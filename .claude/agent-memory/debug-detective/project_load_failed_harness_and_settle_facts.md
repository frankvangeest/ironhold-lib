---
name: load-failed-harness-and-settle-facts
description: S1b-0 LoadFailed screen — setup_test_app enters LoadFailed at a varying frame; force_app_state skips OnExit; settle-timer paths untested; footer dir from first entry
metadata:
  type: project
---

Observed reviewing feature/project_load_failure_screen (2026-12-10, S1b-0):

- `setup_test_app()`'s project is NotFound, so every harness app now goes LoadingProject -> LoadFailed at a varying frame
  (async IoTaskPool read). `support::force_app_state` inserts `State` directly: if the transition already applied, no
  OnExit runs, so the panel entity and `LoadFailure` resource leak into the forced InGame test (DebugState.load_error non-empty).
- Same-frame race (tests only): executor `LoadScene` sets NextState(LoadingScene) in the frame the NotFound lands;
  whichever writes NextState last wins; if LoadingScene wins, `LoadFailure` stays inserted with no OnExit to remove it.
- `check_project_loaded`'s `first_failure_at: Local` and `PendingProjectLoads` are never reset on report: a future
  Retry (LoadFailed -> LoadingProject) would re-report instantly with stale "still loading" entries.
- Surviving mutations at review time: deleting `first_failure_at.get_or_insert(now)` (stuck sibling hangs forever) and
  `failed.extend(unsettled)`; the timeout path has no integration test (native reader never hangs).
- Panel footer `ironhold validate <dir>` uses the FIRST entry's directory, so a catalog in `logic/` names the wrong folder.

**Why:** these are the non-obvious edges of the LoadFailed state machine and its harness interaction.
**How to apply:** when a test flakes on AppState after S1b-0, suspect the NotFound timing first; when Retry is built,
reset the Local and PendingProjectLoads. Related: [[test-harness-message-buffers-never-rotate]].
