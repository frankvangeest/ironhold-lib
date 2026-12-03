---
name: executed-action-log
description: D5 opt-in ExecutedActionLog resource in action_executor_system — absent in game = one Option branch per action; don't re-flag
metadata:
  type: project
---

D5 (two-App determinism smoke, reviewed 2026-12-03) added `ExecutedActionLog(Vec<Action>)` (runtime/actions.rs) as
`Option<ResMut<..>>` in `SceneStateParams`; executor pushes `action.clone()` per popped action only when present.

**Why it's fine:** absent in shipped game -> one predictable branch per executed action (actions are event-driven, not
per-frame). Only `action_executor_system` touches it in the engine, so no new ambiguity/ordering edges; WASM is
single-threaded anyway. `Action` already derives Clone (used elsewhere) -> ~0 binary size. The real per-action cost
in the executor is the pre-existing `debug.last_action = format!("{:?}", action)` (String alloc per action, release too).

**How to apply:** don't re-flag the log; if executor perf ever matters, target the `last_action` format! instead.
Engine never clears the log — only safe because the test harness `take()`s it every FixedLast.
