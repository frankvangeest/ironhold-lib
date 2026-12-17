# Feature: Player seat redesign, S1b-1c (open seats: scene `seats:`, `JoinPlayerBySeat`, `coop.player_joined`)

_Status: Draft revision 2 (2026-12-17; plan-review round 1 applied, Frank answered Decisions 1-6); next: confirmation review, then Ready_
_Planned at: `f564d7c` (2026-12-17)_

Parent: `planning/features/player_seat_s1b1.md` (Decisions 1-9, the 1c outline). Master plan: `planning/features/player_seat_redesign_s1.md` (Decisions 10, 12, 14, 21, 22 apply; Decision 10's `starts_empty: true` is dropped by Decision 6 below, Frank's OK on 2026-12-17). S1b-1a (seat identity) and S1b-1b (input config, `seat_player`, `SeatFill::Join`) are shipped. Fact sheet: explorer at `f564d7c` (every claim read from the code; unverified items at the end).

## What

A scene declares the seats that start empty and fill by hot join, instead of a positional list of prefab names:

```ron
// room8.scene.ron (was: join_prefab_keys: [None, None, "player_p3_grid", "player_p4_grid"])
seats: [
    (seat: "p3", prefab: "player_p3_grid"),
    (seat: "p4", prefab: "player_p4_grid", spawn_point: "bonus_start"),
],
```

Every entry in `seats:` is an open seat: it is empty when the scene loads and a hot join fills it. `join_prefab_keys` is removed. `JoinPlayer` (unchanged, no arguments) fills the lowest free open seat of the current scene; the new `JoinPlayerBySeat("p3")` fills that seat. A hot join emits `coop.player_joined` and `coop.player_joined:p3`. The keys of the joined player still come from the project's `seat_inputs:` entry, and a joiner still binds only the pad that pressed join (1b, `SeatFill::Join`).

## Why

`join_prefab_keys: [None, None, "x", "y"]` ties a prefab to a list position that means "seat number minus one", and `validate` has 16 read sites for it. S1b-1a gave seats a name; the scene should use it, and a designer should be able to bind one join button per seat.

## Decisions (Frank, 2026-12-17)

