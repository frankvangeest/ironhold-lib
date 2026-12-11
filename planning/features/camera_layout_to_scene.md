# Feature: The co-op camera layout (`split:` / `party:`) moves from the player prefab to the scene (S1b-2)

_Status: Draft revision 1 (written 2026-12-11 from an explorer fact sheet; awaiting plan-review and Frank's answers to Decisions 1-2)_
_Planned at: `c958e3c` (2026-12-11)_
_Part of: `planning/features/player_seat_redesign_s1.md` (phase S1b-2; Decisions 7, 18, 19 there). Ships before S1b-1. A hard RON break, taken once, with every project migrated._

## What

A scene says how its screen is shared. Today the layout sits on the **first player's prefab** (`components.split` / `components.party`, or the legacy nested `components.camera.split`/`.party`), so a designer who wants room3 to be a vertical split must pick a different first-player prefab. After this feature the layout is a **scene field**:

```ron
// scenes/room3.scene.ron
split: (orientation: Vertical),                 // or: party: (zoom_margin: 6.0)   (both set = error)
entities: [ (id: "player_01", prefab: "player_p1", ..), (id: "player_02", prefab: "player_p2", ..) ],
```

`split:` is the existing `SplitScreenDef` (`orientation`, `dynamic`, `own_viewport_only`), `party:` the existing `PartyZoomDef` (`zoom_margin`, `allow_manual_zoom`). Their shape does not change; only where they are written. The camera **tuning** (offset, radii, zoom speed, orbit button) stays on the player prefab (Decision 19 of the S1 plan; the full collapse is the backlog item "camera tuning off the prefab").

## Why

- S1b-1 needs the layout off the prefab so a seat's prefab no longer decides the screen layout; today eight first-player prefabs in `local_coop_demo` exist only because the layout is bundled with them.
- Today only the first player's layout is read; a layout on any later prefab is silently ignored. A scene field makes the rule visible and checkable.
- It removes `is_split_screen = first.split.is_some()` and the "first player in `entities:` order decides" trap (`capabilities/CLAUDE.md` ~l.290).

## Facts the design rests on (explorer, `c958e3c`)

- `SplitScreenDef` (`schema/player.rs:203`, no `deny_unknown_fields`), `PartyZoomDef` (`:189`, `zoom_margin` required, no default), `PartyCameraDef` (`schema/camera.rs:262`) is a different type (the `camera_mode: Party` payload, rejected on player prefabs).
- Authored today in `PrefabComponents.split/.party` (sibling, `schema/catalog.rs:1427-1432`, `deny_unknown_fields`) **and** in the legacy `CameraConfig.split/.party` (`schema/player.rs:154-162`; `CameraConfig` has **no** `deny_unknown_fields`, and `CameraModeDef::Orbit` reuses it). Resolution: `assemble_player_config` (`entity_spawner.rs:1792-1795`), sibling first, then `components.camera.*`.
- `GameSceneV2` (`schema/scene_v2.rs:45`) has `deny_unknown_fields`; no scene `camera`/`camera_mode` field exists (`camera_modes` is only the `SetCameraMode` registry). A scene-level `split:` is a parse error today.
- Runtime reads: only `player_configs.first()`: `is_split_screen` (`scene_loader.rs:851-853`, also used at `:1149`, `:1167`), the flycam warning (`:959-968`), the dispatch in `spawn_players_and_camera` (`entity_spawner.rs:727-969`; fewer than 2 players resets the split resources and spawns one camera; static split, dynamic split and party branches), the terrain-deferred path (the whole `Vec<PlayerConfig>` is parked in `PendingPlayerConfig` and later passed to the same function).
- Dead today and untouched by this feature: `Action::Spawn` players (a full-window camera each), hot-join joiners (`spawn_split_camera_for_player` at slot `ActiveSplitSlotCount`), join prefabs' own layouts. Hot join works only because the first player's layout is `Grid`; after the move the scene's `Grid` plays that role, and `join_check` stays keyed on `ActiveSplitSlotCount`.
- Authored: only `local_coop_demo` (8 first-player prefabs, 10 scenes; see Migration). No other project authors a layout.

## Approach

**Schema.**
- `GameSceneV2.split: Option<SplitScreenDef>` and `GameSceneV2.party: Option<PartyZoomDef>`, both `#[serde(default)]`, siblings; both set is an error (validate `split_and_party_both_set`, and a runtime warning with `split` winning, as today).
- `PrefabComponents.split` / `.party` and `CameraConfig.split` / `.party` are **removed** (no compatibility shim; Decision 1 chooses how the removal is enforced).
- `PlayerConfig.split` / `.party` are removed; `assemble_player_config` stops resolving them. A new `SceneCameraLayout { split: Option<SplitScreenDef>, party: Option<PartyZoomDef> }` is built once in `spawn_scene_v2` from the scene and passed to `spawn_players_and_camera`; the terrain-deferred path carries it in `PendingPlayerConfig` (or a sibling resource) so the layout is the one the scene had at load.

**Runtime semantics: unchanged, only the source moves.**
- `spawn_players_and_camera` reads `layout.split` / `layout.party` instead of `first.split` / `first.party`. The fewer-than-2-players reset, the split/dynamic/party branches, the warnings (texts updated, see below) and the resources written (`ActiveSplitScreen`, `DynamicSplitConfig`, `ActiveSplitSlotCount`, `TargetRingVisibilityMode`) are identical. The `LoadScene` arm reset stays as is.
- `is_split_screen` = `!has_flycam && players >= 2 && scene.split.is_some()` (party still does not count, as today).
- Camera tuning for the party camera and the dynamic merged camera still comes from `first` (`resolve_orbit_config_for_multiplayer`); S1b-1 changes `first` to the p1-seated player (Decision 18). Static split keeps each player's own camera config.
- **A scene with 2 or more players and neither `split:` nor `party:`** keeps today's behaviour (one orbit camera on the first player, runtime warning with new text). Decision 2 decides the `validate` severity.

**Validate** (`ironhold_cli`):
- New `split_and_party_both_set` (error; the S1 plan listed it under S1b-1, it belongs here).
- New check for a scene with 2 or more player entities (flycam scenes exempt) and no layout (severity: Decision 2).
- The hint for the removed prefab fields (Decision 1).
- `camera_mode_nested_split_party`: remedy text updated ("`split`/`party` are scene fields now; remove them from the prefab").
- Join checks unchanged (`unreachable_join_slot`, `unsupported_join_prefab`, missing reference).
- The runtime warning texts that name "the first player's `camera` config" (`entity_spawner.rs:775-779, 784-790, 960-966`, `scene_loader.rs:962-967`, the validate remedy at `validate.rs:437-443`) are rewritten to name the scene fields.

**Removed-field hint on the error screen.** A prefab that still sets `split:`/`party:` fails to parse; with S1b-0 that is a fatal screen with file, line and column. Add `HintCase` entries (file kind = prefab catalog, field `split`/`party`): "`split`/`party` moved to the scene: write it at the top level of the scene file (see docs/20_data_formats.md, 'Camera layout')" (ASCII, docs pointer, covered by the hint-table test).

## Migration (every project)

- `local_coop_demo`: the layout moves into each scene; the first-player prefab loses its layout field. Scene -> layout:

| Scene | Layout (from the first-player prefab today) |
|---|---|
| `main`, `room2` | `party: (zoom_margin: 6.0)` (`player_p1`) |
| `room3` | `split: (orientation: Vertical)` (`player_p1_split`) |
| `room4` | `split: (orientation: Horizontal)` (`player_p1_split_h`) |
| `room5` | `split: (orientation: Vertical, dynamic: (split_distance: 12.0, merge_distance: 5.0, merged_zoom_margin: 3.0, merged_allow_manual_zoom: false))` (`player_p1_dynamic`) |
| `room6`, `room8` | `split: (orientation: Grid)` (`player_p1_grid`) |
| `room7` | `split: (orientation: Vertical)` (`player_p1_primitive`) |
| `room9`, `room10` | `split: (orientation: Vertical, own_viewport_only: true)` (`player_p1_split_ring`) |
| `room11` | `split: (orientation: Vertical)` (`player_p1_camera_switch`) |

- Prefab collapse, honestly counted: after the move, prefabs that differed only by layout become identical and collapse. Verified by an exact comparison in the task, not by comment: `player_p1_split` and `player_p1_split_ring` (the comment says "verbatim copy except `own_viewport_only`"; room9/room10 then use `player_p1_split`), and `player_p2_primitive` / `player_p2_primitive_split_ring` **only if** the comparison shows them identical. The others differ in tuning and stay (that is the backlog item "camera tuning off the prefab"). The legacy-nested-vs-sibling placement mix (`prefabs.ron:611-614`, a deliberate compat-path test) disappears with the nested placement.
- Comments: `room5` / `room8` and the prefab comments that describe the first-player rule are rewritten; `blank_project`'s `main.scene.ron` gets a commented `split:` / `party:` example.
- Every other project authors no layout: verified by grep and left unchanged (a task line records the check).

## Tasks

- [ ] Branch cut from `integration` (the plan was written against it; `main` lags the whole batch).
- [ ] Schema: `GameSceneV2.split/.party`; remove the prefab fields (Decision 1); remove `PlayerConfig.split/.party`; `SceneCameraLayout` built in `spawn_scene_v2`, passed to `spawn_players_and_camera`, carried through the terrain-deferred path.
- [ ] Runtime: the reads, `is_split_screen`, the flycam warning (scene-based text), the rewritten warning texts, the unchanged resource writes; a regression test per branch (static Vertical/Horizontal/Grid, dynamic, party, fewer than 2 players, terrain-deferred, flycam, `Action::Spawn` player, hot join after a scene `Grid`).
- [ ] Hint-table entries for the removed prefab fields (+ the ASCII/docs-pointer test); a headless fixture test that a prefab with `split:` ends in `LoadFailed` with that hint.
- [ ] CLI: the new checks, the updated remedy text, fixtures and tests in `validate_cross_file.rs`; `cargo check -p ironhold_cli`.
- [ ] Tests: about 80 lines in `local_coop_tests.rs` (69), `camera_modes_tests.rs` (7), `gamepad_binding_tests.rs` (4), `sim_digest_tests.rs` (1) set the layout by mutating `CameraConfig.split/.party`; move them to a scene-level helper (`local_coop_tests.rs` ~l.127-136 and ~l.167-259 are the leverage points). Mutation evidence for the scene read and the party/split choice.
- [ ] Migration of `local_coop_demo` (table above), the exact-equality prefab comparison and collapse, comments; verify every other project untouched; `validate --strict` over every project; ron_lint and ron_validation.
- [ ] Docs: `docs/20_data_formats.md` (scene field table ~l.149 and a new "Camera layout" section; remove or rewrite the prefab `camera` rows ~l.2539-2547, "Where `split:`/`party:` live" ~l.2635-2664, the party/split/dynamic/grid sections ~l.2782-3223 that say "first player only", hot join ~l.3223-3242, flycam notes ~l.2238, ~l.580, ~l.2976; a "Removed" callout mapping old to new); `docs/15_authoring_tools.md` (~l.160 row text, new rows); `docs/dev/split-screen-cameras-and-widgets.md` (~l.113-116, 157, 175, 206); `capabilities/CLAUDE.md` (~l.121, 290-294) and `runtime/scene_manager/CLAUDE.md` ("Local co-op camera rules"); stale doc comments (`player.rs:45-47, 188, 202, 245`, `catalog.rs:1423-1432`, `scene_v2.rs:141`, `scene_manager/mod.rs:223, 243`); `docs/STATUS.md` if it lists the field.
- [ ] Playtest: `local_coop_demo` main and every room 2-11 (layout unchanged on screen), room8 hot join (P3/P4 still join), room11 camera switch; a Playwright check is optional (the existing `local_coop_demo` baselines cover the layouts; re-capture none unless a diff appears).
- [ ] Backlog: the Active bullet; follow-ups below. Own `/ship-feature` run.

## Open questions (Decisions for Frank)

1. **How is the removal of the prefab fields enforced?**
   - **(a) Remove the fields; `PrefabComponents` already rejects unknown fields, and add `deny_unknown_fields` to `CameraConfig` too.** A leftover `split`/`party` on a prefab becomes a fatal error screen with file, line, column and the new hint (S1b-0 infrastructure). Pros: fail loud, one place, no silent ignore, the long-term design. Cons: `deny_unknown_fields` on `CameraConfig` (also the `camera_mode: Orbit` payload) makes any other stale field in a camera block fatal too; the shipped projects are verified by `validate --strict` and the headless fixtures, so the cost is a one-time migration check. Impact: designers get a clear error; engineering small; the check covers all 22 project files.
   - **(b) Remove the fields from `PrefabComponents` only; leave `CameraConfig` lenient and add a validate check for a leftover nested `camera.split/.party`.** Pros: no new strictness. Cons: a nested leftover is silently ignored at runtime (only the CLI catches it), the exact trap this feature removes. Recommendation: (a).
2. **Severity of "2 or more players and no layout" in `validate`.**
   - **(a) Error** (flycam scenes exempt). Pros: today it is a runtime warning that almost always means a forgotten layout; one rule. Cons: a deliberate "two players, one orbit camera on the first" scene is no longer expressible without a layout. That setup is unusual (the second player has no camera). Recommendation: (a).
   - **(b) Warning.** Pros: keeps the deliberate case legal. Cons: the common forgotten-layout mistake stays a warning people ignore.

## Backlog items to log

- Camera tuning off the prefab (already logged); after this feature the prefab keeps tuning only.
- A scene-level `camera:` block for tuning (offset, radii, zoom) as the natural next step, once the prefab collapse is wanted.
- `first` as the camera-tuning source for party/dynamic is replaced by the p1-seated player in S1b-1 (Decision 18).

## Acceptance criteria

- Given a scene with `split:` or `party:` and two or more players, then the screen layout is exactly what the prefab field produced before (every `local_coop_demo` room looks and plays the same: viewports, party zoom, dynamic merge, grid hot join, own-viewport rings).
- Given a prefab that still sets `split:` or `party:` (either placement), then the catalog fails to parse with the hint to the scene (a fatal screen at runtime, an error in `validate`).
- Given a scene with both `split:` and `party:`, then `validate` errors and the runtime warns and uses `split`.
- Given a scene with 2 or more players and no layout, then the result follows Decision 2 and the runtime warning names the scene fields.
- Given a terrain-deferred scene, then the layout is the scene's, applied when the terrain is ready.
- Hot join in room8 still adds P3 and P4 (Grid from the scene); a player added by `Action::Spawn` still gets a full-window camera.
- Every project under `assets/projects/` validates; `ron_lint` and `ron_validation` pass; no layout field remains on any prefab.
