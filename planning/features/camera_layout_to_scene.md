# Feature: The co-op camera layout moves from the player prefab to the scene as one `screen_layout:` field (S1b-2)

_Status: Ready (revision 3; plan-review round 1 on 2026-12-11 applied; Frank accepted Decisions 0b, 1a and 2a on 2026-12-11)_
_Planned at: `c958e3c` (2026-12-11)_
_Part of: `planning/features/player_seat_redesign_s1.md` (phase S1b-2; Decisions 7, 18, 19 there). Ships before S1b-1. A hard RON break, taken once, with every project migrated._

## What

A scene says how its screen is shared. Today the layout sits on the **first player's prefab** (`components.split` / `components.party`, or the legacy nested `components.camera.split`/`.party`), so a designer who wants room3 to be a vertical split must pick a different first-player prefab. After this feature the layout is a **scene field**:

```ron
// scenes/room3.scene.ron
screen_layout: Split(orientation: Vertical),     // one viewport per player
// screen_layout: Shared(zoom_margin: 6.0),      // one camera follows everyone
// screen_layout: Single,                        // one camera on the first player, on purpose
entities: [ (id: "player_01", prefab: "player_p1", ..), (id: "player_02", prefab: "player_p2", ..) ],
```

`screen_layout:` is an enum with **struct variants** (single parens, like `Action`; never newtype wrappers, which would need `Split((...))`):
- `Split(orientation: Vertical|Horizontal|Grid, dynamic: (..), own_viewport_only: bool)`: today's `SplitScreenDef` fields, same names and defaults.
- `Shared(zoom_margin: f32, allow_manual_zoom: bool)`: today's `PartyZoomDef` fields (`zoom_margin` stays required).
- `Single`: one camera on the first player, deliberately (no warning).
Omitting the field means no layout: fine for a one-player scene, a `validate` error for two or more players (Decision 2). The variant fields keep their existing names, so the migration is a mechanical rewrite of each block. All variants reject unknown fields (`deny_unknown_fields`), so `Split(orientaton: Horizontal)` is an error and not a silent Vertical, and `Shared(min_radius: 4.0)` is an error and not a silently dropped field (UX B4); `DynamicSplitDef` too. The name does not start with `camera_`, so it is clearly separate from `camera_mode` / `camera_modes` and from the prefab's `camera:` tuning block. The camera **tuning** (offset, radii, zoom speed, orbit button) stays on the player prefab (Decision 19 of the S1 plan; the full collapse is the backlog item "camera tuning off the prefab").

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
- `GameSceneV2.screen_layout: Option<ScreenLayoutDef>` (`#[serde(default)]`), the enum above (in `schema/scene_v2.rs` or `schema/player.rs` beside the types it mirrors). `SplitScreenDef` and `PartyZoomDef` stay as the runtime types; `ScreenLayoutDef` converts to them (`split()` / `party()` accessors or `From`), so the camera code changes minimally. "Both set" cannot be written, so there is no `split_and_party_both_set` check and no runtime "split wins" warning (the existing runtime warning for both is removed).
- `PrefabComponents.split` / `.party` and `CameraConfig.split` / `.party` are **removed** (no compatibility shim; Decision 1 chooses how the removal is enforced).
- `PlayerConfig.split` / `.party` are removed; `assemble_player_config` stops resolving them. A new runtime struct `SceneCameraLayout { split: Option<SplitScreenDef>, party: Option<PartyZoomDef> }` (built from `screen_layout`; `Single` and an omitted field both give `None`/`None`, and only the omitted case warns) (in `runtime/scene_manager/`, not `schema/`: it is never deserialized) is built once in `spawn_scene_v2` from the scene and passed to `spawn_players_and_camera` (no new system parameter: `spawn_scene_v2` is at its 16-parameter limit and the layout comes from the scene asset). The terrain-deferred path carries it **inside the `PendingPlayerConfig` component** (a `LevelEntity`, torn down with the scene), never in a resource: a resource would survive a second `LoadScene` issued before the terrain is ready and leak into the next scene. The layout is a static scene input and deliberately stays out of the digest and the replay key.

