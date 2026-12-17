//! The open seats of the current scene (S1b-1c): the scene's `seats:` list resolved once at Replace load into the `OpenSeats` resource, which the
//! hot-join arms (`Action::JoinPlayer`, `Action::JoinPlayerBySeat`) read instead of the scene asset. An overlay load never touches it.

use bevy::prelude::*;

use crate::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabKind};
use crate::schema::scene_v2::GameSceneV2;
use crate::schema::seat::seat_name;

/// One open seat, resolved at scene load: the seat's 0-based slot, the player prefab a joiner plays, its model path and the spawn point name.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenSeat {
    pub slot: u32,
    pub prefab_key: String,
    pub model_path: String,
    /// The `spawn_points` name (written, else `player_{n}_start`). May be absent from the scene: the join then falls back to the primary player's position.
    pub spawn_point: String,
}

/// The current scene's open seats, ordered by seat (a `Vec`, no hash container). Overwritten on every Replace load, untouched by overlays.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct OpenSeats(pub Vec<OpenSeat>);

impl OpenSeats {
    /// The open seat with this 0-based slot.
    pub fn get(&self, slot: u32) -> Option<&OpenSeat> {
        self.0.iter().find(|s| s.slot == slot)
    }

    pub fn contains(&self, slot: u32) -> bool {
        self.get(slot).is_some()
    }
}

