# runtime/ — boot and update systems outside `scene_manager/`

Rules for `input.rs`, `actions.rs`, `messages.rs`, `model_spawner.rs`, `material_factory.rs` and `mod.rs`. Loaded
when you touch a file in this folder (`scene_manager/` has its own `CLAUDE.md`); the crate-wide rules are in
`../CLAUDE.md`.

## Topic references

- Gamepad binding, claiming and hot join, in full: `docs/dev/gamepad-routing.md` (the two rules in this file are the
  part that must never be violated).

<!-- b:1530.rule -->
## Gamepad binding (`input.rs`)

`InputMap.gamepad_index` is only a **one-time seed**. The source of truth every gamepad consumer reads is
`BoundGamepad(pub Option<Entity>)` (`capabilities/player.rs`): `None` is "pending", `Some(entity)` is locked to that
gamepad entity for the player's lifetime. Gamepad and keyboard are read additively (`||`), never exclusively.

- **`gamepad_bind_system` (`FixedUpdate`, `.before(input_translator_system)`) must never bind a player to an `Entity`
  another player already holds, even across frames.** It keeps a `claimed: HashSet<Entity>` seeded from every
  already-bound player **and from every undrained hot-join (`SeatFill::Join`) spawn's captured `bound_gamepad`** (a hot-joined
  player can wait in `PendingEntitySpawns` for a frame or more), grown as the pass binds new ones. Without the
  `claimed` check a pad that connects later with a lower `Entity::index()` shifts the sorted list and a pending
  player's seed resolves to a pad another player already owns.
- Pending players are visited in **ascending `PlayerSlot` order**, so which player wins a duplicated seed is
  deterministic, not an accident of query order. A displaced player stays pending (no auto-rebind this session) and
  gets one `warn!` after `GAMEPAD_DIAGNOSTIC_WARN_SECS` (3.0).
- `unclaimed_gamepad_trigger_system` (the capture layer, `RunFixedMainLoop`) must also reserve the pad a still-pending live player's seed is about
  to resolve to: the capture layer runs before the tick, so on the frame a pad first appears `gamepad_bind_system` has not run yet (it
  runs in the tick, which may also run zero times) and the pad would look unclaimed for one frame.

Consumers of the pad (`input_translator_system` here, and the gamepad readers in `capabilities/`) take `Option<&BoundGamepad>`,
**never a required `&BoundGamepad`** (a required one silently drops any test-built player missing it from the whole query tuple,
not just gamepad logic), and look the pad up with `bound.and_then(|b| b.0).and_then(|e| gamepad_query.get(e).ok())`.

## Menu focus (`menu_focus.rs`)

Pad and keyboard menu navigation is capture-layer presentation: `menu_nav_system` runs **right after `global_input_system` and before `unclaimed_gamepad_trigger_system`**
(it records the pad presses it consumed in `MenuInputConsumed`; the join trigger skips them). It acts only in a menu context (`Menu` hold or no `CharacterController`), writes the
`UiEvent` a click writes, never touches `Interaction` or `BackgroundColor`, and the focus ring `Outline` has one writer (`menu_focus_visual_system`). Details: `docs/dev/menu_focus.md`.

## Stick reads (`stick.rs`)

**Every stick read goes through `runtime/stick.rs`** (`move_stick`, `stick_filter`, `look_stick`, `split_role_stick`/`split_role_pitch`: a scaled radial zone on the whole stick vector, zone from the seat's
`left_stick_deadzone` / `right_stick_deadzone`), **never a per-axis `abs() >` cut**: a per-axis cut leaks a resting diagonal offset and jumps at the zone edge. The
module is pure (no state, exact arithmetic only: the look curve is `m * m.sqrt()`, not `powf`), so the translator can call it inside the fixed tick. `Gamepad::get`
returns the raw axis value, so this zone is the only one. In third person the right stick has two jobs, so the character turn (X, no curve) and the orbit pitch (Y, with the look curve) go through `split_role_stick` / `split_role_pitch`, which add a small scaled axial zone on the one component used; first-person look (both axes) uses `look_stick`. Defaults of the zones live in `schema/` (re-exported by `stick.rs`).

