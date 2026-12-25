# Feature: Beta 0.5 completion, replay capture and playback, determinism harness (umbrella plan)

_Status: In Progress (P2 Done 2026-12-07, `2094fa0`; the other phases Queued). Plan-review rounds 1-4 done; Frank answered every decision 2026-12-06/07; both round-4 reviewers said Ready, their text fixes are folded in_
_Planned at: `1207e83` (2026-12-06)_

Umbrella for the open items of the roadmap's "Beta 0.5, Deterministic Tick + Replay" (`docs/dev/50_roadmap_and_milestones.md`). Frank, 2026-12-06: finish Beta 0.5 **including the cross-platform harness**, bump the beta, then the web-audio refactor (`web_audio_decoupling.md`), then `/release`, then networking. Each phase below is its own branch, plan section and `/ship-feature` run; this file holds the shared design and the order.

## What

A designer or tester can **record a play session to a file and play it back**, and the engine can prove the replay reproduces the same gameplay: the same events, the same actions, the same per-tick state digest, on native and in the browser. "The same inputs give the same gameplay events; visuals and load timing can differ per machine."

**What a replay is (command sourcing, not event sourcing).** The file stores what the players *did* (a typed per-tick `SimCommand`: a device frame of button edges, level samples, aim, UI choices, joins) and the engine **re-simulates** to get the state. It does not store state changes. The only stored facts about state are the checkpoint hashes (the expected digest), which is how a replay detects that this build or this content no longer reproduces the recording. Executed actions and gameplay events are derivable from the run and are used only to diagnose a divergence, never replayed. This is the same shape a lockstep network layer sends, so the entry type is meant to become the network message.

## Why

The fixed tick is done (64 Hz, the whole gameplay pipeline in `FixedUpdate`, D1-D5 order work). What is missing is the evidence and the tooling multiplayer needs: a recorded command stream, a state digest the engine owns (today it lives in `tests/support/determinism.rs`), a seeded RNG, and a measured answer to "does Rapier plus `glam` stay bit-identical across native and WASM" (`deterministic_fixed_timestep.md` v2, never run).

## What exists (verified at `1207e83`)

- `SimInput` (`runtime/sim_input.rs`): latched edges (keys, pad buttons per pad `Entity`, mouse with capture flag, slot clicks, `TargetClick`, the `AimSample` level). **Not the whole command stream** (see "Gaps").
- `tests/support/determinism.rs`: the D5 recorder keyed by `(SimTick, control_seq)`; FNV-1a, floats as `to_bits`, no `Entity` ids. Test-only; formats `Action`s with `{:?}`; puts `SceneReadyWatermark` message counts in the digest.
- `AppRunMode {Live, Static}` (today named `RunMode`, `lib.rs:69-103`) and `AppOptions` (`start_app_with`, `lib.rs:1060`): the run-mode seam. Replay extends it; no second `ReplayMode` resource. It is renamed `AppRunMode` because `schema::player::RunMode` already exists.
- `SimTick`, `SimActive`, `SimClock`/`PauseHold`, `SceneReadyWatermark`, `ExecutedActionLog`, `det_math` (libm trig for known sites).
- No `rand` use in `ironhold_core`; `docs/dev/40` plans a `ChaCha8Rng` resource.
- All RON is loaded through core's own `schema/ron_loader.rs` (`ImplicitRonLoader`). `bevy_common_assets` is a dependency that nothing uses (cleanup item below).
- R2 (merged `1207e83`): the lowest-free `player_index` and `cmp_player` ties exist, but `PlayerIndex` is still the local seat, not a session key.

## Gaps (review rounds 1-2; each becomes a task)

