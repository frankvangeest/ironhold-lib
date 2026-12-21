---
name: third-person-camera-controls
description: Phase A camera controls (yaw_offset, recenter, ClickGesture) — per-frame cost negligible; click_select_capture_system now runs body every frame
metadata:
  type: project
---

Phase A (feature/third_person_camera_controls_a, reviewed 2026-12-21): camera_orbit_system adds per-camera
to_euler(YXZ) + idle timer + O(1) LocomotionState get (only when recenter enabled and idle past delay). ≤4
cameras, zero alloc; `&mut *mode` already marked Changed every frame, so idle_secs adds no new churn.

click_select_capture_system (RunFixedMainLoop CaptureSet::Ui, ungated) is NO LONGER press-gated: every frame
it sums MouseMotion (alloc-free) and runs `ui_interactions.iter().any(Pressed)` — O(interactive UI nodes)/frame.
ui_blocked is only consumed on just_pressed, so it can be computed lazily (nit raised).

CameraConfig moved to per-field serde defaults + impl Default (default_camera_config() deleted); tiny size.
Zero new deps.

**Why:** baseline for later phases (B etc.) that extend camera_orbit_system / ClickGesture.
**How to apply:** don't re-flag to_euler cost; check whether the lazy ui_blocked nit landed. See [[camera-modes-v1]].
