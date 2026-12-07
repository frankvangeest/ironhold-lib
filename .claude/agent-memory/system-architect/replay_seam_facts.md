---
name: replay-seam-facts
description: Beta 0.5 replay plan-reviews (2026-12-06, rounds 1-2) - sim inputs outside SimInput, boot SimTick offset, capture-written UI state, RON loader/truncation, lazy dialogue load, CRLF content hashes, old-world window, seat key vs S1
metadata:
  type: project
---

Facts verified at `1207e83` while reviewing `planning/features/beta_0_5_deterministic_replay.md`.

Round 1 (verdict Needs more design work):
- **Update-side writes of the player's Transform from mouse/keys** (not in SimInput, frame-rate dependent): `camera.rs` `camera_orbit_system` `character_rotate` (`rotate_y(-mouse.x * orbit_speed * time.delta_secs())`, pixels times frame dt) and `first_person_camera_system`. Moving yaw into the tick changes `orbit_speed` semantics (drop the `* dt`) and makes look 64 Hz unless presentation applies the unconsumed accumulator.
- **The tick reads hardware directly:** `input_translator_system` reads `ButtonInput::pressed`, `Gamepad` axes; `gamepad_bind_system` (tick) reads `Gamepad` entities and `Time` for the stable-connect window; `tab_targeting` reads Shift live.
- **Capture writes sim-read UI-mode state:** `bar_assign_click_system` writes `LoadedInventoryUi.assign_mode` (persistent mode, not a per-tick payload).
- **SimTick advances during LoadingProject/LoadingScene**; `RunMode::Static` already holds from boot and works, so a boot hold is proven viable.
- `RunMode {Live, Static}` + `AppOptions` exist in `lib.rs` (name collides with `schema::player::RunMode`).
- Cross-platform: Chrome vs Firefox same wasm; native vs wasm likely diverges (glam SSE2 vs scalar, CRT trig).

Round 2 (verdict Needs more design work, narrower):
- **Core does not use `bevy_common_assets` loaders**: every RON asset goes through core's own `schema/ron_loader.rs` `ImplicitRonLoader` (`from_bytes` of the whole file, IMPLICIT_SOME). The crate is still a dependency but unused in `src`. A whole-document parse cannot "play up to the last full entry" of a truncated file, and `#` is not a RON comment (`//` is).
- **Headless tests drop path loads** (D5 note), and a user-picked file (web Load replay) or a native path outside `assets/` is not reachable through the asset server: replay ingestion needs a bytes path.
- **`StartDialogue` loads the `DialogueDef` lazily** (`action_executor.rs` ~1225): a sim-relevant asset missing from a "behaviours + state machines" preload list. Behaviours load per spawn (`entity_spawner.rs`), dynamic `Spawn` can reach any prefab, so project-wide preload is the right scope.
- **`GameplayHidden` is set only by `SetEntityVisible`** (sim-deterministic); model-load reveal affects only capture pickers, whose decisions are recorded. Model-load timing is not a sim risk.
- **Hot-join SpawnId is `{prefab_key}_{counter}`** and the seat is `player_index` = lowest free (R2); duplicates of authored `player_index` are only a `--strict` warning. Backlog S3 changes player SpawnId derivation and S6 says replay keyed by slot.
- **D5 recorder skips idle control ticks**; control-tick count is frame-rate dependent (one per rendered frame while held).
- **Old-world window**: after `LoadScene` the old world keeps ticking until the new scene's asset is loaded, so the number of old-world ticks is IO-dependent.
- **Any `SimClock` hold pauses `Time<Virtual>`**: Update presentation on virtual time (a splash/loading-scene animation) freezes during a loading hold.
- No `.gitattributes`: raw-byte content hashes differ between a Windows CRLF checkout and LF served files; normalise `\r` or hash a canonical form.

Round 3 (revision 3, S1 pulled forward; verdict Needs more design work, text-level only):
- **The hot-join slot is a sim output:** `Action::JoinPlayer`'s executor arm computes `lowest_free_index` over live players + queued spawns (`action_executor.rs` ~1611). A join log entry cannot "carry the PlayerSlot"; the command is the press plus the pad token, the slot is derived (at most an expected-value check).
- `capabilities::player::player_slot(Option<&PlayerIndex>) -> u32` already exists as R2's one-function seam; its name collides with the planned `PlayerSlot` type.
- `PauseHold` has no `Loading` yet (`Menu/Static/FocusLoss/Session`, idempotent BTreeSet): boot, on-demand and Replace loading sharing one variant would let the first finished reason release the others; derive the hold each frame from one "sim assets pending" predicate instead.
- `mark_replace_load_announced_system` (last of `Interpret`, tick and control tick) is the in-tick point where a Replace hold can be taken deterministically (old world runs exactly the read tick).
- Only terrain builds a collider from a mesh (`terrain.rs` ~111); GLB bytes are not sim input, no animation-finished events exist.
- f32 sums are not associative: "same total mouse motion over different frame splits gives bit-equal yaw" needs fixed-point (integer) accumulation in capture.

**How to apply:** when this plan comes back (round 3) or its phases reach code review, check these are addressed; related: [[fixed-tick-pipeline-facts]], [[determinism-networking]], [[player-index-identity-facts]], [[static-scene-mode-facts]], [[asset-fetch-failure-handling]].

Round 4 (revision 4, verdict Ready with text fixes):
- `orbit_speed` lives in TWO schema structs: `CameraConfig` (`schema/player.rs` ~108) and `PartyCameraDef` (`schema/camera.rs` ~263, `#[serde(default)]` = 0.0). Neither has `deny_unknown_fields`, so a rename silently zeroes look unless both get it (or a validate rule).
- First-person player yaw (`camera.rs` ~684) mixes mouse px * sensitivity with key/stick rate * `look_speed * dt` read from hardware in Update; moving yaw into the tick moves both terms.
- Orbit camera yaw (`camera.rs:228`) and character yaw (`:282`, only while `character_rotate_*` held) are separate accumulations of the same mouse delta; movement is character-relative, so camera yaw is not sim input.
- A per-frame derived hold predicate can release a tick-taken Replace hold early when the new scene asset is already resident; the Replace term must persist until teardown.

P2 code review (sim_digest_engine, 2026-12-07):
- **Single-use `fmt::Arguments` trap:** `DigestWriter::line` formats `value` twice (hash, then `format!` for the sink); a take-once `DebugIter` (RefCell<Option<I>>) prints empty the second time, so verbose rows lose registry ids / delayed / pending_spawns while hashes stay right. D5 compares rows, so D5 silently lost that coverage. Any value formatted for both hash and sink must be re-entrant (Clone-based iter adapter).
- No float reaches `Debug` in the digest (all `to_bits`, `remaining_secs.map(to_bits)`); core::fmt is pure software so native == WASM; the Rust-version risk is derived-Debug shape and `str` Debug escaping (Unicode tables), and the golden world covers almost no Debug-hashed type.
- `LatestDigest` is overwritten per tick: a multi-tick frame keeps only the last; the control tick (FixedLast runs in it, SimTick not advanced) also overwrites. P4a needs (tick, seq/control) keying and an in-FixedLast or buffered consumer.
- Not hashed (P5 gaps): `CharacterController` jump/air-grace state, `CooldownMap`, `ActiveDialogue`, entity existence without any hashed component.
