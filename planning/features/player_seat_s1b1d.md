# Feature: Player seat redesign, S1b-1d (`local_coop_demo` player prefabs named for what they are)

_Status: Ready (revision 1; plan-review round 1 with cross-read applied, confirmation review 2026-12-18 by architect and UX reviewer: Ready; Frank accepted Decisions 1-2, scope A)_
_Planned at: `a6d35c5` (2026-12-18)_

Parent: `planning/features/player_seat_s1b1.md` (the 1d outline). Master plan: `planning/features/player_seat_redesign_s1.md` (collapse note, lines ~39 and ~121). Fact sheet (explorer, read-only, [V]/[U] marks): scratchpad `s1b1d_facts.md`; the findings that matter are copied into "Current state" below.

## What

After S1b-1a/b/c no player prefab carries a seat number, keys, a gamepad or a layout. The `local_coop_demo` prefab names still do (`player_p1_split`, `player_p3_grid`, ...), which tells a designer who copies the demo that a prefab belongs to a seat. This step renames the player prefabs after what they are and merges the ones that are really the same prefab. No schema change, no engine change.

Naming scheme (written as a header comment in the player section of `prefabs.ron`): `player_<body>[_<what differs>]`. Body is `male`, `female`, `capsule` or `composed`; the suffix names the one thing that differs (`_mana` a stat pool and bar, `_blue` a tint material, `_wide_zoom` a wider camera radius, `_shared_camera` the tuning a shared camera reads). A prefab is a character; the seat is written on the scene entity (`seat: "p2"`) and keys and controller come from the project's `seat_inputs:`.

Target names (`prefabs/prefabs.ron` of `local_coop_demo`):

