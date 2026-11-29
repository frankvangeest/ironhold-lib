---
name: web-audio-context-facts
description: How the engine's Web Audio context is created on wasm (cpal 0.15.3 / rodio 0.20.1 / wasm-bindgen glue) and why gesture unlock must happen in the host page or a glue-imported snippet
metadata:
  type: project
---

Verified 2026-11-28 (web_audio_unlock plan review, at 030cb82):

- wasm-bindgen glue `pkg/ironhold_web.js` captures the constructor ONCE at module evaluation:
  `const lAudioContext = (typeof AudioContext !== 'undefined' ? AudioContext : webkitAudioContext...)`.
  A constructor wrapper must be installed before the glue module evaluates (classic script before the
  dynamic import in play.html, or a wasm-bindgen `module=` snippet, which ESM evaluates before the glue
  body). Anything installed from Rust/wasm at runtime is too late. GH Pages fallback glue behaves the same.
- cpal 0.15.3 webaudio: `build_output_stream_raw` does `AudioContext::new_with_context_options`; `play()`
  calls `ctx.resume()` once, then kicks a chain of AudioBufferSourceNodes via setTimeout; each node's
  `onended` re-schedules itself. While suspended `currentTime` is frozen, so onended never fires and the
  chain parks (no further `start()` calls, so Chrome's "start() after gesture" auto-resume never triggers).
  A later `resume()` restarts the parked chain; no catch-up burst from the clock, but rodio sources queued
  during the silent period start together.
- Bevy's AudioOutput owns the rodio OutputStream privately: the engine cannot reach the AudioContext to
  call resume() from Rust without an upstream hook. `cpal::Stream::audio_context()` exists but is buried.
- Playwright 1.62 (python driver here) adds no `--autoplay-policy` switch; headless adds `--mute-audio`
  (does not change `ctx.state`). test_web.py shares one BrowserContext across projects. A test of the
  unlock must assert `suspended` BEFORE the click, or it proves nothing.
- Only play.html imports ironhold_web.js (index.html/assets.html do not host the engine).

Code review 2026-11-29 (cbbf531, feature/web_audio_unlock): play.html Proxy (Reflect.construct with
newTarget, Map dedupe of aliased ctors) is correct. Open risk: the test's `suspended` precondition depends
on the browser's autoplay policy, which may differ headless vs headed; the test FAILS (not skips) if
already running. Deterministic fix: pass `--autoplay-policy=document-user-activation-required` in the
CHROMIUM_ARGS lists so every mode has the real-user policy.

**How to apply:** any future engine-owned audio feature (pause-suspend, AudioWorklet, mixer decoupling)
must coexist with a host-level "resume when not running" listener — see [[time-and-animation-advance]]
and the audio stutter backlog item.
