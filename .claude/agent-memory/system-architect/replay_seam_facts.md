---
name: replay-seam-facts
description: Beta 0.5 replay plan-review (2026-12-06) - verified sim inputs outside SimInput, boot SimTick offset, capture-written UI-mode state, cross-platform float expectations
metadata:
  type: project
---

Facts verified at `1207e83` while reviewing `planning/features/beta_0_5_deterministic_replay.md` (round 1, verdict Needs more design work).

- **Update-side writes of the player's Transform from mouse/keys** (not in SimInput, frame-rate dependent): `camera.rs` `camera_orbit_system` `character_rotate` (`rotate_y(-mouse.x * orbit_speed * time.delta_secs())`, pixels times frame dt) and `first_person_camera_system` (mouse yaw plus look keys/stick at `Update` dt). Both are live nondeterminism, not just a replay gap.
- **The tick reads hardware directly:** `input_translator_system` reads `ButtonInput::pressed`, `Gamepad` axes, and `gamepad_bind_system` (tick) reads `Gamepad` entities; `tab_targeting` reads Shift live. A playback with no pads cannot reproduce `BoundGamepad`.
- **Capture writes sim-read UI-mode state:** `bar_assign_click_system` writes `LoadedInventoryUi.assign_mode`, which the tick's action bar folds into `click_fired`. Disabling capture in playback loses it.
- **SimTick advances during LoadingProject/LoadingScene** (FixedUpdate is not gated on `AppState`; only `check_project_loaded` is), so absolute SimTick stamps have a machine-dependent boot offset. No boot hold exists (`PauseHold::{FocusLoss,Session}` are declared with no writer; only `Static` is used).
- Asset-timing sim inputs beyond scene load: `resolve_pending_behaviors_system` (behaviour activation tick = asset IO), terrain collider from an `AsyncComputeTaskPool` task (+ terrain-deferred player spawn). Prefab colliders are RON shapes (sync).
- `RunMode {Live, Static}` + `AppOptions` already exist in `lib.rs` - replay should extend them, not add a parallel `ReplayMode` seam.
- Digest includes `SceneReadyWatermark` (message counts) - only stable if playback writes byte-identical message sequences.
- Cross-platform expectation: Chrome vs Firefox run the same wasm (strict equality expected, NaN payload aside); native x86_64 vs wasm32 likely diverges via glam SSE2 vs scalar `Quat` composition and std (CRT) trig in spawn-time `from_euler`; candidate fix is glam `scalar-math` everywhere + det_math at spawn. Rust does not contract FMA, so dev vs release on one target should match.

**How to apply:** when this plan comes back (round 2), check these are addressed; related: [[fixed-tick-pipeline-facts]], [[determinism-networking]], [[player-index-identity-facts]].
