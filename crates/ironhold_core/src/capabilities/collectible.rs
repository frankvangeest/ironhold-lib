use bevy::prelude::*;
use bevy_rapier3d::prelude::*;
use crate::capabilities::player::CharacterController;
use crate::capabilities::inventory::LoadedInventoryUi;
use crate::runtime::messages::GameEvent;
use crate::runtime::scene_manager::SpawnId;

/// Marker component placed on any sensor entity that should be removed when the player
/// walks through it. The entity must also have `Collider + Sensor + ActiveEvents::COLLISION_EVENTS`
/// so Rapier generates `CollisionEvent`s on overlap.
///
/// On overlap, `collectible_system` emits:
///   `GameEvent::Trigger("entity.collected:{spawn_id}")`
///
/// This fires into the normal Message → Interpreter → Action → Executor pipeline.
/// What actually happens on collection (Despawn, PlaySound, IncrementVariable, etc.) is defined
/// entirely in `state_machine.ron` — no recompile needed to change collectible behaviour.
#[derive(Component)]
pub struct Collectable;

/// Reads Rapier `CollisionEvent::Started` pairs and fires a `UiEvent` trigger for any
/// `Collectable` entity touched by the player. The trigger name follows the convention
/// `"entity.collected:{spawn_id}"` so rules in `state_machine.ron` can match it.
///
/// Runs in `FixedUpdate` (`GameStreamSet::World`). Reads `CollisionEventQueue`, which `clear_collision_events_system` empties after the world
/// readers of an active tick, so a collision that happens while a modal panel blocks the pickup is always dropped. (Before Phase 4a an unread `Started` could stay buffered for a frame or two and fire late if the panel closed in that window; a pickup is now never granted for a collision that happened under the panel.)
pub fn collectible_system(
    collision_events: Res<crate::capabilities::physics::CollisionEventQueue>,
    players: Query<(), With<CharacterController>>,
    collectibles: Query<&SpawnId, With<Collectable>>,
    mut game_events: MessageWriter<GameEvent>,
    inventory_ui: Res<LoadedInventoryUi>,
    mut blocked_logged: Local<bool>,
) {
    // Log once per block, not once per frame: this system runs every fixed tick.
    if let Some(panel) = inventory_ui.blocking_panel() {
        if !*blocked_logged {
            debug!("pickup suppressed: the {:?} panel is open", panel);
            *blocked_logged = true;
        }
        return;
    }
    *blocked_logged = false;

    // Rapier's event order follows its own handle order, which is not stable across spawn history: the events are written in `SpawnId` order (D4; stable,
    // so one collectible keeps its own order).
    let mut collected: Vec<&str> = Vec::new();
    for event in collision_events.0.iter() {
        let CollisionEvent::Started(e1, e2, _flags) = event else { continue };

        let collectible_entity = if players.contains(*e1) && collectibles.contains(*e2) {
            *e2
        } else if players.contains(*e2) && collectibles.contains(*e1) {
            *e1
        } else {
            continue;
        };

        if let Ok(spawn_id) = collectibles.get(collectible_entity) {
            collected.push(spawn_id.0.as_str());
        }
    }
    if collected.len() > 1 {
        collected.sort_by(|a, b| crate::runtime::ordering::cmp_id(Some(a), Some(b)));
    }
    for id in collected {
        info!("Collected: {}", id);
        game_events.write(GameEvent::Trigger(format!("entity.collected:{}", id)));
    }
}
