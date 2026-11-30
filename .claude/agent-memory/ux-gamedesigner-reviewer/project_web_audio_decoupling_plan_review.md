---
name: web-audio-decoupling-plan-review
description: web_audio_decoupling plan reviews 2026-11-30 (r1 + r2, both Needs work, docs-level) - late_sound_cutoff_ms 0-sentinel reads backwards, validate has no non-strict warn tier, Unity loop tip is wrong for media-element loops, iOS silent switch
metadata:
  type: project
---

Plan `planning/features/web_audio_decoupling.md` (audio seam in core + Web Audio backend in ironhold_web; music = streamed
HTMLAudioElement, SFX = decodeAudioData). Investigation `planning/investigations/audio_lag.md` (Decisions + Prior art F1-F4).

**r1 (2026-11-30)** findings, all FIXED in r2 text: docs/20 format table (~1988-1998, .ogg for music, "avoid mp3",
first-play decode delay), example catalog `theme.ogg` (~1589), docs/15 ~246 OGG claim, docs/30 PlaySound despawn wording,
loop-gap verbatim text, playtest mapping (`?scene=` deep link for pending music; primitive_world pause overlay gets
SetVolume/ToggleMute aid buttons; quick_scene Ping first-click row).

**r2 (2026-11-30) open items:**
- `late_sound_cutoff_ms` (AudioConfig, default 250, browser-only): `0 = never drop` reads backwards (a "cutoff of 0 ms"
  sounds like zero tolerance). Suggested `None` = never drop (precedent: `inputs:` keys accept `None` to unbind).
- `ironhold validate` has NO non-strict warning tier (docs/15: always-checked = errors, `--strict` = advisory). Any
  plan saying "validate warns" must name the tier + a code; a soft upper bound belongs in the strict table.
- Plan doc list missed docs/20 line ~118 (project table "Omit for defaults (max_volume..., mute_on_start...)") and the
  AudioConfig example block/intro ("controls project-level audio volume").
- Dropped late SFX had no log: a silent "my sound didn't play"; wanted a debug/info line naming key and lateness.
- Unity loop tip (WAV + >=1024 samples leading silence + smpl loop point) does NOT transfer: media-element `loop`
  ignores `smpl` chunks, so leading silence ADDS a gap; WAV music is ~10 MB/min stereo download.
- iOS silent switch (F1): `ambient` default mutes Web Audio SFX but not media-element music. UX view: set
  `audioSession.type = "playback"` (consistency guaranteed), document "plays through the silent switch and pauses
  other apps' audio"; per-project choice is a redesign candidate.
- Shipped `audio:` blocks: only 3rd_person_game_demo.project.ron (`mute_on_start: true`).
- Related: [[web-audio-unlock-plan-review]], [[audio-no-gamevariable]], [[pkg-rebuild-required]], [[warn-vs-silent-fallback-principle]].
