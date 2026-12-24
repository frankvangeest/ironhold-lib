use bevy::prelude::*;
use bevy::input::gamepad::{Gamepad, GamepadAxis};
use std::collections::{HashMap, HashSet};
use crate::runtime::messages::*;
use crate::runtime::scene_manager::{
    LoadedKeyBindings, LoadedGamepadBindings, PendingJoinGamepad, PendingEntitySpawns,
};
use crate::capabilities::player::{BoundGamepad, CharacterController, PlayerSlot};
use crate::schema::AppState;
use crate::schema::player::{InputMap, KeyRole};

/// How long a stuck gamepad-binding situation (a bound player's pad has disappeared, or a pending
/// player's seed keeps resolving to a pad another player already holds) must persist before
/// `gamepad_bind_system` logs its one-shot diagnostic `warn!`. Not a design-critical value —
/// see `planning/features/gamepad_player_binding_hardening.md`'s "Open questions".
const GAMEPAD_DIAGNOSTIC_WARN_SECS: f32 = 3.0;

/// A candidate gamepad must have been continuously present (matching `Query<(Entity, &Gamepad)>`
/// without interruption) for at least this long before a pending player's seed is allowed to bind
/// to it. Exists because of a real, hardware-confirmed failure mode found during this feature's
/// own playtest: a single physical Xbox controller can report as **two** separate browser gamepad
/// entries for a brief moment (a `bevy_gilrs`/browser-level artifact — the second, spurious entry
/// disconnects on its own shortly after) — without this debounce, a pending player's seed could
/// permanently lock onto that spurious entry in the brief window before it disappears, since
/// binding is otherwise immediate and (by design) never re-derived once committed. Real hardware
/// showed this isn't a rare unlucky case: the spurious entry reliably wins the lower sorted
/// position (it's discovered first) and reliably outlives at least one `gamepad_bind_system` tick,
/// so without a debounce this reproduced on every single connection attempt with the affected
/// controller, not just occasionally. Not a design-critical exact value; picked to comfortably
/// exceed the observed spurious-entry lifetime without being perceptible as input lag on an
/// ordinary single, stable connection.
const GAMEPAD_STABLE_CONNECT_SECS: f32 = 0.5;

/// Translates global key presses into UI messages using the project's `global_key_bindings`.
/// Only fires in `InGame` state. Runs in the capture layer (`CaptureSet::Ui`, `RunFixedMainLoop`: once per rendered frame, before the
/// tick), not in `FixedUpdate`, so it responds every rendered frame regardless of physics tick rate.
///
/// `LoadedKeyBindings` is a `BTreeMap`, so when two bound keys are pressed in the same frame their
/// `UiEvent`s are written in **key-name order** (e.g. `"Escape"` before `"KeyI"`) on every run and
/// platform. The FSM reads UI events in write order and takes the first matching transition, so a
/// randomly ordered map could change the outcome.
pub fn global_input_system(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    state: Res<State<AppState>>,
    key_bindings: Res<LoadedKeyBindings>,
    mut ui_events: MessageWriter<UiEvent>,
) {
    if *state.get() != AppState::InGame { return; }

    for (key_name, trigger) in &key_bindings.0 {
        if let Some(key_code) = InputMap::parse_key(key_name) {
            if keyboard_input.just_pressed(key_code) {
                ui_events.write(UiEvent::ButtonPressed(trigger.clone()));
            }
        } else {
            // Unknown key name — silently skip. A warning is logged at project load time
            // in check_project_loaded so the designer gets early feedback without spamming.
        }
    }
}