1. **Look is frame-rate dependent in `Update`:** every use of `orbit_speed` is multiplied by the frame time: orbit camera yaw and pitch (`camera.rs:228-229`), party camera yaw and pitch (`:462-463`) and the player rotation (`:282`); first-person yaw is written at `:684-688`. FirstPerson and flycam `sensitivity` are already true radians per pixel. Player yaw becomes a per-slot look level accumulated in capture and applied in the tick; camera pitch stays presentation. See "Look and yaw" (Decision R3-1).
2. **The tick reads hardware:** `gamepad_bind_system` and `input_translator_system` read live `Gamepad` entities through `BoundGamepad(Entity)`. Device binding moves into capture; the sim sees device frames keyed by a capture-assigned `PadToken`, never an `Entity`.
3. **Capture writes UI-mode state and payloads the tick reads:** `LoadedInventoryUi.assign_mode` (`bar_assign.rs`), `menu_action`, `assign_handoff`, `PendingJoinGamepad`, `cursor.lock_lost`. The command stream is **everything capture writes**; a guard test enforces it (P3a-1).
4. **`SimTick` has a machine-dependent boot offset:** `FixedUpdate` runs during `LoadingProject`/`LoadingScene`. The clock is held from boot (`PauseHold::Loading`) until the first scene is ready, so tick 1 is the first in-game tick everywhere.
5. **Asset timing reaches the sim:** behaviours (`resolve_pending_behaviors_system`), the terrain collider task (`terrain.rs:88-137`), the terrain-deferred player spawn, dialogues (`action_executor.rs:1225`, loaded lazily on `StartDialogue`), and Replace loads (the old world keeps ticking until the new asset loads).
6. **Inspector in the tick:** `input_translator_system` returns early under `InspectorEnabled`; forced off in playback.
7. **Backend:** replies and the `Time<Real>` "now" in `backend.rs` are inputs; in playback the adapter is replaced by the log and sends nothing.
8. **A player has no stable session identity.** The log needs a per-player key that survives the seat redesign; `SpawnId` (`{prefab}_{counter}` for hot joins) does not (Decision 1).

Closed risks (round 2): model-load timing is not a sim risk (`GameplayHidden` is set only by `SetEntityVisible`, picker decisions are recorded as `TargetClick`/`AimSample`). A `?scene=` deep-link boot starts with nothing carried over, so its recording is self-consistent.

## Phases (order = ship order)

