//! `SimInput`: the polled input edges (`just_pressed`) a fixed-tick system reads, latched across frames
//! (`planning/features/gameplay_fixed_tick_pipeline.md`, Phase 2).
//!
//! # Why
//! `ButtonInput::just_pressed` is cleared every `PreUpdate`, but `FixedUpdate` runs 0 to 16 times per frame. A fixed-tick reader
//! therefore *loses* a press made on a frame that runs no tick (about 56 % of frames at 144 Hz) and sees it *twice* on a frame that
//! runs two (about 4 a second at 60 Hz, every frame at 30 fps). Messages do not have this problem (the buffers flip only after a tick
//! has run); polled state does.
//!
//! # How
//! - [`sim_input_capture_system`] runs **once per frame** in `RunFixedMainLoopSystems::BeforeFixedMainLoop` (after `PreUpdate` fed the
//!   input resources, before any tick) and *unions* the frame's edges into [`SimInput`]: a frame with no tick accumulates, a press and a
//!   release between two ticks both survive.
//! - [`clear_sim_input_edges`] runs **last in every tick** (`FixedLast`), so only the first tick of a multi-tick frame sees an edge.
//! - Level state (held keys, stick axes) is not latched: it is sampled live at tick time.
//! - While the clock is held (`!SimClock::is_running()`) or `Time<Virtual>` is paused, capture **skips and clears** the edges: a held
//!   clock runs zero ticks until the pause control tick of a later phase, so latched edges would fire on the first tick after Resume
//!   (today they are dropped). This is engine plumbing, an allowed exception to "gameplay never reads `Time<Virtual>::is_paused()`".
//! - Gamepad edges are captured **per pad `Entity`** and resolved to the owning player in the tick (through `BoundGamepad`): a pad that
//!   binds in this very tick keeps its press, because `gamepad_bind_system` runs after capture.
//! - A press the capture layer already **used as a trigger for an unclaimed pad** (the hot-join) is removed from the latch
//!   ([`SimInput::consume_pad_button`]), so the player it spawns does not also jump on it; a Replace-mode scene load clears the whole latch
//!   (`spawn_scene_v2`). Keyboard edges are not consumed: a key bound to both a trigger and jump keeps both effects.
//!
//! Fixed-tick systems read edges through [`SimInputRead`], which (in debug builds, so in tests) panics when read outside `FixedMain`:
//! an `Update` reader would see an empty latch on every frame that had a tick (the clear ran in `FixedLast`). Only readers that already
//! live in `FixedUpdate` migrate to it (`input_translator_system`); `Update` readers switch when their schedule moves (Phase 4).
//!
//! `SimInput` plus the message streams is the command stream a replay or lockstep layer records (the plan's convergence target).

use bevy::ecs::system::SystemParam;
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::prelude::*;

use crate::runtime::sim_clock::SimClock;

/// The edges latched since the last tick cleared them. Small `Vec`s, not sets: a frame has a handful of edges at most, and nothing
/// iterates them in a gameplay-visible order.
#[derive(Resource, Default, Debug)]
pub struct SimInput {
    keys: Vec<KeyCode>,
    pad_buttons: Vec<(Entity, GamepadButton)>,
}

impl SimInput {
    /// `true` when no edge is latched.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.pad_buttons.is_empty()
    }

    /// Drops every latched edge. Also used by a Replace-mode scene load (the keys of the old scene must not reach the new world's first step).
    pub(crate) fn clear(&mut self) {
        self.keys.clear();
        self.pad_buttons.clear();
    }

    /// Removes a latched pad edge because the capture layer's join trigger (`unclaimed_gamepad_trigger_system`, which runs right after the capture) already used it. The case: on a frame with no tick the latch is
    /// not cleared before `Update`, so the press that made an unclaimed pad join would otherwise still be latched when the new player's
    /// first tick runs (the join spawns the player in `Update`, after the trigger), and the joiner would jump the moment it spawned (`South` is both the join and the default jump button).
    /// Only for edges of a pad **no player owns** (an unclaimed pad): an owned pad's edge is meant for its player.
    pub fn consume_pad_button(&mut self, pad: Entity, button: GamepadButton) {
        self.pad_buttons.retain(|edge| *edge != (pad, button));
    }
}

/// `true` only while a `FixedMain` tick is running (set in `FixedFirst`, cleared in `FixedLast`). Bevy exposes no "current schedule", and
/// [`SimInputRead`] needs one. **The tick owns it** (tests aside, through `support::run_input_translator_once`): it only feeds a
/// `debug_assert!`, so the two systems that write it are registered in debug builds only (`cfg(debug_assertions)`; a `--dev` WASM build
/// keeps them, a release build has neither the systems nor the check).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InFixedMain(pub bool);