/// Detects a `join`-style press (or any other `global_unclaimed_gamepad_bindings`/
/// `scene_unclaimed_gamepad_bindings` trigger) on an **unclaimed** gamepad and, for the specific
/// purpose of `Action::JoinPlayer` binding the right physical pad to a freshly-joined player,
/// records which pad triggered it in `PendingJoinGamepad`. Only fires in `InGame` state. Must run
/// `CaptureSet::Ui` (before the tick and the interpreters, after `sim_input_capture_system`) so `Action::JoinPlayer`'s executor sees this frame's
/// value, not last frame's.
///
/// No separate "live signal" prefilter is needed: a phantom/dead duplicate gamepad entry (the
/// documented Xbox 360 dual-registration quirk — see `docs/20_data_formats.md`) reports zero for
/// every button forever, so it can never produce the `just_pressed` edge this system requires —
/// requiring that edge on the specifically-bound button already excludes it.
///
/// `PendingJoinGamepad` is **no longer reset here** (fixed-tick plan, Phase 4c): this system runs before the frame's
/// ticks, which may be zero or several, so the slot is cleared at the end of every tick's `Execute`
/// (`clear_tick_payloads_system`), and **while it is still set no new unclaimed-pad join is serviced** (neither the slot nor the
/// `UiEvent`): one join per tick window. A pad that presses in a frame with no tick while another pad's join is waiting is
/// simply not serviced (press again), because a second event would read the first pad's slot (the mispair bug below).
///
/// **At most one (pad, button) match is serviced per tick window, full stop — capped at emission, not
/// just at capture.** `PendingJoinGamepad` can only hold one `Entity`, and nothing downstream can
/// tell which of several same-frame `UiEvent::ButtonPressed` messages a captured pad belongs to
/// (`fsm_interpreter_system` has no concept of "this message paired with that resource
/// value") — so emitting more than one qualifying event in a frame this system also captures a
/// pad for would silently mispair, or worse, both events could resolve to `Action::JoinPlayer`
/// and spawn two players from one pad's worth of same-frame pairing capacity (debug-detective /
/// system-architect finding: an earlier version capped only the `PendingJoinGamepad` write, not
/// the `ui_events.write` call, so a second unclaimed pad's simultaneous press still produced its
/// own `Action::JoinPlayer` with no pad bound — a permanently half-controlled player, since v1 has
/// no hot-leave to undo it). The loop stops (`break` out to the pad loop) the instant the first
/// match is found this frame — deterministic: lowest `Entity::index()`-sorted pad first, and
/// among that pad's own bindings, button-name order (`LoadedGamepadBindings` is a `BTreeMap`; only
/// matters if one pad has two different bound buttons pressed the same frame). A second pad's press, or a
/// second *different* trigger on any pad, this same frame is simply not serviced — not queued, not
/// delayed, just dropped for this frame; the player presses again next frame.
pub fn unclaimed_gamepad_trigger_system(
    state: Res<State<AppState>>,
    gamepad_bindings: Res<LoadedGamepadBindings>,
    gamepad_query: Query<(Entity, &Gamepad)>,
    players: Query<(&BoundGamepad, &CharacterController)>,
    pending_spawns: Res<PendingEntitySpawns>,
    mut pending_join_gamepad: ResMut<PendingJoinGamepad>,
    mut ui_events: MessageWriter<UiEvent>,
    claimed_bindings: Res<crate::runtime::scene_manager::ProjectClaimedGamepadBindings>,
    // The pad edge that triggers a join is consumed from the `FixedUpdate` latch (see `SimInput::consume_pad_button`).
    mut sim_input: ResMut<crate::runtime::sim_input::SimInput>,
    // Pad presses the menu focus driver consumed this frame (`menu_nav_system` runs right before this system): never a join trigger.
    menu_consumed: Res<crate::runtime::menu_focus::MenuInputConsumed>,
) {
    if *state.get() != AppState::InGame { return; }
    if gamepad_bindings.0.is_empty() && claimed_bindings.0.is_empty() { return; }

    let mut sorted_gamepads: Vec<(Entity, &Gamepad)> = gamepad_query.iter().collect();
    sorted_gamepads.sort_by_key(|(e, _)| e.index());

    // A pad is "claimed" if it drives a live player (via that player's resolved `BoundGamepad`),
    // or is already mid-flight through the deferred spawn queue via an undrained hot-join (`SeatFill::Join`)
    // entry's own captured `bound_gamepad` (mirrors the queued-split-fills same-frame double-join
    // guard `Action::JoinPlayer`'s executor already has). `Entity`-based, not the old positional
    // `HashSet<usize>` derived from live `gamepad_index` values — that set went stale the instant
    // any pad connected/disconnected mid-session (e.g. a hot-leave shifting every remaining pad's
    // sorted position), risking a spurious extra join on an already-claimed pad. See
    // `planning/features/gamepad_player_binding_hardening.md`.
    let mut claimed: HashSet<Entity> = players.iter() // det: lookup-only
        .filter_map(|(bound, _)| bound.0)
        .chain(
            pending_spawns.0.iter()
                .filter(|q| q.fill.is_join())
                .filter_map(|q| q.player_config.as_ref().and_then(|pc| pc.bound_gamepad))
        )
        .collect();

    // Also reserve the pad a still-pending authored player's seed is *about* to resolve to.
    // `gamepad_bind_system` (`FixedUpdate`) is what actually writes `BoundGamepad`, but the fixed
    // timestep accumulator can tick zero times in a given frame — so on the very frame a pad first
    // becomes visible (its first press, which on the web is also this system's join-trigger
    // frame), a pending player whose seed resolves to that pad would otherwise look unclaimed for
    // one frame here and lose it to a spurious join before `gamepad_bind_system` ever gets to bind
    // them (debug-detective finding, post-implementation review). Positional on purpose — this is
    // exactly the one-frame gap `gamepad_bind_system` hasn't closed yet, not a live re-derivation
    // of an already-bound player's position.
    let sorted_entities: Vec<Entity> = sorted_gamepads.iter().map(|(e, _)| *e).collect();
    for (bound, controller) in &players {
        if bound.0.is_some() { continue; }
        if let Some(seed) = controller.inputs.gamepad_index {
            if let Some(&e) = sorted_entities.get(seed) {
                claimed.insert(e);
            }
        }
    }

    // Claimed pads: `global_claimed_gamepad_bindings` (a joined player's pause button). Evaluated against the SAME
    // `claimed` set, so a pad is either claimed or unclaimed each frame, never both. Emits `UiEvent` only: it never
    // touches `pending_join_gamepad`. Each trigger fires at most once per frame across ALL pads (pads in sorted order,
    // buttons in `BTreeMap` order), otherwise two players pressing Start together would toggle the pause twice.
    // Deliberately not gated on the pause state: the button that pauses must also resume.
    if !claimed_bindings.0.is_empty() {
        let mut emitted: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for (entity, gamepad) in sorted_gamepads.iter() {
            if !claimed.contains(entity) { continue; }
            for (button_name, trigger) in claimed_bindings.0.iter() {
                let Some(button) = InputMap::parse_gamepad_button(button_name) else { continue };
                // A press the menu focus driver consumed this frame (South on a focused button in a menu context) is not a binding either.
                if menu_consumed.contains(*entity, button) { continue; }
                if gamepad.just_pressed(button) && emitted.insert(trigger.as_str()) {
                    ui_events.write(UiEvent::ButtonPressed(trigger.clone()));
                }
            }
        }
    }

    // One join per tick window: the slot is still set when the last capture's join has not reached a tick yet.
    if pending_join_gamepad.0.is_some() { return; }

    for (entity, gamepad) in sorted_gamepads.iter() {
        if claimed.contains(entity) { continue; }

        let matched_trigger = gamepad_bindings.0.iter().find_map(|(button_name, trigger)| {
            let button = InputMap::parse_gamepad_button(button_name)?;
            // `gamepad_bindings` holds the global AND the scene unclaimed bindings: a press the menu consumed (South on a focused button)
            // does not join, for both.
            if menu_consumed.contains(*entity, button) { return None; }
            gamepad.just_pressed(button).then(|| (button, trigger.clone()))
        });

        if let Some((button, trigger)) = matched_trigger {
            ui_events.write(UiEvent::ButtonPressed(trigger));
            pending_join_gamepad.0 = Some(*entity);
            // An unclaimed pad belongs to no player yet, so no existing player needs this edge; the player this join spawns must not
            // jump on it on the next tick (the latch outlives this system on a frame with no tick).
            sim_input.consume_pad_button(*entity, button);
            break;
        }
    }
}

