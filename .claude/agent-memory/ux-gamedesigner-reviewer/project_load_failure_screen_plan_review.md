---
name: project-load-failure-screen-plan-review
description: S1b-0 fatal load-failure panel plan review (2026-12-10) - missed doc spots, not-found case, phone overflow, playtest copy rules
metadata:
  type: project
---

Plan `planning/features/project_load_failure_screen.md` (draft r1) reviewed 2026-12-10. Verdict: Needs more design work (small).

Findings to re-check at implementation review:
- Doc spot the plan's grep list misses: docs/20 ~3996-4006 "Typos in action fields are now hard errors ... every binding stops firing ... open the browser console" - stale for state_machine.ron and prefabs.ron once they are fatal; still true for .behavior/.dialogue/scene files. Also docs/15 parse_error table row (~l.70) "the file is ignored or the asset fails to load".
- Panel template assumed a parse error; a missing file (404, wrong path, folder renamed but `<name>.project.ron` not) has no line/col. Web runner builds `projects/{name}/{name}.project.ron` from `?project=` (ironhold_web lib.rs ~58), so folder and file name must match.
- Reload/validate lines placed LAST in the panel get cut first on a phone; long unbroken paths do not word-wrap.
- backend.ron is a 7th project-named file that deliberately degrades to offline - the "configured and fails is fatal" rule must name the six, not "every file".
- Playtest copy must live under assets/projects/ (serve.py serves repo root, path built from ?project=), renamed file, never committed; quick_scene covers 4 of 6 catalogs (no stats/items).
- play.html hides its overlay at first frame -> old symptom is a black canvas, so docs saying "loading screen never finishes" were already wrong.

Related: [[ron-parse-failure-diagnostics]], [[em-dash-font-glyph-gap]], [[player-seat-redesign-s1-plan-review]].
