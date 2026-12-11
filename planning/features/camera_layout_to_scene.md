# Feature: The co-op camera layout (`split:` / `party:`) moves from the player prefab to the scene (S1b-2)

_Status: Draft revision 2 (plan-review round 1 on 2026-12-11: architect Ready after four spec corrections, UX Needs more design work; every uncontested finding is applied here; Decisions 0-2 await Frank)_
_Planned at: `c958e3c` (2026-12-11)_
_Part of: `planning/features/player_seat_redesign_s1.md` (phase S1b-2; Decisions 7, 18, 19 there). Ships before S1b-1. A hard RON break, taken once, with every project migrated._

## What

A scene says how its screen is shared. Today the layout sits on the **first player's prefab** (`components.split` / `components.party`, or the legacy nested `components.camera.split`/`.party`), so a designer who wants room3 to be a vertical split must pick a different first-player prefab. After this feature the layout is a **scene field**:

```ron
// scenes/room3.scene.ron
split: (orientation: Vertical),                 // or: party: (zoom_margin: 6.0)   (both set = error)
entities: [ (id: "player_01", prefab: "player_p1", ..), (id: "player_02", prefab: "player_p2", ..) ],
```

`split:` is the existing `SplitScreenDef` (`orientation`, `dynamic`, `own_viewport_only`), `party:` the existing `PartyZoomDef` (`zoom_margin`, `allow_manual_zoom`). Their shape does not change; only where they are written (Decision 0 asks whether the two sibling fields are the right surface). Once they live in the scene, all three layout types (`SplitScreenDef`, `PartyZoomDef`, `DynamicSplitDef`) get `deny_unknown_fields`, so `split: (orientaton: Horizontal)` is an error and not a silent Vertical, and `party: (min_radius: 4.0)` is an error and not a silently dropped field (UX B4). The camera **tuning** (offset, radii, zoom speed, orbit button) stays on the player prefab (Decision 19 of the S1 plan; the full collapse is the backlog item "camera tuning off the prefab").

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
- `PlayerConfig.split` / `.party` are removed; `assemble_player_config` stops resolving them. A new runtime struct `SceneCameraLayout { split: Option<SplitScreenDef>, party: Option<PartyZoomDef> }` (in `runtime/scene_manager/`, not `schema/`: it is never deserialized) is built once in `spawn_scene_v2` from the scene and passed to `spawn_players_and_camera` (no new system parameter: `spawn_scene_v2` is at its 16-parameter limit and the layout comes from the scene asset). The terrain-deferred path carries it **inside the `PendingPlayerConfig` component** (a `LevelEntity`, torn down with the scene), never in a resource: a resource would survive a second `LoadScene` issued before the terrain is ready and leak into the next scene. The layout is a static scene input and deliberately stays out of the digest and the replay key.

**Runtime semantics: unchanged, only the source moves.**
- `spawn_players_and_camera` reads `layout.split` / `layout.party` instead of `first.split` / `first.party`. The fewer-than-2-players reset, the split/dynamic/party branches, the warnings (texts updated, see below) and the resources written (`ActiveSplitScreen`, `DynamicSplitConfig`, `ActiveSplitSlotCount`, `TargetRingVisibilityMode`) are identical. The `LoadScene` arm reset stays as is.
- `is_split_screen` = `!has_flycam && players >= 2 && scene.split.is_some()` (party still does not count, as today).
- Camera tuning for the party camera and the dynamic merged camera still comes from `first` (`resolve_orbit_config_for_multiplayer`); S1b-1 changes `first` to the p1-seated player (Decision 18). Static split keeps each player's own camera config.
- **A scene with 2 or more players and neither `split:` nor `party:`** keeps today's behaviour (one orbit camera on the first player, runtime warning with new text). Decision 2 decides the `validate` severity.

