---
name: deterministic-replay-plan-review
description: Beta 0.5 replay/harness umbrella plan review r1-r3 (2026-12-06) - r3: most r2 items closed; open: orbit_speed scope+units, no exit/speed controls, input during Loading hold, docs/30 lifecycle
metadata:
  type: project
---

Plan `planning/features/beta_0_5_deterministic_replay.md`. r1 (rev 1) workflow gaps; r2 (rev 2) format + web flows;
r3 (rev 3, same day): umbrella order Ready; narrow fixes needed before the P3a-2 and P4b plan sections.
S1 (player seat redesign) pulled forward as its own plan `planning/features/player_seat_redesign_s1.md`.

Closed by rev 3: real RON `header: (...)` + one `//` generated line; custom line parser (truncation OK); web Load via
file picker + reload `&replay=local`; rebase = banner button + native `--rebase`; recorder cap + "recording stopped";
engine-build warning; project-relative `?replay=`; stale "replay not built" lines move to P4b; `rng_seed`.

Durable fact (verified in source at r3): only `orbit_speed` is multiplied by frame dt (orbit yaw+pitch, party
yaw+pitch, player rotate). FirstPerson `sensitivity` and flycam `sensitivity` are already true radians/pixel
(default 0.002). docs/20 ~2530 already claims `orbit_speed` is "radians per pixel" (false today: shipped 0.4-0.5
would be ~60x too fast once dt is dropped). Shift+Tab reverse-target is still in no designer doc.

Open at r3 (check at P3a-2 / P3b-2 / P4b plan and impl reviews):
- orbit_speed: dt drop must cover camera orbit and party camera too, not only player yaw; give the new unit and the
  rescale (~old/60); recommended rename to `orbit_sensitivity` so stale values fail loudly.
- No Stop/exit-playback control, no viewer speed/pause control in the top-bar list; `?bar=hidden` interplay.
- Input pressed during a `PauseHold::Loading` (boot, Replace, on-demand) is latched and lands in the new scene unless
  dropped; plan silent. Loading hold must be stated non-announcing (no `game.paused`).
- P3b-2 changes designer-visible scene lifecycle (old world frozen after `scene.unloading`): docs/30 needs updating,
  Decision 7 names only docs/20.
- IndexedDB vs sessionStorage undecided (sessionStorage ~5 MB, too small for 30-60 min).
- `ironhold replay info` (P4a-2) has no docs/15 section planned; ron_lint/asset scans must use the replay parser.
- Which golden replays the release harness runs (all `replays/` folders or replay_demo only) is unstated.

r4 (rev 4, 2026-12-07): Ready. Frank chose `orbit_sensitivity` (rad/px ~0.007, old/60) and drop-presses-during-hold.
Carry to impl reviews: old-name error must name the new field + /60 rule (plain unknown-field text does not);
orbit_speed lives in 4 prefabs.ron files + 14 docs/20 spots; docs/30 hold text must say what happens to HELD
keys/sticks and UI clicks; docs/35 outline lacks a playback-controls section; Decision R2-5 text still says
"IndexedDB/sessionStorage" (body says IndexedDB only).

**Why:** replay is the first designer/QA-facing tool in Beta 0.5.
**How to apply:** at each phase's plan/impl review, check the open bullets landed; see
[[static-scene-mode-plan-review]] for the non-announcing hold precedent, [[real-pause-plan-review]] for pause.
