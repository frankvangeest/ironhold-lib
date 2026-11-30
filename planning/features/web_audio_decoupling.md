# Feature: Web audio decoupled from the main thread (audio seam + browser-native Web Audio backend)

_Status: Ready (task 0, the console-experiment gate, passed 2026-11-30; plan reviewed twice 2026-11-30 by system-architect and ux-gamedesigner-reviewer; decisions 1-6 answered by Frank 2026-11-30; scheduled after the fixed-tick batch (4b/4c), decision 7 answered by Frank 2026-11-30)_
_Planned at: `7ad0299` (2026-11-30)_

Backlog: `planning/backlog.md` ▸ "Web audio decoupled from the main thread". Investigation and Frank's decisions
(2026-11-30, final): `planning/investigations/audio_lag.md` ▸ Decisions. Plan-review (architect + UX) folded in
2026-11-30.

## Phases

| Phase | Backlog item | Status | Completed |
|---|---|---|---|
| v1 | Audio seam in `ironhold_core`; the Bevy route (bevy_audio/rodio) behind it; no behaviour change | Queued (gated) | — |
| v2 | Web Audio backend in `ironhold_web` (SFX decoded once, music streamed); web runner disables bevy's `AudioPlugin` | Queued (gated) | — |
| v3 | Drop bevy_audio/rodio/cpal/decoders from the wasm build (size). **Gated:** starts only after a release-build playtest of v2 passes and Frank confirms (decision 1) | Queued (gated on v2 release playtest) | — |

v1 is a pure refactor and may merge on its own; the user-visible fix is v2. v1 and v2 can be one feature branch. v3 is
its own later branch: removing the native audio stack from the web build also removes the fallback, so the new backend
must have proven itself in a release build first.

## What

Nothing changes for designers in RON: `PlaySound`, `PlayMusicLoop`, `StopMusic`, `SetVolume`, `ToggleMute`,
`SyncAudioState`, `AudioConfig` (`max_volume`, `mute_on_start`) and the `assets.ron` `audio:` entries (`path`, `volume`)
keep their meaning. In the browser, a sound that is already playing can no longer stutter, drop out or play
"doubled" when a frame takes long (pipeline compile, spawn wave, fixed-tick catch-up): playback runs on the
browser's own audio thread. Only the *start* of a new sound can still be delayed by a long frame, because game logic
runs on the main thread. Mute and volume changes now apply at once to everything playing, music and sound effects,
on web and native.

## Why

On the web, bevy_audio mixes and decodes on the main thread through cpal's two 2048-frame buffers, so any main-thread
block longer than ~46 ms underruns, and cpal's missing cursor re-sync then plays garbled audio as long as the stall
(investigation, "The web device layer"). Frank heard it in the 2026-11-26 playtest. It cannot be fixed by tuning
(option A was rejected: a fork, more SFX latency, no decoupling). Side wins: the ~37 MB rodio `Buffered` copy of a
looping track disappears on the web, and the compressed audio bytes leave the wasm heap (wasm linear memory never
shrinks, so today the 8.4 MB music file is a permanent high-water mark).

## Approach

### 1. The seam (core, `runtime/audio.rs`, new)

Mirrors the online-backend pattern (`runtime/backend.rs`: contract in core, adapter installed by the runner):

- **`AudioCommand`** (plain data, no Bevy or JS types): `Preload { entries: Vec<(key, path)> }` (the whole catalog),
  `PlaySfx { key, path, volume }`, `PlayMusic { key, path, volume }` (always looped, replaces the current track),
  `StopMusic`, `SetMasterVolume(f32)`. `volume` is the final per-sound gain (`entry.volume * action volume`, clamped),
  computed once in core; `path` is the catalog path, so no backend ever resolves a key.
- **`AudioOutbox`** resource: a FIFO `Vec<AudioCommand>`, a resource and not a `Message` (same reason as `BackendHub`:
  a message buffer drops entries while a reader is skipped). Push order = apply order, so `[StopMusic, PlayMusicLoop]`
  in one frame stays correct.
- **`AudioBackend` trait** (`fn submit(&mut self, cmd: AudioCommand)`), held in a `NonSend` **`AudioBackendSlot`**
  (a web backend owns `!Send` JS handles). No trait method for reports yet (decision 2: stays backlog item R2).
- **Installation.** `AppOptions.audio_backend: Option<AudioBackendFactory>`, an `Arc`-wrapped factory with a manual
  `Debug`, like `BackendFactory`. It returns `Result<Box<dyn AudioBackend>, String>` and receives
  `AudioBackendInit { asset_root }` (core owns the `"assets"` root in `start_app_with`; the backend never hardcodes it).
  `start_app_with` calls it **synchronously, before building `DefaultPlugins`** (`lib.rs` ~1070), because
  `.disable::<bevy::audio::AudioPlugin>()` has to be decided while the plugin group is built: on `Ok` it disables
  `AudioPlugin` (so cpal never creates its context or its `onended` chain) and installs the backend; on `Err` it
  `warn!`s and keeps the Bevy route. Installing goes through a public `install_audio_backend(&mut App, Box<dyn
  AudioBackend>)` (inserts the slot and sets **`AudioRoute::Runner`**), used by `start_app_with` and by tests
  (`setup_test_app` never calls `start_app_with`). Without it the route stays `AudioRoute::Bevy` (native runner, tests).