/// Resolves a scene's `seats:` into the open list, plus the load warnings (pure, so a test can read the texts). `placed_slots` are the seats the scene's
/// `entities:` players hold (after assignment). Each entry is resolved once; a broken one is dropped with one warning, so it no longer hides valid ones.
pub fn resolve_open_seats(
    scene: &GameSceneV2,
    placed_slots: &[u32],
    prefab_catalog: &PrefabCatalog,
    asset_catalog: &AssetCatalog,
) -> (OpenSeats, Vec<String>) {
    let mut warnings = Vec::new();
    let mut out: Vec<OpenSeat> = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    for entry in scene.open_seats() {
        let slot = entry.seat.index();
        let seat = seat_name(slot);
        let scene_name = &scene.name;
        if seen.contains(&slot) {
            warnings.push(format!(
                "seat \"{seat}\" is filled twice in scene \"{scene_name}\" (two entries in seats:); the first entry wins. Remove the other one."
            ));
            continue;
        }
        seen.push(slot);
        if placed_slots.contains(&slot) {
            warnings.push(format!(
                "scene \"{scene_name}\": seat {seat} is in seats: but a player placed in entities: already holds it, so nobody can join there. Remove the seats: entry, or give the placed player another seat."
            ));
            continue;
        }
        let Some(prefab) = prefab_catalog.prefabs.get(&entry.prefab) else {
            warnings.push(format!(
                "scene \"{scene_name}\": open seat {seat} names prefab \"{}\", which is not in the prefab catalog, so nobody can join there. Fix the prefab name in seats:.",
                entry.prefab
            ));
            continue;
        };
        if !prefab.is_player() {
            warnings.push(format!(
                "scene \"{scene_name}\": open seat {seat} names prefab \"{}\", which has no tags: [\"player\"], so nobody can join there. Point seats: at a player prefab.",
                entry.prefab
            ));
            continue;
        }
        if prefab.kind == PrefabKind::Primitive {
            warnings.push(format!(
                "scene \"{scene_name}\": open seat {seat} names prefab \"{}\", which is primitive-shaped (kind: Primitive); a hot join supports GLB (Actor-kind) players only, so nobody can join there. Use a GLB player prefab in seats:.",
                entry.prefab
            ));
            continue;
        }
        let Some(model) = asset_catalog.models.get(&prefab.model) else {
            warnings.push(format!(
                "scene \"{scene_name}\": open seat {seat} names prefab \"{}\" whose model \"{}\" is not in the asset catalog, so nobody can join there. Fix the model key of the prefab.",
                entry.prefab, prefab.model
            ));
            continue;
        };
        let spawn_point = entry.spawn_point_name();
        if !scene.spawn_points.contains_key(&spawn_point) {
            warnings.push(format!(
                "scene \"{scene_name}\": open seat {seat} appears at spawn point \"{spawn_point}\", which is not in this scene's spawn_points; the joiner appears next to player 1 instead. Add the spawn point, or name another one with spawn_point:."
            ));
        }
        out.push(OpenSeat { slot, prefab_key: entry.prefab.clone(), model_path: model.path.clone(), spawn_point });
    }
    out.sort_by_key(|s| s.slot);
    (OpenSeats(out), warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse<T: serde::de::DeserializeOwned>(text: &str) -> T {
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(text)
            .unwrap_or_else(|e| panic!("parse: {e}"))
    }

    fn scene(seats: &str) -> GameSceneV2 {
        parse(&format!(
            "(schema_version: 2, name: \"room\", spawn_points: {{\"player_3_start\": (0.0, 0.0, 0.0), \"bonus\": (1.0, 0.0, 0.0)}}, seats: [{seats}])"
        ))
    }

    fn catalogs() -> (PrefabCatalog, AssetCatalog) {
        let prefabs: PrefabCatalog = parse(
            "(schema_version: 3, prefabs: {
                \"hero\": (kind: Actor, model: \"m\", components: (tags: [\"player\"])),
                \"rock\": (kind: Actor, model: \"m\"),
                \"ball\": (kind: Primitive, model: \"m\", components: (tags: [\"player\"])),
                \"lost\": (kind: Actor, model: \"gone\", components: (tags: [\"player\"])),
            })",
        );
        let assets: AssetCatalog = parse("(schema_version: 3, models: {\"m\": (path: \"m.glb\")})");
        (prefabs, assets)
    }

    #[test]
    fn entries_resolve_in_seat_order_with_default_and_named_spawn_points() {
        let (p, a) = catalogs();
        let (open, w) = resolve_open_seats(&scene("(seat: \"p4\", prefab: \"hero\", spawn_point: \"bonus\"), (seat: \"p3\", prefab: \"hero\")"), &[0, 1], &p, &a);
        assert!(w.is_empty(), "{w:?}");
        let order: Vec<(u32, &str)> = open.0.iter().map(|s| (s.slot, s.spawn_point.as_str())).collect();
        assert_eq!(order, vec![(2, "player_3_start"), (3, "bonus")], "ordered by seat, not by writing order");
        assert!(open.contains(2) && open.contains(3) && !open.contains(1));
    }

    #[test]
    fn a_broken_entry_is_dropped_once_and_does_not_hide_the_valid_ones() {
        let (p, a) = catalogs();
        let (open, w) = resolve_open_seats(
            &scene("(seat: \"p2\", prefab: \"nope\"), (seat: \"p3\", prefab: \"hero\"), (seat: \"p4\", prefab: \"rock\")"),
            &[0],
            &p,
            &a,
        );
        assert_eq!(open.0.len(), 1);
        assert_eq!(open.0[0].slot, 2, "the valid entry behind the broken ones stays joinable");
        assert_eq!(w.len(), 2, "one warning per broken entry: {w:?}");
        assert!(w[0].contains("open seat p2 names prefab \"nope\", which is not in the prefab catalog"), "{w:?}");
        assert!(w[1].contains("open seat p4 names prefab \"rock\", which has no tags: [\"player\"]"), "{w:?}");
    }

    #[test]
    fn primitive_and_missing_model_entries_are_dropped_with_their_own_warning() {
        let (p, a) = catalogs();
        let (open, w) = resolve_open_seats(&scene("(seat: \"p3\", prefab: \"ball\"), (seat: \"p4\", prefab: \"lost\")"), &[0, 1], &p, &a);
        assert!(open.0.is_empty());
        assert!(w[0].contains("primitive-shaped"), "{w:?}");
        assert!(w[1].contains("model \"gone\" is not in the asset catalog"), "{w:?}");
    }

    #[test]
    fn a_seat_written_twice_keeps_the_first_entry_with_one_warning() {
        let (p, a) = catalogs();
        let (open, w) = resolve_open_seats(&scene("(seat: \"p3\", prefab: \"hero\", spawn_point: \"bonus\"), (seat: \"p3\", prefab: \"hero\")"), &[0, 1], &p, &a);
        assert_eq!(open.0.len(), 1);
        assert_eq!(open.0[0].spawn_point, "bonus", "the first entry wins");
        assert_eq!(w.len(), 1);
        assert!(w[0].starts_with("seat \"p3\" is filled twice in scene \"room\""), "{w:?}");
    }

    #[test]
    fn an_entry_for_a_seat_a_placed_player_holds_is_never_joinable() {
        let (p, a) = catalogs();
        let (open, w) = resolve_open_seats(&scene("(seat: \"p2\", prefab: \"hero\")"), &[0, 1], &p, &a);
        assert!(open.0.is_empty());
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("seat p2 is in seats: but a player placed in entities: already holds it"), "{w:?}");
    }

    #[test]
    fn a_missing_spawn_point_warns_once_and_keeps_the_entry() {
        let (p, a) = catalogs();
        let (open, w) = resolve_open_seats(&scene("(seat: \"p4\", prefab: \"hero\")"), &[0, 1], &p, &a);
        assert_eq!(open.0.len(), 1, "the runtime keeps today's fallback position");
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("spawn point \"player_4_start\", which is not in this scene's spawn_points"), "{w:?}");
    }
}
