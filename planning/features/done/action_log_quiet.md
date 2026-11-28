# Feature: Quiet the per-action logs, with a web log switch

_Status: Done 2026-11-28 (`e8687cb`, `3a5ea7a`; dev playtest passed)_
_Planned at: `af62113` (2026-11-26)_

Backlog item: Queued > Engine / Runtime > **"Quiet the per-action `info!` logs"**.

## Problem
`runtime/scene_manager/action_executor.rs` logs about 40 actions at `info!` as they run. A self-requeueing behaviour (the campfire's `SpawnEffect`,
`primitive_world`) writes a line every few hundred ms, which buries real warnings in the browser console.

## Approach
1. **Demote the frequent per-action logs to `debug!`**: `SpawnEffect`, `EmitEvent`, `EmitEventAfterDelay`, `SetVariable`, `IncrementVariable`, `ModifyStat`,
   `SetStat`, `ApplyModifier`, `RemoveModifier`, `PlaySound`, `PlayAnimation`, `PlayAnimationOn`, `ShowFloatingText`, `ShowDamagePopup`, `SetEntityVisible`, `Despawn`,
   `SetDespawnTimer` (20 call sites; `Spawn` stays at `info!`, a wave spawn is worth seeing). Lifecycle and designer-written lines stay
   at `info!`: `LoadScene*`, `UnloadOverlay`, `ToggleOverlay`, `Quit`, `Log`, `PlayMusicLoop`, `StopMusic`, `SetVolume`, `ToggleMute`, `SyncAudioState`, the `Preload*` actions.
   Warnings are untouched.
2. **A dedicated target and a switch to turn the trace back on without a rebuild** (architect review, round 1: a bool plus `ironhold_core=debug` would also turn on every per-frame
   `debug!` such as the animation retry line, and a hand-written filter dropped Bevy's `DEFAULT_FILTER` entries). Every trace line goes through `action_trace!` (`debug!` on
   target `ironhold::action`), in the executor **and in both FSM interpreters** (the interpreters logged every bound action at `info!`, about 12 lines/s for the campfire;
   transition lines stay `info!`). `AppOptions.log_filter: Option<String>` is appended to `bevy::log::DEFAULT_FILTER`; `debug` is shorthand for `ironhold::action=debug`, any other
   value is passed through as `EnvFilter` directives. `ProjectDecal`, `SetTarget` and `ClearTarget` join the demoted actions.
   Native gets `--log <debug|directives>` (same field), so both runners go through `resolve_log_filter`. Bevy's `LogPlugin` reads `RUST_LOG` first and **replaces** its filter with it, so a
   `RUST_LOG` recipe has to be `info,wgpu=error,naga=warn,ironhold_core=debug` (alignment review, verified in `bevy_log` 0.18).
3. **Docs**: a line for designers in `docs/15_authoring_tools.md` ("open the browser console first") and `docs/30_runtime_events_and_logic.md` (`Log(msg)`), and one short section in `docs/dev/browser_tests.md` ("Seeing the action trace") and a line in `docs/dev/70_profiling.md`'s logging notes if it has one.

## Not in scope
Per-action filtering (a designer choosing which actions log). If wanted later it is a backlog item (target per action kind).

## Tests
- A pure unit test for `resolve_log_filter` (default untouched, `debug` adds only the action target, directives pass through).
- `ironhold_web` reads the param; covered by `cargo check -p ironhold_web --target wasm32-unknown-unknown` (it is a wasm-only crate) and the dev build.
- Check no test, `test_web.py` step or tool matches on one of the demoted lines (grep for `Executing Action` and `Action::` in `test_web.py`, `tools/`, `tests/`).

## Playtest
`primitive_world` (campfire at the start): the console stays quiet by default; reload with `?log=debug` and the `Action::SpawnEffect` lines return.
