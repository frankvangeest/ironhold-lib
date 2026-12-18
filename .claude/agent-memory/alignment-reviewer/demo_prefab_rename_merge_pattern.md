---
name: demo-prefab-rename-merge-pattern
description: S1b-1d review (2026-12-18) - how to audit a RON-only demo prefab rename/merge for silent behaviour change; what still couples to a prefab key
metadata:
  type: project
---

S1b-1d renamed/merged `local_coop_demo` player prefabs (17 -> 14, `player_<body>[_<diff>]`). Verdict ALIGNED.

**Audit recipe for a RON-only merge:** diff old vs new prefab fields per room (primary checkout = integration copy; no shell needed). A merged prefab may only GAIN fields that are inert in the rooms that newly use it. Here: `player_male` gained `transition` in room4 (inert: only `SetCameraMode` reads it, and the Digit1/2 triggers are room11 `scene_key_bindings` only); `player_female` gained a split `camera_mode` in main/room2 (inert: Shared reads only seat p1's tuning, gate test G3). Everything else field-identical.

**What still couples to a prefab key (not engine logic, but visible):** hot-join entity id `{prefab_key}_{counter}` (a demo rename changes runtime ids, e.g. `player_male_green_7`), nameplate fallback when `display_name` is absent, the demo gate tests in local_coop_tests.rs (intentional pins), the hint example text in load_failure.rs (test asserts only the prefix).

**Trap:** a naming-scheme header that claims "suffix = the one thing that differs" is false for capsule/composed prefabs (tint + mana + movement; "steel" is primitive.color, not `material:`).

**How to apply:** future demo collapses (Tier B: seat-derived tint, stat_overrides max/regen) — re-run the per-room inert-gain check; see [[open-seats-s1b1c-pattern]].
