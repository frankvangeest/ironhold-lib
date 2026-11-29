---
name: web-audio-unlock-plan-review
description: web_audio_unlock plan review (2026-11-28) - start-menu "audio gate" RON comments become false; gamepad is not a user gesture; real sound content per project
metadata:
  type: project
---

Plan `planning/features/web_audio_unlock.md` (play.html wraps AudioContext, resumes on pointerdown/keydown/touchend). Reviewed 2026-11-28, verdict Needs work (small).

- entity_logic_demo's `scenes/start_menu.scene.ron` + `logic/state_machine.ron` comments claim the Start click "lets the AudioContext start" - false today (backlog bug says the click did NOT unlock) and redundant after the fix. That menu exists ONLY for audio. 3rd_person_game_demo's menu has no such comment.
- Real audio content: primitive_world = bg_music PlayMusicLoop on scene.ready:main (after menu Start), jump, coin collect, NPC greets; campfire is particles only (NO sound). entity_logic_demo = PlaySound zone_enter (score zone) + score (gem/box), no music. No shipped project plays music before a gesture (all music projects start on a menu).
- Gamepad buttons are not browser user activation: a pad-only player gets silence until a click/key. Relevant for local_coop_demo.
- Suspended context likely means one-shot sounds queue and play late at the first gesture, and music starts at the gesture (needs verification).
- Designer note belongs after the audio table in docs/20 (~4851), with cross-ref from docs/15 blind-spot line (~281).

**How to apply:** on the implementation review, check those comments were rewritten, the docs/20 note exists, and the playtest uses real content above. Related: [[pkg-rebuild-required]].
