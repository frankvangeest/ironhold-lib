---
name: logging-pipeline-facts
description: Bevy 0.18 LogPlugin/EnvFilter and tracing-wasm facts (DEFAULT_FILTER contents, RUST_LOG precedence, WASM perf marks per log line), plus where per-action info! noise lives
metadata:
  type: project
---

Verified 2026-11-26 (action_log_quiet review, bevy_log 0.18.0, tracing-wasm 0.2.1):

- `bevy::log::DEFAULT_FILTER` is NOT just `wgpu=error,naga=warn`: it also has 7 `symphonia_*::demuxer=warn` and `calloop::loop_logic=error` directives (with a trailing comma). Hand-copying a filter string silently drops them; build on `DEFAULT_FILTER` instead.
- LogPlugin build: `EnvFilter::try_from_default_env()` (RUST_LOG) wins WHOLESALE, replacing both `level` and `filter` (so RUST_LOG also drops wgpu=error). Fallback is `parse_lossy(format!("{level},{filter}"))` (invalid directives ignored, no panic). On wasm32-unknown-unknown env is absent, so the fallback always runs.
- tracing-wasm (as Bevy constructs it, `WASMLayerConfig::default()`): every level goes to `console.log` (not console.debug, so Chrome's "Verbose" hiding does not apply; warn! is not console.warn either), AND `report_logs_in_timings: true` -> each enabled event does `performance.mark` + `measure` with the formatted message, never cleared. High-frequency logging on web is a growing user-timing buffer, not just console noise. Bevy hardcodes the config; mitigation would be periodic `performance.clearMarks/clearMeasures` from the web runner.
- Per-action noise has TWO sources: action_executor.rs AND the interpreters (`fsm_interpreter.rs`, `entity_fsm_interpreter.rs` log every bound action at info! as "FSM ... -> {action:?}"). A self-requeueing entity behaviour (campfire) floods through the entity interpreter even after the executor lines are demoted.
- Other info! candidates: `capabilities/animation.rs` `[DIAG]` lines (per clip change), `Action::ProjectDecal`, `SetTarget`/`ClearTarget`, item_actions no-op reasons. `animation.rs` "Waiting for AnimationTransitions (retrying next frame)" is a per-frame debug! that any `ironhold_core=debug` switch turns on.

**How to apply:** for any log-level/filter work, prefer a dedicated tracing target (e.g. `ironhold::action`) over crate-wide `ironhold_core=debug`, and compose with DEFAULT_FILTER. See [[wasm-pitfalls]].