<!-- b:1606.rule -->
## Gamepad-triggered hot join (`input.rs`)

`unclaimed_gamepad_trigger_system` (`CaptureSet::Ui`, in `RunFixedMainLoop` after `sim_input_capture_system`, so before the interpreters) checks the global unclaimed-gamepad bindings
only against pads **not** claimed by a live player's `BoundGamepad`, by an undrained hot-join (`SeatFill::Join`) entry's captured
`bound_gamepad`, or by a pending player's seed resolving this frame. On a `just_pressed` match it emits the usual
`UiEvent::ButtonPressed` and writes the pad's `Entity` into `PendingJoinGamepad(Option<Entity>)`.

- **At most one pad is captured per tick window** (lowest `Entity::index()` wins; **while the slot is still set the capture emits no new unclaimed-pad `UiEvent`
  and takes no pad**, because `Action::JoinPlayer` cannot pair an event with a slot value), and the slot is **cleared at the end of every tick's `Execute`**
  (`clear_tick_payloads_system`; it replaces the old reset at the top of this system, which a frame with no tick would have made useless): a non-join
  gamepad trigger (a pause button) or a join with no bound rule leaves no stale pad identity for a later keyboard-triggered join to inherit. A join reached
  through an `EmitEvent` chain gets no pad.
- `Action::JoinPlayer`'s executor arm `.take()`s `PendingJoinGamepad` and writes it straight into
  `PlayerConfig.bound_gamepad`, with no round trip through `inputs.gamepad_index`: re-resolving an index to an
  `Entity` a frame later is a window in which pad churn binds the wrong device. `seat_player(.., SeatFill::Join, ..)` clears the resolved
  `gamepad_index` first (a seat's configured `gamepad:` is ignored for a joiner), so a keyboard-triggered join binds **no** pad.

## Polled input edges in the fixed tick: `SimInput` (`sim_input.rs`)

A `FixedUpdate` system must **never read `ButtonInput::just_pressed` or `Gamepad::just_pressed`**: `FixedUpdate` runs 0 to 16 times per frame, so
the press is lost on a frame with no tick and seen twice on a frame with two. Read the edge through `SimInputRead` (a `SystemParam`); level state
(`pressed`, sticks) is still read live. `sim_input_capture_system` (once per frame in `BeforeFixedMainLoop`) latches the frame's key, pad and **mouse** edges
(each mouse edge with `CursorLockState::locked` as it was *before* this frame's `cursor_capture_system`, so the click that captures the cursor is never also a
shot) and `clear_sim_input_edges` (last in every *active* tick) empties them, so only the first tick of a frame sees one. The capture layer also records the
slot clicks (`action_bar_click_capture_system`: `(bar id, slot key)`, decided at capture: inspector, assign mode and mouse-button slots already applied), the click-to-target
decisions (`click_select_capture_system`: `TargetClick`) and the crosshair **level sample** (`aim_target_capture_system`: `AimSample`, replaced every frame and kept
across the frame's ticks); the tick applies them (`target_click_apply_system`, `aim_target_apply_system`). Capture **skips and clears while the clock is
held or `Time<Virtual>` is paused** (a latched press would fire after Resume; the capture systems that read `Interaction` keep running while held so their
change baseline advances). Gamepad edges are keyed by the pad's `Entity` and resolved to the owner in the tick (`BoundGamepad`). `SimInputRead` panics in debug builds outside `FixedMain`
(`InFixedMain`): an `Update` reader would see an empty latch, so a system that reads an edge belongs in the tick (or reads `ButtonInput` in the capture layer).
A test that runs `input_translator_system` with `run_system_once` goes through `support::run_input_translator_once`. Detail: `docs/dev/40_determinism_and_networking.md`.

## The per-tick latch: `SimActive` (`sim_tick.rs`)

`SimActive` is `SimClock::is_running() && !Time<Virtual>::is_paused()`, **latched once per tick in `FixedFirst`**, before `advance_sim_tick` (which
only runs when it is `true`). Gate fixed-tick work with `run_if(sim_active)` (the latch), **never a live read of the clock**: a Resume in the middle of
a tick must run no physics step that tick (Rapier ignores `Time`, so `PhysicsSet::{SyncBackend, StepSimulation, Writeback}` carry the condition
too). A held clock runs zero normal ticks, but **the control tick** (`control_tick_system`, `CaptureSet::Control`: one `FixedMain` run per frame while
`!SimClock::is_running() || Time<Virtual>::is_paused()`, a live read) runs every tick system with the latch off. Only the always-run row does anything in it: the
interpreters, `flush_pending_intent`, `default_panel_actions`, the executor, the spawn drain, the stat recompute and threshold systems, `npc_hit_relay`,
`apply_bar_assignments`, `clear_tick_payloads`, `mark_replace_load_announced`, `target_auto_clear`, `resolve_pending_behaviors`, the dialogue sim half and
the collision-queue drain (the list, with a reason each, is `ALWAYS_RUN` in `tests/schedule_order_tests.rs`, which fails on any change to it);
everything else is gated. The generic `Time` is `Time<Virtual>` in the control tick, so no always-run system may read it (also tested). The movement chain, `World`,
`ActionBar`, `Interact`, `DelayedEvents`, `Stats` and the `motion`/`mark_dirty_trees` tail carry the latch (set conditions only on groups with no always-run
member); `Targeting`, `DirectActions` and `Dialogue` are mixed groups (per-system conditions, or an in-body gate for a message reader). **A system under `sim_active` must not own a `MessageReader`** (it would replay or lose its skip window): use a persistent queue
drained ungated (`CollisionEventQueue`, `NpcHitQueue`) or an in-body gate; the one named exception is `player_movement_system`, whose single
`InputActionMessage` writer is in the same gated chain.
Rapier's `CollisionEvent`s go through `CollisionEventQueue` (`capabilities/physics.rs`): drained ungated at the head of every tick, read by
`collectible`/`trigger_zone`, cleared only after an active tick, dropped by a Replace-mode load.

## The sim digest (`sim_digest.rs`)

`sim_digest::compute(world, sink)` hashes the simulation state (Beta 0.5 P2, `planning/features/sim_digest_engine.md`): FNV-1a streamed through `fmt::Write`, a **logic lane** and a **physics lane** (transform and velocity bits), one sub-hash per `Section`. It is **opt-in**: `SimDigestConfig.enabled` is off by default and `sim_digest_system` (`FixedLast`) only runs when it is on, so the disabled path allocates nothing. Rules:

- No `Entity` id, query order, `DefaultHasher` or rounded float may reach a hash. Entities are visited sorted by `SpawnId`, maps are sorted, floats are `to_bits`.
- A new sim field goes in `compute` through `row.field(Section, name, format_args!(..))` or `w.line(..)`, in the section (and so the lane) it belongs to, with a test that changes only that field. The pinned golden hash in `sim_digest_tests.rs` is bumped on purpose when the encoding changes (a replay's stored checkpoints change with it).
- `Section::Player` (appended at the END of the enum: the section list is part of the format) hashes the SET of player slots, reserved or live, **without** that state (a terrain-deferred player turns live at a wall-clock moment, so a state row would depend on timing). `LocalSeat` (machine-local) is never hashed.
- A `DigestSink` only receives text; passing one must never change a hash (a test pins it). A value formatted by `format_args!` is formatted twice in verbose mode (hash, then text), so it must format the same way both times: use `DebugIter` (re-entrant), never a single-use iterator.
- Framing bytes (`0x1f`, `0x1e`, escape `0x1b`) inside a value are escaped; every entity's presence is hashed into `registry`; entities with equal `SpawnId` are ordered by a hash of their own values.
- **Cost when enabled:** about 5 us per entity per tick on wasm32 (a reviewer's estimate, not measured): for tests and the harness, not always-on web use. `LatestDigest` keeps only the last tick of a frame and a held tick overwrites it with `active: false`; P4a's checkpoint consumer runs in `FixedLast` after `sim_digest_system` (or drains a buffer).
- Bump `DIGEST_FORMAT_VERSION` and the golden hash together when the encoding, field set or section list changes.

## Online backend (`backend.rs`)

- The contract lives here (`Backend` poll trait, `BackendRequest`/`BackendEvent`, `FakeBackend`); adapters live in their own crate and
  are installed by the runner into the `NonSend` `BackendSlot`. No network, async runtime or platform code in core.
- The online `Action`s only push onto `BackendHub`'s outbox (a resource, never a `Message`: a message buffer drops entries while a
  reader is gated or paused). `backend_glue_system` (`GameStreamSet::Backend`) is the one place that submits, polls, sorts the
  batch by `request_id`, times requests out on `Time<Real>` and writes events plus the `backend.*`/`leaderboard.*` variables.
- **Lobbies (v3a-1).** Core drives the heartbeat: `lobby_tick` (in the glue system) queues a `LobbyHeartbeat` every `LOBBY_HEARTBEAT_SECS` on
  `Time<Real>` (a normal request with its own dedupe key; no clock in the `Backend` trait, and `Instant` panics on wasm32), and
  `apply_lobby_state` diffs each reply into `lobby.member_joined`/`member_left`/`started` (the fake gets them for free). Every request
  stores `LobbyTracker::gen`; a lobby reply from an older generation is dropped (the membership ended or the session did), so a late
  heartbeat can never bring `lobby.current.*` back. `drop_lobby` is the only way a membership ends (bumps `gen`, clears `lobby.current.*`
  and `lobby.member.*`). Failure reasons are the fixed `LOBBY_REASONS` (anything else from an adapter becomes `server`) and fire as the
  generic event then the `:<reason>` form. `JoinLobby(row:)` resolves against core's own row snapshot, never the variables. The names of the
  engine's lobby events and variables are a closed vocabulary (`is_lobby_event`/`is_lobby_variable` in `schema/backend.rs`) that
  `ironhold validate --strict` checks designers' bindings against: add a new one there too (a test in `tests/lobby_tests.rs` fails when the
  engine emits a name the vocabulary does not know). Variables are written only when changed (`put`).
- Event names carry only designer-writable ids, never JSON or error text (the interpreter matches names exactly); reasons go to
  `backend.last_error`. Every failure is per operation (`score.submit_failed:{lb}`), never one generic error.
- The runner hands the engine a `BackendFactory` through `AppOptions` (`backend_factory`, plus `backend_endpoint` to override `backend.ron`'s endpoint);
  `choose_backend` calls it once, only for a non-`fake://` endpoint with nothing installed in the slot. The server key belongs to the file's
  own endpoint: `ResolvedBackendConfig::server_key` is `backend.ron`'s `server_key`, and `None` when a runner override replaced the endpoint; the
  runner's key (`?nakama_key=`, env, key file) only fills in (`ironhold_nakama::resolve_server_key`). The runners resolve the key and the device
  secret inside the factory (which runs when `backend.ron` resolves, only for a real endpoint with a key), never at startup, so an offline
  project never creates or stores a device secret. The server only ever sees `{game_id}:` plus a hash of the game and that secret
  (`ironhold_nakama::ns`), and the web runner's `?backend=` filter (`is_fake_endpoint`) is load-bearing for keeping it from a link-chosen server. The Nakama adapter (`crates/ironhold_nakama`)
  is request/response over `ehttp` and channels, with no thread or runtime of its own of ours (ehttp on native spawns one OS thread per request,
  so a request is not free); its pure server-config generator is behind `default-features = false` so `-p ironhold_cli` alone never links
  an HTTP stack (a workspace-wide build unifies the feature on). `Backend::cancel` is how a timed-out request stops its retry chain; an
  adapter must forget a cancelled request and drop its late answer. The Nakama adapter answers `SignOut` with `SignedOut` at once, but a
  lobby create, join or leave still in flight finishes with the old session (kept in its `Teardown`, never in `self.session`): a leave waits
  for an unanswered create or join, the logout goes out last, a `SignIn` is held until then, and every step also ends on `cancel` (the
  teardown's own session renewal has no engine id, so it never holds anything up). A leave names the lobby of the adapter's last answered create or join (`lobby_id`, fixed per request in `leave_ids` so a 401 retry says the same), so the server ignores a late leave after a re-join; a create or join start resets it to unknown (`{}` = leave whatever I am in), because its answer may never arrive.
- Never use Bevy task pools for adapter I/O. `FakeBackend` latency counts polls, never wall-clock time.