| Today | New name | What really differs |
|---|---|---|
| `player_p1` | `player_male_shared_camera` | male model; carries the tuning a `Shared` camera reads (only the lowest seat's `camera:` is read) |
| `player_p2`, `player_p2_split_h`, `player_p2_camera_switch` | `player_female` | female model, fixed orbit camera. `p2_split_h` and `p2_camera_switch` are already identical; `player_p2` (no camera block) merges only if gate G3 passes |
| `player_p1_split_h`, `player_p1_camera_switch` | `player_male` | male model, fixed orbit camera; the 0.5 s transition of `p1_camera_switch` merges only if gate G1 passes |
| `player_p1_dynamic` / `player_p2_dynamic` | `player_male_wide_zoom` / `player_female_wide_zoom` | `max_radius: 15` (the others use 9): not mergeable, see Design 2 |
| `player_p1_split` | `player_male_mana` | adds a mana pool 100/5 and an overhead bar |
| `player_p2_split` | `player_female_mana` | mana pool 60/3 and the same bar |
| `player_p1_grid` / `p2_grid` / `p3_grid` / `p4_grid` | `player_male_blue` / `player_female_pink` / `player_male_green` / `player_female_red` | tint material per seat colour |
| `player_p1_primitive` / `player_p2_primitive` | `player_capsule_blue` / `player_capsule_red` | primitive capsule body, tint, mana, its own walk/run/jump |
| `player_p2_primitive_split_ring` | `player_composed_steel` | composed body (4 children), no tint |

Result: 17 prefabs become 14 when every gate passes; a failing gate keeps one prefab separate under a descriptive name (`player_female_no_camera` for G3, `player_male_blending` for G1), at most 16.

## Why

- **Designer workflow:** the demo is the example a designer copies. A `p3_grid` name suggests the prefab is bound to seat 3; since 1a-1c it is not (the seat comes from the scene).
- **Honest scope:** the older plans expected "about 25 prefabs to about 4-6". The fact sheet shows 17 player prefabs, one strictly identical pair, and differences that are not seat differences (model, mana, tint, body, camera radius). Getting to about 6 needs engine work (see Decision 2, backlog).
- **Batch goal:** low-risk cleanup that closes the S1b-1 series (no `player_index`, `owner_player`, `join_prefab_keys` or seat-number prefab names left) before the fixed-tick phases.

## Decisions (Frank, 2026-12-18)

1. **Scope A:** descriptive renames plus the safe merges. Rejected: B (about 6, needs engine work and changes 5 baselines), C (rename only), D (drop 1d).
2. **Tier B prerequisites go to the backlog:** a seat-derived tint (reusing the engine's per-seat palette) and `stat_overrides` that can set max and regen, not only `base`. Not part of 1d.

Reviewer-agreed points (architect and UX, no divergence; Frank can overrule): `display_name: "Player N"` stays on the prefabs in 1d (no baseline change), each player prefab gets a comment that it names the seat this demo puts the prefab in, and the engine follow-up (a nameplate without `display_name` shows the seat label) goes to the backlog.

## Current state (verified by the explorer and the architect unless marked [U])

- 17 player prefabs, `prefabs.ron` L341-1222. Only `{player_p2_split_h, player_p2_camera_switch}` are field-identical.
- Differences that remain are not seat numbers: male/female model; shared-camera tuning on `player_p1` only; `camera:` vs `camera_mode: Orbit(..)`; `max_radius` 15 on the two `_dynamic` prefabs; a 0.5 s transition on `player_p1_camera_switch` only; mana pool and bar (100/5 vs 60/3); tint; primitive and composed bodies; `display_name`.
- `camera_mode: Orbit(cfg)` wins over `camera:` in `resolve_orbit_config_for_multiplayer` (`entity_spawner.rs:1369-1384`); split and party cameras both read it. The camera form is therefore neutral. [V, architect]
- `transition` is read only by `SetCameraMode` (`action_executor.rs:1212`), so carrying it on a merged prefab is inert in rooms that never switch to that mode. [V, architect]
- **`max_radius` has a runtime effect** (architect, V): the merged party camera clamps to the first player's `max_radius` (`camera.rs:451`; room5 is 15 today), and `camera_orbit_system` clamps a split camera's radius on any mouse-wheel event even with `zoom_speed: 0` (`camera.rs:222-225`). The fixed offset `(0, 4.5, 9)` has length 10.06, so with `max_radius: 9` the first wheel scroll snaps the camera to 9, with 15 it stays at 10.06. A baseline compare cannot see either (static shot, no wheel).
- In a `Shared` layout only the lowest seat's camera tuning is read; no per-player camera is spawned and main/room2 have no `label_depth_scale`, so a camera block on `player_p2` is ignored there. [V, architect; gate G3 still proves it]
- No engine or `validate` code keys off a prefab name. The name appears in the hot-join entity id `{prefab_key}_{counter}` (docs/20, docs/30) and as the nameplate fallback when `display_name` is absent. The digest does not hash `PrefabKey`; spawn order follows `entities:` and the seat sort. [V, architect]
- Scene references: main, room2 (`player_p1`/`p2`), room3, room9, room10 (split, split ring), room4 (split_h), room5 (dynamic), room6 and room8 (grid; room8 also `seats:` p3/p4), room7 (primitive), room11 (camera_switch). `state_machine.ron`, behaviors and dialogue name no player prefab; the `SetCameraMode` rules use `seat:`.
- Test hazard: `crates/ironhold_core/tests/local_coop_tests.rs:~926-955` parses the real `prefabs.ron` and asserts `checked >= 15` prefabs with `orbit_button: "None"` (exactly 15 today). It cannot detect a split prefab that never set `orbit_button: "None"` (such a prefab is just skipped).
- Baselines: 11 `local_coop_demo` baselines (`screenshot_baselines/scenes/`), none carries a prefab name. Mana on prefabs that lack it would change rooms 4, 5, 6, 8, 11; the fixed camera on `player_p1`/`p2` would change main and room2; dropped tints would change rooms 6, 7, 8. The plan adds or drops none of these.
- Other projects have no seat-number duplication, but `3rd_person_game_demo` already has its own `player_male` / `player_female` (different characters). Prefab keys are project-local.
- Rename sites outside the demo: the designer-visible hint text at `crates/ironhold_core/src/runtime/scene_manager/load_failure.rs:201` (names `player_p3_grid`); comments at `entity_spawner.rs:1367`, `local_coop_tests.rs:847`/`:882`, `crates/ironhold_cli/tests/validate_projects.rs:36-38`/`:486` ("~14 camera: blocks"); a comment in `primitive_world/prefabs/prefabs.ron:46`; stale cross-references inside `prefabs.ron` (~1037, ~1161) and room10 comments (~8, ~91); 13 scene comment sites; docs/20 (about L181, 1170-1205, 2369-2375, 2740-2769, 2825, 2885-2969, 3014-3118, 3156-3269, 3291-3292, 3308) and `docs/30_runtime_events_and_logic.md:515`.

## Design

1. **Renames and the exact merge (no gate).** Rename per the table. `player_p2_split_h` and `player_p2_camera_switch` become one `player_female` (rooms 4 and 11). Nothing is added to or dropped from any prefab, so no baseline can change from this part.
2. **Gated merges (each gate is a test in `local_coop_tests`; a passing gate merges, a failing gate keeps the prefab separate and the reason goes in Tasks):**
   - **G1, transition:** `player_p1_camera_switch` merges into `player_male` if `SetCameraMode(seat: "p1", ...)` back to the fixed mode still blends over 0.5 s in room11 and no other switch changes. Failure name: `player_male_blending`.
   - **G2, camera form (regression check, gates no merge in the table):** `camera:` and `camera_mode: Orbit(fixed)` resolve to the same orbit config. `resolve_orbit_config_for_multiplayer` is private, so the test spawns the players and reads the resulting `ActiveCameraMode::Orbit` state (as `local_coop_tests.rs` ~880-910 does); a non-Orbit `camera_mode` falls back to `camera:`.
   - **G3, `player_p2` in a `Shared` scene:** the party camera resolves to p1's tuning whatever camera block `player_p2` carries, asserted on `PartyState` in a `Shared` scene built with the `local_coop_tests` helpers (the real main and room2 files cannot be loaded headless; the baseline compare covers them). If it passes, `player_p2` merges into `player_female` and the name `player_female_shared_camera` does not exist; if it fails the prefab is named `player_female_no_camera` with a comment that in a `Shared` scene only the first seat's camera tuning is read.
   - **`_dynamic` (decided now, no gate):** `max_radius` 15 vs 9 changes the room5 party camera range and the wheel clamp (see Current state), and the baseline compare cannot catch it. `player_p1_dynamic` / `player_p2_dynamic` stay separate as `player_male_wide_zoom` / `player_female_wide_zoom`, each with a comment: "`max_radius: 15` (the others use 9): when room5's two players stand together the merged camera zooms out up to 15 m. A split camera ignores it except for the mouse wheel."
   A baseline compare on rooms 4, 5, 11 (`python test_web.py --real-gpu --skip-build --project local_coop_demo`, compare only) is the second check.
3. **`player_p1` stays separate:** it holds the shared tuning (`player_male_shared_camera`); `player_male` has the fixed camera.
4. **Replace the `checked >= 15` test with a scene-driven rule.** For every scene whose `screen_layout` is `Split(..)`, every player prefab it places (`entities:`) or opens (`seats:`) must resolve (`camera_mode: Orbit` first, then `camera:`) to `orbit_button: "None"`, `zoom_speed: 0` and `character_rotate_button: None`; the test asserts that at least one scene was checked. This survives renames and merges and also catches a split prefab that never set the fields. The failure message names scene, seat and prefab and the fix: `room4 seat p2 prefab player_female: a split camera needs orbit_button "None", zoom_speed 0 and character_rotate_button None, or one mouse moves every view`. (A `validate --strict` version of the rule goes to the backlog.)
5. **Names and comments.**
   - A header comment in the player section of `prefabs.ron` states the naming scheme and the seat/prefab split (see What).
   - Every prefab says why it exists and which room shows it (mana: "pool 100/5 vs 60/3 so the two overhead bars differ; room3, room9, room10"; capsules: "primitive body next to the GLB players; room7"; composed: keep the "no `material:`" note; room10).
   - Every tinted prefab (grid x4, capsules x2): "the tint matches the seat p3 label colour; use it in seat p3 or change `material:`" (the corner labels use an engine palette matched by hand to the `tint_*` materials; write "the seat p3 corner-label colour" in the RON comment and keep the Rust constant name `PLAYER_LABEL_COLORS` for code comments only).
   - Every player prefab: "`display_name` shows on nameplates; it names the seat this demo puts the prefab in".
   - Stale cross-references follow the renames (prefabs.ron ~1037/~1161, room10 ~8/~91, the 13 scene comment sites, the `primitive_world` comment).
   - The hint text at `load_failure.rs:201` uses a neutral name, not a demo name that can change again (`"hero_green"`), and the code comments listed under Current state follow.
6. **Docs.** docs/20 and docs/30 examples use the demo's new names and say which project each example comes from (`3rd_person_game_demo` has its own `player_male`/`player_female`); one sentence says prefab keys are project-local; the `Shared`-layout note says "only seat p1's `camera:` is read; other players' blocks are ignored"; the hot-join id example becomes `player_male_green_7` and a sentence says a joiner's id follows its prefab key (seat-addressed targeting is the backlog answer).
7. **Hot-join id change.** A hot joiner's entity id follows the prefab key (`player_p3_grid_7` becomes `player_male_green_7`). Nothing in the project, tests or docs addresses it by that id (grep, verified); the digest does not hash it and players compare by slot first.
8. **Backlog items logged at step 2:** nameplate fallback to the seat label (or `{seat}` token) when `display_name` is absent; seat-derived tint; `stat_overrides` for max and regen (Decision 2); camera tuning off the prefab (would collapse `_wide_zoom` and `_shared_camera`); a `validate --strict` check for the split-camera invariant of Design 4; **bug** "the first mouse-wheel scroll snaps a fixed split camera inward" (found at `a6d35c5`; Reproduce: `local_coop_demo` room4, scroll the wheel once; cause: offset length 10.06 above `max_radius` 9 and `camera_orbit_system` clamping on any wheel event even with `zoom_speed: 0`; candidate fix: clamp the initial radius at spawn or ignore the wheel when `zoom_speed` is 0, plus a `validate --strict` warning when the offset length is outside `[min_radius, max_radius]`).

## Migration

- `local_coop_demo` only: `prefabs/prefabs.ron`, all 11 scenes that name a player prefab (`prefab:` and `seats:`), comments. Fixtures under `crates/*/tests/fixtures` define their own `player_p1` and are not touched.
- Other projects: none. `blank_project` and the docs templates already use generic names.
- Designers of existing projects: nothing to migrate (prefab names are project-local keys).

## Playtest (mapped to real content; to be grepped again before the checklist)

| Path | Project and room | Check |
|---|---|---|
| Shared camera, renamed prefabs | `local_coop_demo` main, room2 | both players spawn, shared camera frames both, unchanged |
| Split, mana bar | room3, room9, room10 | mana bar over each player; room10 nameplates read "Player 1" / "Player 2 (primitive)", P2 composed body |
| Horizontal split | room4 | P1 top, P2 bottom; scroll the mouse wheel once (the camera must not jump further than before; today it snaps inward, a known bug logged) |
| Dynamic split | room5 | walk the players apart until the view splits, then together: the merged view zooms out as far as before |
| Camera switch | room11 | Digit1 switches P1 to the fixed camera, Digit2 blends back in about 0.5 s |
| Grid and hot join | room6, room8 (G, Digit3, Digit4) | each body's tint matches its corner P-label colour; p3/p4 join with their prefab from `seats:` |
| Capsules | room7 | blue and red capsules with bars |
| Validate | `ironhold validate --strict assets/projects/local_coop_demo` | exit 0, no unused-prefab or `open_seat_prefab_not_player` report |
| Baseline compare | all 11 baselines | compare only, no re-capture unless Frank agrees |

## Tasks

- [x] Frank's answers: Decisions 1-2 (2026-12-18)
- [x] `/plan-review` round 1 (architect and UX, cross-read done; revision 1 written)
- [x] Confirmation review of revision 1 (Ready, 2026-12-18)
- [x] Backlog: mark S1b-1d Active; branch `feature/player_seat_s1b1d` from `integration`; log the Design 8 items
- [x] Renames, the exact merge and the three gates (G1-G3) with tests; record each gate outcome here
  - G1 (transition) PASSED, merged: `test_gate_g1_player_male_blends_back_to_the_fixed_camera_over_half_a_second`; mutation-checked (dropping the `transition:` from `player_male` fails it).
  - G2 (camera form) PASSED (regression check): `test_gate_g2_camera_form_does_not_change_the_spawned_orbit_state`; mutation-checked (a differing `max_radius` in the `camera:` form fails it).
  - G3 (`player_p2` in a Shared scene) PASSED, merged into `player_female`: `test_gate_g3_shared_party_camera_reads_only_seat_p1s_tuning`; mutation-checked (seats swapped in the test scene, and main's seat-p1 prefab swapped to `player_female`, both fail it).
  - Result: 14 player prefabs (17 before); `player_male_blending` / `player_female_no_camera` not needed.
- [x] Scene-driven camera-invariant test replaces `checked >= 15` (mutation-checked: `orbit_button` removed, a prefab with no camera block, a non-zero `zoom_speed` on a `seats:` prefab each fail it)
- [x] Comments, hint text and code comments, docs/20, docs/30
- [x] Core test loop, `cargo check -p ironhold_cli`, CLI tests, validate all projects (strict clean for local_coop_demo), `ron_lint`, `ron_validation`
- [ ] Step-4 reviews, WASM dev build, playtest, baseline compare, `/ship-feature` step 10 (step 6 not needed: no schema file changes)

## Open questions

None. (The end count, 14 to 16, depends on the gates G1 and G3; each outcome is recorded in Tasks.)

## Acceptance criteria

- `grep -rn 'player_p[0-9]' assets/projects/local_coop_demo assets/projects/primitive_world docs/20_data_formats.md docs/30_runtime_events_and_logic.md crates/` finds nothing, except the self-contained `crates/ironhold_core/tests/fixtures/load_failure/*` prefabs and the historical "Removed" rows in docs.
- `ironhold validate --strict assets/projects/local_coop_demo` exits 0 and prints no new warnings.
- All 11 baselines compare within the existing tolerance.
- The camera-invariant test is scene-driven, has no hard-coded count and fails with the message of Design 4 when a split prefab loses a field (mutation-checked).
- Each gate has a test that fails when the merge is reverted to the unequal values.
- docs/20 and docs/30 name the project of every prefab example.
