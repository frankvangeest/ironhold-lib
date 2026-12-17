---
name: open-seats-s1b1c-facts
description: S1b-1c plan-review facts (2026-12-17, acfefdf) - drain_spawn_queue_system params/schedule, deferred-insert staleness for OpenSeats at scene load, viewport order vs per-seat join, JoinPlayer match sites, ron struct-variant spelling
metadata:
  type: project
---

Verified at `acfefdf` (2026-12-17) reviewing `planning/features/player_seat_s1b1c.md`:

- `drain_spawn_queue_system` (`entity_spawner.rs:356`) has 12 params and no `GameEvent` writer; it is chained after the executor in
  `GameplaySet::Execute` (schedule.rs:103) and is in the always-run row. Adding `MessageWriter<GameEvent>` is room-safe (13 params).
  A hot-join `QueuedSpawn` already carries `player_config.slot`, so the drain needs no new seat field to emit `coop.player_joined:{n}`.
- A resource inserted with `commands.insert_resource` inside `spawn_scene_v2` is NOT visible to readers later in the same run: scene-load
  warnings (`action_bar_seat_warnings`, label-depth union) must use a local value, not `Res<OpenSeats>` (they would read the previous scene's).
- Joiner camera slot = contiguous count (`ActiveSplitSlotCount`), not the seat. With a per-seat `JoinPlayer(seat:)`, joining p4 before p3
  gives viewport order p1,p2,p4,p3, violating S1b-1 Decision 5 ("viewports follow seat order") in the normal case, not only with gaps.
- `Action::JoinPlayer` match sites: executor :1597, action_substitution.rs :155/:297/:438 (test), actions.rs :519/:603, query.rs :733,
  validate.rs :1834 (`join_triggers`). The SeatRef payload needs no `{self}`/`{target}` handling.
- ron 0.11 struct variant: needs parens; all-default form is `JoinPlayer()`; bare `JoinPlayer` fails with a generic "expected (" error,
  not `NoSuchStructField`, so `SEAT_HINTS` cannot hint it.
- `SEAT_HINTS` uniqueness test (load_failure.rs:831) now only protects (found, outer) pairs and split/party `found`; a `GameSceneV2` row is allowed.
- `join_triggers` only sees `ui.button_pressed:` bindings in the state machine; a JoinPlayer in dialogues/items/behaviors/EmitEvent chains is
  invisible to it, so a "no JoinPlayer reachable" check must use the project-wide `actions` list.

Related: [[seat-inputs-s1b1b-facts]], [[player-index-identity-facts]], [[scene-load-resource-threading]], [[camera-architecture]]