**Validate** (`ironhold_cli`):
- New `split_and_party_both_set` (error; the S1 plan listed it under S1b-1, it belongs here; moot under Decision 0 option b).
- New `missing_camera_layout`: a scene with 2 or more player entities (same tag rule as the runtime; flycam scenes exempt; `join_prefab_keys` entries do not count) and no layout (severity: Decision 2).
- New checks that are now possible from the scene alone: `join_prefab_keys` without `split: (orientation: Grid)` (no hot join can ever happen; today silent; error), a layout on a scene with fewer than 2 players (`--strict` warning; the runtime ignores it silently), `Grid` together with `dynamic` (today a runtime warning; error).
- **Remove, do not reword**, the checks that become unreachable once `CameraConfig` rejects unknown fields (Decision 1a): `camera_mode_nested_split_party_problem` and its two call sites (`validate.rs:2857`, `:3107`), its "Known non-coverage" doc comment and the `:4406` comment, and the runtime warning at `entity_spawner.rs:1774-1788`. Three CLI fixtures change: `camera_mode_nested_split_in_prefab` becomes a prefab-catalog parse error asserting the new hint; `camera_mode_nested_party_in_registry` becomes a scene parse error (exit 1; its message assertion at `validate_cross_file.rs:1097-1101` changes); `camera_mode_valid_prefab_camera_mode` (the positive control) moves its layout to the scene.
- Join checks (`unreachable_join_slot`, `unsupported_join_prefab`, missing reference) are unchanged.
- The runtime warning texts that name "the first player's `camera` config" (`entity_spawner.rs:775-779, 784-790, 960-966`, `scene_loader.rs:962-967`) are rewritten to name the scene fields.

**Removed-field hint, one source (architect B4).** One shared function in core (e.g. `removed_field_hint(file_kind, found, outer)`) is called by both `classify_ron_error` (the error screen) and the CLI's prefab parse-error path, so the two texts cannot drift. It matches on all three keys: `field == "prefab_catalog"` and `found` in `{split, party}` and `outer` in `{PrefabComponents, CameraConfig}` (ron reports only the innermost struct name; `camera_mode: Orbit((split: ..))` also reports `CameraConfig`); matching on `found` alone would put a wrong hint on any other prefab struct that gains a same-named field. Text (ASCII, plain): "split / party moved to the scene: add it at the top level of every scene that uses this prefab as its first player (see docs/20_data_formats.md, Removed: split/party on the player prefab); run ironhold validate to list every prefab that still has it". RON stops at the first error, so a project with several stale prefabs needs one reload per prefab; the hint says to run `validate`.

**Scene parse errors are still console-only.** A scene with a stray field inside a `camera_modes:` Orbit entry, or a typo in a scene `split:`, fails to load with no on-screen panel (scenes are not on the S1b-0 error screen yet); `validate` reports it. This is stated in docs/15 and closes part of backlog item "one fail-loud policy"; it makes that item more urgent (backlog below).

## Migration (every project)

- `local_coop_demo`: the layout moves into each scene; the first-player prefab loses its layout field (all 8 first-player prefabs, 6 of them in the legacy nested `camera:` placement at `prefabs.ron` ~l.351/471/712/818/1071/1266, 2 in the sibling placement). Scene -> layout (checked against every real scene and prefab by the UX reviewer):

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

- **Prefab collapse, verified by a comment-stripped comparison (architect and UX):**
  - `player_p1_split_ring` collapses into `player_p1_split` (the only difference is `own_viewport_only: true`, which is the layout); `player_p2_split_ring` collapses into `player_p2_split` (identical today apart from the key; P2 never carried a layout). `room9` becomes "room3 plus one scene line"; `room9` entity 1 and 2 and `room10` entity 1 use the `_split` prefabs.
  - `player_p2_primitive_split_ring` is **not** identical to `player_p2_primitive` (tint material, camera offset 2.3 vs 2.8, walk/run 5.5/10.0 vs 5.0/8.5, extra `target_next`/`look_*` inputs, primitive colours, four cosmetic children) and has no layout; it is out of this feature. Its name describes a layout it never carried; renaming it (for example `player_p2_primitive_composed`) is optional and goes in the S1b-1 collapse.
  - The names `_split_h`, `_dynamic`, `_grid` describe a layout the prefab no longer carries; they stay until S1b-1 collapses these prefabs in the same batch (say so in the prefab comments). Re-check the `local_coop_tests.rs:934` guard (`checked >= 15` blocks with `orbit_button: "None"`): 20 matches today, about 18 after the collapse.
