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

- Phase 3 IMPL review (2026-11-23, feature/capture_layer): docs/30:405-408 rewritten correctly ("keys work the frame
  AFTER the scene appears; load-frame key ignored" - verified). Open: heading "A scene load runs first in the frame"
  is now false (capture + tick run before spawn_scene_v2 in Update); the real ignore window is LoadScene ->
  LoadingScene (action_executor:73) until the frame after spawn (InGame via NextState, scene_loader:1202), not one
  frame; the new "Fixed (input, scene load)" callout says "a scene load" but only Replace clears the latch
  (scene_loader:149) and sits in event-order item 2 instead of beside the scene-load paragraph.
  schedule.rs:62 still says input on a Replace-load frame sees the new bindings (dev-only, stale).

- Phase 4 plan-review (2026-11-23, rev 6): Needs more design work. Key UX blocker: within a step the reader
  order is UI > game > SCENE events last, so once the scene stream is before the tick, the new scene's first-step
  NPC/trigger events AND (on a 0-tick load frame at 144 Hz) the first InGame frame's keys are read BEFORE
  scene.ready = old FSM state. Falsifies Phase 3's new docs/30 "by then scene.ready rules have already run";
  breaks primitive_world Retry (game_over -> scene.ready:main -> playing, resets in scene.ready). Recommended
  invariant: the step that reads scene.ready reads it first. Phase 4 docs bullet cites PRE-Phase-3 docs/30 lines
  (after ~380: +2; 403-406 became 405-414; 696 -> ~704). Missed spawn "max 2/frame" at docs/30:648 and
  docs/20:4027; docs/30:416-418 "gate closes next frame", :437, :596-626 planned-fixed-tick milestones, docs/20:3253.
  Plan's own payload rule already answers the join-pad-through-EmitEvent question: NO (cleared end of first tick).
  No shipped project sets max_frame_delta_secs.

- Round 7 (2026-11-25, rev 7, Phase 4 split 4a/4b/4c, 4d backend deferred, scene stream stays in Update = option A):
  4a/4b Ready-ish, 4c needs the scene.ready-first SCOPE pinned: with option A Ready is read in the NEXT frame's first
  tick, so first-InGame-frame keys collide at EVERY refresh rate (not only 144 Hz), and DirectActions (behaviour
  activation entry_actions) push BEFORE Interpret, so "Ready first" must cover action order too. Option A also draws
  the new scene's first frame BEFORE scene.ready actions: backend_demo_lobby hides 8 nodes in scene.ready:main =
  1-frame flash. Deferring 4d moves backend replies from item 2.3 "same frame" to next step: docs/30:482-485 missed.
  Wrong docs/30 cites (capture-layer file): input-gate is :424-426 not 416-418; NPC/regen is :443-447 not 435-437;
  fixed-tick-planned is :596-609 + :632-634 not 624-626; Actions spawn is :656 not 648. docs/20 cites all correct;
  also missed docs/20:3358-3360 (one join per frame -> per step, second pad must press again). 4b moves action bar/
  interact into the tick => docs/30:387-396 "Changed (interim)" goes stale AT 4b, but only 4c has a docs bullet.
  despawn_timer listed in 4b table+task but the boundary note defaults it to 4c (contradiction).

- Round 8 (2026-11-25, rev 8, 4b/4c confirmation): all docs/30 + docs/20 cites verified against the
  ironhold-lib-capture-layer worktree. 4b miss: docs/30:424-426 ("skill key + pause same frame still fires the skill")
  turns FALSE at 4b on >64 Hz screens (slot press latched on a 0-tick frame, Esc pauses in Update, capture clears the
  latch while held => skill dropped); plan only lists :424-426 at 4c. Also docs/20:1164 slot "same frame" order is a 4b
  surface. 4c text is neutral on Q13 (event read order, not action order) but docs/30:416-422 action list must be
  re-checked once Q13 is decided. "one-frame flash" is not eyeball-checkable at 60 Hz (16 ms).

- Round 9 (2026-11-25, rev 9, after Phase 3 merged on integration): 4b + 4c Ready. All docs/30 + docs/20 cites
  verified on integration EXCEPT Q13/4c-task "docs/30:410-412" (today's action order) = really :418-420 (410-412 is
  the "Fixed (input, scene load)" callout). Watch at impl: (a) docs must say scene.ready-first is a LOAD-STEP rule,
  not a reorder of the :416-422 list; add it to :338-340; (b) old-scene authored Buttons still fire on the load
  frame (button_system ungated) and are read BEFORE scene.ready in the old state - docs/30:405-406 never says so;
  (c) "drawn once (two at 144 Hz)" is up to 3 frames at 144 Hz, say "for about 1/60 s"; (d) 7 links to
  #same-frame-event-order (3 in docs/20, 4 in docs/30) - keep heading or update all; (e) Q15 wording should cover
  slot click / gamepad_key too; (f) between 4b and 4c the load-step order is scene.ready-first with no docs note.

- 4b+4c IMPL docs review (2026-12-01, worktree ironhold-lib-fixed_tick_4bc; Q16 accepted = skill fires then pause):
  docs/30 event-order list still describes the 4b model (rules once per frame AFTER the steps): "carried over from
  the previous frame" (:384), "the steps of this frame"/"two steps arrive together" (:388-393), "2.3 after the steps:
  backend replies" (:394) contradicts :504 (reply read next step, at the END of carry-over). Scene.ready-step list
  names all four scene events, but unloading/requested are written by the executor at LoadScene (only together on a
  preloaded load). Claimed-pad dedupe is per FRAME (input.rs:152) not "once-per-step" (docs/30:350). Timing
  resolution docs/20:4913 "repeating timer one step long" likely FALSE after 4c (fire+rearm same tick, f32 exact).
  max_frame_delta 0.1 burst is up to 14 spawns not 12 (overstep < 1 tick). Plan-listed 4c lines left as "frame":
  docs/20:110/112/1172/4420/5249/5252/5471, docs/30:207/452/459/472; docs/30:881 Interactable "runs in Update";
  docs/30:223/617-627 "(planned)" + 🧭 stale; 00_overview:91; STATUS date + "control tick" jargon. All 7 anchors OK.

**How to apply:** at each phase's implementation review, grep these surfaces. Related:
[[same-frame-event-order]], [[real-pause-plan-review]], [[max-fixed-delta-secs]].