/// Read access to [`SimInput`] for fixed-tick systems. Panics in debug builds when used outside `FixedMain`.
#[derive(SystemParam)]
pub struct SimInputRead<'w> {
    input: Res<'w, SimInput>,
    in_fixed_main: Res<'w, InFixedMain>,
}

impl SimInputRead<'_> {
    /// Was `key` pressed (a new edge) since the previous tick? Only the first tick of a frame sees it.
    pub fn key_just_pressed(&self, key: KeyCode) -> bool {
        self.assert_in_fixed_main();
        self.input.keys.contains(&key)
    }

    /// Was `button` on the gamepad `pad` pressed (a new edge) since the previous tick? `pad` is the gamepad's `Entity`
    /// (`BoundGamepad.0`), resolved to its owner by the caller in the tick.
    pub fn gamepad_just_pressed(&self, pad: Entity, button: GamepadButton) -> bool {
        self.assert_in_fixed_main();
        self.input.pad_buttons.contains(&(pad, button))
    }

    fn assert_in_fixed_main(&self) {
        debug_assert!(
            self.in_fixed_main.0,
            "SimInput was read outside FixedMain: its edges are cleared at the end of every tick, so an Update reader would see an empty latch \
             (planning/features/gameplay_fixed_tick_pipeline.md, Phase 2). Only a system that already runs in FixedUpdate may read it."
        );
    }
}

/// Unions this frame's polled edges into [`SimInput`]. Runs once per frame before the fixed loop; skips and clears while the sim is held.
pub fn sim_input_capture_system(
    keyboard: Res<ButtonInput<KeyCode>>,
    gamepads: Query<(Entity, &Gamepad)>,
    clock: Res<SimClock>,
    virtual_time: Res<Time<Virtual>>,
    mut sim_input: ResMut<SimInput>,
) {
    if !clock.is_running() || virtual_time.is_paused() {
        if !sim_input.is_empty() {
            sim_input.clear();
        }
        return;
    }
    // Collect first, so a frame with no new edge never takes the mutable borrow (it would mark the resource changed every frame).
    let new_keys: Vec<KeyCode> = keyboard.get_just_pressed().copied().collect();
    let mut new_pad_buttons: Vec<(Entity, GamepadButton)> = Vec::new();
    for (pad, gamepad) in &gamepads {
        new_pad_buttons.extend(gamepad.get_just_pressed().map(|button| (pad, *button)));
    }
    if new_keys.is_empty() && new_pad_buttons.is_empty() {
        return;
    }
    for key in new_keys {
        if !sim_input.keys.contains(&key) {
            sim_input.keys.push(key);
        }
    }
    for edge in new_pad_buttons {
        if !sim_input.pad_buttons.contains(&edge) {
            sim_input.pad_buttons.push(edge);
        }
    }
}

/// Clears the latched edges. Runs last in every tick, before [`leave_fixed_main`].
pub fn clear_sim_input_edges(mut sim_input: ResMut<SimInput>) {
    if !sim_input.is_empty() {
        sim_input.clear();
    }
}

/// Marks the start of a tick for [`SimInputRead`]'s guard. Runs first in `FixedFirst` (debug builds only).
pub fn enter_fixed_main(mut flag: ResMut<InFixedMain>) {
    flag.0 = true;
}

/// Marks the end of a tick. Runs after [`clear_sim_input_edges`] in `FixedLast` (debug builds only).
pub fn leave_fixed_main(mut flag: ResMut<InFixedMain>) {
    flag.0 = false;
}

/// Inserts [`SimInput`] and wires the capture, the end-of-tick clear and the `FixedMain` guard.
pub struct SimInputPlugin;

impl Plugin for SimInputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SimInput>()
            .init_resource::<InFixedMain>()
            .add_systems(
                RunFixedMainLoop,
                sim_input_capture_system.in_set(crate::runtime::schedule::CaptureSet::Latch),
            )
            .add_systems(FixedLast, clear_sim_input_edges);
        // The guard exists to catch an `Update` reader in tests and dev builds; a release build pays nothing for it. The two clears are
        // ordered explicitly (both in `FixedLast`): the latch is emptied, then the guard drops.
        #[cfg(debug_assertions)]
        app.add_systems(FixedFirst, enter_fixed_main)
            .add_systems(FixedLast, leave_fixed_main.after(clear_sim_input_edges));
    }
}
