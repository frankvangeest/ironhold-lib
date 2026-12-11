---
name: camera-layout-to-scene-plan-review
description: S1b-2 camera_layout_to_scene - plan r1 (2026-12-11) and impl review (2026-12-11); screen_layout enum shipped; open: validate-lists-all claim false, dead anchor, strict row, "party mode" term
metadata:
  type: project
---

Plan r1 recommended ONE enum field; Frank accepted (Decision 0): scene `screen_layout: Split(..) | Shared(..) | Single`, struct variants, deny_unknown_fields on enum + SplitScreenDef/PartyZoomDef/DynamicSplitDef/CameraConfig. Prefab split:/party: in any placement = parse error + shared `removed_field_hint` (load_failure.rs ~147; CLI validate.rs ~140 reuses it).

Impl review (2026-12-11) open findings, re-check on next touch:
- Hint text AND docs/20 "Removed" para (~2824) say "run ironhold validate to list every prefab that still has it" - FALSE: validate's parse_file stops at the first RON error per file, and all prefabs are one prefabs.ron. Also missing_screen_layout needs a parsed prefab catalog, so it is silent until the prefab is fixed (two-pass migration). Recommend "search prefabs.ron for split: / party:".
- docs/20 ~2809 links `15_authoring_tools.md#the-error-screen` (dead; real anchor `#the-error-screen-project-file-and-catalogs`).
- docs/15 has no row for strict `screen_layout_needs_two_players`.
- Scene-level `split:`/`party:` gets plain "Unexpected field `split` in GameSceneV2" with no hint (hint keyed to prefab_catalog only). Newtype `Split((..))` message not asserted anywhere.
- "party mode"/"Party camera" still the designer term in docs/20 (~588, 592, 651, 918, 921, 2246, 2731-2734, 3400) and prefabs.ron comments; designer-facing name is now `Shared`. docs/20 ~2732 still says `split.dynamic`.
- "S1b-1" codename in docs/20 ~2803 and scene/prefab comments (see [[ron-comments-cite-dev-paths]]).
- removed_split_sibling load-failure baseline PNG not yet captured (created at first --load-failure run).
Clean: no "MUST be first"/"sole switch" left in assets; heading "Removed: split/party on the player prefab" matches hint docs pointer and anchors; blank_project example good; room11 baseline now exists.

Related: [[camera-config-party-split-nesting]], [[split-switch-prefab-duplication]], [[player-seat-redesign-s1-plan-review]], [[ron-parse-failure-diagnostics]].