| # | Phase | Size | Depends on |
|---|---|---|---|
| P2 **(Done, `2094fa0`, 2026-12-07)** | Engine-owned state digest: promote D5's recorder digest into `runtime/sim_digest.rs`, opt-in, streaming FNV (no `String` rows per tick; rows only in verbose/bisect mode via a `DigestSink`), **logic lane** (events, actions, FSM, variables, inventories, spawn registry) and **physics lane** (transform and velocity bits), per-section sub-hashes; derived "ready stamped" row instead of watermark message counts; velocities added | M | none |
| S1a | **Player seat redesign, internal half** (pulled forward, Decision R2-1 = C): `PlayerIndex` splits into a unique session `PlayerSlot` and a machine-local `LocalSeat` behind R2's accessor (renamed so it does not collide with the `PlayerSlot` type); absorbs R2 follow-ups (1) lowest free seat that has an entry, (2) one "can another player join?" predicate, (5) deferred despawns counted in the lowest-free rule. **Its own plan file** (`planning/features/player_seat_redesign_s1.md`, S1a and S1b) and its own plan-review before any code | L | none (may run parallel to P2) |
| S1b | **Seat redesign, designer half** (S1b-0 `.project.ron` parse-hang fix, S1b-2 camera layout to the scene, then S1b-1; see `player_seat_redesign_s1.md`): project `seat_inputs:`, scene `seats:` (open seats only), numbering from 1, `p1`..`p4` (one spelling), `seat:` replacing `owner_player`; the `validate` checks; `local_coop_demo` migration; `docs/20` "Players and seats", `docs/15` rows | L | S1a |
| P3a-1 | Device routing into capture: the `SimCommand` enum (**types only, no serde**), device frames keyed by `PadToken`, pad connect/disconnect as explicit commands, `InputMap` stays in the tick and routes to slots; the graph-access guard test | L | P2, S1a, S1b |
| P3a-2 | Look in the tick: fixed-point per-slot look level, `orbit_sensitivity` migration of orbit, party and player yaw together (Decision R3-1), presentation applies the unconsumed remainder, quantised stick axes; `docs/20` row corrected | M | P3a-1 |
| P3a-3 | Small items: document Shift+Tab reverse-cycle in `docs/20` first, then the latch; inspector off in playback; aim order | S | P3a-1 |
| P3b-1 | Boot hold: `PauseHold::Loading` from boot until the first scene is ready, never raising `game.paused`; engine-owned loading overlay on `Time<Real>`; `Failed`/timeout handling; checkpoint 0 = "the digest at release" | M | P2 |
| P3b-2 | Readiness: sim assets (behaviours, state machines, dialogues) preloaded at project load; the hold is one derived predicate "any sim asset pending" (boot, on-demand and Replace share it); backlog R-c; mid-session Replace hold (Decision R2-2); gameplay presses during a hold are dropped (Decision R3-2); **docs/30** scene-lifecycle update | M-L | P3b-1, P3a-1 |
| P4a-1 | `SimRng` (`ChaCha8Rng`, `rand_chacha` `default-features = false`, `determinism_lint` bans `thread_rng`/`from_entropy`, seed from the header) | S | P2 |
| P4a-2 | Format and framing, `schema::replay::parse`, serde on `SimCommand`, `ironhold replay info` header print (CLI, with a docs/15 section), content hashing; `ron_lint`/`validate`/asset scans route `.replay.ron` through `parse()` | M | P3a |
| P4a-3 | **In-memory recorder** (capture to typed `SimCommand` entries), player (`AppOptions.replay: AssetPath \| Bytes`, web-safe), checkpoint compare, first-divergence report, `AppRunMode::Replay`, the `RunMode` to `AppRunMode` rename | L | P4a-1, P4a-2, P3b-2 |
| P6 | Cross-platform harness (`deterministic_fixed_timestep.md` v2): a replay recorded by a native test, played on native and WASM Chrome and Firefox (dev and release), faster than real time, `#debug-state` channel for Playwright; first answer to native vs WASM; the `scalar-math` experiment. P6 runs only replays its own tests record; the `/release` gate over every project's `replays/` folder comes in P7 | L | P4a-3 |
| P4b | Always-on capture with the cap, `play.html` top bar, Save/Load replay, result banner, **playback controls** (Back to live, Pause and speed, Replay again; the bar is forced on during a replay; recording and Save are off during a replay), native `--record`/`--replay`/`--rebase`, `?replay=`, `?record=0`; golden-replay home, `validate --strict` stale warning; first designer page `docs/35_replays_and_determinism.md` (outline below); **the stale designer "replay not built" lines move here** (`docs/00_overview.md:91`, `docs/30:226,674,700-701`, `docs/STATUS.md:20`) | L | P4a-3 |
| P5 | Snapshot/restore stub: serialise the digest's fields, restore into a freshly loaded copy of the same scene; success criterion "the digest is equal immediately after restore" (continuation equality is out of scope, logged as rollback groundwork) | S-M | P2 |
| P7 | `replay_demo` project (`/new-project`), golden replay, `docs/dev/40` rewrite (its overclaims at :109 and :218), the one owner of the release-gate update: the harness runs in `/release` steps 12-13 and feature step 7, over the golden replays of **every project's `replays/` folder** (a stale one blocks `/release`; docs/35 says so) | M | P4b, P6 |

After P7: mark Beta 0.5 complete in the roadmap, `STATUS.md` and README. The beta bump is a docs-only commit on `integration` and carries the roadmap's "Breaking changes in this milestone" paragraph in designer terms (seats table replaces `player_index`/`owner_player`; the Tab Shift modifier is latched; `orbit_speed` is renamed `orbit_sensitivity`, now radians per pixel (about 0.007, old value divided by about 60), and look is frame-rate independent; `gamepad_index` meaning; scene loads now freeze the world until ready without raising `game.paused`, and gameplay presses during a load are dropped).

Each phase that changes designer-visible behaviour updates the matching `docs/20`/`docs/15` text in its own branch (Decision 7), not at the bump.

