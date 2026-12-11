---
name: screen-layout-scene-field-pattern
description: S1b-2 co-op layout moved from first-player prefab to scene `screen_layout: Split|Shared|Single`; review checklist, removed-field hint, and the "validate lists every prefab" false-claim trap
metadata:
  type: project
---

S1b-2 (`feature/camera_layout_to_scene`, reviewed 2026-12-11) moved the local co-op layout off the
player prefab to `GameSceneV2.screen_layout: Option<ScreenLayoutDef>` (struct variants, all
`deny_unknown_fields`); runtime form `SceneCameraLayout {split, party, explicit}` built once in
`spawn_scene_v2`, parked inside `PendingPlayerConfig` (component, not resource) for terrain scenes.
`CameraConfig` gained `deny_unknown_fields` so stale `split:`/`party:` fail the prefab parse.
Camera TUNING stays on the prefab (party/dynamic merged camera = first player's prefab until S1b-1).

Review checklist that worked:
- Compare each scene's `screen_layout` against the integration first-player prefab
  (`C:\workspace\frank\projects\Ironhold\ironhold-lib` primary checkout is on integration; read it directly when no shell).
- Hot-join joiner camera reads `TargetRingVisibilityMode`/`ActiveSplitSlotCount` resources, not the layout - so no layout threading needed in drain_spawn_queue.
- `removed_field_hint(file_kind, found, outer)` in `load_failure.rs` is the shared text for error screen + CLI; CLI derives file kind via `type_name::<T>().ends_with("PrefabCatalog")` (fragile).

Trap found: the hint and docs/20 ("Removed: split/party") claim "run ironhold validate to list
every prefab that still has it", but `validate`'s `parse_file` also stops at the first RON error,
so it lists only one. Any future "validate lists all X" claim for a parse-level error needs a
`ron::Value` pre-scan or is false.

Also: new `--strict` kind `screen_layout_needs_two_players` was missing from docs/15's strict table
(recurring: new validate kinds documented only in docs/20). See [[validate-cross-file-blind-spots]], [[local-coop-pattern]].