1. **How a join is triggered: per-seat join now.** Frank chose B (a seat payload now). Plan-review found that an optional payload on `JoinPlayer` needs either the first `X()` form in RON or a hand-written `Deserialize` for the whole `Action` enum (it would degrade the error messages of every action in 5 file kinds). **Refined 2026-12-17 to a separate variant: `JoinPlayer` stays a unit action ("next free open seat") and `JoinPlayerBySeat("p3")` fills that seat** (name kept next to `JoinPlayer` in the docs and autocomplete). Plain serde, nothing existing to migrate. A declarative join key on the seat entry stays logged.
2. **`coop.player_joined` is emitted when the spawn drains (the player exists), only for a hot join.** Both `coop.player_joined` (any seat) and `coop.player_joined:p3` (that seat; the seat spelling is the same `"p3"` as everywhere else in RON; the master plan's `:{n}` predates `SeatRef`). `coop.lobby_full` is computed right after, at drain, so a rule sees "joined" then "full".
3. **Open seats come from an `OpenSeats` resource filled at Replace load**, not read from the scene handle at press time.
4. **`Spawn(.., seat: "p3")` into an open seat is allowed:** it fills the seat like a join (character select), after which the seat is no longer open; Decision 14 still refuses a fill of an occupied seat. It raises no `coop.player_joined` (the event means "a person joined"; the rule that ran the `Spawn` already knows), but `coop.lobby_full` is re-evaluated after any fill of an open seat.
5. **Viewports follow seat order after a per-seat join** (S1b-1 Decision 5 keeps its promise): the joiner's viewport slot is its rank among live seats at drain, the cameras at or above it shift by one. If this grows beyond a small, tested edit, ship the documentation exception and a backlog item instead (architect and UX both accepted that fallback).
6. **No `starts_empty` field.** `seats:` lists open seats only (master Decision 12), so a required field whose only legal value is `true` is boilerplate. When rejoin (S2) arrives it adds an optional `fill: Join | Rejoin` defaulting to `Join` (additive, no second break).

Settled without a question (master Decisions 12, 22, parent Decision 9): the gap check runs over entity `seat:` values plus the `seats:` entries; an open seat binds only the pad that pressed join; a keyboard join binds no pad.

Scoped out and logged (design priorities: ship the smaller step, log the redesign): reserve or draw a viewport for an empty seat; allow one placed player plus open seats (a single camera growing into a Grid); both need a new camera path. The Grid limit stays (at least 2 placed players).

## Current state (explorer fact sheet, verified by reading; line numbers approximate)

- `join_prefab_keys: Vec<Option<String>>` only on `GameSceneV2` (`schema/scene_v2.rs` ~l.139-144, `deny_unknown_fields`). Read by the `JoinPlayer` arm (`action_executor.rs` ~l.1597-1753; prefab at ~l.1639), `scene_loader.rs` (`action_bar_seat_warnings` ~l.1471-1495, label-depth radius union ~l.1629), `validate.rs` (34 hits), `local_coop_tests.rs` (16), `validate_cross_file.rs` (19), 16 CLI fixture directories, docs (`20`: 16, `15`: 5, `30`: 2, `dev/player-spawn-sites.md`: 2) and three CLAUDE.md files. Not read by `runtime/input.rs` or `query.rs`. Only `local_coop_demo` room8 uses it.
- Join flow: the trigger is RON (a key in `scene_key_bindings` or a pad button in `scene_unclaimed_gamepad_bindings` emits `ui.button_pressed:join`, a state-machine rule runs `JoinPlayer`); the executor takes the lowest free slot that has an entry, derives `player_{n}_start` (fallback: the primary player's position plus an X offset, no warning), calls `seat_player(.., SeatFill::Join, ..)`, then takes `PendingJoinGamepad`. The slot is reserved only after the prefab checks pass, so a broken entry is retried on every press. Only `coop.lobby_full` exists today (exact-match strings, no wildcard), emitted in the executor arm.
- `validate`: `scene_seat_uses` marks a join entry `JoinOnly` when no placed player holds its slot, feeding `seat_unconfigured`, `seats_share_key`, `join_scene_seat_seeds_pad`, `gamepad_on_join_only_seat`, `unused_seat_inputs`, `join_key_collides_with_seat`; `duplicate_gamepad` excludes `JoinOnly`; `seat_gap` and `missing_seat` ignore join entries; `filled_seats` (for `unknown_seat_ref`) counts them. `join_triggers` (`validate.rs` ~l.1829) only sees `ui.button_pressed:` bindings in the state machine. Join-specific checks: `unreachable_join_slot`, `missing_reference` (prefab, and a missing `player_{n}_start`), `unsupported_join_prefab`, `join_prefab_keys_without_grid`, `join_prefab_keys_not_joinable`.
- Viewports exist only for placed players; a Grid needs at least 2 placed players or `ActiveSplitSlotCount` is None and every join is refused; a joiner's camera slot is the contiguous count, not its seat (`entity_spawner.rs` ~l.396-407). Players do not persist across scenes. `drain_spawn_queue_system` (`entity_spawner.rs` ~l.356, 12 params) has no `GameEvent` writer today; it is chained after the executor in `GameplaySet::Execute` (`schedule.rs` ~l.103).
- Match sites for `Action::JoinPlayer`: `action_executor.rs` ~l.1597, `action_substitution.rs` ~l.155, ~l.297, ~l.438 (test), `actions.rs` ~l.519, ~l.603, `query.rs` ~l.733, `validate.rs` ~l.1834.

## Design

1. **Schema.** `GameSceneV2.seats: Vec<SceneSeatDef>` (`#[serde(default)]`), `SceneSeatDef { seat: SeatRef, prefab: String, spawn_point: Option<String> }`, `deny_unknown_fields`; `seat` and `prefab` are required (a missing one is a parse error naming the field). `spawn_point` defaults to `player_{n}_start`. One schema helper `GameSceneV2::open_seats()` returns the raw entries, used by the runtime and the CLI. `join_prefab_keys` is removed (hint, point 7). `Action::JoinPlayerBySeat(SeatRef)` is added (a tuple variant like `LoadScene("..")`; `JoinPlayer` is untouched); every match site above gains one pattern; no `{self}`/`{target}` handling.
2. **`OpenSeats` resource (Decision 3).** Built in the Replace branch of `spawn_scene_v2`, overwritten on every Replace load (a terrain scene like any other), untouched by overlays, `init_resource` in `lib.rs`. **Built as a local value first**, passed to the two readers that run inside `spawn_scene_v2` (`action_bar_seat_warnings`, `warn_label_depth_scale_reference_distance`), then inserted: a `commands.insert_resource` is deferred, so reading the resource inside that system would give the previous scene's list. Ordered by seat (`Vec`, no hash container). Each entry is resolved once: prefab exists, is a player, is not Primitive-shaped, model key present, spawn point named or defaulted (a missing spawn point keeps today's fallback at runtime with one load-time warning, because `validate` makes it an error). A broken entry is dropped from the open list with one warning, so it no longer hides valid ones. Runtime rules: two entries for one seat, first wins with one load warning naming both (1a form: `seat "p3" is filled twice in scene "room8" (entity player_03, open seat entry in seats:); ...`); an entry whose seat an `entities:` player already holds is never joinable, one warning at load. `PlayerSlots` stays the owner of "taken".
3. **Join arms.**
   - `JoinPlayer`: lowest free open seat via `PlayerSlots::lowest_free_where` over the open list. `JoinPlayerBySeat(s)`: that seat; refused with one `warn!` and no event when `s` is not open in this scene or is taken. Both: refused quietly (debug line, no warning) while a Replace load is pending (the old world keeps ticking and the spawn would be dropped at teardown). Then the existing `join_check` (Grid, viewport cap) and `seat_player(.., SeatFill::Join, ..)`.
   - The `QueuedSpawn` already carries `player_config.slot`, so no new field. `drain_spawn_queue_system` gets a `GameEvent` writer (13 params; check that `schedule_order_tests` accepts a second Execute-set writer), writes `coop.player_joined` and `coop.player_joined:p{n}` after the player exists, then re-evaluates `coop.lobby_full` (no open seat left free). The executor arm no longer emits `coop.lobby_full`. A spawn dropped by `reset_scene_bound_queues` emits nothing. A `Spawn` into an open seat re-evaluates `coop.lobby_full` at the same point but emits no join event.
   - Viewport (Decision 5): at drain, the joiner's `SplitViewportSlot` is its rank among live seats; split cameras at or above it shift by one slot and one `Camera.order`; `split_screen_viewport_system` reflows as it does after any join. Corner labels and rings read the seat or `LocalSeat`, not the slot. Test: join p4, then p3, assert the order p1, p2, p3, p4.
4. **Other runtime readers** use the local list or `OpenSeats`: `action_bar_seat_warnings` (a seat is joinable when it is open), the label-depth radius union.
5. **CLI `validate`.** One helper replaces the 16 read sites. Re-pointed: `JoinOnly` means "a `seats:` entry whose seat no `entities:` player holds" (same classification, new source); `seat_gap` counts `seats:` entries as filled; `unknown_seat_ref`/`filled_seats` read the same list; strict `unused_seat_inputs` counts open seats as used; `gamepad_on_join_only_seat` keeps its meaning (a project `seat_inputs:` entry writes `gamepad:` for a seat a scene declares open; `seats:` itself has no `gamepad:` field). One code family named after the thing (`open_seat_*`), each message with the fix, in the 1b style:
   - Renamed (docs/15 rename rows): `unsupported_join_prefab` to `open_seat_prefab_not_player`; `join_prefab_keys_without_grid` to `open_seat_needs_grid`; `unreachable_join_slot` (a seat beyond the cap is now a `SeatRef` parse error) and `join_prefab_keys_not_joinable` to `open_seat_unjoinable` (structural only: fewer than 2 placed players, or a flycam). Draft text: `scene "room8": open seat p3 can never be joined: a hot join needs screen_layout: Split(orientation: Grid) and at least 2 players placed in entities: (this scene places 1). Place a second player, or remove the seats: entry.`
   - New: `open_seat_spawn_point_missing` (the named or defaulted spawn point is not in the scene's `spawn_points`; replaces the `missing_reference` case); `duplicate_seat` also between an `entities:` seat and a `seats:` entry (and two `seats:` entries): `... (entity player_02, open seat entry in seats:)`; `join_seat_not_open` (a `JoinPlayerBySeat(s)` names a seat that no scene in the project declares in `seats:`: error; the per-scene case, where the rule can run in a scene that does not declare it, is a strict warning under its own code `join_seat_not_open_here`); strict `open_seat_no_join_action` (no `JoinPlayer`/`JoinPlayerBySeat` that can reach this seat anywhere in the project: it scans actions in all 5 file kinds (state machine, behaviors, dialogues, items, project `entry_actions`/`do_actions`), not `join_triggers`, and the message says "no join action found" with the note that an `EmitEvent` chain is not followed, never "unreachable").
   - `join_key_collides_with_seat` uses `join_triggers` only for the key analysis and becomes exact for `JoinPlayerBySeat(s)` (the trigger key collides with the keys of the seat that will be playing there); a `JoinPlayer` trigger keeps the lowest-open-seat heuristic. `join_triggers` returns `(trigger, Option<seat>)`.
6. **Events and docs.** `coop.player_joined`, `coop.player_joined:p3` and the order "joined, then full" in `docs/30` next to `coop.lobby_full`, with a one-rule-per-seat example (no `{seat}` token exists): `( event: "coop.player_joined:p3", do_actions: [ SetVariable("join_msg", "P3 joined") ] )` plus one `Label` bound to `join_msg` (ASCII only); one sentence that a character-select `Spawn` raises no join event. `docs/20`: the `seats:` field row with a **joinable-seat checklist** (1 `screen_layout: Split(orientation: Grid)`; 2 at least 2 players placed in `entities:` (a single player cannot grow into a split today); 3 a key or unclaimed-pad binding plus a rule that runs `JoinPlayer` or `JoinPlayerBySeat`; 4 a `seat_inputs:` entry for the seat; 5 a `player_N_start` spawn point or `spawn_point:`), the hot-join section, both action table rows (`JoinPlayer` = next free open seat; `JoinPlayerBySeat("p3")` = that seat, refused with a warning if it is not open or taken), the viewport-order note, and the pad recipe (keyboard seats in a join scene write `gamepad: None`, or a newcomer's controller binds to a keyboard-playing p1). `docs/15` rows and rename rows, the `query actions` output, three CLAUDE.md files (rewrite, not delete, the schema `CLAUDE.md` paragraph that says `duplicate_seat` is deliberately not extended to join entries), `docs/dev/player-spawn-sites.md`.
7. **Hint.** `SEAT_HINTS` row `("join_prefab_keys", "GameSceneV2")`: "`join_prefab_keys` moved to `seats:`: list position N (counting from 0) is seat p{N+1}; write one entry per `Some` slot, e.g. `seats: [(seat: "p3", prefab: "...")]`, and drop the `None` entries" (the CLI prints scene hints; in the browser the scene just fails to load, console only; the `docs/15` row says so).
8. **Determinism and WASM.** No new sim state: the digest hashes the set of slots; `OpenSeats` is config; `lowest_free_where` iterates an ordered map; no `HashMap`/`HashSet` in core. All work at load or per join; cameras are a projection of the slots. No digest or replay change.

## Migration

- `local_coop_demo` room8: `seats:` with p3 and p4 (prefabs `player_p3_grid`, `player_p4_grid`, spawn points default). The existing `JoinPlayer` rule, `KeyG` and `South` bindings stay unchanged. Added per-seat demo: `Digit3` runs `JoinPlayerBySeat("p3")` and `Digit4` runs `JoinPlayerBySeat("p4")` through two rules (both keys are free in room8; the earlier idea of `KeyH` collided with p3's `look_left`), plus a `coop.player_joined:p3`/`:p4` rule each that sets a variable shown on one `Label` (ASCII). The `join_prompt` label is already ~75 characters: the per-seat keys go on their own label. The room8 comments get the pad recipe (p1/p2 keep their default controllers there, so say why or write `gamepad: None`). Prefab names stay (collapse is S1b-1d).
- 16 CLI fixture directories rewritten (`join_prefab_keys` to `seats:`); the 11 CLI tests, `local_coop_tests.rs` (16 sites) and the scene_loader unit test follow; new fixtures per check (one failing and one passing each); `JoinPlayerBySeat` round-trip in the 5 file kinds that embed `Action`.
- No other project uses join slots. `tools/bin/ironhold.exe` rebuilt at step 6.

## Playtest (mapped to real content; to be grepped again before the checklist)

| Path | Project and room | Check |
|---|---|---|
| Next free seat | `local_coop_demo` room8 | G joins p3 then p4 (IJKL, numpad); a free pad (A) joins and binds that pad; the grid reflows; the "press to join" label hides when full (`coop.lobby_full`) |
| Per-seat join and viewport order | room8 | Digit4 joins p4 first, then Digit3 joins p3: the quadrants read p1, p2, p3, p4 and the corner labels match |
| `coop.player_joined` | room8 | the "P3 joined" / "P4 joined" label appears once per join, after the player is visible |
| Overlay does not break joining | room8: P (pause), P again, then G | p3 still joins (the backlog overlay hazard) |
| Removed field hint | scratch copy of `local_coop_demo` with `join_prefab_keys` on room8 | `validate` prints the hint |

## Tasks

- [x] Frank's answers: Decisions 1-4 (2026-12-17: 1 = B, 2-4 recommended); round-1 refinements 1 (A3, `JoinPlayerBySeat`) and 6 (C2, no `starts_empty`) accepted 2026-12-17; Decisions 2, 5 and the event spelling follow the reviewers' agreed findings
- [x] `/plan-review` round 1 (architect and UX, cross-read done; revision 2 written)
- [ ] Confirmation review of revision 2, then Ready
- [ ] Backlog: mark S1b-1c Active; branch `feature/player_seat_s1b1c` from `integration`
- [ ] Schema (`seats:`, `open_seats()`, `JoinPlayerBySeat`), `OpenSeats`, join arms, drain event and viewport re-rank, runtime consumers
- [ ] CLI: helper, `open_seat_*` checks, hint, fixtures
- [ ] Migrate room8, rewrite fixtures and tests, mutation checks (open-seat order, broken entry dropped once, event after spawn, overlay does not change the open list, viewport order, `lobby_full` after `player_joined`)
- [ ] Docs, step-4 reviews with cross-read, step 6, WASM dev build, playtest, `/ship-feature` step 10
- [ ] Backlog items for the scoped-out work (viewport for empty seats, one placed plus open seats, seat-entry `id:` template, declarative join key on the seat entry, `{seat}` token, `lobby_open`)

## Open questions

None. Decisions 1-6 answered by Frank on 2026-12-17. Not verified by the explorer: the event list in `query.rs` and scene hot-reload (no join-specific code found); `JoinPlayerBySeat("p3")` round-tripping in all 5 file kinds (the implementer's first test).

## Acceptance criteria

- No `join_prefab_keys` remains in code, assets, fixtures or docs (except the removed-field row and hint); `grep -rn join_prefab_keys crates assets docs/*.md` shows only those.
- Every project under `assets/projects/` validates; `local_coop_demo` room8 joins p3 and p4 as before, with the events firing and the viewports in seat order.
- The full core test loop, the CLI tests and `cargo check -p ironhold_cli` pass; the sim digest golden is unchanged.
- After 1c: no `player_index`, `owner_player`, `join_prefab_keys` or prefab `inputs` field remains anywhere.
