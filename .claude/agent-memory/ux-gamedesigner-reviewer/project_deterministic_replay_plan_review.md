---
name: deterministic-replay-plan-review
description: Beta 0.5 replay/harness umbrella plan review r1+r2 (2026-12-06) - r1 workflow gaps mostly closed in rev 2; r2 open: `#` header is not RON, truncation vs whole-doc asset loader, web Load/rebase/exit flows undesigned
metadata:
  type: project
---

Plan `planning/features/beta_0_5_deterministic_replay.md`. r1 (rev 1): P4/P6/P7 lacked a designer/QA workflow.
r2 (rev 2, same day): verdict Needs more design work, narrow (P4a format + P4b web flows); P2/P3/P6 fine.

r1 items now RESOLVED in rev 2: warn-and-play per-file hashes (Decision 10), golden home `replays/` excluded from
hash, playback sends no backend requests, non-announcing viewer hold, on-screen divergence banner in seconds+tick
with lane/section, always-on recording from boot, Firefox via headless WebGL2, stale designer lines listed (in P7),
breaking-changes paragraph present.

Open at r2 (check at P4a/P4b plan sections and implementation review):
- Plan says a `#`-style comment header in a `.replay.ron`: RON comments are `//` and `/* */` only; `#` only starts
  `#![enable(...)]`. Also duplicates the real header fields (drift if hand-edited). Recommended: real RON header
  first + one `// generated, do not edit (except note:)` line.
- "Whole file parses as one document" + bevy_common_assets loader contradicts "truncated file plays to last entry"
  (a cut file is missing its closing brackets). Needs a custom line loader or the criterion changes.
- Web Load replay: playback needs a fresh boot (tick 1); a file picker gives bytes, not an asset path, and a page
  reload loses them. Recommended: stash in IndexedDB/sessionStorage, reload with `?replay=local`.
- Rebase trigger never named (CLI has no Bevy). Recommended: "Save rebased replay" on the web result banner + native
  `--rebase`; docs must say watch the playback before rebasing (accepts new behaviour, like baselines).
- No Stop/exit-playback control; viewer speed/pause not in the top-bar list; top bar hidden by `?bar=hidden`.
- Always-on recorder has no memory cap (cannot ring-buffer without snapshots): cap + indicator.
- Engine build id mismatch should warn in the banner too. Banner example names ui/hud.ui.ron (least sim-relevant).
- `?replay=` is assets-root relative; rest of play.html keys off `?project=`; recommended project-relative.
- Breaking changes: Shift+Tab reverse-target is undocumented anywhere in docs/, so "Tab Shift latched" means
  nothing to a designer; character_rotate yaw dt fix may change effective `orbit_speed` feel (retune shipped
  projects?); say whether `gamepad_index` meaning changes. Recommended P3a updates docs/20 itself, not at beta bump.
- docs/35 with P4b is right; move the stale "replay not built" lines (docs/00:91, docs/30:226,674,700-701,
  STATUS.md:20) into P4b too, else they are false from P4b to P7.
- Replay seed header field: name it `rng_seed` (clash with tree `seed`).

**Why:** replay is the first designer/QA-facing tool in Beta 0.5.
**How to apply:** at P4a/P4b reviews, check each open bullet landed; see [[static-scene-mode-plan-review]] for the
non-announcing hold precedent.