**Runtime semantics: unchanged, only the source moves.**
- `spawn_players_and_camera` reads `layout.split` / `layout.party` instead of `first.split` / `first.party`. The fewer-than-2-players reset, the split/dynamic/party branches, the warnings (texts updated, see below) and the resources written (`ActiveSplitScreen`, `DynamicSplitConfig`, `ActiveSplitSlotCount`, `TargetRingVisibilityMode`) are identical. The `LoadScene` arm reset stays as is.
- `is_split_screen` = `!has_flycam && players >= 2 && layout is Split` (`Shared` still does not count, as today).
- Camera tuning for the party camera and the dynamic merged camera still comes from `first` (`resolve_orbit_config_for_multiplayer`); S1b-1 changes `first` to the p1-seated player (Decision 18). Static split keeps each player's own camera config.
- **A scene with 2 or more players and no `screen_layout:`** keeps today's runtime behaviour (one orbit camera on the first player, a runtime warning with new text naming `screen_layout:`); `validate` reports it as an error (Decision 2a). `screen_layout: Single` is the deliberate form and does not warn.

**Validate** (`ironhold_cli`):
- New `missing_screen_layout` (**error**, Decision 2a): a scene with 2 or more player entities (same tag rule as the runtime; flycam scenes exempt; `join_prefab_keys` entries do not count) and no `screen_layout:`. Message shape: `scene "room3" has 2 players but no screen_layout; write screen_layout: Split(orientation: Vertical) (one viewport each), Shared(zoom_margin: 6.0) (one shared camera) or Single (one camera on purpose)`.
- New checks that are now possible from the scene alone: `join_prefab_keys` without `screen_layout: Split(orientation: Grid, ..)` (no hot join can ever happen; today silent; error), a `Split` or `Shared` layout on a scene with fewer than 2 players (`--strict` warning; the runtime ignores it silently; `Single` is fine), `Split(orientation: Grid, dynamic: ..)` (today a runtime warning; error).
- **Remove, do not reword**, the checks that become unreachable once `CameraConfig` rejects unknown fields (Decision 1a): `camera_mode_nested_split_party_problem` and its two call sites (`validate.rs:2857`, `:3107`), its "Known non-coverage" doc comment and the `:4406` comment, and the runtime warning at `entity_spawner.rs:1774-1788`. Three CLI fixtures change: `camera_mode_nested_split_in_prefab` becomes a prefab-catalog parse error asserting the new hint; `camera_mode_nested_party_in_registry` becomes a scene parse error (exit 1; its message assertion at `validate_cross_file.rs:1097-1101` changes); `camera_mode_valid_prefab_camera_mode` (the positive control) moves its layout to the scene.
- Join checks (`unreachable_join_slot`, `unsupported_join_prefab`, missing reference) are unchanged.
- The runtime warning texts that name "the first player's `camera` config" (`entity_spawner.rs:775-779, 784-790, 960-966`, `scene_loader.rs:962-967`) are rewritten to name the scene fields.

**Removed-field hint, one source (architect B4).** One shared function in core (e.g. `removed_field_hint(file_kind, found, outer)`) is called by both `classify_ron_error` (the error screen) and the CLI's prefab parse-error path, so the two texts cannot drift. It matches on all three keys: `field == "prefab_catalog"` and `found` in `{split, party}` and `outer` in `{PrefabComponents, CameraConfig}` (ron reports only the innermost struct name; `camera_mode: Orbit((split: ..))` also reports `CameraConfig`); matching on `found` alone would put a wrong hint on any other prefab struct that gains a same-named field. Text (ASCII, plain): "split / party moved to the scene as screen_layout: write screen_layout: Split(...) or Shared(...) at the top level of every scene that uses this prefab as its first player (see docs/20_data_formats.md, Removed: split/party on the player prefab); run ironhold validate to list every prefab that still has it". RON stops at the first error, so a project with several stale prefabs needs one reload per prefab; the hint says to run `validate`.

**Scene parse errors are still console-only.** A scene with a stray field inside a `camera_modes:` Orbit entry, or a typo in a scene `screen_layout:`, fails to load with no on-screen panel (scenes are not on the S1b-0 error screen yet); `validate` reports it. This is stated in docs/15 and closes part of backlog item "one fail-loud policy"; it makes that item more urgent (backlog below).

## Migration (every project)

- `local_coop_demo`: the layout moves into each scene; the first-player prefab loses its layout field (all 8 first-player prefabs, 6 of them in the legacy nested `camera:` placement at `prefabs.ron` ~l.351/471/712/818/1071/1266, 2 in the sibling placement). Scene -> layout (checked against every real scene and prefab by the UX reviewer):