- **Comments to rewrite:** the "MUST be first ... sole switch" comment in 10 scenes (main ~l.41, room3 ~l.75, room4 ~l.39, room5 ~l.39, room6 ~l.41, room7 ~l.46, room8 ~l.70, room9 ~l.6 and ~l.64, room10 ~l.72, room11 ~l.61; keep the true half: the first player still supplies the shared camera's tuning until S1b-1); prefab comments at `prefabs.ron` ~l.334-339, 396, 484, 554, 611-614 (the deliberate compat-path test goes away), 629, 660, 1279, 1333, 1423, 1469; the room9 / room10 / room3 / room7 comments that name the collapsed prefabs (room9 ~l.6/64/68/195, room10 ~l.6/72/77/203/238, room3 ~l.75/253, room7 ~l.47); `validate_projects.rs:38`.
- `blank_project/scenes/main.scene.ron` gets a commented one-field `split:` / `party:` example labelled "needs 2 or more players", plus a line pointing to the tuning on the prefab.
- Every other project authors no layout: verified by grep and left unchanged (a task line records the check).

## Tasks

- [ ] Branch cut from `integration` (the plan was written against it; `main` lags the whole batch).
- [ ] Schema: `GameSceneV2.split/.party` (or the Decision 0 enum field); `deny_unknown_fields` on `SplitScreenDef`, `PartyZoomDef`, `DynamicSplitDef` and `CameraConfig` (Decision 1a); remove `PrefabComponents.split/.party`, `CameraConfig.split/.party` and `PlayerConfig.split/.party`; `SceneCameraLayout` built in `spawn_scene_v2`, passed to `spawn_players_and_camera`, carried through the terrain-deferred path inside the `PendingPlayerConfig` component; update the stale doc comments (`schema/camera.rs:14-16`, `player.rs:45-47, 188, 202, 245`, `catalog.rs:1423-1432`, `scene_v2.rs:141`, `scene_manager/mod.rs:223, 243`).
- [ ] Runtime: the reads, `is_split_screen`, the flycam warning (scene-based text), the rewritten warning texts, the unchanged resource writes; a regression test per branch (static Vertical/Horizontal/Grid, dynamic, party, fewer than 2 players, terrain-deferred, flycam, `Action::Spawn` player, hot join after a scene `Grid`).
- [ ] The shared `removed_field_hint` (three-key match), used by the error screen and the CLI; the ASCII and docs-pointer test; a headless fixture test per placement (sibling `components.split`, nested `components.camera.split`, `camera_mode: Orbit((split: ..))`) that ends in `LoadFailed` with that hint; the Playwright `--load-failure` suite gets a case with a baseline for it.
- [ ] CLI: the new checks, the removals and the three fixture changes (see Validate), tests in `validate_cross_file.rs`; `cargo check -p ironhold_cli`.
- [ ] Tests: `local_coop_tests.rs` (69 lines), `camera_modes_tests.rs` (7), `gamepad_binding_tests.rs` (4) set the layout by mutating `CameraConfig.split/.party` and carry `party: None, split: None` literals; move the layout parameter from `two_player_catalogs_with_split` / `n_player_catalogs_with_split` (~l.244, ~l.1286) to the scene-building helper and delete the `None` literals (`local_coop_tests.rs:78`, `gamepad_binding_tests.rs:61, 80`, `camera_modes_tests.rs`); re-check the estimate (`sim_digest_tests.rs` has no layout mutation). Mutation evidence for the scene read and the party/split choice. A test that `SetCameraMode` while split is active is unchanged.
- [ ] Migration of `local_coop_demo` (table above), the two verified prefab collapses, the comment rewrites, `blank_project` example; verify every other project untouched; `validate --strict` over every project; ron_lint and ron_validation; re-check the `local_coop_tests.rs:934` guard.
- [ ] Docs: `docs/20_data_formats.md` (scene field table ~l.149 and a new "Camera layout" section; remove or rewrite the prefab `camera` rows ~l.2539-2547, "Where `split:`/`party:` live" ~l.2635-2664, the party/split/dynamic/grid sections ~l.2782-3223 that say "first player only", hot join ~l.3223-3242, flycam notes ~l.2238, ~l.580 (the pointer to the first player's `camera.split` for `own_viewport_only`), ~l.2976; the `CameraModeDef Party` row ~l.2607; ~l.2662-2678 ("Party is not normally authored directly" and "Backward compatibility"); the grid sentence ~l.3122 ("first player wins for the switch field"); the "only the first player's is read" comments in the examples ~l.2911, 3019-3020, 3089, 3165; the `camera_modes` row ~l.164 ("not the layout"); a new **"Camera layout" section with a two-column table**, "in the scene: layout (`split`, `party`, `dynamic`, `own_viewport_only`, `zoom_margin`) | on the player prefab: tuning (offset, radii, zoom and orbit speed, orbit button; for party and dynamic the first player's prefab until S1b-1)"; a "Removed: split/party on the player prefab" heading that the hint points at; a "Removed" callout mapping old to new); `docs/15_authoring_tools.md` (~l.160 row removed, the new rows, the "Hints the panel knows today" bullet ~l.320-325 with the new hint, a line that scene parse errors are still console-only); `docs/dev/split-screen-cameras-and-widgets.md` (~l.113-116, 157, 175, 206); `capabilities/CLAUDE.md` (~l.121, 290-294) and `runtime/scene_manager/CLAUDE.md` ("Local co-op camera rules"); stale doc comments (`player.rs:45-47, 188, 202, 245`, `catalog.rs:1423-1432`, `scene_v2.rs:141`, `scene_manager/mod.rs:223, 243`); `docs/STATUS.md` if it lists the field.
- [ ] Playtest (mostly automated): first capture a `local_coop_demo` room11 baseline on `integration` in its own commit (none exists; baselines exist for main and room2-room10); then `python test_web.py --real-gpu --skip-build --project local_coop_demo` on the dev build without updating baselines, any diff is a layout regression; about 5 minutes by hand for what static baselines cannot show: room5 (walk apart until the view splits, together until it merges), room9 and room10 (P1 presses KeyT, P2 presses KeyM: each ring shows only in its owner's half), room8 (G twice: P3 then P4 join), room11 (the camera switch), main (party zoom follows the distance); plus the removed-field screen (a prefab with `split:` in a copy, or the Playwright case).
- [ ] Backlog: the Active bullet; follow-ups below. Own `/ship-feature` run.

## Open questions (Decisions for Frank)

0. **The RON surface: two sibling fields or one enum field? (UX review; reopens S1 Decision 19, so it is Frank's call.)**
   - **(a) Two sibling optional fields, `split:` and `party:` (Decision 19 as written).** Pros: migration is copy-paste of today's blocks; the types do not change; no new concept. Cons: "both set" is writable, so it needs a validate rule and a runtime "split wins" warning; two table rows and two docs entry points; a bare `party:` at the top of a scene reads like an RPG party roster, worse beside S1b-1's `seats:`, and clashes with `camera_mode: Party(...)` (a different type with `min_radius` etc.); no way to say "one camera on purpose", which makes Decision 2 a trade-off.
   - **(b) One enum field, for example `screen_layout: Split(orientation: Vertical, ..)` / `Shared(zoom_margin: 6.0)` / `Single`.** Pros: "both set" cannot be written, so `split_and_party_both_set` and the "split wins" warning disappear; a typo says "expected one of Split, Shared, Single"; one table row and one docs section; `Single` covers the deliberate one-camera case, so Decision 2 can be an error with nothing lost; the name does not start with `camera_`, so it is clearly separate from `camera_mode`/`camera_modes` and the prefab's `camera:` tuning. Cons: the variants must be struct variants (single parens, like `Action`), not newtype wrappers (`Split(SplitScreenDef)` would need `Split((...))`, the known double-paren trap); the variants duplicate the fields of the two Def types; a little more engine work; scene parse errors are still console-only.
   - **Reviewers:** UX recommends (b). Architect: keep (a) for S1b-2 because Frank already chose it, and revisit with the "camera tuning off the prefab" item (the enum is a clean follow-up, not a blocker). Impact: the migration cost is the same either way (ten scenes), and a later switch from (a) to (b) is another hard RON break for the same ten scenes. **Recommendation: (b)** under the design priorities (the better long-term design; the break is taken once, now, while only `local_coop_demo` is affected).
1. **How is the removal of the prefab fields enforced?** (both reviewers recommend (a))
   - **(a) Remove the fields; `PrefabComponents` already rejects unknown fields, and add `deny_unknown_fields` to `CameraConfig` too.** A leftover `split`/`party` on a prefab becomes a fatal error screen with file, line, column and the new hint (S1b-0 infrastructure). Pros: fail loud, one place, no silent ignore, the long-term design. Cons: `deny_unknown_fields` on `CameraConfig` (also the `camera_mode: Orbit` payload) makes any other stale field in a camera block fatal too; the shipped projects are verified by `validate --strict` and the headless fixtures, so the cost is a one-time migration check. Impact: designers get a clear error; engineering small; the check covers all 22 project files.
   - **(b) Remove the fields from `PrefabComponents` only; leave `CameraConfig` lenient and add a validate check for a leftover nested `camera.split/.party`.** Pros: no new strictness. Cons: a nested leftover is silently ignored at runtime (only the CLI catches it), the exact trap this feature removes. Recommendation: (a).
2. **Severity of "2 or more players and no layout" in `validate`.** (both reviewers recommend (a); with Decision 0 option b the deliberate case is written `Single`, so an error loses nothing)
   - **(a) Error** (flycam scenes exempt). Pros: today it is a runtime warning that almost always means a forgotten layout; one rule. Cons: a deliberate "two players, one orbit camera on the first" scene is no longer expressible without a layout. That setup is unusual (the second player has no camera). Recommendation: (a).
   - **(b) Warning.** Pros: keeps the deliberate case legal. Cons: the common forgotten-layout mistake stays a warning people ignore.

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

- Given a scene with `split:` or `party:` and two or more players, then the screen layout is exactly what the prefab field produced before (every `local_coop_demo` room looks and plays the same: viewports, party zoom, dynamic merge, grid hot join, own-viewport rings).
- Given a prefab that still sets `split:` or `party:` (either placement), then the catalog fails to parse with the hint to the scene (a fatal screen at runtime, an error in `validate`).
- Given a scene with both `split:` and `party:`, then `validate` errors and the runtime warns and uses `split`.
- Given a scene with 2 or more players and no layout, then the result follows Decision 2 and the runtime warning names the scene fields.
- Given a terrain-deferred scene, then the layout is the scene's, applied when the terrain is ready.
- Hot join in room8 still adds P3 and P4 (Grid from the scene); a player added by `Action::Spawn` still gets a full-window camera.
- Every project under `assets/projects/` validates; `ron_lint` and `ron_validation` pass; no layout field remains on any prefab.
- Given a project whose prefab still sets `split:` or `party:` in any of the three placements, then the screen shows the shared hint (file, line, column) and `validate` prints the same hint text.
- Given a scene with a layout field typo (`split: (orientaton: ..)`), then `validate` errors and the runtime scene load fails (console only) instead of silently using the default.
- Given `join_prefab_keys` on a scene that is not `Grid`, then `validate` errors.
- The layout is not in the digest or the replay key. `local_coop_demo` baselines for main and room2-room10 (and room11 once captured) show no diff.
