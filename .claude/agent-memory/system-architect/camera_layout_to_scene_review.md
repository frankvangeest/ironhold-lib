---
name: camera-layout-to-scene-review
description: S1b-2 plan + implementation review (2026-12-11) facts - ron 0.11 NoSuchStructField `outer` semantics, which code reads split/party, local_coop_demo prefab collapse truth
metadata:
  type: project
---

Plan `planning/features/camera_layout_to_scene.md` (S1b-2) reviewed at `e4e7a31`, 2026-12-11.

- **ron 0.11 `NoSuchStructField { found, outer }`**: `outer` is the INNERMOST struct's name only (no path, no depth): `components: (split:..)` -> `PrefabComponents`; `camera: (split:..)` -> `CameraConfig`; `camera_mode: Orbit((split:..))` -> still `CameraConfig` (newtype_variant_seed only fills `outer` when it is `None`). A hint keyed on (file-kind label, found, outer) is precise; keying on `found` alone misfires on any other struct with a same-named field.
- `classify_ron_error` knows the file kind only through the `field` label (`"prefab_catalog"`, `""` = project file). Scenes, behaviors, dialogues are NOT on the fatal screen yet (log and degrade), so a `deny_unknown_fields` on a type a scene embeds (e.g. `CameraConfig` via `camera_modes:` Orbit) fails a scene with no screen/hint.
- The ONLY readers of PlayerConfig.split/.party: entity_spawner `spawn_players_and_camera` (~l.772), `assemble_player_config` (~l.1779 nested-in-Orbit warn, ~l.1792 resolve), scene_loader `is_split_screen` (~l.853) and flycam warn (~l.960); CLI `camera_mode_nested_split_party_problem`. Everything downstream (target_indicator, hot-join drain, join_check, widgets) reads the 4 resources, and sim_digest hashes none of them.
- local_coop_demo truth: `player_p1_split` == `player_p1_split_ring` except `own_viewport_only`; `player_p2_split` == `player_p2_split_ring` byte-identical TODAY; `player_p2_primitive` vs `player_p2_primitive_split_ring` differ widely (material, offset, movement, inputs, children) - not a collapse pair.
- Pre-existing, not fixed by S1b-2: terrain-deferred scenes write `ActiveSplitSlotCount` at wall-clock terrain-ready time, so `join_check` (sim-affecting) depends on timing.

Implementation review (83796d1, 2026-12-11): runtime type `SceneCameraLayout {split, party, explicit}` in scene_manager/mod.rs re-admits the split+party state the enum forbade (redesign candidate: hold `Option<ScreenLayoutDef>`). `SplitScreenDef`/`PartyZoomDef` keep `Deserialize`+`deny_unknown_fields` but are no longer deserialized anywhere (dead derives). CLI `parse_file` picks the hint's file kind via `type_name::<T>().ends_with("PrefabCatalog")`; better a typed file-kind enum shared with `classify_ron_error`'s string `field` labels. Grid + 1 placed player + `join_prefab_keys` passes cross-file validate but can never join (the <2-player reset clears `ActiveSplitSlotCount`).

**How to apply:** S1b-1 and later camera work: reuse these facts; re-verify line numbers. Related: [[load-failure-screen-facts]], [[schema-tightening-blast-radius]], [[cli-runtime-mirror-check-pairs]].
