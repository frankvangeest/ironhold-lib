---
name: project-load-failure-screen
description: S1b-0 fatal load-failure screen (load_failure.rs, check_project_loaded Phase 2, DebugState.load_error) web cost profile
metadata:
  type: project
---

S1b-0 (reviewed 2026-12-10, feature/project_load_failure_screen): zero InGame hot-path cost; panel is OnEnter/OnExit(LoadFailed) only (~2 nodes + <=20 Text, built-in font via bevy default features), zero deps, <10 KB size.

- check_project_loaded Phase 2 now polls all 6 catalog handles each LoadingProject frame (old code short-circuited at the first pending one) and builds a `still_loading_entry` (3-4 String allocs) per unsettled file per frame. Bounded to the load window; nit, materialize only on Settle::Report.
- `first_failure_at: Local` is never reset: harmless while LoadFailed is terminal, stale if a retry path ever re-enters LoadingProject.
- update_debug_state: None -> String::default (no alloc), but `json_escape("")` does `with_capacity(2)` = +1 tiny alloc/frame in release. In LoadFailed, `LoadFailure::log_text()` is rebuilt every frame (idle screen, irrelevant).
- Redesign candidate: a borrowing `JsonEscaped<'a>` Display wrapper writing straight into debug_state_json's buffer would remove every per-field escape alloc. Related: [[project-debug-state-dom-sync]]

**Why:** lets the next review skip re-deriving that the loader/settle path is load-window-only.
**How to apply:** do not flag check_project_loaded allocations as per-frame gameplay cost; re-check if a LoadFailed retry/leave path is added.
