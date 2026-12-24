---
name: menu-focus-core
description: Gamepad UI nav phase 1 (runtime/menu_focus.rs) — sync system ungated per-frame Vec+sort over MenuFocusable; bevy_input_focus already linked (zero size)
metadata:
  type: project
---

Reviewed 2026-12-24 (feature/menu_focus_core). menu_focus_sync_system (RunFixedMainLoop, CaptureSet::Ui) has NO
menu-context gate: every frame collect_cands Vec + navigable_candidates Vec + sort + atan2 (to_scale_angle_translation)
per MenuFocusable. Free with 0 buttons; gameplay HUDs DO carry Buttons (3rd_person_game_demo main 7, primitive_world main 1).
shared_mut() every frame marks MenuFocus Changed (blocks resource_changed gating). menu_nav_system is gated before
any alloc except pads Vec collect in menu context. Visual system O(N) no alloc, Outline insert/remove only on change;
Outline rides the existing UI pipeline (no warmup gap).

bevy_input_focus: bevy_ui hard-depends on it and it is in bevy's default_app, so it was already compiled; code registers
no InputDispatchPlugin; only find_best_candidate is new code (few KB).

**Why:** phase 2-4 (stick, per-owner focus, windows) will extend these systems; per-owner would multiply collect.
**How to apply:** check whether Local buffer reuse / change-gating landed; don't re-flag input_focus size. See [[inventory-system]].
