---
name: loadscene-clear-timing
description: Fixed-tick 4c made scene.ready-LoadScene leak the redirected scene's entry_actions Spawn/EmitEventAfterDelay; 2026-12-01 decision review recommended clear-at-teardown (option 3)
metadata:
  type: project
---

2026-12-01 decision review (worktree ironhold-lib-fixed_tick_4bc): since 4c, scene.ready rules are front-inserted, so a
`scene.ready:<s>` rule with `LoadScene` executes BEFORE that scene's behaviour `entry_actions`; LoadScene clears delayed
events + queued spawns at the action, so entry_actions' timers/spawns leak into the next scene. Pre-4c they ran first and
were cleared.

- No shipped project has scene.ready -> LoadScene (grep 2026-12-01); every shipped LoadScene list has it last or alone.
- Same bug class likely PRE-EXISTS for rules on `scene.requested`/`scene.unloading` (read the step after the clear) and
  for `SpawnEffect` in the same list as LoadScene (docs/30 ~469 warns). Unverified in code.
- Doc claims made false: docs/20 ~4049 "cleared on LoadScene so delayed events do not leak"; docs/20 "Survives LoadScene?"
  table ~5146 is the natural home for a full "dies with the scene" list.
- My recommendation: option 3 TEARDOWN variant (clear scene-bound queues when the old scene is replaced, keep the
  request-time clear too); option 1 (truncate queue) rejected: drops transition exit/entry_actions on the same event.
  Safe pattern under every option: timed splash via EmitEventAfterDelay -> LoadScene; resets in the NEW scene's scene.ready.

**How to apply:** on later reviews of LoadScene/scene lifecycle, check which option shipped and whether docs/20 ~4049 and
the survives table were reworded. Related: [[same-frame-event-order]], [[fixed-tick-pipeline-review]].
