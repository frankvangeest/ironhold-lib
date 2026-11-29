---
name: playwright-queries-grant-user-activation
description: Playwright evaluate / inner_text / wait_for_selector grant sticky user activation (CDP userGesture), so an AudioContext created after any query starts "running"; affects test_web.py audio:unlock precondition
metadata:
  type: project
---

Probe-verified 2026-11-29 (Playwright 1.5x bundled chromium + headless shell, harness in a scratchpad): `page.evaluate`, `page.inner_text` and `page.wait_for_selector` each set `navigator.userActivation.hasBeenActive = true` (they run with CDP `userGesture: true`). With NO Playwright call before creation, a fresh context's AudioContext is `suspended` in both headless and headed; after any of those calls it is created `running`. Default headless does NOT auto-allow audio (`--mute-audio` is added but autoplay policy is still gesture-required). A plain `page.click` without the play.html unlock script leaves a cpal-style (resume-once, buffer source started) context `suspended`, so the audio test does discriminate a missing unlock.

**Why:** `test_audio_unlock` (feature/web_audio_unlock) asserts `suspended` before its click. `open_project` calls `wait_for_selector` right after `goto(networkidle)`; the engine creates its AudioContext synchronously at plugin build (bevy_audio `init_resource::<AudioOutput>`) right after wasm instantiation. If networkidle (500 ms quiet) ever resolves before that, the precondition fails with a message blaming "browser profile already allows audio".

**How to apply:** any browser test that needs a no-activation baseline must not issue Playwright queries before the thing under test exists; record `hasBeenActive` at creation time in-page (e.g. an init script) to tell the two causes apart. See [[play-html-ready-signal-never-fires-on-adapter-failure]].
