---
name: validate-seat-checks-project-wide-spawns
description: S1b-1a validate seat checks (missing_seat, seat_gap, unknown_seat_ref) treat every Action::Spawn as reaching every scene; respawn pattern false-positives
metadata:
  type: project
---

S1b-1a (`feature/player_seat_s1b1a`, reviewed 2026-12-12): `seat_errors`/`seat_warnings` in `crates/ironhold_cli/src/commands/validate.rs` take `player_spawns()` project-wide (no LoadScene reachability), so:
- `missing_seat` (hard error) fires on the Despawn-then-seatless-Spawn respawn pattern in any project whose scene places a player, though the runtime gives that Spawn p1 cleanly; the Spawn error repeats once per player-placing scene and "has N players" counts every seatless Spawn line.
- Zero placed players + two seatless player Spawns (co-op via Spawn) passes validate; runtime refuses the second (p1 taken).
- `seat_gap` (--strict): `players.iter().all(..)` is vacuously true on a playerless scene, so every menu scene warns when the project Spawns p2+ but never Spawns p1.
- Runtime logs print `Option<SeatRef>` with `{:?}` -> `Some(SeatRef(1))` for p2 (0-based leak).

**Why:** seat checks were written as per-scene but fed project-wide Spawn data.
**How to apply:** when reviewing later seat phases (S1b-1b/1c, per-scene reachability), re-check these; see [[project-hot-join-seat-vs-camera-slot]] and [[project-reverse-reachability-false-positive-asymmetry]].
