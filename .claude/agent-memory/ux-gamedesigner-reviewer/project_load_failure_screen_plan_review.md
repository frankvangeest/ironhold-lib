---
name: project-load-failure-screen-plan-review
description: S1b-0 fatal load-failure panel plan + impl review (2026-12-10) - validate footer path bug, UiScale shrinks panel font, still-loading wording, docs pointers
metadata:
  type: project
---

Plan `planning/features/project_load_failure_screen.md` reviewed r1 (Needs small work) then impl reviewed 2026-12-10 on feature/project_load_failure_screen.

Impl review open items (check they were fixed or logged):
- Footer "Optional: ironhold validate <dir>" takes <dir> from the FIRST entry's parent folder (load_failure.rs panel_lines) -> for state_machine (logic/) or prefabs (prefabs/) it names a subfolder, a wrong command. Untested.
- Panel font is fixed 16 px but a catalog failure runs after the project's ui_scale applies: ui_demo/backend_demo* (reference 1280x720, min_scale 0.5) at 360x640 -> ~8 px text. The playtest uses quick_scene (no ui_scale) so it cannot catch this.
- Entries are not visually separated (same colour as details, uniform row_gap); "still loading" entries look like failures under the "missing or has an error" title.
- "+N more" is unreachable today (max 6 catalog entries = 3 full + 3 short); short lines carry no reason.
- Hints point at "docs/15 section 7"; folder=file=?project= rule is not stated anywhere except the hint itself (docs/20 ~67 is the natural home).
- docs/20 ~4012 says "the error screen and the console" show the console-format block; panel format differs.

Still-valid lessons from the plan review:
- backend.ron deliberately degrades to offline; the fatal rule names six files only.
- play.html hides its overlay at first frame -> old symptom was a black canvas; a ?scene= typo still is one (backlog item 1).
- Phone math: Bevy default font is Fira Mono subset, ~9.6 px/char at 16 px -> ~33 chars in a 90% box at 360 px.

Related: [[ron-parse-failure-diagnostics]], [[em-dash-font-glyph-gap]], [[player-seat-redesign-s1-plan-review]], [[responsive-ui-plan-review]].
