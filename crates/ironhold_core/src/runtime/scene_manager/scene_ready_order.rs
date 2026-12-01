//! `scene.ready` is the first event a new scene's rules read (fixed-tick plan, Phase 4c, Open questions 11, 13 and 14).
//!
//! The scene stream (`spawn_scene_v2`) stays in `Update`, after the fixed tick, so `SceneEvent::Ready` is written *after* the tick of the load
//! frame and first read by the next frame's first tick, together with everything captured meanwhile (the keys of the first `InGame` frame, a
//! click on the old screen). Inside one step the interpreters read UI events, then game events, then scene events, which would put `scene.ready`
//! last. **One watermark per stream, stamped where `Ready` is written** ([`SceneReadyWatermark`]) restores the order the designer expects without
//! reordering any other step:
//!
//! A step whose scene events contain `Ready` (and for which a stamp exists) is interpreted in four phases:
//!  1. UI events, then game events, with a message id **below** their stream's stamp (the old scene's leftovers: an old-UI button click captured
//!     before the load, `action_bar.activated`, threshold crossings, `game.resumed` of the Retry step), today's UI -> Game order;
//!  2. all scene events in write order (`Unloading`, `Requested`, `Loaded`, `Ready`);
//!  3. UI events at or above the stamp (the new scene's first keys and clicks);
//!  4. game events at or above the stamp (a `backend_glue` reply written in the `Ready` frame, after the stamp, counts as new; one that arrived while the
//!     scene loaded was read by a tick of the old world, which keeps ticking until the teardown: `scene_replace.rs`).
//!
//! Every other step keeps today's UI -> Game -> Scene order. The latest stamp wins and **no interpreter clears it**: `fsm_interpreter_system`
//! returns early without a `LoadedStateMachine` and `entity_fsm_interpreter_system` without events, so a clear in one of them would make the
//! two see different orders. An interpreter only looks at the stamp on a step whose scene events contain `Ready`, and two `Ready` events cannot
//! meet in one step (the executor runs only in ticks, and an overlay load never writes `Ready`). Without a stamp (a test that writes `Ready`
//! directly) the order stays UI -> Game -> Scene. **Never move `Ready` alone ahead of the rest**: it would run before `scene.unloading` and
//! `scene.requested` of the same load.
//!
//! The state-machine interpreter pushes the phase 1-2 actions to the **front** of the `ActionQueue` (`ActionQueue::push_front_all`), so the
//! scene's `scene.ready` actions run before the behaviours' `entry_actions`, despawns and dialogue that `Emit` pushed earlier in the same tick
//! (Open question 13). The entity interpreter keeps a plain `push`, so an entity's own `scene.ready` reaction runs after its `entry_actions`.

use bevy::prelude::*;

use crate::runtime::messages::{GameEvent, SceneEvent, UiEvent};
use crate::runtime::scene_manager::action_substitution::scene_path_stem;

/// The next message id of the UI and the game stream at the moment `spawn_scene_v2` wrote `SceneEvent::Ready` (`None` until the first load).
/// Messages with a smaller id were written before the load finished (the old scene's leftovers); the rest belong to the new scene.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneReadyWatermark {
    pub ui: Option<usize>,
    pub game: Option<usize>,
}

impl SceneReadyWatermark {
    /// Stamps both streams with the id the next message of each will get (`oldest + len`: the ids are a running count that buffer swaps
    /// never reset).
    pub fn stamp(&mut self, ui: &Messages<UiEvent>, game: &Messages<GameEvent>) {
        self.ui = Some(ui.oldest_message_count() + ui.len());
        self.game = Some(game.oldest_message_count() + game.len());
    }

    fn both(&self) -> Option<(usize, usize)> {
        Some((self.ui?, self.game?))
    }
}

/// The names an interpreter matches this step, in interpretation order.
pub struct StepEvents {
    pub names: Vec<String>,
    /// How many leading names are phase 1-2 of a `scene.ready` step (their actions go to the front of the `ActionQueue`); `0` on every other step.
    pub front: usize,
}

fn scene_event_name(event: &SceneEvent) -> String {
    match event {
        SceneEvent::Requested(p) => format!("scene.requested:{}", scene_path_stem(p).unwrap_or_default()),
        SceneEvent::Loaded(p) => format!("scene.loaded:{}", scene_path_stem(p).unwrap_or_default()),
        SceneEvent::Ready(p) => format!("scene.ready:{}", scene_path_stem(p).unwrap_or_default()),
        SceneEvent::Unloading(p) => format!("scene.unloading:{}", scene_path_stem(p).unwrap_or_default()),
    }
}

/// Reads this step's three message streams and returns their names in the order described in the module docs.
pub fn collect_step_events(
    ui_events: &mut MessageReader<UiEvent>,
    game_events: &mut MessageReader<GameEvent>,
    scene_events: &mut MessageReader<SceneEvent>,
    watermark: &SceneReadyWatermark,
) -> StepEvents {
    let ui: Vec<(usize, String)> = ui_events
        .read_with_id()
        .map(|(event, id)| {
            let UiEvent::ButtonPressed(trigger) = event;
            (id.id, format!("ui.button_pressed:{}", trigger))
        })
        .collect();
    let game: Vec<(usize, String)> = game_events
        .read_with_id()
        .map(|(event, id)| {
            let GameEvent::Trigger(name) = event;
            // Trigger names are used as-is; the caller namespaces them (e.g. "entity.collected:coin_01").
            (id.id, name.clone())
        })
        .collect();
    let mut has_ready = false;
    let scene: Vec<String> = scene_events
        .read()
        .map(|event| {
            has_ready |= matches!(event, SceneEvent::Ready(_));
            scene_event_name(event)
        })
        .collect();

    let mut names = Vec::with_capacity(ui.len() + game.len() + scene.len());
    let stamp = if has_ready { watermark.both() } else { None };
    let Some((ui_stamp, game_stamp)) = stamp else {
        names.extend(ui.into_iter().map(|(_, n)| n));
        names.extend(game.into_iter().map(|(_, n)| n));
        names.extend(scene);
        return StepEvents { names, front: 0 };
    };

    let (old_ui, new_ui): (Vec<_>, Vec<_>) = ui.into_iter().partition(|(id, _)| *id < ui_stamp);
    let (old_game, new_game): (Vec<_>, Vec<_>) = game.into_iter().partition(|(id, _)| *id < game_stamp);
    names.extend(old_ui.into_iter().map(|(_, n)| n));
    names.extend(old_game.into_iter().map(|(_, n)| n));
    names.extend(scene);
    let front = names.len();
    names.extend(new_ui.into_iter().map(|(_, n)| n));
    names.extend(new_game.into_iter().map(|(_, n)| n));
    StepEvents { names, front }
}
