---
name: siminput-latch-outlives-update-consumer
description: SimInput (fixed-tick Phase 2) keeps an edge from a zero-tick frame alive into frame N+1's tick, after frame N's Update already acted on the same press (hot-join South = default gamepad_jump South)
metadata:
  type: project
---

`SimInput` edges latched on a frame that runs zero ticks survive until the next frame's first tick, which runs after that frame's
`Update` (interpreter/executor/`drain_spawn_queue_system`). So a press an `Update` system consumed (join trigger, UI key binding) is
replayed to the fixed-tick translator one frame later. Concrete case (review of feature/sim_input, 2026-11-19): local_coop_demo room8
binds `South` to `join`, and `default_gamepad_jump` is `South`; the hot-joined player spawns in Update N with `BoundGamepad(Some(pad))`
and jumps on its first tick. Only on >64 Hz frame rates (zero-tick frames); at 60 Hz every frame ticks before Update, clearing the latch.

**Why:** pre-SimInput the edge died in PreUpdate N+1, so Update-consumed presses never reached a later tick.
**How to apply:** when reviewing any new SimInput reader or an Update->tick migration, ask "can an Update system act on this press
in a zero-tick frame?"; the fix shape is to drop latched edges for entities spawned/bound after capture, or consume at the Update consumer.
Related: [[fixedupdate-vs-rapier-clock]], [[gamepad-join-emit-vs-capture]].
