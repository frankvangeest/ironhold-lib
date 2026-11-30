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

Audio-lag investigation 2026-11-30 (at 7ad0299, `planning/investigations/audio_lag.md`):
- cpal webaudio: DEFAULT_BUFFER_SIZE 2048 frames @44.1k = 46.4 ms, exactly TWO buffer-source workers,
  so the main thread may block at most ~46 ms before underrun; rodio decode+mix runs inside onended on
  the main thread. After an underrun the time cursor is never resynced (only `now+25ms` when cursor==0):
  both workers start in the past and overlap, garbled catch-up as long as the stall.
- bevy_audio 0.18 `AudioOutput` is `pub(crate)` + `OutputStream::try_default()` -> buffer size not
  configurable without a bevy_audio/cpal fork. AudioLoader stores compressed bytes; decode is lazy in-callback.
- rodio `repeat_infinite()` = `Buffered`: retains every decoded frame (bg-music-balance.mp3 320kbps 210 s
  -> ~37 MB i16 PCM).
- Dev wasm build is opt-level 3 (release is "s" + wasm-opt -Oz): dev is not slower at decoding.
- No-rebuild probe: patch `AudioBufferSourceNode.prototype.start` from the console (glue looks it up
  per call) and log `when - currentTime < 0` = underrun.
- Recommended redesign: core audio seam + Web Audio-native backend in ironhold_web (decodeAudioData SFX,
  streamed media element music), no RON change; Frank's decision pending.

Plan facts 2026-11-30 (`planning/features/web_audio_decoupling.md`, at 7ad0299):
- Bevy 0.18 feature collections `2d`, `3d` and `ui` ALL include `audio` (bevy_audio + vorbis); workspace bevy also
  enables wav/vorbis/mp3. So a Web Audio backend alone does not shrink wasm; dropping rodio/cpal needs
  `default-features = false` + feature-unification audit (rapier/egui/common_assets). Disabling `AudioPlugin` on web
  is mandatory or cpal still creates a 2nd context and its main-thread onended chain.
- web-sys `AudioContext` has `vendor_prefix = webkit`, so the glue's captured `lAudioContext` IS the web-sys
  constructor: a runner-created context goes through the play.html Proxy.
- Executor is at 16 params incl. `global_volume` + `bg_music_query`; seam frees them. No project uses per-action
  `volume:`; no spatial/entity audio exists.

Plan review 2026-11-30 (web_audio_decoupling, at 7ad0299):
- Fixed-tick plan Phase 4c moves Interpret/Execute/PostExecute into FixedUpdate and lists `audio_state`/
  `audio_volume_var`/audio as Update projections that LOSE GameplaySet membership: never park audio drains in
  `GameplaySet::PostExecute`; give them an Update-only set ordered after it.
- `DefaultPlugins.disable::<AudioPlugin>()` must be decided at plugin-group build time, so an audio factory has to run
  synchronously inside `start_app_with` (unlike `BackendFactory`, which runs lazily on backend.ron) and its success,
  not its presence, picks the route.
- `decodeAudioData` detaches the ArrayBuffer (no blob afterwards); a compressed-size decode threshold is format-blind
  (a 3-4 MB 128 kbps mp3 decodes to ~70-90 MB float32).
- Catalog-referenced largest SFX is run-grass.wav 1.9 MB; unreferenced fire-aggresive.wav is 4.3 MB.
- bevy_audio 0.18 `AudioSink::new(rodio::Sink)` is pub; a headless sink test needs rodio as a dev-dep (`Sink::new_idle`).
- Test apps (`setup_test_app`) have no AudioPlugin; GlobalVolume is inserted by hand in audio_tests.

Plan re-review 2026-11-30 (late_sound_cutoff_ms + prior art):
- `AudioState` is inserted at TWO sites in `check_project_loaded` (phase 1 ~156, phase 2 ~351); only one ProjectConfig
  loads per app lifetime. A per-project audio setting is cleaner as a resource diffed by one AudioSet system than as a
  push from the loader.
- `preload_audio_system` sits in `GameplaySet::PostExecute` (lib.rs ~312), so it rides into FixedUpdate with 4c unless moved.
- A catalog `Preload` cannot tell music keys from SFX keys (decision 2: no schema hint), so "music is never preloaded" only
  holds via the decode-size limit or a core-side scan of PlayMusicLoop keys.
- ironhold_web has no Rust gesture listener today (play.html owns pointerdown/pointerup/keydown/touchend capture).
- Safari AudioContext can report "interrupted" (not in web-sys's enum): test `== Running`, never `== Suspended`.
- iOS audioSession "playback" ignores the silent switch but interrupts other apps' audio; "ambient" mixes and obeys it.

**How to apply:** any future engine-owned audio feature (pause-suspend, AudioWorklet, mixer decoupling)
must coexist with a host-level "resume when not running" listener — see [[time-and-animation-advance]]
and the audio stutter backlog item.
