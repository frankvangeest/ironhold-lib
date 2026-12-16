# Feature: Player seat redesign, S1b-1c (open seats: scene `seats:`, `coop.player_joined`)

_Status: Draft revision 1 (2026-12-17); Frank answered Decisions 1-4 (1 = B, 2-4 = recommended); next: `/plan-review`_
_Planned at: `f564d7c` (2026-12-17)_

Parent: `planning/features/player_seat_s1b1.md` (Decisions 1-9, the 1c outline). Master plan: `planning/features/player_seat_redesign_s1.md` (Decisions 10, 12, 14, 21, 22 apply). S1b-1a (seat identity) and S1b-1b (input config, `seat_player`, `SeatFill::Join`) are shipped. Fact sheet: explorer at `f564d7c` (every claim read from the code; unverified items listed at the end).

## What

A scene declares the seats that start empty and fill by hot join, instead of a positional list of prefab names:

```ron
// room8.scene.ron (was: join_prefab_keys: [None, None, "player_p3_grid", "player_p4_grid"])
seats: [
    (seat: "p3", starts_empty: true, prefab: "player_p3_grid"),
    (seat: "p4", starts_empty: true, prefab: "player_p4_grid", spawn_point: "bonus_start"),
],
```

`join_prefab_keys` is removed. `JoinPlayer` fills the lowest free open seat of the current scene, or the named one: `JoinPlayer()` or `JoinPlayer(seat: "p3")` (Decision 1 B). Filling an open seat emits `coop.player_joined` and `coop.player_joined:3` (3 is the seat number). The keys of the joined player still come from the project's `seat_inputs:` entry, and a joiner still binds only the pad that pressed join (1b, `SeatFill::Join`).

## Why

`join_prefab_keys: [None, None, "x", "y"]` ties a prefab to a list position that means "seat number minus one", and `validate` has 16 read sites for it. S1b-1a gave seats a name; the scene should use it. The outline's checks (`starts_empty_*`) can only exist once the open seats are data with a `seat:`.

## Decisions (Frank; Draft, recommendations marked)

1. **How a join is triggered. ANSWERED 2026-12-17: B** (`JoinPlayer(seat: ..)` optional payload now). Today it is pure RON: a key in `scene_key_bindings` or a pad button in `scene_unclaimed_gamepad_bindings` emits `ui.button_pressed:join`, a state-machine rule runs the unit action `JoinPlayer`. `seats:` replaces only the per-seat prefab lookup.
   - **A (recommended):** keep the unit `JoinPlayer` = "fill the lowest free open seat". Pros: no `Action` change (it is embedded in 5 file kinds), the existing bindings and rule keep working, 1c stays small. Cons: no way to bind "this key joins p3". Impact: designers change nothing but the scene field; `validate` keeps `join_triggers`.
   - **B:** `JoinPlayer(seat: "p3")` optional payload now. Pros: one button per seat, helps rejoin (S2) and character select. Cons: an `Action` change at 4 rewrite sites plus `query.rs` and the CLI `join_triggers` scan; scope grows. Impact: moderate.
   - **C:** a join key on the seat entry (`join_key:`). Pros: fully declarative. Cons: a second input mechanism next to `scene_key_bindings` and the unclaimed-pad capture; largest change.
   - Recommendation was A (payload as a later follow-up); Frank chose B: the `Action` change is accepted now (0.x: the better long-term handle over a smaller step).
2. **When and how `coop.player_joined` is emitted. ANSWERED 2026-12-17: A (recommended).** The executor arm only queues the spawn; the player exists 0-1 ticks later (`SPAWNS_PER_TICK = 2`), and a Replace load can clear the queue.
   - **A (recommended):** emit when the spawn drains (the player exists), carrying the seat in `QueuedSpawn`, and emit both `coop.player_joined` (any seat) and `coop.player_joined:{n}` (that seat), like `target.changed` / `target.changed:{id}`. Pros: a rule reacting with `SetEntityVisible` or `ActionBar` for the new player finds it; never announces a player who is dropped. Cons: the drain system needs a `GameEvent` writer (unverified, see below). Impact: small.
   - **B:** emit in the executor arm, as `coop.lobby_full` does. Pros: trivial. Cons: the event fires before the entity exists and can announce a player who never spawns.
   - Recommendation: A.