## Approach

### Seat identity (S1, Decision R2-1)
The replay and the future network message key every per-player entry by the engine-internal unique `PlayerSlot`, never by `SpawnId` or `Entity`. S1 is done in full first (as S1a then S1b, both before P3a-1) because the identity half alone would leave the designer surface (`player_index`, `owner_player`) inconsistent with the log. The S1 plan covers: how it relates to R2's accessor and `cmp_player`/`lowest_free_index`, the `local_coop_demo` migration, and a hot join taking the lowest free slot. P2's digest and P5's snapshot reach player rows only through the one accessor. S1a adds one digest row (`Section::Player`: the `PlayerSlot`, reserved slots included; `LocalSeat` is never hashed) and bumps `DIGEST_FORMAT_VERSION`; S1a does not change the replay key, P3a-1 owns that switch.

### What a `SimCommand` is (P3a-1 types, P4a-2 serde)
A **per-tick device frame**: key and mouse edges and levels, per-pad data under a capture-assigned `PadToken` (connect and disconnect are explicit commands, because `gamepad_index` seeding needs the pad order in the tick), UI choices captured at the hit-test, the backend reply and `Time<Real>` "now". The keyboard is shared between seats in `local_coop_demo`, so a raw key edge belongs to no seat; `InputMap` stays in the tick and routes frames to slots. Per-slot logical intents (the network-ideal shape) is a redesign candidate (XL). Stick axes are quantised at capture.

