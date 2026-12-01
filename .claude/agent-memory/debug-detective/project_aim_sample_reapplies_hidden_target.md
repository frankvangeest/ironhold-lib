---
name: aim-sample-reapplies-hidden-target
description: Fixed-tick 4b AimSample is a per-frame level applied every tick after target_auto_clear; the applier checks the registry but not Visibility, so a target hidden mid-frame is re-selected in later ticks of a multi-tick frame
metadata:
  type: project
---

`aim_target_capture_system` (capture layer) filters `Visibility::Hidden` when it samples; `aim_target_apply_system` (every tick, after
`target_auto_clear_system`) only checks `SpawnRegistry`. `target_auto_clear_system` clears on Hidden OR missing. In a frame with 2+ ticks
(30 fps, catch-up burst) a target hidden in tick k (e.g. first_person_starter's training_dummy "down" state: `SetEntityVisible(false)`)
is cleared then re-selected in tick k+1 (target.cleared + target.changed, `target_*` vars and `{target}` point at a hidden entity) until
the next frame's capture. Pre-4b the crosshair was recomputed live after the auto-clear, so this could not happen.

**Why:** the capture-time decision was split from the tick-time apply, but only the despawn half of the auto-clear rule was copied.
**How to apply:** any capture->apply split of a selection must re-check every condition the tick-time clearer uses (registry AND visibility).
Related: [[executor-in-tick-scene-event-split]], [[siminput-latch-outlives-update-consumer]].
