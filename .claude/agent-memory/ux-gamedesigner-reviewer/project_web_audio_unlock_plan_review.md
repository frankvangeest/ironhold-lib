---
name: web-audio-unlock-plan-review
description: web_audio_unlock plan (2026-11-28) + impl review cbbf531 (2026-11-29) - all plan points addressed; "heard late" wording unverified; note is a bold para, not a linkable heading
metadata:
  type: project
---

Plan `planning/features/web_audio_unlock.md` (play.html Proxy-wraps AudioContext, resumes on pointerdown/pointerup/keydown/touchend). Plan review 2026-11-28: Needs work (small). Impl review of cbbf531 2026-11-29: Ready, pending playtest of the pre-gesture wording.

- Plan points all landed: entity_logic_demo start_menu + state_machine comments rewritten (menu = cosmetic, not an audio gate); docs/20 "Sound in the browser" bold paragraph after AudioConfig events (~4853); docs/15 ~280 blind-spot bullet links it + `window.__ironholdAudioContexts.map(c => c.state)` tip; gamepad caveat in docs. No other AudioContext/autoplay claims anywhere in assets/.
- Open at impl time: docs/20 says pre-gesture sound "is heard late, from the first input" - plausible (rodio pulls samples only when cpal callback runs, clock frozen) but unverified; also unmentioned that several pre-gesture one-shots all burst together at the first input.
- Polish left: note is not a heading (no anchor; docs/15 cites it by quoted name); PlaySound/PlayMusicLoop rows (~4034) don't link it; console tip doesn't say F12 or what `[]` / `["suspended"]` means.
- Deferred by Frank 2026-11-29: click-to-start overlay (Beta 0.7a), unlock as ironhold_web snippet (R1), audio.unlocked event (R2), entity_logic_demo menu removal, iOS silent switch.
- Real audio content for playtests: primitive_world bg_music on scene.ready:main, jump, coins; entity_logic_demo zone_enter + score. Campfire has no sound. Related: [[pkg-rebuild-required]].