| Scene | `screen_layout:` (from the first-player prefab today) |
|---|---|
| `main`, `room2` | `Shared(zoom_margin: 6.0)` (`player_p1`) |
| `room3` | `Split(orientation: Vertical)` (`player_p1_split`) |
| `room4` | `Split(orientation: Horizontal)` (`player_p1_split_h`) |
| `room5` | `Split(orientation: Vertical, dynamic: (split_distance: 12.0, merge_distance: 5.0, merged_zoom_margin: 3.0, merged_allow_manual_zoom: false))` (`player_p1_dynamic`) |
| `room6`, `room8` | `Split(orientation: Grid)` (`player_p1_grid`) |
| `room7` | `Split(orientation: Vertical)` (`player_p1_primitive`) |
| `room9`, `room10` | `Split(orientation: Vertical, own_viewport_only: true)` (`player_p1_split_ring`) |
| `room11` | `Split(orientation: Vertical)` (`player_p1_camera_switch`) |
| any scene of the 1-player demos | no field (or `Single`) |

- **Prefab collapse, verified by a comment-stripped comparison (architect and UX):**
  - `player_p1_split_ring` collapses into `player_p1_split` (the only difference is `own_viewport_only: true`, which is the layout); `player_p2_split_ring` collapses into `player_p2_split` (identical today apart from the key; P2 never carried a layout). `room9` becomes "room3 plus one scene line"; `room9` entity 1 and 2 and `room10` entity 1 use the `_split` prefabs.
  - `player_p2_primitive_split_ring` is **not** identical to `player_p2_primitive` (tint material, camera offset 2.3 vs 2.8, walk/run 5.5/10.0 vs 5.0/8.5, extra `target_next`/`look_*` inputs, primitive colours, four cosmetic children) and has no layout; it is out of this feature. Its name describes a layout it never carried; renaming it (for example `player_p2_primitive_composed`) is optional and goes in the S1b-1 collapse.
  - The names `_split_h`, `_dynamic`, `_grid` describe a layout the prefab no longer carries; they stay until S1b-1 collapses these prefabs in the same batch (say so in the prefab comments). Re-check the `local_coop_tests.rs:934` guard (`checked >= 15` blocks with `orbit_button: "None"`): 20 matches today, about 18 after the collapse.
