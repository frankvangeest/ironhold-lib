# Investigation: audio lags while moving in `primitive_world` (WASM)

Investigated at: `7ad0299` (2026-11-30), `integration`, by `system-architect`. No code changed.
Backlog item: `planning/backlog.md` ▸ "Frame/audio stutter worsens on camera movement (WASM release)".

## Symptoms

- Frank, 2026-11-26 (Phase 4a playtest, WASM **dev** build, `inspector` on): audio starts to
  stutter / lag while the player moves in `primitive_world`. Expectation: audio must not be
  hampered by frame hitches or other main-thread work.
- The backlog item already records frame stalls in the **release** build of the same project that
  get worse when the camera moves (suspected: synchronous WebGPU pipeline creation when new
  mesh + material combinations enter the frustum).
- The web audio unlock (`play.html`) only resumes the context once; it is not involved.

## Files read

- `Cargo.toml` (workspace bevy features `wav`, `vorbis`, `mp3`; `[profile.dev]` opt-level 3 +
  debug-assertions + overflow-checks + debuginfo; `[profile.release]` opt-level `"s"`, thin LTO,
  codegen-units 1), `crates/ironhold_web/Cargo.toml` (release `wasm-opt -Oz`, `inspector`, `webgpu`),
  `crates/ironhold_core/Cargo.toml`, `Cargo.lock` (bevy_audio 0.18.0, rodio 0.20.1, cpal 0.15.3,
  symphonia 0.5.5, lewton 0.10.2, hound 3.5.1).
- `crates/ironhold_core/src/runtime/scene_manager/action_executor.rs` (`PlaySound`,
  `PlayMusicLoop`, `StopMusic`, `SetVolume`, `ToggleMute`), `runtime/scene_manager/mod.rs`
  (`AudioState`, `audio_state_system`, `LoadedAudioHandles`),
  `runtime/scene_manager/scene_loader.rs` (`preload_audio_system`), `lib.rs` (registration,
  `action_trace!`), `runtime/scene_manager/entity_fsm_interpreter.rs` (per-transition `info!`),
  `crates/ironhold_web/src/lib.rs` (`?log=`).
- Registry sources: `cpal-0.15.3/src/host/webaudio/mod.rs`, `rodio-0.20.1/src/stream.rs`,
  `rodio-0.20.1/src/source/{repeat,buffered}.rs`, `rodio-0.20.1/src/sink.rs`,
  `bevy_audio-0.18.0/src/{audio_output,audio_source,lib}.rs`, `bevy_audio-0.18.0/Cargo.toml`.
- `assets/projects/primitive_world/{assets.ron,logic/state_machine.ron,behaviors/*.ron,scenes/main.scene.ron}`,
  `assets/shared/audio/bg-music-balance.mp3` (header only), `docs/dev/70_profiling.md`,
  `docs/dev/browser_tests.md`, `planning/investigations/fixed_timestep_max_delta.md`.

## How audio works today

### Pipeline (identical on native and web, up to the device layer)

1. RON: `PlayMusicLoop(key: "bg_music")` at scene start (`primitive_world/logic/state_machine.ron:18`),
   event-driven `PlaySound(...)` for jump, coins, NPC greet, goblin hits. **No footstep or other
   per-step movement sound exists in `primitive_world`** (no `walk` key in its `assets.ron`).
2. `action_executor_system` (Update) spawns an entity with `AudioPlayer<AudioSource>` +
   `PlaybackSettings::LOOP` (music, tagged `BackgroundMusic`) or `PlaybackSettings::DESPAWN` (SFX).
   Paths come from `LoadedAssetCatalog` (no hardcoding).
3. `preload_audio_system` loads every catalog audio file on `scene.ready`. Bevy's `AudioLoader`
   only stores the **compressed bytes** (`AudioSource { bytes: Arc<[u8]> }`); nothing is decoded at
   load time.
4. `bevy_audio::play_queued_audio_system` (PostUpdate) creates a rodio `Sink`, calls
   `AudioSource::decoder()` = `rodio::Decoder::new(Cursor::new(bytes))` (format probe on the main
   thread, cheap) and appends it; looping music becomes `decoder.repeat_infinite()`.
5. **Decoding and mixing happen lazily, inside the device callback**: rodio's `DynamicMixer`
   pulls samples from every sink, which pulls from each `Decoder` (symphonia for mp3, lewton for
   ogg, hound for wav), with sample-rate conversion and the 5 ms `periodic_access` control polling.

### The web device layer (the part that couples audio to frame time)

