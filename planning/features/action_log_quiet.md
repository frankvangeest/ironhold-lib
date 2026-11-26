# Feature: Quiet the per-action logs, with a web log switch

_Status: Ready (small, S; design decided with Frank 2026-11-26)_
_Planned at: `af62113` (2026-11-26)_

Backlog item: Queued > Engine / Runtime > **"Quiet the per-action `info!` logs"**.

## Problem
`runtime/scene_manager/action_executor.rs` logs about 40 actions at `info!` as they run. A self-requeueing behaviour (the campfire's `SpawnEffect`,
`primitive_world`) writes a line every few hundred ms, which buries real warnings in the browser console.

## Approach
1. **Demote the frequent per-action logs to `debug!`**: `SpawnEffect`, `EmitEvent`, `EmitEventAfterDelay`, `SetVariable`, `IncrementVariable`, `ModifyStat`,
   `SetStat`, `ApplyModifier`, `RemoveModifier`, `PlaySound`, `PlayAnimation`, `ShowFloatingText`, `SetEntityVisible`, `Despawn`. Lifecycle and designer-written lines stay
   at `info!`: `LoadScene*`, `UnloadOverlay`, `ToggleOverlay`, `Quit`, `Log`, `PlayMusicLoop`, `StopMusic`, `SetVolume`, `ToggleMute`, `SyncAudioState`, the `Preload*` actions.
   Warnings are untouched.
2. **A switch to turn the trace back on without a rebuild.** `AppOptions` gains `log_debug: bool` (default `false`; core stays platform-agnostic). `start_app_with` sets
   `LogPlugin { filter: "wgpu=error,naga=warn,ironhold_core=debug", level: INFO }` when it is set, and Bevy's default otherwise. The web runner reads `?log=debug` into it.
   Native needs no new flag: Bevy's `LogPlugin` already honours `RUST_LOG` (for example `RUST_LOG=ironhold_core=debug`).
3. **Docs**: one short section in `docs/dev/browser_tests.md` ("Seeing the action trace") and a line in `docs/dev/70_profiling.md`'s logging notes if it has one.

## Not in scope
Per-action filtering (a designer choosing which actions log). If wanted later it is a backlog item (target per action kind).

## Tests
- A pure unit test that the filter string is chosen from `log_debug` (a small `fn log_filter(debug: bool) -> &'static str`, no Bevy app).
- `ironhold_web` reads the param; covered by `cargo check -p ironhold_web --target wasm32-unknown-unknown` (it is a wasm-only crate) and the dev build.
- Check no test, `test_web.py` step or tool matches on one of the demoted lines (grep for `Executing Action` and `Action::` in `test_web.py`, `tools/`, `tests/`).

## Playtest
`primitive_world` (campfire at the start): the console stays quiet by default; reload with `?log=debug` and the `Action::SpawnEffect` lines return.