/// Resolves each pending player's `BoundGamepad` once, using `InputMap.gamepad_index` purely as a
/// one-time seed against the current frame's sorted-by-`Entity::index()` gamepad slice. Once a
/// player binds, their `BoundGamepad` is never touched again (barring a future hot-leave/rejoin) —
/// see `BoundGamepad`'s doc comment in `capabilities/player.rs`. Ordered `.before(
/// input_translator_system)` so a player who binds this tick already has gamepad input applied
/// the same tick.
///
/// Visits every player in one pass — not a per-player branch folded into another system — because
/// of a hard invariant: it must never bind a player to a gamepad `Entity` any other player's
/// `BoundGamepad` already holds. Without this, a cross-*time* race is possible: pad B connects
/// first and binds to P1 (seed 0); P2 (seed 1) is out of range, stays pending; pad A connects
/// later with a *lower* `Entity::index()` than B; the sorted slice becomes `[A, B]`; P2's seed 1
/// now resolves to B — already bound to P1. `claimed` starts from every already-bound player, plus
/// every undrained hot-join spawn's own captured `bound_gamepad` (mirrors
/// `unclaimed_gamepad_trigger_system`'s equivalent chain — a hot-joined player can sit in
/// `PendingEntitySpawns` for one or more frames since `drain_spawn_queue_system` is rate-limited,
/// and without this a pending scene player could bind to the *same* pad in that window, producing
/// two live players on one controller; system-architect/debug-detective finding, post-
/// implementation review) — and grows as this same pass binds new ones, so two players sharing a
/// duplicated `gamepad_index` in one scene can also never both claim the same pad within a single
/// frame (see `planning/features/gamepad_player_binding_hardening.md`'s cross-time-race fix and
/// duplicate-detection sections). Pending candidates are visited in ascending `PlayerSlot` order
/// (not raw query/archetype order) so which player wins a duplicated seed is deterministic and
/// reproducible, not an accident of component layout.
///
/// A displaced pending player is never auto-rebound to a different, already-free pad this session
/// (see the feature plan's "Explicitly out of scope") — it just stays pending, diagnosed by the
/// one-shot `warn!` below once the stuck state persists past `GAMEPAD_DIAGNOSTIC_WARN_SECS`. A
/// seed that simply doesn't resolve to any connected pad (the ordinary "no gamepad plugged in yet"
/// case) is never warned about at all — that's expected, silent, keyboard-only play. Same
/// treatment for a candidate pad that exists but hasn't been continuously present for
/// `GAMEPAD_STABLE_CONNECT_SECS` yet (see that constant's doc comment) — ordinary, silent, no
/// diagnostic; expected to resolve within a fraction of a second in the common case.
pub fn gamepad_bind_system(
    mut query: Query<(Entity, Option<&PlayerSlot>, &CharacterController, &mut BoundGamepad)>,
    spawn_ids: Query<&crate::runtime::SpawnId>,
    gamepad_query: Query<(Entity, &Gamepad)>,
    pending_spawns: Res<PendingEntitySpawns>,
    time: Res<Time>,
    mut stuck_secs: Local<HashMap<Entity, f32>>, // det: order-independent
    mut warned: Local<HashSet<Entity>>, // det: order-independent
    mut stable_secs: Local<HashMap<Entity, f32>>, // det: order-independent
) {
    let mut sorted_gamepads: Vec<Entity> = gamepad_query.iter().map(|(e, _)| e).collect();
    sorted_gamepads.sort_by_key(|e| e.index());
    let connected: HashSet<Entity> = sorted_gamepads.iter().copied().collect(); // det: lookup-only

    // How long each currently-connected gamepad has been continuously present, without
    // interruption — reset to zero (via the `retain` below dropping its entry) the instant it
    // disappears from `gamepad_query`, so a pad that disconnects and reconnects starts its
    // stability clock over rather than picking up where it left off.
    for &e in &sorted_gamepads {
        *stable_secs.entry(e).or_insert(0.0) += time.delta_secs();
    }
    stable_secs.retain(|e, _| connected.contains(e));

    // pad -> the slot of the seat that owns it (for the "already bound to seat p1" text). Lookup-only: never iterated.
    let mut claimed: HashMap<Entity, u32> = query.iter() // det: lookup-only
        .filter_map(|(_, idx, _, bound)| bound.0.map(|pad| (pad, crate::capabilities::player::slot_of(idx))))
        .chain(
            pending_spawns.0.iter()
                .filter(|q| q.fill.is_join())
                .filter_map(|q| q.player_config.as_ref().and_then(|pc| pc.bound_gamepad.map(|pad| (pad, pc.slot))))
        )
        .collect();

    // Stale `Local` entries for despawned players (scene unload, a future hot-leave) would
    // otherwise persist for the rest of the session — harmless (Bevy's entity generation prevents
    // a recycled index from false-matching), just an unbounded leak. Pruned once per call, cheap:
    // both `retain` calls are no-ops in the common case where nothing is currently stuck.
    if !stuck_secs.is_empty() {
        stuck_secs.retain(|&e, _| query.contains(e));
    }
    if !warned.is_empty() {
        warned.retain(|&e| query.contains(e));
    }

    // R2: unbound players claim a pad in player-number order (P1 first); two sharing a number go to the lower `SpawnId`, never to query order.
    let mut pending_order: Vec<(u32, Option<&str>, Entity)> = query.iter()
        // Only players with a gamepad seed can ever claim a pad (the loop below skips the others first), so a keyboard-only scene collects nothing here.
        .filter(|(_, _, controller, bound)| bound.0.is_none() && controller.inputs.gamepad_index.is_some())
        .map(|(e, idx, _, _)| (crate::capabilities::player::slot_of(idx), spawn_ids.get(e).ok().map(|s| s.0.as_str()), e))
        .collect();
    pending_order.sort_by(|a, b| crate::runtime::ordering::cmp_player(a.0, a.1, b.0, b.1));

    for (player_entity, player_index, _controller, bound) in &query {
        let Some(gp_entity) = bound.0 else { continue };
        if connected.contains(&gp_entity) {
            stuck_secs.remove(&player_entity);
            warned.remove(&player_entity);
        } else {
            let elapsed = stuck_secs.entry(player_entity).or_insert(0.0);
            *elapsed += time.delta_secs();
            if *elapsed >= GAMEPAD_DIAGNOSTIC_WARN_SECS && warned.insert(player_entity) {
                warn!(
                    "Seat {}: controller disconnected — reconnect it to the same port to resume controller input (keyboard bindings, if any, are unaffected).",
                    crate::schema::seat_name(crate::capabilities::player::slot_of(player_index))
                );
            }
        }
    }

    for (_, _, player_entity) in pending_order {
        let Ok((_, player_index, controller, mut bound)) = query.get_mut(player_entity) else { continue };
        let Some(seed) = controller.inputs.gamepad_index else { continue };
        let Some(&gp_entity) = sorted_gamepads.get(seed) else { continue };

        if let Some(&owner) = claimed.get(&gp_entity) {
            let elapsed = stuck_secs.entry(player_entity).or_insert(0.0);
            *elapsed += time.delta_secs();
            if *elapsed >= GAMEPAD_DIAGNOSTIC_WARN_SECS && warned.insert(player_entity) {
                warn!(
                    "Seat {}: controller {} is already bound to seat {}; seat {} stays on the keyboard. Give each seat its own gamepad: number in seat_inputs.",
                    crate::schema::seat_name(crate::capabilities::player::slot_of(player_index)), seed + 1,
                    crate::schema::seat_name(owner),
                    crate::schema::seat_name(crate::capabilities::player::slot_of(player_index))
                );
            }
            continue;
        }

        if stable_secs.get(&gp_entity).copied().unwrap_or(0.0) < GAMEPAD_STABLE_CONNECT_SECS {
            continue;
        }

        bound.0 = Some(gp_entity);
        claimed.insert(gp_entity, crate::capabilities::player::slot_of(player_index));
        stuck_secs.remove(&player_entity);
        warned.remove(&player_entity);
    }
}

