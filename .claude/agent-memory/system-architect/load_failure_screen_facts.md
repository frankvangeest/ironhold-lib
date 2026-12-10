---
name: load-failure-screen-facts
description: S1b-0 AppState::LoadFailed review facts — harness now enters LoadFailed at a varying frame, force_app_state leaks the panel, Local settle timer, footer dir bug, wasm reader error mapping
metadata:
  type: project
---

S1b-0 (`load_failure.rs`, reviewed 2026-12-10 on feature/project_load_failure_screen).

- Bevy 0.18 wasm `HttpWasmAssetReader`: 403|404 -> `AssetReaderError::NotFound`, other non-200 -> `HttpError(status)`, fetch rejection -> `Io`. Native FileAssetReader `Io` is NOT a network error, so a "Download / check your connection" hint is web-only wording.
- A failed handle stays `Failed`; `asset_server.load` of the same path returns it again. Any future Retry must `reload()` and reset the load attempt (PendingProjectLoads + the settle timer, which lives in a `Local` in `check_project_loaded` and is never reset).
- Harness (`setup_test_app`) project is unreachable, so every harness app enters LoadFailed at an async-dependent frame and spawns panel entities then. `force_app_state` inserts `State` directly: no OnExit, so the panel and `LoadFailure` leak into the forced state. A real transition (NextState) cleans up via DespawnOnExit/OnExit.
- LoadFailed is resource-equivalent to the old LoadingProject hang (same missing resources), so no every-frame system newly misbehaves; only `check_project_loaded` and `scene_loader` `can_spawn_state` gate on non-InGame states.
- Redesign candidate (logged by plan): an explicit "no project" harness mode makes the harness deterministic again. See [[d5-two-app-harness-facts]].
