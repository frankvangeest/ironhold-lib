---
name: open-seats-s1b1c-pattern
description: S1b-1c open seats review (2026-12-17) - seats:/OpenSeats/JoinPlayerBySeat/coop.player_joined wiring, the Spawn-into-open-seat camera trap, unaddressable joiner id
metadata:
  type: project
---

S1b-1c replaced `join_prefab_keys` with scene `seats: [(seat, prefab, spawn_point?)]` (`SceneSeatDef`, scene_v2.rs), `OpenSeats` resource (open_seats.rs, built as a LOCAL value in spawn_scene_v2's Replace branch then inserted), `Action::JoinPlayerBySeat(SeatRef)`, and `coop.player_joined` + `coop.player_joined:p3` written by `drain_spawn_queue_system` (not the executor). Viewport order = seat rank via `split_viewport_seat_order_system` after the drain.

**Traps found (open at review):**
- `Spawn(seat:)` into an open seat (Decision 4, docs/20 "fills the seat like a join") goes through `spawn_player_entity` = full-window Orbit camera in a Grid scene; no split camera, ActiveSplitSlotCount not bumped, re-rank ignores it. Test only checks slots/events.
- Joiner spawn id is `{prefab_key}_{counter}`; docs claim a `coop.player_joined` rule "can address the new player" - only seat-keyed actions can; per-player stat keys (`<id>.hp`) unreachable. `id:` on seat entry was logged as backlog.
- `coop.lobby_full` re-eval emits on any `can_join` false incl. NotGrid -> contradicts docs/30 "never fires if nobody can join from load".
- No vocabulary check for `coop.player_joined:<seat>` names (typo `:P3`/`:3` silent).
- Pad recipe texts claim writing `gamepad: 1/2` frees pads; it equals the default and only silences strict `join_scene_seat_seeds_pad`.

**How to apply:** S1b-1d/S2 rejoin: any new fill path must pick the camera path by "is this an open seat in a Grid scene", not by `is_hot_join`; see [[seat-inputs-s1b1b-pattern]], [[hot-join-pattern]].