- **Comments to rewrite:** the "MUST be first ... sole switch" comment in 10 scenes (main ~l.41, room3 ~l.75, room4 ~l.39, room5 ~l.39, room6 ~l.41, room7 ~l.46, room8 ~l.70, room9 ~l.6 and ~l.64, room10 ~l.72, room11 ~l.61; keep the true half: the first player still supplies the shared camera's tuning until S1b-1); prefab comments at `prefabs.ron` ~l.334-339, 396, 484, 554, 611-614 (the deliberate compat-path test goes away), 629, 660, 1279, 1333, 1423, 1469; the room9 / room10 / room3 / room7 comments that name the collapsed prefabs (room9 ~l.6/64/68/195, room10 ~l.6/72/77/203/238, room3 ~l.75/253, room7 ~l.47); `validate_projects.rs:38`.
- `blank_project/scenes/main.scene.ron` gets a commented `screen_layout:` example (Split / Shared / Single) labelled "needs 2 or more players", plus a line pointing to the tuning on the prefab.
- Every other project authors no layout: verified by grep and left unchanged (a task line records the check).

## Tasks

- [ ] Branch cut from `integration` (the plan was written against it; `main` lags the whole batch).
- [ ] Schema: `GameSceneV2.screen_layout: Option<ScreenLayoutDef>` (struct-variant enum `Split` / `Shared` / `Single`, `deny_unknown_fields`); `deny_unknown_fields` on `SplitScreenDef`, `PartyZoomDef`, `DynamicSplitDef` and `CameraConfig` (Decision 1a); remove `PrefabComponents.split/.party`, `CameraConfig.split/.party` and `PlayerConfig.split/.party`; `SceneCameraLayout` built from `screen_layout` in `spawn_scene_v2`, passed to `spawn_players_and_camera`, carried through the terrain-deferred path inside the `PendingPlayerConfig` component; update the stale doc comments (`schema/camera.rs:14-16`, `player.rs:45-47, 188, 202, 245`, `catalog.rs:1423-1432`, `scene_v2.rs:141`, `scene_manager/mod.rs:223, 243`).
- [ ] Runtime: the reads, `is_split_screen`, the flycam warning (scene-based text), the rewritten warning texts, the unchanged resource writes; a regression test per branch (static Vertical/Horizontal/Grid, dynamic, `Shared`, `Single`, omitted with 2 players warns, fewer than 2 players, terrain-deferred, flycam, `Action::Spawn` player, hot join after a scene `Grid`).
- [ ] The shared `removed_field_hint` (three-key match), used by the error screen and the CLI; the ASCII and docs-pointer test; a headless fixture test per placement (sibling `components.split`, nested `components.camera.split`, `camera_mode: Orbit((split: ..))`) that ends in `LoadFailed` with that hint, and a scene-level test that a `screen_layout:` typo, a newtype-style `Split((..))` and an unknown variant fail to parse (with the variant names in the message); the Playwright `--load-failure` suite gets a case with a baseline for it.
- [ ] CLI: the new checks, the removals and the three fixture changes (see Validate), tests in `validate_cross_file.rs`; `cargo check -p ironhold_cli`.
- [ ] Tests: `local_coop_tests.rs` (69 lines), `camera_modes_tests.rs` (7), `gamepad_binding_tests.rs` (4) set the layout by mutating `CameraConfig.split/.party` and carry `party: None, split: None` literals; move the layout parameter from `two_player_catalogs_with_split` / `n_player_catalogs_with_split` (~l.244, ~l.1286) to the scene-building helper and delete the `None` literals (`local_coop_tests.rs:78`, `gamepad_binding_tests.rs:61, 80`, `camera_modes_tests.rs`); re-check the estimate (`sim_digest_tests.rs` has no layout mutation). Mutation evidence for the scene read and the party/split choice. A test that `SetCameraMode` while split is active is unchanged.
- [ ] Migration of `local_coop_demo` (table above), the two verified prefab collapses, the comment rewrites, `blank_project` example; verify every other project untouched; `validate --strict` over every project; ron_lint and ron_validation; re-check the `local_coop_tests.rs:934` guard.
- [ ] Docs: `docs/20_data_formats.md` (scene field table ~l.149 and a new "Camera layout" section; remove or rewrite the prefab `camera` rows ~l.2539-2547, "Where `split:`/`party:` live" ~l.2635-2664, the party/split/dynamic/grid sections ~l.2782-3223 that say "first player only", hot join ~l.3223-3242, flycam notes ~l.2238, ~l.580 (the pointer to the first player's `camera.split` for `own_viewport_only`), ~l.2976; the `CameraModeDef Party` row ~l.2607; ~l.2662-2678 ("Party is not normally authored directly" and "Backward compatibility"); the grid sentence ~l.3122 ("first player wins for the switch field"); the "only the first player's is read" comments in the examples ~l.2911, 3019-3020, 3089, 3165; the `camera_modes` row ~l.164 ("not the layout"); a new **"Camera layout (`screen_layout`)" section with a two-column table**, "in the scene: layout (`Split`, `Shared`, `Single`, `dynamic`, `own_viewport_only`, `zoom_margin`) | on the player prefab: tuning (offset, radii, zoom and orbit speed, orbit button; for party and dynamic the first player's prefab until S1b-1)"; a "Removed: split/party on the player prefab" heading that the hint points at; a "Removed" callout mapping old to new); `docs/15_authoring_tools.md` (~l.160 row removed, the new rows, the "Hints the panel knows today" bullet ~l.320-325 with the new hint, a line that scene parse errors are still console-only); `docs/dev/split-screen-cameras-and-widgets.md` (~l.113-116, 157, 175, 206); `capabilities/CLAUDE.md` (~l.121, 290-294) and `runtime/scene_manager/CLAUDE.md` ("Local co-op camera rules"); stale doc comments (`player.rs:45-47, 188, 202, 245`, `catalog.rs:1423-1432`, `scene_v2.rs:141`, `scene_manager/mod.rs:223, 243`); `docs/STATUS.md` if it lists the field.
- [ ] Playtest (mostly automated): first capture a `local_coop_demo` room11 baseline on `integration` in its own commit (none exists; baselines exist for main and room2-room10); then `python test_web.py --real-gpu --skip-build --project local_coop_demo` on the dev build without updating baselines, any diff is a layout regression; about 5 minutes by hand for what static baselines cannot show: room5 (walk apart until the view splits, together until it merges), room9 and room10 (P1 presses KeyT, P2 presses KeyM: each ring shows only in its owner's half), room8 (G twice: P3 then P4 join), room11 (the camera switch), main (party zoom follows the distance); plus the removed-field screen (a prefab with `split:` in a copy, or the Playwright case).
- [ ] Backlog: the Active bullet; follow-ups below. Own `/ship-feature` run.

## Decisions (Frank, 2026-12-11, accepted every recommendation)

0. **The RON surface is one enum field, `screen_layout:`** with struct variants `Split(..)`, `Shared(..)` and `Single` (UX review; **supersedes S1 Decision 19's two sibling fields**, which is updated there). Why: "both set" cannot be written, a typo lists the valid variants, `Single` states the deliberate one-camera case, and the name stays clear of `camera_mode`/`camera_modes`. Cost accepted: struct variants only (no double-paren trap), the variants duplicate the fields of the two Def types.
1. **The removal is enforced by rejecting unknown fields**: `deny_unknown_fields` on `CameraConfig` too, so a leftover `split`/`party` on a prefab is a fatal screen with the shared hint (file, line, column). The architect's scan found no shipped RON that newly breaks. The other four camera payloads get the same in a separate backlog item.
2. **Two or more players and no `screen_layout:` is a `validate` error** (flycam scenes exempt); `Single` is the deliberate form.

No questions open.

## Playtest result so far (2026-12-11, before Frank's manual check)

Automated (Playwright, `--real-gpu`, dev build with the inspector): all 12 `local_coop_demo` scene baselines (main, room2-room11 and pause is not baselined) match within 0.00-0.02 % of the `integration` run, so no layout changed on screen; the `--load-failure` suite passes 12/12 including the new `removed_split_sibling` case (the panel shows the full hint). Left for Frank (what static baselines cannot show, about 5 minutes, `python serve.py` from the feature worktree, project `local_coop_demo`): room5 (walk apart until the view splits, together until it merges), room9 and room10 (P1 presses KeyT, P2 presses KeyM: each ring shows only in its owner's half), room8 (press G twice: P3 then P4 join), room11 (the camera switch), main (the shared camera zooms with the distance between players).

## Backlog items to log

- Camera tuning off the prefab (already logged); after this feature the prefab keeps tuning only. A scene-level `camera:` tuning block as the natural next step.
- `deny_unknown_fields` for the other four camera payloads (`FollowCameraDef`, `FirstPersonCameraDef`, `FixedCameraDef`, `FlyCamDef`), each with its own scan of every project and fixture.
- Scene, `.behavior.ron` and `.dialogue.ron` parse failures on the S1b-0 error screen (more urgent now that layout typos live in scenes; extends "one fail-loud policy").
- Write the four layout resources at scene load (only the camera spawn deferred), so `join_check` stops depending on terrain wall-clock timing (a terrain-deferred scene writes `ActiveSplitSlotCount` when the terrain is ready, which is wall-clock; pre-existing).
- "Start with one player, others join a Grid": the fewer-than-2-players reset blocks it; tied to S1 seats.
- A scene `split:` overriding the shared-mouse camera settings (S1 follow-up 8 gets its natural home).
- Remove `CameraModeDef::Party` (no authored use) once the scene layout exists.
- A web baseline for `local_coop_demo` room11 (none exists today).
- `first` as the camera-tuning source for party/dynamic becomes the p1-seated player in S1b-1 (Decision 18).

## Acceptance criteria

- Given a scene with `screen_layout: Split(..)` or `Shared(..)` and two or more players, then the screen layout is exactly what the prefab field produced before (every `local_coop_demo` room looks and plays the same: viewports, party zoom, dynamic merge, grid hot join, own-viewport rings).
- Given `screen_layout: Single` on a scene with two players, then one camera follows the first player and nothing warns.
- Given a scene with 2 or more players and no `screen_layout:`, then `validate` errors (flycam scenes exempt) and the runtime warns, naming `screen_layout:`.
- Given a terrain-deferred scene, then the layout is the scene's, applied when the terrain is ready.
- Hot join in room8 still adds P3 and P4 (Grid from the scene); a player added by `Action::Spawn` still gets a full-window camera.
- Every project under `assets/projects/` validates; `ron_lint` and `ron_validation` pass; no layout field remains on any prefab.
- Given a project whose prefab still sets `split:` or `party:` in any of the three placements, then the screen shows the shared hint (file, line, column) and `validate` prints the same hint text.
- Given a scene with a layout typo (`screen_layout: Split(orientaton: ..)`, an unknown variant, or `Split((..))`), then `validate` errors and the runtime scene load fails (console only) instead of silently using the default.
- Given `join_prefab_keys` on a scene whose `screen_layout` is not `Split(orientation: Grid, ..)`, then `validate` errors.
- The layout is not in the digest or the replay key. `local_coop_demo` baselines for main and room2-room10 (and room11 once captured) show no diff.
