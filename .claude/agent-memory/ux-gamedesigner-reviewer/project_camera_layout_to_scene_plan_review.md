---
name: camera-layout-to-scene-plan-review
description: Plan-review r1 (2026-12-11) of camera_layout_to_scene (S1b-2) - split:/party: from first-player prefab to scene; recommended single enum field, wrong collapse pair, docs gaps, baseline-diff playtest
metadata:
  type: project
---

Plan `planning/features/camera_layout_to_scene.md` r1 (draft 1, c958e3c): **Needs more design work**.

Findings to re-check at r2 / impl review:
- RON surface: plan gives sibling `split:`/`party:` as settled. I recommended ONE enum field (e.g. `screen_layout: Split(orientation: ..)` / `Shared(zoom_margin: ..)` / `Single`) as STRUCT variants (single parens; avoids [[ron-enum-double-paren]]); `Single` makes Decision 2 an error with no lost case. Scene-level `party:` reads as an RPG roster next to S1b-1's `seats:`.
- `SplitScreenDef`/`PartyZoomDef`/`DynamicSplitDef` have NO deny_unknown_fields: a scene typo silently defaults (orientation -> Vertical). Scene parse failures are still log-only (not on the S1b-0 error screen).
- Collapse pair in plan is wrong: `player_p2_split_ring` == `player_p2_split` already (P2 never had a layout); `player_p2_primitive_split_ring` differs from `player_p2_primitive` (composed body, speeds, bar offset) and should be RENAMED, not collapsed. After collapse room9 = room3 + one scene line.
- Party/dynamic merged camera TUNING still comes from the first player's prefab: docs need a layout(scene) vs tuning(prefab) table; "MUST be first" comments stay half-true in main/room2/room5.
- "MUST be first ... sole switch" comments are in 10 scene files (main, room3-11), not just room5/room8; docs code comments ~2911, 3019, 3089, 3165; CameraModeDef Party row ~2607; docs/15 "Hints the panel knows today" bullet (~320).
- Baselines exist for local_coop_demo main + room2..room10 (static), NOT room11. They do not show dynamic split/merge, own_viewport_only rings, hot join.

Related: [[camera-config-party-split-nesting]], [[split-switch-prefab-duplication]], [[player-seat-redesign-s1-plan-review]], [[ron-parse-failure-diagnostics]].