### 2. Who writes the outbox (all in core, all in the existing pipeline)

- `action_executor.rs`: the `PlaySound`/`PlayMusicLoop`/`StopMusic` arms push commands instead of spawning
  `AudioPlayer` entities; `SetVolume`/`ToggleMute` only change `AudioState` and write their events. The executor loses
  its `global_volume` and `bg_music_query` params (it is at 16) and gains `ResMut<AudioOutbox>`. The duplicated
  `SUPPORTED` extension check becomes one format helper in `runtime/audio.rs`, shared with `ironhold validate`; unknown
  key / unsupported format keep their `warn!` and push nothing.
- `audio_state_system`: pushes `SetMasterVolume(effective)` on any `AudioState` change (init, `mute_on_start`
  re-insert by `project_loader.rs`, `SetVolume`, `ToggleMute`). `AudioState` stays the single source of truth; the
  master volume has exactly one writer. **This plan deletes its dead `.before(GameplaySet::Interpret)` edge** (both
  `GamePlugin` copies, `lib.rs` ~149/~348) and supersedes the `BeforeFixedMainLoop` placement suggested in
  `planning/features/gameplay_fixed_tick_pipeline.md` (~line 470); update that line there.
- `preload_audio_system`: moves from `GameplaySet::PostExecute` (`lib.rs` ~312) into `AudioSet`, before the drain, and
  pushes `Preload` with every catalog entry once per **project load** (when `LoadedAssetCatalog` changes), not on every
  `scene.ready`. The catalog changes twice per load (the default empty catalog at `project_loader.rs` ~154, the filled
  one later), so an empty catalog pushes nothing. The `asset_server.load` + `LoadedAudioHandles` part moves into the
  Bevy route.
- **Backend settings.** `check_project_loaded`'s phase-2 tail (`project_loader.rs` ~351, beside the second `AudioState`
  insert; the first is at ~156) inserts a small `AudioSettings` resource from `AudioConfig` once. One system in
  `AudioSet`, ahead of the drain, pushes `AudioCommand::Configure(AudioBackendSettings { max_sound_delay_ms, ios_audio_session_type, .. })`
  when it `is_changed()`. `AudioBackendSettings` is a struct, so the iOS session type (decision 5, fixed to
  `"playback"` by core for now) and the latency hint extend it without new command variants. One app runs one `ProjectConfig`, so it is pushed once (if project switching
  is ever added, the same change detection covers it). A shared core constant `DEFAULT_MAX_SOUND_DELAY_MS = 250` is
  used by the serde default fn and by the backend's start state (before the first `Configure`).
- **The late-sound policy is core data, not web code.** `LateSoundQueue` in `runtime/audio.rs` (plain data, no JS):
  `push(now)`, `drain_ready(now)`, `should_play(delay, max_delay)`. The pre-running queue is pruned by age on every push
  and has a hard length cap (32, oldest dropped first) that also bounds a very large `max_sound_delay_ms`. The web backend
  only supplies timestamps (`performance.now()`) and plays what the policy returns, so the rule is unit-tested natively.
  Each dropped sound logs one `debug!` naming the key and how late it was (visible with `?log=debug`; not a `warn!`).

### 3. Schedule: a new Update-only `AudioSet`

`audio_state_system`, `preload_audio_system`, the settings system and both drain systems go in a new **`AudioSet` in
`Update`, ordered after `GameplaySet::PostExecute`**, never inside `PostExecute`: fixed-tick Phase 4c moves
`GameplaySet` into `FixedUpdate` (`gameplay_fixed_tick_pipeline.md` ~52, 87-88, 96), and audio is a render-rate
projection. Inside `AudioSet`: settings, `audio_state_system` and preload before the drain. `audio_volume_var_system`'s edge is unchanged. `schedule_order_tests` gets the
set.

### 4. Consumers

- **Bevy route** (core, `run_if(AudioRoute::Bevy)`): today's code moved, not rewritten: `Preload` fills
  `LoadedAudioHandles`; `PlayMusic` despawns `BackgroundMusic` (`try_despawn`) and spawns `AudioPlayer` +
  `PlaybackSettings::LOOP`; `PlaySfx` spawns `PlaybackSettings::DESPAWN`; `SetMasterVolume` writes `GlobalVolume` and
  updates the live sinks. One parity improvement: in-flight SFX get a marker and are updated too (today only music
  is), so mute silences everything on both platforms, as it will on the web.
