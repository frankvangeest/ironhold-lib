use bevy::prelude::*;
use bevy::input::gamepad::Gamepad;
use crate::capabilities::player::{BoundGamepad, CharacterController};
use crate::runtime::sim_input::SimInputRead;
use crate::capabilities::inventory::{has_item, LoadedInventoryUi, PlayerInventory};
use crate::runtime::messages::*;
use crate::runtime::scene_manager::SpawnId;

/// Marks an entity as player-interactable.
///
/// When the player presses the interact key (configured via `inputs.interact` in the player prefab, default: `"KeyF"`) the system acts on the
/// NEAREST interactable within its `radius` metres (R1; a tie goes to the id that sorts first; one carrying [`GameplayHidden`] is skipped). It emits:
///   `GameEvent::Trigger("entity.interacted:{spawn_id}")`
/// unless `requires_item` is set and the player's `PlayerInventory` lacks that item key, in which
/// case it emits `GameEvent::Trigger("entity.interact_blocked:{spawn_id}")` instead.
///
/// The response is configured in RON — either in `state_machine.ron` or the entity's own
/// `.behavior.ron` file.
#[derive(Component)]
pub struct Interactable {
    /// Player must be closer than this (metres) to trigger interaction.
    pub radius: f32,
    /// Optional hint shown near the entity when the player enters range.
    /// Not yet rendered — reserved for a future UI pass.
    pub hint_text: Option<String>,
    /// Optional `items.ron` catalog key the player must hold in `PlayerInventory` to interact.
    /// `None` (the default) means no gate — unchanged legacy behavior.
    pub requires_item: Option<String>,
}

/// Simulation-owned "hidden by the designer" flag: inserted by `Action::SetEntityVisible(visible: false)` and removed by `visible: true`, never by the engine's
/// own presentation code. `interactable_system` skips an entity that carries it. It is NOT `Visibility`: the animation guard inserts `Visibility::Hidden` on every
/// `animation_policy` entity at spawn and reveals it once its asset has loaded, so reading `Visibility` in the fixed tick would make interact depend on asset IO
/// timing (not replay-deterministic, and different on native and WASM).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct GameplayHidden;

/// Checks each frame whether each player is within range of any `Interactable` entity
/// and that player's own interact key/button was just pressed. The interact key is read from
/// each player's own `InputMap.interact` field (default: `"KeyF"`); the gamepad equivalent from
/// `InputMap.gamepad_interact` (default: `"West"`). Runs in the fixed tick (`GameStreamSet::Interact`, behind the `SimActive` latch as a
/// set condition); the key and button edges come from the `SimInput` latch, so a press made on a frame that runs no tick is not lost.
///
/// Per-player loop (mirrors `tab_targeting_system`'s shape) — this system previously used
/// `player_query.single()`, which fails and early-returns for *every* player the moment a scene
/// has 2+ `CharacterController`s, so interact silently did nothing for anyone in any
/// local-coop/split-screen scene. Found during `gamepad_controller_input.md`'s plan review
/// (system-architect, 2026-07-19); fixed independently of that feature since the bug predates
/// gamepad input entirely. The gamepad check below was added by that same feature once this fix
/// landed — folds into the per-player loop exactly like `tab_targeting_system`'s own gamepad
/// fold, so gamepad-interact works in local co-op too, not just single-player.
pub fn interactable_system(
    input: SimInputRead,
    player_query: Query<(&Transform, &CharacterController, Option<&BoundGamepad>, Option<&SpawnId>)>,
    gamepad_query: Query<&Gamepad>,
    interactables: Query<(&Transform, &SpawnId, &Interactable), Without<GameplayHidden>>,
    mut game_events: MessageWriter<GameEvent>,
    inventory_ui: Res<LoadedInventoryUi>,
    player_inventory: Res<PlayerInventory>,
    mut blocked_logged: Local<bool>,
) {
    // Log once per block, not once per frame: this system runs every frame.
    if let Some(panel) = inventory_ui.blocking_panel() {
        if !*blocked_logged {
            debug!("interact suppressed: the {:?} panel is open", panel);
            *blocked_logged = true;
        }
        return;
    }
    *blocked_logged = false;

    // D4: players that pressed this tick are visited in `SpawnId` order, never query order; nothing is collected or sorted unless a press happened.
    // R1: each pressing player acts on the NEAREST interactable in range only (a tie goes to the id that sorts first); one hidden by `SetEntityVisible` is skipped.
    let mut pressed_players: Vec<(&Transform, Option<&SpawnId>)> = Vec::new();
    for (player_transform, controller, bound, player_id) in &player_query {
        let keyboard_pressed = controller.inputs.key("interact")
            .map(|k| input.key_just_pressed(k))
            .unwrap_or(false);
        let pad = bound.and_then(|b| b.0).filter(|e| gamepad_query.get(*e).is_ok());
        let gamepad_interact = controller.inputs.gamepad_button("interact");
        let gamepad_pressed = pad.zip(gamepad_interact)
            .map(|(pad, btn)| input.gamepad_just_pressed(pad, btn))
            .unwrap_or(false);
        if keyboard_pressed || gamepad_pressed {
            pressed_players.push((player_transform, player_id));
        }
    }
    if pressed_players.is_empty() {
        return;
    }
    pressed_players.sort_by(|a, b| crate::runtime::ordering::cmp_id(a.1.map(|s| s.0.as_str()), b.1.map(|s| s.0.as_str())));
    for (player_transform, _) in pressed_players {
        let mut nearest: Option<(f32, &SpawnId, &Interactable)> = None;
        for (transform, spawn_id, interactable) in &interactables {
            let dist = player_transform.translation.distance(transform.translation);
            // `is_finite` is the precondition of `cmp_dist_then_id`; `<=` alone would also reject NaN.
            if !(dist.is_finite() && dist <= interactable.radius) {
                continue;
            }
            let better = nearest.map_or(true, |(best_dist, best_id, _)| {
                crate::runtime::ordering::cmp_dist_then_id(dist, Some(spawn_id.0.as_str()), best_dist, Some(best_id.0.as_str())).is_lt()
            });
            if better {
                nearest = Some((dist, spawn_id, interactable));
            }
        }
        if let Some((_, spawn_id, interactable)) = nearest {
            let gated_and_missing = interactable.requires_item.as_deref()
                .is_some_and(|key| !has_item(&player_inventory.slots, key));
            // A blocked interact still counts as "hit something": the press landed on the nearest entity and was refused, which is not the same as pressing
            // interact with nothing in range (see planning/features/item_gated_interactable.md). The nearest wins whatever its gate.
            if gated_and_missing {
                info!("Interact blocked (missing item) on: {}", spawn_id.0);
                game_events.write(GameEvent::Trigger(format!("entity.interact_blocked:{}", spawn_id.0)));
            } else {
                info!("Interacted with: {}", spawn_id.0);
                game_events.write(GameEvent::Trigger(format!("entity.interacted:{}", spawn_id.0)));
            }
        } else {
            game_events.write(GameEvent::Trigger("player.attack_missed".to_string()));
        }
    }
}
