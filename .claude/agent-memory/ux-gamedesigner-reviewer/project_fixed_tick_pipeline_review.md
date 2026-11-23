---
name: fixed-tick-pipeline-review
description: Designer-facing facts from the 2026-10-02 and 2026-11-19 (rounds 2+3) plan-reviews of gameplay_fixed_tick_pipeline.md - timer resolution, pause contract, per-phase doc surfaces, round-3 blockers
metadata:
  type: project
---

Plan `planning/features/gameplay_fixed_tick_pipeline.md` moves timers (Phase 1) then interpreter/executor
(Phase 4) to 64 Hz FixedUpdate. Authored values stay seconds; timers fire on first tick >= deadline.

- Shortest shipped timers: 0.05 s are one-shot ENTRY delays (torch/star_shower/lightning_orb); the loops are
  0.18-0.30 s. Cooldowns 0.2/0.25/0.3. None sub-tick-sensitive. 3rd_person monster respawn 30 s.
- Pause contract SHIPPED (real_pause): docs/30 317-321, 343-345; docs/20 4049, 5143 (bag clicks), 1182 (bar
  clicks), 1467 (PauseGame on panel open - tension with 5143). Rev 3 now preserves it (round-2 B1 closed).
- Round 3 (2026-11-19) blockers I raised:
  1. Phase 3 puts the BackendReply applier in FixedUpdate before the control tick exists (Phase 4) => replies
     stall while paused, contradicting docs/30 459-460 and docs/20 5446 ("arrive while paused").
  2. Phase 3 scene-load-frame change (gate or accept) flips docs/30 392-395; Phase 3 docs bullet omits it.
  3. Phase 4 tick order puts GameStreamSet::World (pickups/trigger/NPC) AFTER Targeting/ActionBar/Interact;
     shipped docs/30 386-387 has physics events BEFORE them (D3 has no World set; physics is FixedUpdate first).
  4. Playtest method relies on a "diagnostics HUD" (F3) that is only PLANNED (docs/dev/70 marks it 🧭, no
     `diagnostics` cargo feature) and on comparing SimTick stamps no designer can see per event.
- Doc lines the plan misses: DebugState field lists docs/30 59/603/688 + STATUS 124/127 go stale at Phase 1
  (SimTick added then, plan defers to Phase 5); docs/20 4420 (threshold next frame), 5224 (item slot follows
  bag same frame), 3365-3370 (join pad valid one frame), 1164/5227 "same frame" wording - all Phase 4.
- "1/64 s per hop" is SLOWER than today on 144 Hz screens (6.9 ms/frame hop) - plan frames it as a gain.
- Spawn cap 2/tick: whole drain in tick, so 128/s is honest; 30 fps = 4/frame, 250 ms burst = 32 at default.

- Round 4 (2026-11-23, Phase 3 only): UI capture moves are designer-neutral (all six systems write only
  UiEvent, pause gates read SimClock that only Update writes). The real change is the SCENE STREAM moving before
  the tick: scene_loader spawns entities directly (Commands, auto sync before FixedMain), so the new scene's first
  step runs on the load frame and its NPC/physics GameEvents can be read BEFORE that frame's scene.ready (game
  events precede scene events) = old FSM state. Also a preloaded LoadScene after a 0-tick frame lets a latched
  edge reach the new scene's player. Edge consumption "at capture for JoinPlayer/LoadScene" is undecidable
  (consumer is a RON rule): recommend consumer-side clear (Replace spawn clears latch; hot-join drain consumes pad).
  Plan table lists sim_input_capture LAST in BeforeFixedMainLoop: must precede unclaimed_gamepad_trigger or the
  Phase 2 join-jump fix regresses. Line shifts after Ph1/2: docs/30 scene-load para 392-395 -> 403-406, backend
  while paused 459-460 -> 469-470, 464-465 -> 474-477, 426 -> 437, DebugState 603/688 -> 613/698; docs/20
  5143->5163, 5224->5244, 5227->5247, 5446->5466, max_frame_delta section 4916 (0.1 advice 4925, table 4937).
  Stale at Ph3 in docs/dev/gamepad-routing.md:41,86-92 and runtime/CLAUDE.md ("Update", "EmitSet::Ui").

- Round 5 (2026-11-23, rev 5, Phase 3): line numbers verified (docs/30 403-406, docs/20 1467/5163/3340-3345/3365-3370).
  Verified in code: global_input returns unless InGame (input.rs:48), Replace spawn sets InGame via NextState
  (scene_loader:1199) and writes Ready the same frame (:1362) => a key on the load frame is NOT read at all, and the
  first InGame frame is already past scene.ready. So docs/30:406 ("matched against the old state") is ALSO false today;
  plan only fixes 403-404. Plan text contradicts itself: "nothing designer-visible" vs Commit 2 "designer-visible bug fix".

**How to apply:** at each phase's implementation review, grep these surfaces. Related:
[[same-frame-event-order]], [[real-pause-plan-review]], [[max-fixed-delta-secs]].
