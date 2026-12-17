//! The open seats of the current scene (S1b-1c): the scene's `seats:` list resolved once at Replace load into the `OpenSeats` resource, which the
//! hot-join arms (`Action::JoinPlayer`, `Action::JoinPlayerBySeat`) read instead of the scene asset. An overlay load never touches it.

use bevy::prelude::*;

use crate::schema::catalog::{AssetCatalog, PrefabCatalog, PrefabKind};
use crate::schema::scene_v2::GameSceneV2;
use crate::schema::seat::seat_name;

/// One open seat, resolved at scene load: the seat's 0-based slot, the player prefab a joiner plays, its model path (**cached at scene load**, so a join never
/// reads the catalogs again) and the spawn point name.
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

/// What is wrong with one `seats:` entry. **One source for the runtime and `ironhold validate`**: the scene load turns the problems into warnings
/// ([`resolve_open_seats`]), the CLI turns the same problems into its errors, so the two cannot drift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenSeatProblem {
    /// A second entry for a seat an earlier entry names (dropped; the first wins).
    DuplicateEntry,
    /// A player placed in `entities:` already holds the seat (dropped: nobody can join there).
    HeldByPlacedPlayer,
    /// The prefab is not in the prefab catalog (dropped).
    PrefabMissing,
    /// The prefab has no `tags: ["player"]` (dropped).
    NotPlayer,
    /// The prefab is tagged both `player` and `flycam`: it spawns as a flycam, so there is no player to join (dropped).
    Flycam,
    /// The prefab is primitive-shaped: a hot join supports GLB (`Actor`) players only (dropped).
    Primitive,
    /// The prefab's model key is not in the asset catalog (dropped).
    ModelMissing,
    /// The spawn point (written, else `player_{n}_start`) is not in the scene's `spawn_points` (kept: the joiner appears next to player 1).
    SpawnPointMissing,
}

impl OpenSeatProblem {
    /// The entry is dropped from the open list (every problem but a missing spawn point).
    pub fn drops_entry(self) -> bool {
        self != OpenSeatProblem::SpawnPointMissing
    }
}

/// Checks a scene's `seats:` entries (pure): the open list, plus every problem as `(index of the entry in scene.seats, problem)` in entry order.
/// `placed_slots` are the seats the scene's `entities:` players hold (after assignment). `assets` is `None` only for a project without an asset catalog
/// (`ironhold validate`): the model key is then not checked. A broken entry is dropped once, so it no longer hides valid ones.
pub fn check_open_seats(
    scene: &GameSceneV2,
    placed_slots: &[u32],
    prefab_catalog: &PrefabCatalog,
    asset_catalog: Option<&AssetCatalog>,
) -> (OpenSeats, Vec<(usize, OpenSeatProblem)>) {
    let mut problems: Vec<(usize, OpenSeatProblem)> = Vec::new();
    let mut out: Vec<OpenSeat> = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    for (index, entry) in scene.open_seats().iter().enumerate() {
        let slot = entry.seat.index();
        if seen.contains(&slot) {
            problems.push((index, OpenSeatProblem::DuplicateEntry));
            continue;
        }
        seen.push(slot);
        if placed_slots.contains(&slot) {
            problems.push((index, OpenSeatProblem::HeldByPlacedPlayer));
            continue;
        }
        let Some(prefab) = prefab_catalog.prefabs.get(&entry.prefab) else {
            problems.push((index, OpenSeatProblem::PrefabMissing));
            continue;
        };
        if !prefab.is_player() {
            problems.push((index, OpenSeatProblem::NotPlayer));
            continue;
        }
        if prefab.is_flycam() {
            problems.push((index, OpenSeatProblem::Flycam));
            continue;
        }
        if prefab.kind == PrefabKind::Primitive {
            problems.push((index, OpenSeatProblem::Primitive));
            continue;
        }
        let model_path = match asset_catalog {
            Some(assets) => match assets.models.get(&prefab.model) {
                Some(model) => model.path.clone(),
                None => {
                    problems.push((index, OpenSeatProblem::ModelMissing));
                    continue;
                }
            },
            None => String::new(),
        };
        let spawn_point = entry.spawn_point_name();
        if !scene.spawn_points.contains_key(&spawn_point) {
            problems.push((index, OpenSeatProblem::SpawnPointMissing));
        }
        out.push(OpenSeat { slot, prefab_key: entry.prefab.clone(), model_path, spawn_point });
    }
    out.sort_by_key(|s| s.slot);
    (OpenSeats(out), problems)
}