3. **Where the open seats are read from. ANSWERED 2026-12-17: A (recommended).** Today the executor, the ActionBar warning, the label-depth radius union and `validate` read `join_prefab_keys` from the current `SceneHandleV2`; an overlay (pause menu) overwrites that handle and is never restored (backlog), and a broken entry is re-checked on every press.
   - **A (recommended):** an `OpenSeats` resource filled once at Replace load from `seats:` (prefab, spawn point resolved and checked then, one warning per broken entry), read by the executor and every runtime consumer; one helper for the CLI (`scene.open_seats()`). Pros: fixes the overlay hazard for joins, warns once instead of per press, one list instead of 16 read sites, S2 rejoin and persisting seats can reuse it. Cons: a new resource (inserted in the loader, cleared at Replace teardown). Impact: small to moderate; no digest change (no sim state, the set of slots is already hashed).
   - **B:** read `seats:` from the scene handle at press time, as today. Pros: smallest change. Cons: keeps the overlay bug and the per-press warnings.
   - Recommendation: A.
4. **`Spawn(.., seat: "p3")` into a seat the scene declares `starts_empty`. ANSWERED 2026-12-17: A (recommended).**
   - **A (recommended):** allowed; it fills the seat like a join (a character-select flow), after which the seat is no longer open (Decision 14 still refuses a fill of an occupied seat). Pros: one rule ("a seat is open until something fills it"). Cons: `unknown_seat_ref` and `seat_gap` must treat an open seat as fillable (they do for join entries today). Impact: small.
   - **B:** refuse with a `validate` error. Pros: stricter. Cons: no good reason to forbid it, and S2 will want it.
   - Recommendation: A.

Settled without a question (master Decisions 10, 12, 22, parent Decision 9): `seats:` lists open seats only and every entry has `starts_empty: true` and an explicit `seat:`; the gap check runs over entity `seat:` values plus the `seats:` entries; a `starts_empty` seat binds only the pad that pressed join; keyboard join binds no pad.

Scoped out and logged (design priorities: ship the smaller step, log the redesign): reserve or draw a viewport for an empty seat, and allow one placed player plus open seats (a single camera growing into a Grid); both need a new camera path. The Grid limit stays (at least 2 placed players).

## Current state (explorer fact sheet, verified by reading; line numbers approximate)