- **Join is a press plus the joining `PadToken`** (today's `PendingJoinGamepad`). The `PlayerSlot` is a simulation output (the executor computes the lowest free slot, and a join is reached through RON rules), so it is derived in the tick; the log may store it only as an expected-value check. **Leave** has no producer until hot-leave v2 and is a reserved variant.
- **Look is a capture-decided per-slot level** (like `AimSample`), not a raw device frame: which slot the mouse drives depends on `CameraTargets`, the `character_rotate_button` level and the first-person camera, all capture-side facts.

**Guard test** (P3a-1), beside `fixed_update_systems_do_not_read_visibility`: every resource a `CaptureSet` system writes is on an allow-list mapped to a `SimCommand` variant; no `FixedUpdate` system accesses `ButtonInput`, `Gamepad`, mouse motion, `Window` or `Camera`.

### Replay format (P4a-2)
- Extension `.replay.ron`. A pure core function `schema::replay::parse(bytes: &[u8]) -> (ReplayFile, Option<Truncation>)` is the only parser; the asset loader (`ImplicitRonLoader` style, not `bevy_common_assets`) and the CLI call it. It reads the version first, parses the header strictly, then each entry line on its own; a cut-off file yields the entries up to the last full line plus a `Truncation` note. `deny_unknown_fields`.
- **Framing:** a `version` line, then `header: (...)`, then `entries: [` with one `(...),` entry per line and a closing `]`. A complete file is one valid RON document; the line-wise parser also handles a truncated one. `.replay.ron` files are skipped by `ron_lint` and the general RON scans, and read through `parse()` by `validate` and `watch`.
- **Header** is real RON, `header: (...)`, in human units (recorded date, duration in seconds and ticks, engine build id as git hash plus dirty flag, project id, start scene, tick rate, `rng_seed`, one content hash per file, optional `note:`), under one `// generated by Ironhold, only note: may be edited` comment line (Decision 4). Entries follow, one per line.
- **Content hash** per RON file and the heightmap image bytes (terrain height is sim input): FNV-1a over the bytes **with `\r` removed** (no `.gitattributes`; a CRLF checkout must equal what GitHub Pages serves). The CLI can reproduce it without Bevy. Comment-only edits count as changes; a rebase handles them. The `replays/` folder is excluded (Decision 3).
- **Entries** stamped `(SimTick, control_seq)`; floats that are inputs (look deltas) stored as bit patterns, delta-encoded per tick; control-tick entries are delivered one per recorded control tick because gated systems do not run there.
- **Checkpoints:** the digest hash every `N` ticks (default 64), at the end, and checkpoint 0 = the digest at release; per-section sub-hashes; playback reports the first divergent checkpoint (time, tick, lane, section) and can re-run in verbose mode to name the row.
- **Quit (note from `pause_main_menu_web_quit`, D9, 2026-12-25):** the header should record `QuitSupport` (native and web runs differ in what `Quit` does) and playback never writes `AppExit`, whatever the recorded actions say. No code until P4a-2.
- Core has **no file I/O**: it reads through the `AssetServer` or from bytes (`AppOptions.replay: AssetPath | Bytes`, needed for the web file picker and native paths outside `assets/`) and exposes an in-memory recorder; native writes the file, the web runner offers a download (`web-sys` in `ironhold_web`), `#debug-state` carries checkpoints out.
- `?replay=` is project-relative: `?project=x&replay=replays/y.replay.ron`. The header's start scene wins over `?scene=`.

### Playback (P4a-3)
`AppRunMode::Replay` replaces the capture layer's writes with the log's (same schedule slots and sets). Ignored: window focus (playback never takes `FocusLoss`), mouse, cursor, inspector. A load hold in playback releases only when the assets are ready **and** every recorded control-tick entry for the frozen `SimTick` has been delivered. The backend adapter is replaced by the log: playback sends nothing. Playback speed and pause use their own non-announcing hold (like `PauseHold::Static`), so `game.paused` never fires from the viewer. When the log ends playback stops in a held "Replay finished" state; it never hands control back live.

### Loading and readiness (P3b, Decisions 2 and 8)
- `PauseHold::Loading` from boot: control ticks run the always-run row; `AppRunMode::Static` already holds from boot. **It never raises `game.paused`** (Static is the precedent). It pauses `Time<Virtual>`, so an **engine-owned** loading overlay (splash progress, the old-world fade) runs on `Time<Real>`; designer-authored animation and particles in a splash or the old scene freeze under any hold (Bevy advances them off virtual time), and `docs/20` says so.
- **One derived predicate.** Boot, on-demand and Replace loading share a single hold, taken and released from `replace_in_flight || any_sim_asset_pending`, evaluated every frame (holds are an idempotent set, so per-reason take/release would release early). `replace_in_flight` is set in `mark_replace_load_announced_system` and cleared at teardown, so a Replace to an already-resident scene cannot release before the teardown. The barrier handles `Failed` loads and a timeout (`serve.py` can drop request bursts) with a readable error.
- Preloading is the speed mechanism; the **correctness mechanism** is the on-demand hold: any sim-relevant asset requested while not resident (dialogue, behaviour) holds the clock until it arrives.
- **Mid-session Replace load (Decision R2-2 = B):** the hold is taken **in the tick**, in `mark_replace_load_announced_system` (last of `Interpret`, runs in the tick and the control tick), so the old world runs exactly the one tick that read the request (`SimActive` is latched in `FixedFirst`); the release happens in `Update` after the teardown. A hold taken in `spawn_scene_v2` (`Update`) would bring frame timing back. No log entry.
- **Input during a hold (Decision R3-2 = A):** gameplay presses (key, pad, click) captured during the hold are dropped at capture. This is **replay-consistent, not machine-deterministic** (how long a hold lasts depends on load speed, so which presses fall inside it differs per machine). It holds because: the recorder sits after the drop filter, so the log contains only kept presses; playback replaces capture with the log and never runs the filter; and entries are stamped with the `(SimTick, control_seq)` that consumes them, not the capture frame. "Gameplay press" excludes UI and menu clicks and the pause key, which still pass as control-tick entries. The drop filter moves with the P3a-1 capture rework. Documented in `docs/30` under scene lifecycle, in one sentence each: whether a key held through the load keeps acting once the hold ends (level state is read live, so yes) and whether a click on a pause-menu or UI button during a load is dropped too (decide in P3b-2 and state it), together with the frozen `scene.unloading` window (a timer, effect or animation started in a `scene.unloading` handler freezes).

### Look and yaw (P3a-2, Decision R3-1)
Look accumulates per slot in capture as **fixed-point integers** (about 1/256 px; `f32` sums are not associative and web deltas are scaled by `devicePixelRatio`) and the tick turns it into an angle once per tick. Every `* delta_secs()` on a mouse delta goes (orbit, party and player yaw), so the camera and the character cannot drift apart; camera pitch stays presentation. `orbit_speed` becomes **`orbit_sensitivity`**, radians per pixel (default about 0.007; shipped 0.4-0.5 becomes about old / 60), every project is migrated, the field lives in **two** schema structs, `CameraConfig` (`schema/player.rs` ~108) and `PartyCameraDef` (`schema/camera.rs` ~263, `#[serde(default)]`, so a missing value is 0.0); neither has `deny_unknown_fields`, so an old `orbit_speed:` would be silently ignored and party look would stop. Both get `deny_unknown_fields` (or a `validate` rule) and one shared default function (~0.007). First-person yaw also moves: its key and stick part (`look_speed * dt`) uses the fixed tick dt and logged levels, not only the mouse part; orbit camera yaw is derived from the same integer accumulator (consumed part plus remainder). An old field name fails loudly with a **specific message** in `validate` and the runtime log ("`orbit_speed` was renamed `orbit_sensitivity` (radians per pixel); divide the old value by about 60, default 0.007"; check that `CameraConfig` rejects unknown fields, else a `validate` rule), and the `docs/20` row (which already claims "radians per pixel"; 14 places) carries a one-line migration note and its examples are corrected. The migration touches 4 `prefabs.ron` files (`local_coop_demo` 18 uses, `3rd_person_game_demo` 3, `camera_modes` 1, `entity_logic_demo` 1) and the RON comments beside the values are retuned with the numbers. Presentation applies the unconsumed remainder so first-person look does not judder at 144 Hz. `zoom_speed` x frame time on the wheel has the same frame-rate problem but only affects the view: **out of scope**, logged to the backlog.

### Changed content (Decision 10)
A hash mismatch **warns and plays** with a banner naming changed files and the cause class, with examples that use a sim-relevant file and an author-stable entity key ("recorded with different project files: `logic/state_machine.ron` changed"); an **engine-build-differs** warning is separate. Refuse only for a different project or unreadable format version, and in strict (harness) mode. Golden replays live in `assets/projects/<name>/replays/`. `ironhold watch` and `validate` treat `replays/` as known content; a malformed golden replay is a `parse_error`; `validate --strict` warns `replay_content_changed` when file hashes are stale; a row in `docs/15_authoring_tools.md`. **Rebase (Decision 6):** a "Save rebased replay" button on the result banner (re-runs the old inputs, re-stamps checkpoints; docs say "watch it first") plus native `--replay <f> --rebase`, committed on its own.

### Recording trigger and web UI (Decisions 5, 11)
Runner-only, no `ProjectConfig` surface. Web: capture is on from boot, a `play.html` top bar with an indicator, Save replay, Load replay and a result banner ("Diverged at 0:12.34 (tick 790), checkpoint 13 of 42: position of `orc_guard_2` differs; stats, FSM and variables match"); `?record=0` opts out, off under `?testing=1` unless `?record=1`. The recorder holds typed entries in memory and writes RON only on Save, with a **60 minute cap** (Save keeps the first 60 minutes) and a visible "recording stopped" indicator. Content hashes are taken at boot; recording stops if loaded content changes. **Load replay (Decision R2-5 = A):** a file picker stores the bytes in **IndexedDB only** (sessionStorage is about 5 MB) and reloads with `?project=<header project>&replay=local`, because tick 1 must be the first in-game tick; the header's project id must equal the project folder name, otherwise a readable refusal. **During a replay** the bar is forced on and offers Back to live (reload without `&replay`, clearing the stored replay), Pause and speed (the non-announcing hold), and Replay again; recording and Save are off. A rebase on the web downloads a file: docs/35 says to copy it into `assets/projects/<name>/replays/` and commit it on its own. Native: `--record <file>`, `--replay <file>`, `--rebase`.

**`docs/35` outline** (web flow first; designers have no native build): Record and save (`?record=0`, the 60 minute cap); Load and watch; Watching a replay: controls and getting back to live (Back to live reloads the replay's project from its start scene, not where you were; Pause and speed; Replay again; the held "Replay finished" state; recording and Save are off); Reading the banner (pass, changed files, engine build, diverged at time/tick/lane); Rebasing a golden replay; What a replay does not capture (visuals, load timing, camera); Limits (cap, browsers). Linked from `docs/README`, `docs/15` and `docs/00`.

### Harness (P6, Decision 7 of round 1)
Reuses `test_web.py`'s Playwright setup. Matrix: a headless WebGL2 build for Chrome and Firefox (headless WebGPU finds no adapter here), Chrome on the WebGPU build (also tests that the render backend does not affect the sim), plus native. **Hard gates:** Chrome == Firefox and dev == release on the same target. **Report only:** native vs WASM until the `scalar-math` experiment (glam `scalar-math`, spawn-time trig through `det_math`) has run. Report: first divergent checkpoint, lane, row. No quantising of the digest. Playback runs faster than real time and waits at the load barrier. Wired into `/release` in P7.

## Decisions

### Round 1 (Frank, 2026-12-06: accepted every recommendation)
1. **Replay scope: A.** Inputs plus checkpoint hashes, per-section sub-hashes.
2. **Level inputs: A, widened.** Per-tick, per-seat samples, delta encoded, covering look/yaw, keyed by seat not pad `Entity`.
3. **File format: B.** RON via serde, one entry per line, asset-server loaded, `.replay.ron`, floats as bits.
4. **Digest in the engine: A.** `runtime/sim_digest.rs`, opt-in, streaming, logic and physics lanes.
5. **Snapshot/restore: A.** Stub with the criterion "digest equal immediately after restore".
6. **Replay UI: C.** Runner-only; `ProjectConfig` hotkeys rejected.
7. **Harness strictness: per pair.** Hard: Chrome == Firefox, dev == release; native vs WASM report-only until `scalar-math`.
8. **Asset readiness: B.** Preload sim assets, `PauseHold::Loading` from boot.
9. **Command stream shape: B.** Typed `SimCommand` entry now; converting side channels is a separate redesign.
10. **Changed content: B.** Per-file hashes, warn and play, strict in the harness; rebasable golden replays.
11. **Recording trigger: B.** Always-on in `play.html`, opt-out `?record=0`.
12. **Device binding: A.** Into capture as its own phase before P4.

### Round 2 (Frank, 2026-12-06)
1. **Seat key in the log: C**, not the recommended B. All of S1 comes first (the `seats:` table and the `local_coop_demo` migration); Frank: "it's fine to pull it forward". Phase S1 above; its own plan and plan-review.
2. **Replace load: B.** Hold until the new scene, terrain and behaviours are ready; presentation on `Time<Real>` together with 0.7a.
3. **Content-hash basis: A.** Bytes with `\r` removed; canonical parsed form is a redesign candidate.
4. **Header form:** real RON `header: (...)` in human units plus one "generated, only `note:` may be edited" line.
5. **Web Load replay: A.** File picker, bytes in IndexedDB (only; refined in round 3), reload with `?project=<header project>&replay=local`.
6. **Rebase trigger: A.** "Save rebased replay" on the banner plus native `--rebase`.
7. **P3 designer docs:** each P3 phase updates `docs/20` itself; the beta paragraph summarises.

### Round 3 (Frank, 2026-12-07: accepted both recommendations)
1. **Look unit: B.** Rename `orbit_speed` to `orbit_sensitivity` (radians per pixel, about 0.007), migrate every project, old name fails loudly.
2. **Input during a loading hold: A.** Gameplay presses captured during the hold are dropped (decided at capture, deterministic), documented in `docs/30`.

## Redesign candidates (backlog, not in this feature)
- One "look sensitivity" model for all camera modes plus a player-facing multiplier in settings; a designer-configurable loading-screen surface; Bevy animation and particles on a presentation clock that survives a sim hold; `PauseHold` built from derived predicates in general; slot assignment by a host (networking) with the join entry carrying only device/session identity; `zoom_speed` frame-rate dependence (logged, out of scope).
- `SimCommand` as the only capture output, and per-slot logical intents instead of device frames (the network-ideal shape).
- `assign_mode` ownership moved into the tick.
- Canonical-parsed-form content hash.
- Remove the unused `bevy_common_assets` dependency (cleanup).
- Rename app-level `RunMode` to `AppRunMode` (done in P4a-3 if not earlier).
- "Take over" a replay (needs real snapshot/restore); real snapshot/restore (seek, scrub, rollback).
- Bundling replays with the hosted build.
- First designer-facing randomness on `SimRng` (random-range action, weighted loot rolls); presentation replay as designer actions (instant replay, kill-cam, ghost racing); a free camera during playback; `ironhold replay check <file>`; glam `scalar-math` crate-wide (the experiment decides); `DigestContributor` per capability; right-stick ownership from player state, not the local first-person camera.

## Open design risks (round 3 should probe these)
- S1 is XL and gates P3a: the plan and review for S1 are separate; does the umbrella order hold if S1 slips (P2, P3b-1, P4a-1 and P5 do not depend on it)?
- Per-slot yaw in the tick versus a per-frame presentation remainder: can the camera stay smooth without a second source of truth?
- Preloading all sim assets at project load (WASM startup time, memory) and holding the clock from boot (first-frame UI, 0.7a).
- The on-demand hold: a mid-session `PauseHold::Loading` visible to designers (a hitch) versus the determinism it buys.
- WASM size and frame cost of the always-on recorder and the digest in a release build.
- Float round trip of recorded levels through RON text (bits make it exact; verify in the P4a-2 tests).
- Dynamic spawn ids (`{prefab_key}_{counter}`) in diagnostics: use author-stable keys.

## Playtest (per phase; mapped before each phase ships)
Each phase's checklist names a project that exercises its path (`3rd_person_game_demo` solo and `local_coop_demo` room8 for S1/P3a/P4; the new `replay_demo` for P7). Filled in per phase at step 8.

## Acceptance criteria (whole feature)
- A recorded session replays to the same checkpoint hashes in the same native build, 10 of 10 runs, and across dev and release builds.
- Chrome and Firefox produce identical checkpoint lists for the golden replay (hard gate); native vs WASM is reported with the first divergent checkpoint, lane and row, its cause documented, and the `scalar-math` experiment result recorded.
- With only the web build, a designer can record, save, load and see a pass or diverge banner.
- A replay of changed content warns, names the changed files and plays; a different project or format version is refused with a readable message; a truncated file plays to its end.
- A golden replay can be rebased (banner button or `--rebase`); `validate --strict` warns when one is stale; a malformed one is a `parse_error`.
- Playback sends no backend requests; pausing or speeding the viewer does not change the checkpoints; `game.paused` is never raised by the viewer.
- The same total mouse motion spread over frames differently gives bit-equal yaw (fixed-point look accumulation), and orbit, party and player yaw turn at the same rate.
- During a replay a designer can go back to live, pause, change speed and replay again; recording and Save are off; a stale golden replay in any project blocks `/release`.
- A press captured during a loading hold is dropped; the hold never raises `game.paused`.
- Tick 1 is the first in-game tick on every machine (no boot offset); a failed or timed-out load shows a readable error.
- The guard test fails if a `FixedUpdate` system reads hardware or a capture system writes an unmapped resource.
- No sim-relevant asset is resolved mid-tick: an on-demand load holds the clock.
- `docs/dev/40` states the constraints of deterministic mode and no longer overclaims; the designer page exists and is linked from `docs/README.md` and `docs/15`; the stale "replay not built" lines are gone.
- Roadmap, `STATUS.md` and README mark Beta 0.5 complete, with the breaking-changes paragraph.
