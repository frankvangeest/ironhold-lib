---
name: deterministic-replay-plan-review
description: Beta 0.5 replay/harness umbrella plan review (2026-12-06) - designer/QA workflow gaps in P4/P6/P7, content-hash refusal policy, playback side effects
metadata:
  type: project
---

Plan-review r1 of `planning/features/beta_0_5_deterministic_replay.md` (2026-12-06, planned at 1207e83).
Verdict: P1-P3 ready (engine-internal); P4/P6/P7 need a designer/QA workflow section first.

Open points to re-check at the next review / implementation review:
- Acceptance "changed content is refused": I recommended warn-and-play by default (banner names the changed files), refuse only in harness/strict mode, refuse hard only for replay-format version / wrong project. Otherwise every cosmetic RON edit rots every golden replay.
- Golden replays need a home (`assets/projects/<p>/replays/`), excluded from the content hash, a `?replay=replays/x.replay` relative URL, a rebase path (re-run inputs, re-stamp checkpoints, like `--update-baseline`), and a `validate --strict` stale-golden warning.
- Playback must not re-send backend requests: `SubmitScore`, lobby actions, sign-in (docs/20 ~4070). Replies come from the log.
- Viewer pause/fast-forward during playback must be a NON-announcing hold (no `game.paused`), like Static mode ([[static-scene-mode-plan-review]]), or rules diverge.
- Divergence report must be on screen on web (play.html banner fed by DebugState fields), in seconds + tick, naming the digest section/entity (per-section sub-hashes), not only a console hash.
- Recording must start at boot (no mid-session start without snapshots); recommended always-on capture so bug reports need no foresight.
- Firefox in the harness needs a WebGL2 build (default build is webgpu; browser_tests.md:49); headless WebGL2 for both browsers is the CI-friendly path on this machine.
- Stale "replay not built" lines outside P7's list: docs/00:91, docs/30:226, :674, :700-701, STATUS.md:20.
- Roadmap requires a "Breaking changes in this milestone" paragraph at beta bump (docs/dev/50 ~103); plan says "docs-only bump" without it.
- P1 SimRng has no designer-facing consumer; header seed is untestable; candidate: one small random action. Name clash: tree `seed` (presentation) vs replay seed.

**Why:** replay is the first designer/QA-facing tool in Beta 0.5; plan is engine-heavy, workflow-light.
**How to apply:** at the P4 plan section / implementation review, check each bullet landed.
