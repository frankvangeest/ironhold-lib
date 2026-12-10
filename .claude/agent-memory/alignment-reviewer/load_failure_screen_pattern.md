---
name: load-failure-screen-pattern
description: S1b-0 fatal load-failure screen (AppState::LoadFailed, load_failure.rs) - what is legitimately hardcoded, the HINTS table, and the footer/hint scoping traps found in review
metadata:
  type: project
---

S1b-0 (reviewed 2026-12-10, feature/project_load_failure_screen): `.project.ron` + six catalogs failing to load
-> `report_load_failure` -> `AppState::LoadFailed` + hardcoded engine panel (`runtime/scene_manager/load_failure.rs`).
Accepted hardcoding: panel colours/font/text, `SETTLE_SECS`, panel limits, the `HINTS` const table (no project UI exists
when the project file fails; plan says never add a schema hook). backend.ron stays degrade-with-reason by design.
No ActionQueue push anywhere (presentation + state only).

**Why:** a broken `.project.ron` was a black canvas; a broken catalog ran the game empty with misleading follow-on warnings.

**How to apply (traps to re-check when extending it, e.g. the later fail-loud item for scenes/behaviors/dialogues):**
- The panel footer "ironhold validate <dir>" derives `<dir>` from the FIRST entry's path parent; for a catalog in a
  subfolder (`logic/state_machine.ron`, `prefabs/prefabs.ron`) that is the subfolder, not the project folder. Found in
  review; fix = carry the project root in `LoadFailure`, not path-guessing. Verify it was fixed.
- The `rules_path`/`rules` hint matches on `NoSuchStructField` in ANY file, not just the project file.
- New hints go in `HINTS` with a docs pointer; docs/15 "The error screen" section lists known hints and must stay in sync.
- The panel cuts messages at 200 chars, so ron's "expected one of ..." field list is usually cut; docs that promise the
  screen shows "the fields that action accepts" overclaim (the console does).
- Adding a new catalog to `.project.ron` means adding a row to the `files` array in `check_project_loaded` Phase 2,
  else it silently regresses to "empty catalog on failure". Related: [[validate-cross-file-blind-spots]].