- `AudioOutput` (bevy_audio, `pub(crate)`) calls `rodio::OutputStream::try_default()`, which uses
  `default_output_config()` -> `BufferSize::Default`. **The engine cannot change the buffer size:**
  the resource is crate-private, so this needs a bevy_audio patch or replacing `AudioPlugin`.
- cpal 0.15.3 webaudio host (`src/host/webaudio/mod.rs`):
  - `DEFAULT_BUFFER_SIZE = 2048` frames; the context is created at 44 100 Hz -> **46.4 ms per buffer**.
  - Exactly **two** `AudioBufferSourceNode` "workers" (double buffering). Each node's `onended`
    closure runs on the **main thread**, calls rodio's data callback (decode + mix of 2048 frames),
    copies into an `AudioBuffer`, and schedules a new node at the time cursor.
  - Consequence: when node A ends, node B is already playing its 46 ms. A's `onended` must run
    before B ends, i.e. **the main thread may block for at most ~46 ms** (minus dispatch delay)
    before the output runs dry. `onended` is an ordinary task: it cannot interrupt a running
    rAF frame (Bevy's `app.update()`), so any frame or task longer than ~46 ms underruns.
  - **cpal bug that makes it sound worse:** after an underrun the cursor is never resynchronised
    to `currentTime` (it only uses `now + 25 ms` while the cursor is still 0). Both workers then
    `start()` in the past, which plays them immediately and **on top of each other**, and the
    cursor advances 2 buffers per 1 buffer of real time. A stall of S ms is therefore followed by
    about S ms of doubled, garbled playback before it settles: the "stutter then lag" Frank hears.
- So on WASM, **mixing and decoding run on the main thread, interleaved with Bevy frames**. On
  native, cpal calls the same rodio callback on its own OS audio thread, which a slow frame does
  not stall: this is a WASM-only design problem.

### Side findings (not the lag, but worth logging)

- `bg-music-balance.mp3`: 8.4 MB, 320 kbps, 44.1 kHz stereo, ~210 s, Xing header.
  `repeat_infinite()` wraps the decoder in rodio `Buffered`, which keeps **every decoded frame**
  of the first pass in a linked list so it can replay. That is ~37 MB of i16 PCM (210 s x 44 100 x
  2 ch x 2 B) plus per-frame `Arc`/`Mutex` overhead, growing in the wasm heap during the first
  3.5 minutes (on native too). Memory, not frame time.
- The fixed-tick catch-up (`fixed_timestep_max_delta.md`): a stall is followed by a frame that
  runs several `FixedUpdate` ticks, which can itself exceed 46 ms and cause a second underrun.

## Hypotheses ranked

| # | Hypothesis | Evidence | Likelihood | Cheap to test? |
|---|---|---|---|---|
| H1 | Long main-thread tasks from **synchronous WebGPU pipeline creation** when new mesh / material / shadow variants enter the view while moving | Mechanism above (46 ms budget vs 100-2000 ms pipeline creation, `wasm_pitfalls`); backlog reports the same stall in release, worse on camera movement; first-lap-only signature expected | **High** | Yes, E1-E3 (no rebuild) |
| H2 | **Steady heavy frames** while moving (dev build: `inspector`/egui pass, debug-assertions; DevTools open: every `info!` is a `console.log` + `performance.mark`; NPC entity-FSM transitions log at `info!` as goblins react to the player; animation clip changes) push frame time near or past 46 ms | 46 ms is only ~3 frames at 60 Hz, so any 25-45 ms frame eats most of the margin; DevTools-open logging is costly | Medium | Yes, E3/E4 |
| H3 | **GPU back-pressure**: GPU-bound frames (shadows re-rendered as the camera moves) block the main thread in present / `getCurrentTexture` | Plausible on integrated GPUs; shows in DevTools as long GPU waits, not script | Medium-low | Yes, E2 (Performance panel) |
| H4 | **mp3 decode cost in the callback** (symphonia on the main thread) | Real but small: ~2 mp3 packets per 2048-frame callback, sub-millisecond in optimised code; it is the same while standing still, so it cannot explain a movement-only symptom | Low | Yes, E1 |
| H5 | **Per-sound churn** (new entity + `Sink` + `Decoder::new` probe per `PlaySound`) | No footsteps in `primitive_world`; sounds are event-driven and rare (jump, coin, greet) | Low | Only if glitches line up with sound triggers (E2) |
| H6 | `GlobalVolume` / `audio_state_system` | Early-returns unless `AudioState` changed; never touches running sinks | Very low | Not needed |

Not a cause: decode-on-first-play stalls (bytes are preloaded; decoding is streamed, not done
upfront), the web audio unlock, and dev-build decoding speed (see below).

## Experiments

All of E1-E5 need **no rebuild**: paste into the DevTools console of the running page
(`play.html?project=primitive_world`), click once so audio is running, then play.

**E0 - probe snippet (paste first, used by E1-E5).** wasm-bindgen glue looks up
`AudioBufferSourceNode.prototype.start` on every call, so patching it at runtime works:

```js
window.__au = { starts: 0, under: 0, minLeadMs: 1e9 };
const __origStart = AudioBufferSourceNode.prototype.start;
AudioBufferSourceNode.prototype.start = function (when = 0, ...rest) {
  const leadMs = (when - this.context.currentTime) * 1000;
  __au.starts++; __au.minLeadMs = Math.min(__au.minLeadMs, leadMs);
  if (leadMs < 0) { __au.under++; console.warn(`audio underrun: scheduled ${leadMs.toFixed(1)} ms in the past`); }
  return __origStart.call(this, when, ...rest);
};
new PerformanceObserver(list => list.getEntries().forEach(e => {
  if (e.duration > 40) console.warn(`long frame ${e.duration.toFixed(0)} ms`, e.scripts?.map(s => s.sourceFunctionName || s.invoker).slice(0, 3));
})).observe({ type: 'long-animation-frame', buffered: false });   // Chrome 123+; fall back to type: 'longtask'
```

Healthy steady state: about 21.5 `start` calls per second, lead around 40-46 ms, zero underruns.
`console.table(__au)` prints the counters.

1. **E1 - prove the coupling and the threshold (2 minutes).** Stand still with music playing and
   block the main thread for a set time:
   `const t = performance.now(); while (performance.now() - t < 30) {}` then 60, then 150.
   Expected: 30 ms is clean; 60 ms gives an underrun warning and an audible glitch; 150 ms gives a
   gap followed by ~150 ms of doubled audio. A positive result confirms the design problem
   independent of what causes the long frames in practice.
2. **E2 - correlate while moving.** Walk around for 30 s. Every `audio underrun` warning should
   be preceded by a `long frame` warning of more than ~46 ms. For attribution, record the same
   walk in DevTools > Performance: the dev build has debuginfo, so wasm frames carry Rust function
   names; long tasks inside `createRenderPipeline` / wgpu pipeline creation confirm H1, long GPU
   waits in present point to H3, long script frames in Bevy systems point to H2.
3. **E3 - first lap vs every lap.** Walk the same loop (around the pond and back) three times.
   Glitches only on the first lap = pipeline compilation (H1, one-time cost per variant).
   Glitches on every lap = steady frame cost (H2/H3).
4. **E4 - logging and DevTools.** Repeat E3 with DevTools closed (keep only the counters, read
   `__au` afterwards by reopening), and with `&log=ironhold_core=warn` added to the URL. Fewer
   underruns = logging overhead is part of H2.
5. **E5 - dev vs release (the cheapest separation).** Run E0 + E1 + E3 on the live GitHub Pages
   build (`main` is a release build; its audio path, cpal/rodio, is identical to `integration`)
   and on the local dev build. Underruns in both = design problem, not dev-build cost.
6. **E6 (needs a code change, only if Frank wants a fix-before-redesign data point).** Patch cpal
   `DEFAULT_BUFFER_SIZE` to 8192 via `[patch.crates-io]` in a throwaway branch and repeat E3:
   fewer glitches but up to ~370 ms SFX latency would show the buffer-size route is a trade-off,
   not a fix. Not recommended unless E1-E5 are inconclusive.

### Dev vs release (question 3)

- A WASM dev build here is **not slower at decoding**: `[profile.dev]` and
  `[profile.dev.package."*"]` are opt-level 3, while release is opt-level `"s"` + `wasm-opt -Oz`
  (size-tuned, if anything slower code). Debug-assertions and overflow-checks add a few percent;
  debuginfo only enlarges the module.
- What does make dev frames heavier is the **`inspector` feature** (bevy_egui runs a context pass
  every frame) and, in playtests, DevTools being open with `info!` logging.
- The release build was already reported to stutter (backlog title), so the coupling is a
  **design problem**; the dev build only makes it easier to trigger. E5 confirms this without any
  build.

## Redesign options

The goal "audio is not affected by frame hitches" means: once a sound is playing, no main-thread
stall can interrupt it. Only the **start** of a new sound may be delayed by a stall (it is
triggered from game logic, which runs on the main thread anyway).

### A. Larger cpal buffer + cursor resync (patch bevy_audio/cpal)

- Pros: smallest code change; keeps one audio path on all platforms.
- Cons: does **not** decouple, only widens the margin. Pipeline stalls of 100-2000 ms still
  glitch. Every extra ms of margin is extra SFX latency (8192 frames = 186 ms per buffer, up to
  ~370 ms from trigger to sound; jump and hit sounds would feel late). `AudioOutput` is
  `pub(crate)`, so it needs a `[patch.crates-io]` fork of bevy_audio and/or cpal, a maintenance
  burden across the Bevy 0.19 upgrade.
- Impact: designers none; effort S; risk low-medium (fork drift); WASM size unchanged.
- Verdict: no, beyond an optional diagnostic (E6).

### B. Web Audio-native playback behind an engine audio seam (recommended)

On web, let the browser do the audio: `AudioContext.decodeAudioData` (async, decoded off the main
thread by the browser) into `AudioBuffer`s for SFX, played via `AudioBufferSourceNode` ->
per-sound `GainNode` -> master `GainNode`; music via a streamed `HTMLAudioElement` with `loop`
routed through `MediaElementAudioSourceNode` into the same master gain. Once started, all of it
runs on the browser's audio rendering thread: **a main-thread stall cannot underrun it.**

Shape:
- `ironhold_core` gets a small platform-agnostic seam: an `AudioCommand` message (or trait
  resource) with `PlaySfx { key, volume }`, `PlayMusic { key, volume, looped }`, `StopMusic`,
  `SetMasterVolume`, plus `Preload { keys }`. The executor arms that today build `AudioPlayer`
  entities, `audio_state_system` and `preload_audio_system` emit these instead. The audio
  touchpoints are already small (`action_executor.rs` 5 arms, `mod.rs` 2 items, one preload system).
- Native backend (in core or `ironhold_native`): today's bevy_audio/rodio code, unchanged in
  behaviour (native already mixes on its own audio thread).
- Web backend in **`ironhold_web`** (web-sys), so core stays platform-agnostic. It owns the
  `AudioContext`, which also solves the unlock follow-ups cleanly: resume on gesture from the
  runner, and emit an `audio.unlocked` event (backlog "Web audio unlock follow-ups" R1/R2) without
  the `play.html` constructor proxy.
- Pros: real decoupling; browser-native decoders (faster, no symphonia/lewton/hound/rodio/cpal in
  the web binary, so **WASM size goes down**, likely several hundred KB); no COOP/COEP; works on
  GitHub Pages as is; future buses / sound zones / spatial audio map onto `GainNode` /
  `PannerNode` (pairs with the "Audio channels" and "Sound zones" backlog items); no per-callback
  Rust work on the main thread at all; fixes the 37 MB `Buffered` music retention on web.
- Cons: two backends to keep behaviourally equal (volume curve, mute, loop, stop-on-scene-change);
  `decodeAudioData` holds float32 PCM (a 1 s stereo SFX is ~350 KB, fine; music must stream, see
  decision 2); format support follows the browser (mp3/wav everywhere, Ogg Vorbis on Safari needs
  verification); media-element looping can leave a small gap for mp3 (encoder padding).
- Impact: designers **no RON change** (same `PlaySound` / `PlayMusicLoop` / `SetVolume` /
  `ToggleMute`; music vs SFX is already expressed by which action is used); effort M (~3-5 days:
  seam + both backends + tests); risk medium (new web-sys surface, behaviour parity), mitigated
  by a recording fake backend in `audio_tests.rs` and a browser test using the E0 probe idea;
  determinism none (audio is presentation-only, which fits the `is_presentation_only` backlog
  rule); WASM size smaller.

### C. AudioWorklet fed from the main thread (rodio still mixes on the main thread)

- Variant C1 with `SharedArrayBuffer` ring buffer: needs cross-origin isolation (COOP/COEP
  headers). GitHub Pages cannot set headers, so it needs a service-worker shim
  (`coi-serviceworker`) that reloads the page and can break third-party embeds; the dev server and
  the future Forgejo Pages host need the same.
- Variant C2 with `postMessage` chunks: no isolation needed.
- Both only buy a bigger, steadier buffer: rodio still decodes and mixes on the main thread, so a
  stall longer than the ring (and every ms of ring is SFX latency) still glitches. Same trade-off
  as A at higher effort (M).
- Verdict: no.

### D. Mixing in a worker (separate audio wasm module, or wasm threads)

- Bevy 0.18 on wasm is single-threaded; wasm threads need atomics + nightly `build-std` + COOP/COEP.
  A separate small Rust audio crate compiled to its own wasm, running rodio-like mixing in a
  Worker or directly inside an AudioWorklet, receiving commands by `postMessage`, would decouple
  fully and keep one Rust mixer for both platforms.
- Cons: a second wasm artifact and build step, asset bytes copied to the worker, its own unlock
  and lifecycle handling, harder debugging; effort L; risk high.
- Verdict: not now. Only worth it if Ironhold ever needs sample-accurate Rust DSP on web; the
  seam from B keeps this door open.

### E. Fix the stalls only (pipeline warmup)

- Needed anyway for the **visual** hitch (separate half of the backlog item), but it cannot meet
  "audio is never hampered by frame work": any future slow frame (asset decode, big spawn wave,
  fixed-tick catch-up) brings the glitch back. Complementary to B, not a substitute.

## Recommendation

1. Run E0 + E1 + E3 + E5 first (no build, ~15 minutes). Expected outcome: E1 confirms the
   ~46 ms coupling, E3 shows first-lap glitches (pipeline compilation), E5 shows the same in release.
2. Adopt **option B** as a feature (`planning/features/web_audio_backend.md`): core audio seam,
   native backend = current bevy_audio path, web backend = Web Audio in `ironhold_web`, music
   streamed via a media element, SFX as decoded buffers. No RON change. Fold in the unlock
   follow-ups R1/R2 (`audio.unlocked`), since the web backend owns the context.
3. Keep the pipeline-warmup work (option E) as the visual half of the existing backlog item; split
   that item into "visual hitch" and "audio decoupling" so each can be closed on its own.
4. Do **not** patch cpal/bevy_audio as an interim step (option A): it is a fork for a partial fix.
   If B cannot be scheduled soon, the smaller first step is B's seam + web SFX/music without
   preload-by-scene or spatial support, with buses/zones as later phases.
5. Log the side findings: the rodio `Buffered` music retention (~37 MB for this track) and the cpal
   cursor non-resync (an upstream issue/PR candidate for cpal's webaudio host if A is ever chosen).

## Open questions for Frank

1. **Direction for decoupling.**
   - (a) B: Web Audio-native backend behind a core audio seam. Pros: real decoupling, smaller
     WASM, no COOP/COEP, path to buses/zones/spatial, owns the context for the unlock event.
     Cons: two backends, parity tests needed. Impact: designers none; effort M; risk medium.
   - (b) A: patch cpal/bevy_audio buffer size + resync. Pros: tiny. Cons: not a decoupling, adds
     SFX latency, fork maintenance. Effort S.
   - (c) C: AudioWorklet ring buffer. Cons: still main-thread mixing; SAB variant needs COOP/COEP
     that GitHub Pages cannot serve. Effort M.
   - (d) D: worker-based Rust mixer. Pros: full decoupling with one mixer. Cons: second wasm
     artifact, effort L, high risk.
   - (e) E only: fix stalls. Cons: does not meet the goal.
   - **Recommendation: (a).**
2. **Music on web: streamed media element or decoded buffer?**
   - (a) Streamed `HTMLAudioElement` + `MediaElementAudioSourceNode` for `PlayMusicLoop`. Pros:
     small memory, starts before fully downloaded. Cons: loop point may have a small gap for mp3.
   - (b) Decoded `AudioBuffer` with `loop = true`. Pros: gapless. Cons: ~74 MB float32 for this
     3.5-minute track, decode time at scene start.
   - (c) Designer flag `stream: true/false` on the `assets.ron` audio entry. Pros: control per
     track. Cons: a new schema field designers must understand; not needed yet.
   - **Recommendation: (a), chosen by action (music streams, SFX decode), no schema field; add
     (c) later only if a gapless-loop need appears.**
3. **Where the web backend lives.** (a) `ironhold_web` (keeps the core rule, mirrors how the
   runner already owns browser concerns); (b) core under `cfg(target_arch = "wasm32")` (one crate,
   but breaks "no platform-specific code in core"). **Recommendation: (a).**
4. **Native audio.** (a) Keep bevy_audio/rodio behind the seam (native is not affected);
   (b) move both platforms to one new engine now (e.g. a firewheel-based crate; web support and
   Bevy 0.19 status unverified). **Recommendation: (a)**; revisit with the Bevy 0.19 upgrade.
5. **Interim fix before B ships.** (a) None, run the experiments and schedule B; (b) the cpal
   buffer patch. **Recommendation: (a).**
6. **Backlog hygiene.** Split the existing item into "visual pipeline-compile hitch" (option E)
   and "web audio decoupling" (option B), and add the `Buffered` music retention as its own small
   item? **Recommendation: yes.**

## Decisions (answered by Frank 2026-11-30: "agreed with recommendations")

1. Decoupling: (a) browser-native Web Audio behind a core audio seam.
2. Web music: (a) streamed media element, chosen by action (music streams, SFX decode); no schema field.
3. Location: (a) `ironhold_web`.
4. Native: (a) keep bevy_audio/rodio behind the seam.
5. Interim: (a) none. Run the console experiment (E1, E3, E5) first; the plan starts only if it confirms the ~46 ms coupling.
6. Backlog: split done 2026-11-30 (pipeline-compile hitch, web audio decoupling, music retention, cpal re-sync upstream report).

Safari question, looked up 2026-11-30: the project ships 90 `.wav` and 1 `.mp3` and no `.ogg`, and Safari decodes
wav and mp3 everywhere, so this does not block the plan. Ogg Vorbis in Safari is documented as supported from
18.4/19 (WWDC25 "What's new in Safari and WebKit") but the `decodeAudioData` behaviour is not confirmed; it only
matters if designers add `.ogg` files, so the plan records it as a doc caveat, not a task.

## Prior art: how other WASM/Bevy apps keep audio from lagging

Added 2026-11-30 (after the decisions above), at Frank's request. This is web research only: no code was changed and
nothing was built. Each date is either the source's own date or the date the page was read (2026-11-30). "Unverified"
marks a claim that none of the sources in the table confirm.

| Engine / library | How web playback works | Survives a main-thread stall? | Needs COOP/COEP? | Source |
|---|---|---|---|---|
| bevy_audio 0.18 (rodio + cpal `webaudio` host) | Rust mixes inside `onended`/`setTimeout` callbacks on the main thread, with a 2048-frame double buffer | No (fails above about 40-46 ms) | No | This investigation. The cpal 0.18.2 `webaudio` host still defaults to 2048 frames and sets its cursor only while the cursor is 0, so upgrading cpal does not fix this ([docs.rs](https://docs.rs/crate/cpal/latest/source/src/host/webaudio/mod.rs), read 2026-11-30) |
| Another Bevy/Rust project ("wenilla" PR #36) | Replaced cpal's web host with its own Web Audio scheduler: 1024-frame chunks, an adaptive lead of 80-350 ms, and a re-sync after an underrun | Mostly: 1-2 underruns per forced 120-250 ms stall. Latency is 80 ms steady and up to 350 ms | No | [PR #36](https://github.com/Arnesen/wenilla/pull/36), merged 2026-10-22. It measured cpal independently: "~40 ms queued (28-45 ms), never resynced". Only the login screen was measured; Firefox and Safari were not tested |
| bevy_kira_audio / kira 0.12.6 | kira's `Renderer::process` runs inside the cpal output callback, and on wasm kira uses `cpal::default_host()` | No, by inference: it uses the same cpal `webaudio` host. The README only says "supports web builds" | No | [kira cpal wasm backend](https://docs.rs/crate/kira/latest/source/src/backend/cpal/wasm.rs), [README](https://raw.githubusercontent.com/NiklasEi/bevy_kira_audio/main/README.md) (both read 2026-11-30). Unverified: whether kira enables cpal's `audioworklet` feature anywhere |
| bevy_seedling / Firewheel (`web_audio` feature, off by default) | Runs the Firewheel graph on the browser's audio thread through wasm multi-threading | Yes | **Yes**. It also needs nightly `build-std` and `+atomics`, supports stereo only, and `credentialless` COEP may fail on Safari | [firewheel-web-audio 0.6](https://docs.rs/firewheel-web-audio), [bevy_seedling docs](https://docs.rs/bevy_seedling/latest/bevy_seedling/) (0.9, read 2026-11-30). Unverified: whether its default wasm build falls back to cpal `webaudio` |
| cpal `audioworklet` host (0.17+) | Runs the callback in an AudioWorklet | Yes | **Yes**. It needs atomics, nightly `-Zbuild-std` and SharedArrayBuffer | [cpal 0.18.2 README/docs](https://docs.rs/crate/cpal/latest) |
| Bevy itself | The 0.19 release post (2026-06-19) has no audio changes. The Better Audio working group plans to make Firewheel Bevy's default engine; it had not shipped as of that post | n/a | n/a | [Bevy 0.19](https://bevy.org/news/bevy-0-19/), [Firewheel README](https://github.com/BillyDM/firewheel). Note: the bevy_kira_audio and bevy_seedling pages now list Bevy 0.20 (not checked further) |
| Godot 4.3+ web export | The default playback type is **Sample**. The AudioServer leaves samples out of its own mix and the web driver plays them as Web Audio nodes: one node chain per sample and a GainNode per bus | Yes | No (only the optional threaded **Stream** mode needs them) | [Progress report: Web export in 4.3](https://godotengine.org/article/progress-report-web-export-in-4-3/) (2024-05-15) says "Audio rendering is tied with the frame rate", which made single-threaded builds "unplayable". Samples became the fix because nothing workable was found in an AudioWorklet without shared memory. [Exporting for the Web](https://docs.godotengine.org/en/stable/tutorials/export/exporting_for_web.html) (4.7 docs): Sample mode supports no AudioEffects and no procedural audio |
| Unity Web (WebGL) | Browser Web Audio does playback and mixing, because FMOD needs threads. Clips are decoded with `decodeAudioData`. *Decompress On Load* plays through an `AudioBufferSourceNode` (SFX), *Compressed In Memory* through a `MediaElementSourceNode` (music) | Yes | No | [Unity 6 Web audio manual](https://docs.unity.com/en-us/engine/6000.0/manual/platform-specific/webgl/develop/audio) (read 2026-11-30). This is the same split as decision 2 |
| quad-snd (macroquad) | The README says "for WebAudio all the playback and mixing is based on Audio nodes" | Yes | No | [quad-snd README](https://github.com/not-fl3/quad-snd) |
| Phaser 3/4, Howler.js | Phaser decodes with `decodeAudioData` and plays the buffers, with HTML5 Audio as a fallback. Howler uses Web Audio by default and `html5: true` for large files and streaming | Yes | No | [Phaser WebAudioSoundManager](https://docs.phaser.io/api-documentation/class/sound-webaudiosoundmanager), [howler on npm](https://npmjs.com/package/howler), [Mozilla Hacks 2013](https://hacks.mozilla.org/2013/02/simplifying-audio-in-the-browser/) |
| Tone.js | Plays through Web Audio nodes. Its event scheduler looks 0.1 s ahead and by default its clock runs in a Web Worker, so a main-thread stall does not delay scheduling | Yes, for events already scheduled | No | [Tone.js Context source](https://unpkg.com/tone@15.1.8/Tone/core/context/Context.ts) |

### Web platform facts that bear on the plan

- `AudioContext({ latencyHint })` defaults to `"interactive"`, the lowest latency that does not glitch. The browser
  may ignore the hint, so read `baseLatency` afterwards. A newer `renderSizeHint` option exists, defaulting to 128
  frames ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/AudioContext/AudioContext)). With node-based playback
  the hint only sets the output buffer of the browser's audio thread; it does not change how long the main thread
  may stall.
- GitHub Pages still cannot set COOP/COEP headers. The request ([community #13309](https://github.com/orgs/community/discussions/13309),
  opened 2022-03-23) is still open, and its last comment is from 2026-10-25. A 2023-07-10 reply says custom headers
  would support this, with "No ETA". The `coi-serviceworker` workaround reloads the page once; one user reported
  (anecdotally) that it stopped working in August 2025 ([coi-serviceworker](https://www.github.com/gzuidhof/coi-serviceworker)).
- iOS Safari: the default audio session is `ambient`, so **the ringer/silent switch mutes Web Audio but not
  `<audio>`/`<video>` elements**. The documented fix is `navigator.audioSession.type = "playback"` (Safari-only, so
  feature-detect it) ([MDN AudioSession.type](https://developer.mozilla.org/docs/Web/API/AudioSession/type),
  [WebKit bug 237322](https://bugs.webkit.org/show_bug.cgi?id=237322)). Unity documents the same symptom: Decompress
  On Load clips are silent on iOS in Silent Mode. Unverified: whether a media element routed through a
  `MediaElementAudioSourceNode` follows the element's rule or the context's.
- Loop gaps: Unity documents that encoders change roughly the first 1024 samples, which makes loops glitch. Its
  advice is to use WAV with at least 1024 samples of leading silence and a `smpl` loop point (Unity manual above).

### Findings against options A-E and the decided direction

1. **The decided direction (B) is what other web engines already do.** Every non-Bevy web engine surveyed (Godot by
   default since 4.3, Unity, quad-snd, Phaser, Howler) hands playback to Web Audio nodes instead of mixing on the main
   thread. Unity uses exactly the plan's split: a buffer source for SFX and a media element for music. Godot moved to
   B for the reason this investigation found ("audio rendering is tied with the frame rate").
2. **Option A has prior art, and it confirms the verdict.** The wenilla PR is a careful version of option A
   (adaptive lead, re-sync, pooled buffers). It still underruns on 120-250 ms stalls and costs 80-350 ms of latency.
3. **No ready-made Bevy crate fixes this on GitHub Pages.** bevy_kira_audio uses the same cpal `webaudio` host
   (inferred from its source). bevy_seedling's web backend and cpal's `audioworklet` host both need wasm threads,
   COOP/COEP and nightly Rust, and GitHub Pages cannot send those headers (options C1 and D). Bevy 0.19 shipped no
   audio change. This supports decision 4 (keep bevy_audio on native). The "one engine on both platforms" redesign
   candidate stays a later item: even if Firewheel becomes Bevy's default, no source confirms it can run on the web
   without threads, so the seam stays useful.
4. **Godot's trade-off is the one Ironhold accepts.** With node-based playback there is no custom DSP and no effects
   on the web. Later effects can map onto Web Audio nodes (as Godot's buses do) or need option D; nothing in the plan
   blocks either.

### Findings that should change or extend `planning/features/web_audio_decoupling.md` (not edited here)

- **F1 (new risk, Safari/iOS):** on an iPhone with the silent switch on, SFX (Web Audio) will be silent while music
  (a media element) may still play, which is the reverse of what players expect. Add this to the plan's Risks and to
  its Safari check. There are two ways to handle it:
  - set `navigator.audioSession.type = "playback"` when the API exists. This is one feature-detected line in the web
    backend, and all game audio then plays through the silent switch, as media apps do.
  - accept the `ambient` default and document it.

  Frank needs to choose. Either way it has to be verified on a real iPhone, including the unverified case of a media
  element routed through the context.
- **F2 (docs tip):** the plan's mp3 loop-gap doc text could add Unity's documented workaround: export loops as WAV,
  or keep mp3 only for long music where a short gap is acceptable. This does not change decision 2.
- **F3 (optional):** create the context with an explicit `latencyHint: "interactive"` (already the default) and log
  `baseLatency` once at `info!`, so playtest reports show the real output latency. Cosmetic; no behaviour change.
- **F4 (redesign-candidate wording):** "One audio engine on both platforms" should say that, on the web, it is blocked
  by wasm threads and COOP/COEP (Firewheel, cpal `audioworklet`) for as long as the demo is on GitHub Pages, not only
  by the Bevy 0.19 upgrade.
- Nothing found challenges decisions 1-5.

## Experiment results (Frank, 2026-11-30)

Environment: Edge on Windows. "Prod" = live GitHub Pages build (`main` at `2e869aa`, release, still has the campfire
info-log spam). The "local" run served the tracked `pkg/` (same engine as prod, not a fresh dev build).

- **E1 (freeze the main thread while standing still), prod and local, same result.** 30 ms: no audible effect.
  60 ms: underruns logged (-82/-36 ms local, about -4 ms on prod), nothing audible. 150 ms: underruns of -94/-48/-51 ms
  (local) and -77/-42/-45 ms (prod), audible glitch. Coupling confirmed on a release build; short gaps are inaudible
  under the music, the audible threshold is around 90-100 ms of lateness.
- **Noisy probe, DevTools open (both builds):** steady 50-90 ms frames even standing still, with 12-28k hidden console
  messages (info-level spam); one 317 ms frame during play with underruns up to -230 ms. Not representative: DevTools
  plus a console flood plus a probe that prints are the load.
- **Quiet probe, DevTools closed, prod, about 4 minutes of play (5142 audio starts):** `underruns 12, worstUnderMs -33,
  longFrames 104 (>50 ms), medianLongFrame 56, worstFrame 91, fpsMedian 59`. Roughly one frame in nine over 50 ms caused
  an underrun; no audible glitch on three laps round the pond.
- **Frank's listening notes:** glitches were heard in earlier sessions, and small glitches are still heard on prod even
  when standing still; he judges it very sensitive to CPU throttling. Consistent with a 46 ms main-thread buffer where
  any frame near or over 46 ms underruns.
- **Not done:** E3 (first lap vs every lap), E4 (log filter comparison), the quiet probe on a fresh `integration` dev
  build, and a CPU-throttled run (DevTools Performance, CPU 4x/6x), which would make the glitches reproducible and is the
  proposed acceptance test for the web audio plan.

Gate verdict (task 0 of `planning/features/web_audio_decoupling.md`): the main-thread coupling is confirmed on a release
build. The size of the user-visible effect under normal conditions is modest (59 fps, small underruns), but it
reproduces while idle and under CPU load, so the plan stays valid; its priority is Frank's decision.