- **Runner route** (core, `run_if(AudioRoute::Runner)`): drains into `Option<NonSendMut<AudioBackendSlot>>`.
- **Both drains always clear the outbox**, whether or not a consumer is present, so it can never grow.
- **Web backend** (`crates/ironhold_web/src/audio.rs`, web-sys; installed by `lib.rs` through `AppOptions`):
  - **Context.** One `AudioContext` created in the factory through web-sys (the glue's captured constructor, which
    `play.html` has already wrapped, so the context lands in `__ironholdAudioContexts` like cpal's did) and a master
    `GainNode` to `destination`, with an explicit `latencyHint: "interactive"`. It logs `baseLatency` and
    `outputLatency` once at `info!` (`outputLatency` feature-checked, some browsers lack it) and exposes them as
    `baseLatencyMs`/`outputLatencyMs` on `window.__ironholdAudio`. It calls `resume()` once at creation (as cpal did)
    and **never** `suspend()`/`close()`: mute and master volume are the master gain; pause does nothing to audio
    (unchanged). Every "is it running" test is `state == Running`, never `!= Suspended`: Safari also reports
    `"interrupted"`, which the web-sys enum does not know.
  - **Master gain.** First apply, or any apply while the context is not `running`: `setValueAtTime` (so a same-frame
    `mute_on_start` + `PlayMusicLoop` never fades in from full volume). Live changes while running: a ~10 ms
    `setTargetAtTime` ramp against clicks.
  - **Bytes and decode are owned by the browser, not the wasm heap.** `Preload` is a **diff by `(key, path)`**: kept
    keys are never refetched, removed keys are dropped, new keys are fetched (unsupported extensions are skipped with
    the same `warn!` native gives). Each fetch reads `Content-Length` before the body and **estimates** the decoded
    size by format (wav ~ bytes x 2.2, mp3/ogg ~ bytes x 20, at the context rate as float32; called an estimate in
    the code too, since `Content-Length` is the transfer size); under the decode limit (start ~16 MB decoded) the body
    is read and decoded with `decodeAudioData` (off the main thread) into a cached `AudioBuffer`; over it, or with no
    `Content-Length`, the fetch is aborted (`AbortController`) without buffering the body and the key decodes on first
    `PlaySfx`. (At `7ad0299` every shipped SFX is well under the limit; the largest file in `shared/audio`,
    `fire/fire-aggresive.wav` at 4.3 MB, is referenced by no project.)
    `Preload` does not know which keys are music (that is decided by the action at play time): a large music file
    exceeds the decode limit and is never decoded (`bg-music-balance.mp3` estimates at ~170 MB); a short music loop
    under the limit may be preloaded and decoded like an SFX, bounded by the limit. Classifying music keys is a
    redesign candidate.
  - **`PlaySfx`**: `AudioBufferSourceNode` -> per-sound `GainNode` -> master; starts at once. A key never preloaded is
    fetched and decoded lazily. A sound whose buffer is still decoding starts when ready, but is dropped if it is more
    than `max_sound_delay_ms` after it was requested (a stale hit or coin sound is worse than none; one value for both
    cases, decided by `LateSoundQueue::should_play`, see decisions 3, 4 and 6).
  - **`PlayMusic`**: stops and detaches the current element, then an `HTMLAudioElement` (`loop = true`, same-origin, so
    `MediaElementAudioSourceNode` is not silenced by CORS) -> gain -> master, **always from the network URL**
    (`asset_root/path`; the media element streams it), so playback never waits for a full download or decode.
    A `play()` rejected by the autoplay policy becomes "pending music", retried on the context's `statechange` to
    `running` and from a backend-owned capture-phase gesture listener (a `Closure` with the same event list as
    `play.html`: `pointerdown`, `pointerup`, `keydown`, `touchend`; registered after `play.html`'s, so it runs after
    the page has called `resume()`; inside the gesture, for Safari's transient activation). The event list is a shared
    contract, named in the `play.html` comment.
  - **Generation tokens.** One for music (bumped by every `PlayMusic`/`StopMusic`), so a late `play()` promise or a
    pending retry can never start a track that was stopped or replaced; one for the preload set, so a late decode of a
    dropped key is discarded. Async state lives in `Rc<RefCell<..>>`; **no borrow is held across an `.await`**.
  - **SFX requested while the context is not `running`** (decision 3, answered (c)): pushed into the `LateSoundQueue`
    with their request time; when the context reaches `running`, requests older than `max_sound_delay_ms` (default
    250 ms) are dropped and fresh ones play, so the sound of the click or key press that unlocks audio is heard. Music
    waits and starts on the first input. With a very large value (e.g. 60000), every sound requested before the first
    click plays at once on that click, bounded by the queue cap.
  - Async completions (fetch, decode, `play()`) come back through `wasm-bindgen-futures` (already in the lockfile) and
    only store a handle or start a node: no per-frame Rust work and no streaming callback on the main thread.
  - Errors (404, decode failure, unsupported codec) are one `warn!` per key, no retry (same as other asset loads).
  - An inspection hook `window.__ironholdAudio` (beside `__ironholdAudioContexts`) exposes counts, the music element
    and the master `GainNode`, for the browser test and for checking the loop point from devtools; it is not
    read-only (setting `currentTime` is the point). Under `?testing=1` it also exposes a recorder tap on the master
    output for the browser test.

### 5. Fit with the rest of the engine

- **Determinism / fixed tick:** audio is presentation-only, outside the simulation. The outbox is filled by the executor
  (in `Update` today; from the tick after fixed-tick Phase 4c) and drained once per frame in `AudioSet` (`Update`);
  it is not a replay input, no RNG, no clock reads. A held `SimClock` changes nothing (as today). When the
  `is_presentation_only` backlog item lands, mark the five audio actions (`PlaySound`, `PlayMusicLoop`, `StopMusic`,
  `SetVolume`, `ToggleMute`) presentation-only.
- **Crate boundaries:** core gains no web-sys and no `cfg(target_arch)` (the route is chosen by the runner passing a
  factory). `ironhold_web` gains the backend and web-sys features (`AudioContext`, `AudioContextState`, `AudioBuffer`,
  `AudioBufferSourceNode`, `AudioDestinationNode`, `AudioNode`, `AudioParam`, `GainNode`, `HtmlAudioElement`,
  `HtmlMediaElement`, `MediaElementAudioSourceNode`, `Response`, `Headers`, `AbortController`, `AbortSignal`,
  `Performance`), plus `js-sys`/`wasm-bindgen-futures`; `navigator.audioSession` (decision 5) is not in web-sys, so
  it is set through `js_sys::Reflect` after a feature check.
  `ironhold_native` is unchanged.
- **`play.html` contract kept:** the classic unlock script stays above the module import; its comments drop the cpal
  wording and state the rule as "mute and pause use the master gain, never `AudioContext.suspend()`".
- **WASM size:** v2 alone does not shrink the binary (bevy_audio, rodio, cpal and the decoders stay linked because the
  workspace `bevy` enables `wav`/`vorbis`/`mp3` and bevy's `2d`/`3d`/`ui` collections all pull `audio`); it adds a few
  KB of web-sys glue. Shrinking is v3 (decision 1).

## Tasks

- [x] **0. Gate (no build; Frank).** Done 2026-11-30, see `planning/investigations/audio_lag.md` ▸ "Experiment results
      (Frank, 2026-11-30)". E1 confirmed the coupling on a release build: a 150 ms freeze is audible, and underruns
      scale with stall length (30 ms clean; 60 ms underruns, inaudible; 150 ms -42 to -94 ms, audible). Quiet probe on
      prod (DevTools closed, ~4 min): `fpsMedian 59`, 12 underruns, worst -33 ms. Frank hears small glitches even when
      idle and finds it very sensitive to CPU throttling. Not done, optional baselines: E3 (first lap vs every lap) and
      the quiet probe on a fresh `integration` dev build.
- [ ] v1: `runtime/audio.rs` (`AudioCommand`, `AudioOutbox`, `AudioBackend`, `AudioBackendSlot`, `AudioRoute`,
      `AudioBackendFactory`, `install_audio_backend`, format helper, `AudioSettings`, `AudioBackendSettings`,
      `DEFAULT_MAX_SOUND_DELAY_MS`, `LateSoundQueue`); `AppOptions.audio_backend` (+ `start_app` default, native
      runner passes `None`); executor arms; `audio_state_system` and `preload_audio_system` moved into `AudioSet` (dead
      `.before(Interpret)` edge deleted; preload once per project load, empty catalog skipped); settings system; Bevy
      route; registration in both `GamePlugin` copies of `lib.rs`; SFX marker so master volume reaches in-flight SFX.
- [ ] v1: CLI: `cargo check -p ironhold_cli`; `ironhold validate` uses the shared format helper (unsupported
      extension), row in `docs/15_authoring_tools.md`.
- [ ] v2: `navigator.audioSession.type = "playback"` (decision 5) from `AudioBackendSettings`, feature-checked through
      `js_sys::Reflect` (Safari 16.4+; a no-op elsewhere); real-iPhone check before v2 ships, else a logged follow-up.
- [ ] v2: `ironhold_web/src/audio.rs` backend, `Cargo.toml` web-sys features (list above) and `js-sys` (for
      `navigator.audioSession` via `Reflect`, decision 5), wiring in `ironhold_web/src/lib.rs`; `latencyHint`,
      latency logging and the `__ironholdAudio` latency fields.
- [ ] v2: backend-owned gesture listener (`Closure`, same event list as `play.html`, registered after it) retrying
      pending music inside the gesture.
- [ ] v2: `play.html` comment update (contract wording, the shared gesture event list; no behaviour change).
- [ ] v2: playtest aid (step 3): `SetVolume(25/50/100)` and `ToggleMute` buttons in `primitive_world`'s `pause` overlay
      (music plays there), so volume and mute can be heard against running music; optionally a `Label` bound to
      `audio_volume_percent` beside them. RON only, `ron_lint` covers it.
- [ ] v2: the maximum sound delay (decisions 3, 4 and 6), one value for "queued before audio runs" and "decoded or
      downloaded late":
  - [ ] schema: `max_sound_delay_ms: u32` on `AudioConfig` (`schema/project.rs`), plain serde default from
        `DEFAULT_MAX_SOUND_DELAY_MS` through a default fn also used by the hand-written `impl Default`; no `Option`, no
        sentinel. Doc comment: a sound that would start more than this many ms after it was requested is skipped;
        `0` skips anything late at all; browser-only.
  - [ ] plumbing: `AudioSettings` inserted at `check_project_loaded`'s phase-2 tail; the settings system pushes
        `AudioCommand::Configure(AudioBackendSettings { .. })` on change; the Bevy route ignores it.
  - [ ] `ironhold validate --strict`: advisory `max_sound_delay_large` above 2000 ms ("a burst of old sounds can play
        at the player's first click; use 250 unless you need more"), emitted through the CLI warning path, **not**
        `ProjectConfig::validate()` (that one is a hard error, `validate.rs` ~2128); the bound is a shared core
        constant. The runtime uses the value as written and logs one `warn!` at load when it is above the bound. Row
        in the `--strict` advisory table of `docs/15_authoring_tools.md` (~197-228).
  - [ ] docs: see the Docs list (`AudioConfig` section, the project-fields defaults line, "Sound in the browser").
  - [ ] tests: native unit tests of `LateSoundQueue` (249/250/251 ms, `0` skips any late sound, a 60000 ms value
        bounded by the 32-entry cap, decode-late vs queued-late); the fake backend receives `Configure` with the configured
        value at project load and the default when the field is omitted; a parse test of an `AudioConfig` with and
        without the field plus `ron_validation` show every existing project still loads (only `3rd_person_game_demo`
        has an `audio:` block; no shipped project needs changing); a CLI test for `max_sound_delay_large`.
- [ ] **Before v1/v2 code: CPU-throttle baseline** on the current build (see Tests, "CPU-throttle run"): record the
      underrun count and worst lateness at 4x and 6x in this plan.
- [ ] Tests (see below).
- [ ] Docs (see below).
- [ ] **v3 gate:** v2 has passed a release-build playtest (step 13) and Frank has confirmed. Only then: v3 on its own
      branch, starting with `cargo tree -e features -i bevy_audio --target wasm32-unknown-unknown`; Cargo feature
      gating of every `bevy::audio` use in core; measure the release `.wasm` size before and after; if it needs forks
      or patches, log it as its own backlog item instead (decision 1).
- [ ] Backlog: when v2 ships, close "Looping music keeps its whole decoded copy" for the web half only (native still
      has it), mark "cpal webaudio never re-syncs" as moot unless v2 is reverted, and add the redesign candidates below.

### Tests

- **Native seam tests in `audio_tests.rs`** (Bevy route): the existing tests keep passing unchanged in meaning
  (`AudioPlayer` spawned, volume composition, `BackgroundMusic` replace/stop, `GlobalVolume` on `SetVolume`/`ToggleMute`,
  preload handles). Mute reaching an in-flight SFX: either a real sink (`AudioSink::new(rodio::Sink::new_idle().0)`,
  `rodio` as a dev-dependency) or, if that is awkward, assert the update system's query covers the SFX marker.
- **Fake backend** (`RecordingAudioBackend` in `tests/support`, installed with `install_audio_backend`):
  `PlaySound` -> one `PlaySfx` with `entry.volume * action volume`; unknown key and unsupported extension -> no
  command; `[StopMusic, PlayMusicLoop]` in one frame -> commands in that order; `SetVolume`/`ToggleMute`/`AudioState`
  re-insert (`mute_on_start`) -> `SetMasterVolume(effective)` the same frame; project load -> one `Preload` with every
  catalog entry, a second `scene.ready` -> none; on this route no `AudioPlayer` entity and no `AudioSource` load ever
  happens; the outbox is empty after every frame on both routes. This also covers "mute mid-swing" (an in-flight SFX
  follows the master) for the web route.
- `schedule_order_tests` stays green with `AudioSet`.
- **Playwright (`test_web.py`, test 6 extended):** (a) exactly **one** AudioContext is recorded (catches a forgotten
  `AudioPlugin` disable); (b) on `primitive_world` (`&scene=scenes/main.scene.ron`), after one click: music element
  playing, and an E0-style probe (`add_init_script`, `when == 0` counted as "now") sees no `AudioBufferSourceNode.start`
  chain while idle (cpal's ~21.5/s is gone); (c) under `?testing=1`, record the master output through the
  `__ironholdAudio` recorder tap across a 150 ms main-thread busy loop and assert no silent gap > 20 ms. First check that
  headless `--mute-audio` still renders the graph into the tap; if (c) proves unreliable headless, keep (a)+(b), run
  (c) in `--real-gpu` mode, and say so in `docs/dev/browser_tests.md`.

- **CPU-throttle run (acceptance test, manual or Playwright).** Throttle the CPU 4x and 6x (Edge/Chrome DevTools >
  Performance > CPU, or Playwright through CDP `Emulation.setCPUThrottlingRate`) on `primitive_world` with music
  playing, stand still for 60 s and walk the pond loop once, with the investigation's **quiet probe** (start lead times
  recorded into arrays, no console output, DevTools closed while measuring).
  - **Baseline, before v2** (current cpal path): record underrun count and worst lateness at 4x and 6x here.
  - **After v2**: no audible glitch at 4x; note the measured numbers here. The cpal probe no longer applies (the new
    backend starts one `AudioBufferSourceNode` per sound and plays music from a media element, with no streaming
    chain to be late), so measure on the new path instead: (1) per sound, compare `context.currentTime` at the actual
    `start()` with the requested time, through the `__ironholdAudio` hook (count of sounds started late or skipped by
    `max_sound_delay_ms`, worst lateness), and (2) for continuity, the `?testing=1` recorder tap on the master output:
    no silent gap > 20 ms while music plays. A Playwright version reuses test 6's tap setup.

Baseline (fill in before v2): 4x: underruns __, worst __ ms; 6x: underruns __, worst __ ms.
After v2 (fill in): 4x: late/skipped __, worst __ ms, tap gaps __; 6x: same.

### Docs

- `docs/20_data_formats.md`:
  - "Sound in the browser": playback no longer stutters on slow frames; mute and volume changes apply at once to
    everything playing; only `PlayMusicLoop` streams, so a long ambience played with `PlaySound` is fully decoded into
    memory; the loop-gap text, verbatim: "In the browser, music loops through the browser's media player, which can
    leave a very short silence at the loop point (most noticeable with mp3). There is no seamless-loop option yet.";
    the narrowed sentence about sounds before the first input (decision 3): "sounds triggered before the player's
    first click or key press are skipped, except the one that click or key press itself triggers; music waits and
    starts then" (plus `max_sound_delay_ms`, decisions 4 and 6); the second late case in plain words: "a sound that is
    still downloading when it is triggered plays when it arrives, or is skipped if that would start it more than
    `max_sound_delay_ms` late"; `0` skips anything late at all; to let everything play, set a large value such as
    `60000`, and then every sound requested before the first click plays at once on that click (up to 32). Do not promise music start on Safari until it has been checked.
  - Loop-seam advice (UX, verbatim intent): "If the loop seam is audible, a WAV export avoids mp3's added silence but
    is about 10x larger, so use it only for short loops; trim silence at both ends." Never recommend leading silence
    (the Unity "1024 samples" tip does not apply to a media element and would add ~23 ms per loop) and never promise
    that a WAV loops gaplessly.
  - "Audio format recommendations" (~1988-1998): rewrite to wav for SFX, mp3 for music, ogg works but test it in
    Safari (decoding there is unconfirmed); drop "avoid mp3" and the first-play decode-delay claim. The clause
    "(and a loader error if it is preloaded)" (~1996) goes away: the web route skips unsupported extensions at
    preload with the same `warn!` native gives, so the warnings match on both.
  - The `assets.ron` example (~1589): `bg_music` to an `.mp3` path.
  - The project-fields table row for `audio` (~118): the defaults list gains `max_sound_delay_ms: 250`.
  - The `AudioConfig` section (~4822-4836): widen the intro beyond "volume" (volume, mute, and how the browser treats
    late sounds), add the table row, and show the field with a comment in the example block.
- `docs/15_authoring_tools.md`: ~246 (`inspect audio` "the format 20_data_formats.md recommends for music" is no
  longer OGG); ~281 tip: one clause on `window.__ironholdAudio` (an inspection hook) for checking music state and
  latency; the format-check row; the `max_sound_delay_large` row in the `--strict` advisory table (~197-228).
- `docs/STATUS.md`: one line: browser audio no longer depends on the frame rate.
- `docs/30_runtime_events_and_logic.md` ~192: drop "(entity despawns on completion)" from `PlaySound`.
- `docs/dev/10_architecture.md`: the audio seam (outbox, routes, `AudioSet`, why the web backend is in the runner).
- `docs/dev/browser_tests.md` ▸ Web Audio unlock: cpal wording replaced, `__ironholdAudio` hook, the new assertions.
- `crates/ironhold_core/src/runtime/scene_manager/CLAUDE.md` ▸ "Audio preloading": handles only on the Bevy route,
  preload per project load.
- `crates/ironhold_core/src/runtime/CLAUDE.md`: a short "Audio seam (`audio.rs`)" section (one writer of the master
  volume; `AudioSet` stays in `Update`; never `suspend()`; no `Message` for audio commands).

### Playtest mapping (step 8; verified by grep at `7ad0299`)

Music plays only in `primitive_world` (`scene.ready:main`, `state_machine.ron:18`) and in `3rd_person_game_demo`'s
`main` scene; `3rd_person_game_demo`'s menu states run `StopMusic` on entry (`state_machine.ron:86`) and its
`SetVolume` buttons exist only in the `options` state, so volume and mute are checked against running music in
`primitive_world`'s pause overlay (the step-3 aid above).

| Engine path | Project, where | What to do |
|---|---|---|
| Pending music (`PlayMusicLoop` before the first gesture) | `play.html?project=primitive_world&scene=scenes/main.scene.ron`, fresh tab | Silent until the first click; music starts on that click. |
| Decoupling | `primitive_world`, `main` | Walk the pond loop 3x with DevTools open: no stutter (compare with the gate run). Console: `const t=performance.now(); while(performance.now()-t<150){}`: music continues cleanly. |
| `PlaySound` (several keys) | `primitive_world`, `main` | Jump (`jump`), coin (`collect_coin`), goblin hit/growl, take damage (`player_pain`), miss (`swing_miss`). |
| Pause keeps music; `SetVolume`/`ToggleMute` live | `primitive_world`, `pause` overlay | Music keeps playing while paused; volume buttons step it audibly; mute silences, unmute restores. |
| `StopMusic` | `primitive_world`, game over | Die: music stops; Retry: restarts. |
| `mute_on_start`, `SyncAudioState` | `3rd_person_game_demo`, start menu -> main | Starts muted (no fade-in burst); unmute in main: music audible. |
| Unlock interplay, first-click sound | `quick_scene`, fresh tab | The first click is on Ping: its click sound is heard (decision 3 (c)). |
| One context | `entity_logic_demo`, fresh tab | Silent until the first click, then `score` sounds play; `__ironholdAudioContexts.length === 1`. |
| Native parity | `cargo run -p ironhold_native -- --project primitive_world` | Same music/SFX/stop/pause-overlay volume behaviour. |
| CPU throttle | `primitive_world`, `main`, DevTools Performance CPU 4x then 6x | Music playing: stand still 60 s, then walk the pond loop: no audible glitch at 4x (6x noted, not required); record the hook/tap numbers in the Tests section. |
| Loop point | `primitive_world` | Devtools: `__ironholdAudio.music.currentTime = 205`, listen across the loop: a very short gap is expected; a click or a doubled section is a fail. |

Mute reaching an in-flight SFX and the per-action `volume:` (used by no project) are covered by the fake-backend tests.

## Risks and mitigations

- **mp3 loop gap** (media element loop + encoder padding): accepted, documented; gapless short loops are a redesign
  candidate (investigation decision 2 chose the media element).
- **Media-element autoplay**: `play()` before activation rejects; "pending music" retried on `statechange` and inside
  the backend's own gesture listener. Safari's rules differ (transient vs sticky activation); verify once on Safari before
  calling v2 done, or log it.
- **Two AudioContexts** if `AudioPlugin` is not disabled: Playwright assertion (a).
- **Decoded SFX memory**: float32 at the context rate; bounded per key by the estimated-decoded-size limit; ~4-6 MB for
  `primitive_world`'s set. A large music file is over the limit and never decoded; a short music loop under the limit
  can be preloaded and decoded like an SFX (bounded by the limit) until music keys are classified (redesign candidate).
- **The size estimate can be wrong** (`Content-Length` is the transfer size; compression ratios vary): it only decides
  eager vs lazy decode, never correctness, and a missing header means lazy.
- **Safari's `"interrupted"` state** (phone call, Siri): not in the web-sys enum; every running test is `== Running`, so
  sounds are queued under the policy rather than started into a dead context.
- **Stale or stopped playback from async completions**: generation tokens (music, preload set); `max_sound_delay_ms`
  for late SFX.
- **Slow resume drops the unlocking sound** (decision 3 (c) is a timing rule): if `resume()` takes longer than
  `max_sound_delay_ms`, the first click's own sound is dropped too. Watch it in the `quick_scene` playtest row; a
  designer can widen it with `max_sound_delay_ms` (decisions 4 and 6).
- **iOS session type** (decision 5): `"playback"` ignores the silent switch and pauses the player's own music; checked
  on a real iPhone before v2 ships, or logged as a follow-up.
- **Behaviour drift between routes** (volume, replace/stop, mute of in-flight sounds): both routes consume the same
  commands with the volume computed in core; the fake-backend tests pin the command stream; the playtest covers both.
- **Entity-attached / spatial audio**: none exists today, so nothing to port; a future spatial feature maps onto
  `PannerNode` behind the same seam.
- **Fades**: none exist today; master changes ramp on the web while running and are instant on native (inaudible
  difference). Music ducking (backlog) would add a fade command to the seam.
- **Schedule drift under fixed-tick 4c**: `AudioSet` is in `Update` by construction; `schedule_order_tests` pins it.
- **Scope of the seam**: prior art (Godot 4.3's web "Sample" playback mode, Unity's split of web audio from its native
  mixer) confirms the shape, a native mixer plus a browser-native web path behind one seam. But this path has no
  DSP or effects: on the web any future effect (reverb, filters, buses) is a Web Audio node graph, not a port of a
  native mixer effect.

## Redesign candidates (separate backlog items, not this plan)

- Retire the `play.html` constructor Proxy once the runner owns the only AudioContext (makes unlock follow-up R1 simpler:
  the runner resumes its own context on gesture).
- Gapless short loops (decoded-buffer loop for small loop files).
- One audio engine on both platforms. On the web this is blocked by wasm threads plus COOP/COEP headers (which
  GitHub Pages cannot serve) while the demo is hosted there, not only by the Bevy 0.19 upgrade.
- Audio channels / volume buses (existing backlog item; maps onto `GainNode`s behind the seam).
- Streamed non-music loops (long ambience through the media-element path instead of a full decode).
- `ironhold validate` checks for browser audio risks: `.ogg` (Safari), an SFX over the decode limit, unsupported
  extension (the last one ships in v1).
- The `audio.unlocked` event (unlock follow-up R2): stays its existing backlog item (decision 2).
- Classify music keys for `Preload` (scan `PlayMusicLoop` keys in the FSM and behaviors at project load) or a stream
  hint, so a short music loop is never decoded and a long ambience can stream.
- Web effects and buses as Web Audio node graphs behind the seam.
- `AudioConfig.ios_audio_session` field (decision 5 option (d)), only if a game ever needs `"ambient"` behaviour.
- A per-project "browser behaviour" doc subsection (unlock, late sounds, loop seam, Safari) instead of scattered notes.

## Open questions

1. **WASM size: drop the native audio stack from the web build (v3)?** **Answered 2026-11-30 (Frank): yes, but only
   after v2 has proven itself:** v3 starts after a release-build playtest of v2 passes and Frank confirms (gate in the
   Phases table and Tasks). Shape as recommended: workspace `bevy` with `default-features = false` and an explicit
   feature list without `audio`/`wav`/`vorbis`/`mp3`; a core Cargo feature (not a `cfg(target_arch)`) gates every
   `bevy::audio` use in core (`LoadedAudioHandles`, `BackgroundMusic`, the Bevy route, the `audio_tests`/support
   registrations), enabled by `ironhold_native` and the tests. Time-boxed: start with the `cargo tree` measurement; if
   it needs forks or patches, log it as its own backlog item instead.
2. **Fold the `audio.unlocked` event (unlock follow-up R2) into this plan?** **Answered 2026-11-30 (Frank): no**, it
   stays backlog item R2. Nothing already built needs redoing: the existing unlock in `play.html` (resume on the first
   gesture, shipped 2026-11-30) is page-level and keeps working with the new backend, because the backend creates its
   context through the constructor the Proxy wraps; what does not exist yet is an engine-visible `audio.unlocked`
   event for RON.
3. **Sound effects requested before audio is running (the first click or key press).** **Answered 2026-11-30 (Frank):
   (c), age-based drop:** when the context reaches `running`, requests older than ~250 ms are dropped and fresh ones
   play (so the unlocking click's own sound is heard); music waits and starts on the first input. Options considered:
   (a) plain drop while not running (rejected by both reviewers: silences the first interaction); (b) drop only before
   any user activation (architect); (c) age-based drop (UX). Whether the ~250 ms is configurable is decision 4.
4. **Make the late-sound limit (~250 ms) configurable in RON?** **Answered 2026-11-30 (Frank): (b)**, a project-level
   field on `AudioConfig`, browser-only, one value for both late cases (queued before the context runs; decoded or
   downloaded late). Named and typed by decision 6: `max_sound_delay_ms: u32`, default 250. Options considered:
   (a) a fixed constant in code (no knob for the slow-resume risk); (b) the project field (data-driven, cheap in 0.x,
   still parses in every project because the field has a default); (c) a per-action field on `PlaySound` (wrong
   granularity for a browser-unlock artefact). Tasks under v2.
5. **iOS silent switch: which `navigator.audioSession.type` does the web backend set?** **Answered 2026-11-30 (Frank):
   (a) `"playback"`**, set in v2 through `AudioBackendSettings`, feature-checked via `js_sys::Reflect`; a real-iPhone
   check before v2 ships, or a logged follow-up if no iPhone is available by then. Option (d), a project field
   `AudioConfig.ios_audio_session`, is a backlog candidate. Options considered: (a) `"playback"` (SFX and music behave
   alike and are audible like a video; ignores the silent switch, pauses the player's own music); (b) `"ambient"`
   (respects the switch; silent with it on, may look broken); (c) leave `"auto"` (inconsistent "music plays, SFX
   silent" state possible); (d) the project field (data-driven; untestable niche, scope creep). Both reviewers
   recommended (a).
6. **The "never skip late sounds" value of the field.** **Answered 2026-11-30 (Frank): rename instead of a sentinel.**
   The field is `max_sound_delay_ms: u32` (plain serde default, `DEFAULT_MAX_SOUND_DELAY_MS = 250`): a sound that would
   start more than this many ms after it was requested is skipped; `0` skips anything that is late at all, which is
   what the name says. There is no "never skip" value: a designer who wants everything to play sets a large value such
   as `60000` (documented), and the 32-entry queue cap still bounds the burst; `ironhold validate --strict` warns above
   2000 ms (`max_sound_delay_large`). Options considered before the rename: (a) an optional field where `None` meant
   "never skip" and an omitted field meant 250 (UX's preference; it needed the three-state parse `InputMapDef` uses,
   because `implicit_some` reads an omitted field and a written `None` the same); (b) zero as the "never skip"
   sentinel, documented twice (the opposite of what a designer reads into `0`). The rename removes the need for both.
7. **When to schedule this plan, given the gate result (modest effect at 59 fps, but glitches while idle and under CPU
   load)?** **Answered 2026-11-30 (Frank): option 1**, the plan stays Ready and is scheduled right after the fixed-tick
   batch (4b/4c); the fixed-tick work stays first. Options considered: (1) Ready, right after the fixed-tick batch;
   (2) start now, ahead of or in parallel with the fixed-tick batch (faster fix, but competes with it for the single
   cargo slot and touches the same `lib.rs` schedule); (3) defer or drop the plan and fix the frame stalls first (goes
   after the pipeline-compile hitches, but leaves audio coupled to the main thread; the coupling is confirmed and
   reproduces while idle and under CPU load).

## Acceptance criteria

- Given `primitive_world` in the browser with music playing and the CPU throttled 4x, when the player stands still and
  walks the pond loop, then there is no audible glitch, and the measured numbers (baseline before v2, new path after)
  are recorded in this plan.
- Given `primitive_world` in the browser with music playing, when the main thread is blocked for 150 ms, then music and
  playing SFX continue without a gap or doubled playback (dev and release builds).
- Given a direct visit to `primitive_world`'s `main` scene, when the player clicks once, then `PlayMusicLoop` from
  `scene.ready` starts, exactly one AudioContext exists, and later key presses never stop audio.
- Given `ToggleMute`/`SetVolume`/`mute_on_start`, then music and in-flight SFX follow the effective volume on web and
  native, a muted start never plays a burst at full volume, and `audio.muted`/`audio.unmuted`/`audio.volume_changed`
  and `audio_volume_percent` behave as before.
- Given `StopMusic` or a second `PlayMusicLoop` (including a late `play()` promise), then exactly one or zero tracks
  play, on both platforms; music keeps playing through a scene load that does not run `StopMusic`.
- Given the native runner, then audio behaves as before the change (existing `audio_tests` green).
- Only the playtest-aid buttons in `primitive_world`'s pause overlay change under `assets/projects/`; `ironhold
  validate` reports nothing new for shipped projects.