pub fn input_translator_system(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    query: Query<(Entity, &CharacterController, Option<&BoundGamepad>)>,
    gamepad_query: Query<&Gamepad>,
    first_person_cameras: Query<
        &crate::capabilities::camera::CameraTargets,
        With<crate::capabilities::camera::FirstPersonCameraMode>,
    >,
    mut input_events: MessageWriter<InputActionMessage>,
    // Polled edges (`just_pressed`) come from the latch, not from `ButtonInput`/`Gamepad`: this system runs in `FixedUpdate`, which
    // runs 0 to 16 times per frame (fixed-tick plan, Phase 2). Held state (`pressed`, the sticks) is still sampled live.
    sim_input: crate::runtime::sim_input::SimInputRead,
    #[cfg(feature = "inspector")]
    inspector_enabled: Option<Res<crate::inspector::InspectorEnabled>>,
) {
    #[cfg(feature = "inspector")]
    if let Some(enabled) = inspector_enabled {
        if enabled.0 {
            return;
        }
    }

    for (entity, controller, bound) in &query {
        // A player's `BoundGamepad` is resolved once by `gamepad_bind_system` and never
        // re-derived from a live sorted position here — immune to any other pad's
        // connect/disconnect churn. `None` (still pending, no gamepad_index authored, or the
        // component simply isn't present on this entity — e.g. a minimal test-constructed player)
        // simply means no gamepad input this tick; keyboard bindings are unaffected either way.
        let pad_entity = bound.and_then(|b| b.0);
        let gamepad = pad_entity.and_then(|e| gamepad_query.get(e).ok());

        let mut move_vec = Vec2::ZERO;
        let mut turn = 0.0;

        if let Some(key) = controller.inputs.key(KeyRole::Forward) {
            if keyboard_input.pressed(key) { move_vec.y += 1.0; }
        }
        if let Some(key) = controller.inputs.key(KeyRole::Backward) {
            if keyboard_input.pressed(key) { move_vec.y -= 1.0; }
        }
        // Strafe keys always move sideways and turn keys always turn, whatever mouse button is held.
        if let Some(key) = controller.inputs.key(KeyRole::StrafeRight) {
            if keyboard_input.pressed(key) { move_vec.x += 1.0; }
        }
        if let Some(key) = controller.inputs.key(KeyRole::StrafeLeft) {
            if keyboard_input.pressed(key) { move_vec.x -= 1.0; }
        }
        if let Some(key) = controller.inputs.key(KeyRole::TurnLeft) {
            if keyboard_input.pressed(key) { turn += 1.0; }
        }
        if let Some(key) = controller.inputs.key(KeyRole::TurnRight) {
            if keyboard_input.pressed(key) { turn -= 1.0; }
        }

        // Gamepad, when bound: left stick strafes/moves, right stick turns (a gamepad has separate sticks for move and turn).
        if let Some(gp) = gamepad {
            // Every stick read goes through `runtime/stick.rs` (a scaled radial zone on the whole vector), never a per-axis cut.
            let left = crate::runtime::stick::move_stick(
                Vec2::new(gp.get(GamepadAxis::LeftStickX).unwrap_or(0.0), gp.get(GamepadAxis::LeftStickY).unwrap_or(0.0)),
                controller.inputs.left_stick_deadzone,
            );
            move_vec += left;

            // A player seen through a `FirstPerson` camera gets right-stick look from
            // `first_person_camera_system` (the one owner of that stick); also emitting `Turn`
            // here would turn the character twice. Decided from the live camera, not from
            // `InputMap.controls`, because `SetCameraMode` can swap the camera at runtime.
            // `first()`, like `first_person_camera_system`, which only drives a camera's first target.
            let first_person_look = first_person_cameras.iter().any(|t| t.0.first() == Some(&entity));
            if !first_person_look {
                // The turn uses the radial zone plus the small axial zone (`split_role_stick`), no look curve: steering stays responsive, and
                // sideways slop while the stick is held fully up (tilting the camera) does not turn the character. Y is discarded (it is the pitch).
                let right = crate::runtime::stick::split_role_stick(
                    Vec2::new(gp.get(GamepadAxis::RightStickX).unwrap_or(0.0), gp.get(GamepadAxis::RightStickY).unwrap_or(0.0)),
                    controller.inputs.right_stick_deadzone,
                );
                turn -= right.x;
            }
        }

        // `clamp_length_max` (not `normalize`) so a fully-analog gamepad tilt keeps its
        // magnitude — only a diagonal keyboard press (length > 1) gets scaled down.
        if move_vec != Vec2::ZERO {
            input_events.write(InputActionMessage {
                entity,
                action: InputAction::Move(move_vec.clamp_length_max(1.0)),
            });
        }

        if turn != 0.0 {
            input_events.write(InputActionMessage {
                entity,
                action: InputAction::Turn(turn),
            });
        }

        let gamepad_jump = controller.inputs.pad_button(crate::schema::player::PadRole::Jump);
        let jump_pressed = controller.inputs.key(KeyRole::Jump)
            .map(|k| sim_input.key_just_pressed(k))
            .unwrap_or(false)
            || pad_entity.zip(gamepad_jump).map(|(pad, btn)| sim_input.gamepad_just_pressed(pad, btn)).unwrap_or(false);
        if jump_pressed {
            input_events.write(InputActionMessage {
                entity,
                action: InputAction::Jump(true),
            });
        }

        let gamepad_run = controller.inputs.pad_button(crate::schema::player::PadRole::Run);
        if controller.inputs.run_mode == crate::schema::player::RunMode::Hold {
            // Hold: report the held state every tick so releasing the key stops the run;
            // `player_movement_system` sets `is_running` from it instead of toggling.
            let held = controller.inputs.key(KeyRole::Run)
                .map(|k| keyboard_input.pressed(k))
                .unwrap_or(false)
                || gamepad.zip(gamepad_run).map(|(gp, btn)| gp.pressed(btn)).unwrap_or(false);
            input_events.write(InputActionMessage {
                entity,
                action: InputAction::Run(held),
            });
        } else {
            let run_pressed = controller.inputs.key(KeyRole::Run)
                .map(|k| sim_input.key_just_pressed(k))
                .unwrap_or(false)
                || pad_entity.zip(gamepad_run).map(|(pad, btn)| sim_input.gamepad_just_pressed(pad, btn)).unwrap_or(false);
            if run_pressed {
                input_events.write(InputActionMessage {
                    entity,
                    action: InputAction::Run(true),
                });
            }
        }
    }
}
