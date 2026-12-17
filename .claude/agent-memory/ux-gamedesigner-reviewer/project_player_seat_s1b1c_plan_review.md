---
name: player-seat-s1b1c-plan-review
description: S1b-1c open seats plan review r1 (2026-12-17) - seats: starts_empty entries, JoinPlayer(seat:) payload, coop.player_joined; traps found (KeyH is p3 look_left, JoinPlayer() first X() in RON, :3 vs "p3")
metadata:
  type: project
---

Plan-review r1 of `planning/features/player_seat_s1b1c.md` (integration acfefdf). Frank chose Decision 1 B (`JoinPlayer(seat: Option<SeatRef>)`, unit form removed), 2-4 A. Verdict: Needs changes.

Verified facts worth keeping:
- No shipped RON uses an empty-parens `Action()` form; `JoinPlayer()` would be the first, while every other no-argument action is a bare unit (`PauseGame`, `ToggleMute`). A bare `JoinPlayer` then fails as a type mismatch (not `deny_unknown_fields`), so no removed-field hint catches it.
- local_coop seat keys taken (after 1b): WASD Z X T, arrows Enter ShiftRight M Comma Period, IJKL U O H Y Semicolon, numpad 0-5 7 8 9, globals P C, interact F, room8 join G, room3 slots G/L, room11 Digit1/2. KeyH is p3's look_left, so a "KeyH joins p4" demo key collides. Free: Digit3/Digit4, B, N, V, R (Q/E may become rotate defaults per the WoW-camera backlog item).
- Joiner viewport = contiguous count, not seat: a named join of p4 before p3 puts P4 in quadrant 3 (breaks "viewports follow seat order").
- `coop.player_joined:{n}` uses a number while every RON surface names seats "p3".

Rev 2 (ac4ec0b) Ready: unit `JoinPlayer` kept + new `JoinPlayerBySeat("p3")` (tuple, Frank's name); no `starts_empty` field (S2 adds optional `fill:`); event `coop.player_joined:p3`; viewport re-rank by seat at drain; demo keys Digit3/Digit4 (verified free); `open_seat_*` codes. Carry to impl review: message texts for the other open_seat_* / join_seat_not_open(_here) / open_seat_no_join_action codes; flycam variant of open_seat_unjoinable text; docs sentence that a Spawn into an open seat seeds the seat's own `gamepad:` (placed fill) unlike a join.

Impl review (worktree player_seat_s1b1c): docs/messages good (checklist at docs/20 seats row, flycam variant, Spawn-pad sentence all landed). Open: room8 P3/P4 labels still "1st/2nd to join" (false with Digit4); join_by_seat_hint never hides; join_msg variable may persist across scene loads; docs/20 ~3359 "join-target prefab's own inputs"; open_seat_no_join_action text omits behaviors.

**How to apply:** at the S1b-1c impl review, check the join key choice, the bare-`JoinPlayer` parse message/hint, `starts_empty: false` handling, the event suffix form, and the per-check message texts. Related: [[player-seat-redesign-s1-plan-review]], [[hot-join-input-prefab-coupling]].