- `join_prefab_keys: Vec<Option<String>>` only on `GameSceneV2` (`schema/scene_v2.rs` ~l.139-144, `deny_unknown_fields`). Read by the `JoinPlayer` arm (`action_executor.rs` ~l.1597-1753; prefab at ~l.1639), `scene_loader.rs` (`action_bar_seat_warnings` ~l.1471-1495, label-depth radius union ~l.1629), `validate.rs` (34 hits), `local_coop_tests.rs` (16), `validate_cross_file.rs` (19), 16 CLI fixture directories, docs (`20`: 16, `15`: 5, `30`: 2, `dev/player-spawn-sites.md`: 2) and three CLAUDE.md files. Not read by `runtime/input.rs` or `query.rs`. Only `local_coop_demo` room8 uses it (the outline said "about 11 fixtures"; it is 16).
- Join flow: the trigger is RON; `JoinPlayer` is a unit action; the executor takes the lowest free slot that has an entry, derives `player_{n}_start` (fallback: the primary player's position plus an X offset, no warning), calls `seat_player(.., SeatFill::Join, ..)`, then takes `PendingJoinGamepad`. The slot is reserved only after the prefab checks pass, so a broken entry is retried on every press. Only `coop.lobby_full` exists today (events are exact-match strings; no wildcard).
- `validate`: `scene_seat_uses` marks a join entry `JoinOnly` when no placed player holds its slot, feeding `seat_unconfigured`, `seats_share_key`, `join_scene_seat_seeds_pad`, `gamepad_on_join_only_seat`, `unused_seat_inputs`, `join_key_collides_with_seat`; `duplicate_gamepad` excludes `JoinOnly`; `seat_gap` and `missing_seat` ignore join entries; `filled_seats` (for `unknown_seat_ref`) counts them. Join-specific checks: `unreachable_join_slot`, `missing_reference` (prefab, and a missing `player_{n}_start`), `unsupported_join_prefab`, `join_prefab_keys_without_grid`, `join_prefab_keys_not_joinable`.
- Viewports exist only for placed players; a Grid needs at least 2 placed players or `ActiveSplitSlotCount` is None and every join is refused; a joiner's camera slot is the contiguous count, not its seat. Players do not persist across scenes.

## Design

1. **Schema.** `GameSceneV2.seats: Vec<SceneSeatDef>` (`#[serde(default)]`), `SceneSeatDef { seat: SeatRef, starts_empty: bool, prefab: String, spawn_point: Option<String> }`, `deny_unknown_fields`. `starts_empty`, `seat` and `prefab` are required (a missing one is a parse error naming the field), so the outline's `starts_empty_seat_without_prefab` check is a parse error, not a `validate` code. `spawn_point` defaults to `player_{n}_start`. `join_prefab_keys` is removed (hint, below). Two `seats:` entries with the same `seat:` are a `validate` error (`duplicate_seat`).
2. **`OpenSeats` resource (Decision 3 A).** Built at Replace load (both loader paths for scenes), ordered by seat; each entry resolved once: prefab exists, is a player, is not Primitive-shaped, model key present, spawn point named or defaulted (a missing spawn point keeps today's fallback at runtime, with one load-time warning, because `validate` makes it an error). A broken entry is dropped from the open list with one warning, so it no longer hides the valid ones behind it. Cleared at Replace teardown, untouched by overlays. `PlayerSlots` stays the owner of "taken".
3. **`JoinPlayer` arm and payload (Decision 1 B).** `Action::JoinPlayer` becomes `JoinPlayer(seat: Option<SeatRef>)` with `#[serde(default)]`: `JoinPlayer()` fills the lowest free open seat, `JoinPlayer(seat: "p3")` fills that seat. The unit form `JoinPlayer` no longer parses; every site is migrated (local_coop_demo `logic/state_machine.ron` ~l.70 and the 4 CLI fixtures with a `JoinPlayer` rule), the parse error is loud (`deny_unknown_fields`), and the plan-review confirms the exact RON spelling of an all-default struct variant (the implementer checks `JoinPlayer()` round-trips in the 5 file kinds that embed `Action`: state machine, behaviors, dialogues, items, project `entry_actions`/`do_actions`). The arm reads `OpenSeats`: with a payload it targets that seat and refuses (one `warn!`, no event) when the seat is not open in this scene or is already taken; without one it takes the lowest free open seat via `PlayerSlots::lowest_free_where` over the open list. Then the existing `join_check` (Grid and viewport cap) and `seat_player(.., SeatFill::Join, ..)` as today. `coop.lobby_full` fires when no open seat remains free. `QueuedSpawn` carries the seat; `drain_spawn_queue_system` writes `GameEvent::Trigger("coop.player_joined")` and `("coop.player_joined:{n}")` after the player exists (Decision 2 A). A designer can now bind one key or button per seat (`KeyG` -> `join_p3`, `KeyH` -> `join_p4`), and a pad press binds that pad to the named seat.
4. **`Action::Spawn` into an open seat (Decision 4 A).** `seat_player(.., SeatFill::Placed, ..)` as today; the seat leaves the open list because `PlayerSlots` marks it taken. Note `SeatFill::Placed` seeds the pad by seat number (1b); the docs say a character-select `Spawn` into an open seat is a placed fill, not a join.
5. **Other runtime readers move to `OpenSeats`:** `action_bar_seat_warnings` (a seat is joinable when it is open), the label-depth radius union (`warn_label_depth_scale_reference_distance`).
6. **CLI `validate`.** One helper `scene.open_seats()` replaces the 16 read sites. Re-pointed: `JoinOnly` means "a `seats:` entry whose seat no `entities:` player holds" (same classification, new source). Renamed (docs/15 rename rows): `unsupported_join_prefab` to `seat_prefab_not_player`; `unreachable_join_slot` and `join_prefab_keys_not_joinable` to `starts_empty_unjoinable` (fewer than 2 placed players, a flycam, no `JoinPlayer` rule reachable from any binding (warning), a spawn bind for no seat); `join_prefab_keys_without_grid` to `starts_empty_needs_grid`. New: `seat_spawn_point_missing` (the named or defaulted spawn point is not in the scene's `spawn_points`; replaces the `missing_reference` case); `duplicate_seat` also between an `entities:` seat and a `seats:` entry (message example in the master plan: "entity player_02, starts-empty entry"). `seat_gap` counts `seats:` entries as filled (master Decision 12). `unknown_seat_ref` and `filled_seats` read the same list. Payload-aware (Decision 1 B): `join_triggers` returns `(trigger, Option<seat>)`; new `join_seat_not_open` (a `JoinPlayer(seat: ..)` names a seat no scene declares in `seats:` anywhere in the project: error; per scene it is a strict warning, because the same rule may run in several scenes); `join_key_collides_with_seat` becomes exact (the key of a `JoinPlayer(seat: "p3")` trigger collides with the keys of the seat that will be playing, and a payload-free trigger keeps the lowest-open-seat heuristic); `starts_empty_unjoinable` also fires when an open seat has no `JoinPlayer` rule that can reach it (an unnamed rule reaches the lowest free open seat only). A `gamepad:` written in a project `seat_inputs:` entry for a seat that a scene declares `starts_empty` keeps the strict `gamepad_on_join_only_seat` warning (the outline's "gamepad on a `starts_empty` entry" meant this entry; `seats:` itself has no `gamepad:` field). Strict `unused_seat_inputs` counts open seats as used.
7. **Hint.** `SEAT_HINTS` row `("join_prefab_keys", "GameSceneV2")`: "`join_prefab_keys` moved to `seats:` with a seat name per entry: `seats: [(seat: "p3", starts_empty: true, prefab: "...")]`" (the CLI always shows removed-field hints; the error screen does not load scenes).
8. **Events and docs.** `coop.player_joined` and `coop.player_joined:{n}` in `docs/30` (next to `coop.lobby_full`) and the hot-join section of `docs/20`; no `validate` vocabulary (only `lobby.*` has one); the action table in `docs/20`, the `query actions` output and `docs/15` get the `JoinPlayer(seat: ..)` form. Docs: scene field table, hot-join section, action table, `docs/15` rows and rename rows, three CLAUDE.md files, `docs/dev/player-spawn-sites.md`.
9. **Determinism and WASM.** No new sim state: the digest hashes the set of slots; `OpenSeats` is config; `lowest_free_where` iterates an ordered map; no `HashMap`/`HashSet` in core. All work at load or per join. No digest or replay change.

## Migration

- `local_coop_demo` room8: `seats:` with p3 and p4 (prefabs `player_p3_grid`, `player_p4_grid`, spawn points default). The join rule becomes `JoinPlayer()` (one key and rule for "next free seat"; the `KeyG` and `South` bindings stay). An added per-seat demo: `KeyH` joins p4 only, via a second rule `JoinPlayer(seat: "p4")` (small, so the payload has a project that exercises it). Prefab names stay (collapse is S1b-1d).
- 16 CLI fixture directories rewritten (`join_prefab_keys` to `seats:`); the 11 CLI tests, `local_coop_tests.rs` (16 sites) and the scene_loader unit test follow; new fixtures per check (one failing and one passing each).
- No other project uses join slots. `tools/bin/ironhold.exe` rebuilt at step 6.

## Playtest (mapped to real content; to be grepped again before the checklist)

| Path | Project and room | Check |
|---|---|---|
| Per-seat join | `local_coop_demo` room8 | H joins p4 directly (before p3); G then joins p3 |
| Open seats | `local_coop_demo` room8 | G joins p3 then p4 (IJKL, numpad); a free pad joins and binds that pad; the grid reflows; the "join" label hides when full (`coop.lobby_full`) |
| `coop.player_joined` | `local_coop_demo` room8 (a small addition: a label or log that shows "P3 joined" via a state-machine rule, so a designer can follow the event) | the rule fires once per join, after the player is visible |
| Overlay does not break joining | room8, open the pause overlay, close it, then press G | p3 still joins (the backlog overlay hazard) |
| Removed field hint | scratch copy of `local_coop_demo` with `join_prefab_keys` on room8 | `validate` prints the hint |

## Tasks

- [x] Frank's answers to Decisions 1-4 (2026-12-17: 1 = B, 2-4 recommended)
- [ ] `/plan-review` (architect, UX; cross-read), revision, Ready
- [ ] Backlog: mark S1b-1c Active; branch `feature/player_seat_s1b1c` from `integration`
- [ ] Schema, `OpenSeats`, `JoinPlayer` arm, drain event, runtime consumers
- [ ] CLI: helper, renamed and new checks, hint, fixtures
- [ ] Migrate room8, rewrite fixtures and tests, mutation checks (open-seat order, broken entry dropped once, event after spawn, overlay does not change the open list)
- [ ] Docs, step-4 reviews with cross-read, step 6, WASM dev build, playtest, `/ship-feature` step 10
- [ ] Backlog items for the scoped-out work (viewport for empty seats, one placed plus open seats, seat-entry `id:` template, declarative join key on the seat entry)

## Open questions

Decisions 1-4 answered (above). Not verified by the explorer: whether `drain_spawn_queue_system` can write `GameEvent` (decides the Decision 2 plumbing), the event list in `query.rs`, and scene hot-reload (no join-specific code found).

## Acceptance criteria

- No `join_prefab_keys` remains in code, assets, fixtures or docs (except the removed-field row and hint); `grep -rn join_prefab_keys crates assets docs/*.md` shows only those.
- Every project under `assets/projects/` validates; `local_coop_demo` room8 joins p3 and p4 as before, with the events firing.
- The full core test loop, the CLI tests and `cargo check -p ironhold_cli` pass; the sim digest golden is unchanged.
- After 1c: no `player_index`, `owner_player`, `join_prefab_keys` or prefab `inputs` field remains anywhere.