/// The scene-load warning for one problem (designer text: scene, seat, fix).
pub fn open_seat_problem_message(scene: &GameSceneV2, entry: usize, problem: OpenSeatProblem, prefab_catalog: &PrefabCatalog) -> String {
    let def = &scene.open_seats()[entry];
    let seat = seat_name(def.seat.index());
    let scene_name = &scene.name;
    let prefab = &def.prefab;
    match problem {
        OpenSeatProblem::DuplicateEntry => format!(
            "seat \"{seat}\" is filled twice in scene \"{scene_name}\" (two entries in seats:); the first entry wins. Remove the other one."
        ),
        OpenSeatProblem::HeldByPlacedPlayer => format!(
            "scene \"{scene_name}\": seat {seat} is in seats: but a player placed in entities: already holds it, so nobody can join there. Remove the seats: entry, or give the placed player another seat."
        ),
        OpenSeatProblem::PrefabMissing => format!(
            "scene \"{scene_name}\": open seat {seat} names prefab \"{prefab}\", which is not in the prefab catalog, so nobody can join there. Fix the prefab name in seats:."
        ),
        OpenSeatProblem::NotPlayer => format!(
            "scene \"{scene_name}\": open seat {seat} names prefab \"{prefab}\", which has no tags: [\"player\"], so nobody can join there. Point seats: at a player prefab."
        ),
        OpenSeatProblem::Flycam => format!(
            "scene \"{scene_name}\": open seat {seat} names prefab \"{prefab}\", which is tagged both player and flycam (it spawns as a flycam, not a player), so nobody can join there. Use a plain player prefab in seats:."
        ),
        OpenSeatProblem::Primitive => format!(
            "scene \"{scene_name}\": open seat {seat} names prefab \"{prefab}\", which is primitive-shaped (kind: Primitive); a hot join supports GLB (Actor-kind) players only, so nobody can join there. Use a GLB player prefab in seats:."
        ),
        OpenSeatProblem::ModelMissing => {
            let model = prefab_catalog.prefabs.get(prefab).map(|p| p.model.as_str()).unwrap_or("");
            format!(
                "scene \"{scene_name}\": open seat {seat} names prefab \"{prefab}\" whose model \"{model}\" is not in the asset catalog, so nobody can join there. Fix the model key of the prefab."
            )
        }
        OpenSeatProblem::SpawnPointMissing => {
            let spawn_point = def.spawn_point_name();
            format!(
                "scene \"{scene_name}\": open seat {seat} appears at spawn point \"{spawn_point}\", which is not in this scene's spawn_points; the joiner appears next to player 1 instead. Add the spawn point, or name another one with spawn_point:."
            )
        }
    }
}

/// Resolves a scene's `seats:` into the open list, plus the load warnings (pure, so a test can read the texts). The model path is **cached here at scene
/// load** (the join reads it from the list, never from the catalogs at press time).
pub fn resolve_open_seats(
    scene: &GameSceneV2,
    placed_slots: &[u32],
    prefab_catalog: &PrefabCatalog,
    asset_catalog: &AssetCatalog,
) -> (OpenSeats, Vec<String>) {
    let (open, problems) = check_open_seats(scene, placed_slots, prefab_catalog, Some(asset_catalog));
    let warnings = problems.into_iter().map(|(entry, problem)| open_seat_problem_message(scene, entry, problem, prefab_catalog)).collect();
    (open, warnings)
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
                \"fly\": (kind: Actor, model: \"m\", components: (tags: [\"player\", \"flycam\"])),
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

    /// The same problems the runtime warns about are what `ironhold validate` reports: a flycam-tagged prefab is dropped like a non-player, and without an
    /// asset catalog (a project that has none) the model key is not checked.
    #[test]
    fn the_checks_name_each_problem_and_skip_the_model_without_an_asset_catalog() {
        let (p, a) = catalogs();
        let s = scene("(seat: \"p3\", prefab: \"fly\"), (seat: \"p4\", prefab: \"lost\")");
        let (open, problems) = check_open_seats(&s, &[0, 1], &p, Some(&a));
        assert!(open.0.is_empty());
        assert_eq!(problems, vec![(0, OpenSeatProblem::Flycam), (1, OpenSeatProblem::ModelMissing)]);
        assert!(open_seat_problem_message(&s, 0, OpenSeatProblem::Flycam, &p).contains("tagged both player and flycam"));
        let (open, problems) = check_open_seats(&scene("(seat: \"p4\", prefab: \"lost\")"), &[0, 1], &p, None);
        assert_eq!(open.0.len(), 1, "no asset catalog: the model is not checked");
        assert_eq!(problems, vec![(0, OpenSeatProblem::SpawnPointMissing)], "only the spawn point (player_4_start is not in the test scene)");
        assert!(!OpenSeatProblem::SpawnPointMissing.drops_entry() && OpenSeatProblem::Primitive.drops_entry());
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
