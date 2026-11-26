---
name: action-trace-log-level
description: Per-action executor logs are debug! behind ?log=debug / RUST_LOG (feature/action_log_quiet, 2026-11-26); what does and does not depend on log lines; designer-doc discoverability gap
metadata:
  type: project
---

Per-action trace in `action_executor.rs` (SetVariable, EmitEvent, SpawnEffect, ModifyStat, PlaySound, ...) is `debug!` since
feature/action_log_quiet (2026-11-26). Switch: `AppOptions.log_debug` <- web `?log=debug`; native relies on `RUST_LOG`.
`Action::Log`, lifecycle (LoadScene*, Quit), music/volume, Spawn, SetTarget, dialogue stay `info!`.

**Why it was safe:** nothing automated reads log text. `test_web.py` `on_console` only matches console errors and
"panicked at"/"VALIDATION ERROR"/"wgpu error"/"No WebGPU"; the harness reads `DebugState` (`#debug-state`, incl.
`last_action`), not log lines. No designer doc told designers to look for `Executing Action::` lines.

**How to apply:** when a review demotes/promotes log levels, re-check those two consumers. Known gap at review time: the
switch was documented only in `docs/dev/` (browser_tests.md, 70_profiling.md); designer pages (`docs/15_authoring_tools.md`
"open the browser console first", `docs/30_runtime_events_and_logic.md`) did not mention it. `SetUiVisible` "no UI node with
id" miss was already `debug!` before this change (a designer diagnostic hidden by default). Redesign candidate: a dedicated
tracing target (e.g. `ironhold::actions`) so the switch shows only the action trace, not every ironhold_core `debug!`.
