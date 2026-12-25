# Project Status

_Last updated: 2026‑12‑01_

## Legend
- ✅ Implemented
- 🟡 In progress / Partial
- ⛔ Planned (not implemented)

---

## Milestones

| Milestone | Name                              | Status | Notes |
|----------:|-----------------------------------|:------:|-------|
| 0.1       | Baseline Runtime                  |   ✅   | Native+web parity; RON project/scene load; UI button → scene load; player/camera/animation; schema v1; validation tests. |
| 0.2       | Event/Action Bus refactor         |   ✅   | Message→Interpreter→Action→Executor fully wired with project-level logic rules. |
| 0.3       | Global Logic (FSM v1)             |   ✅   | Named logic states and full `StateMachineAsset` (states, transitions, entry/exit, in-state `on`, `global_on`, any-state transitions). `3rd_person_game_demo` migrated to FSM. |
| 0.4       | Entity Logic (FSM v1)             |   ✅   | Per-entity `StateMachineAsset` behaviors (`.behavior.ron`), `{self}` substitution, `entity_fsm_interpreter_system`, `TriggerZone` and `Interactable` capabilities, `PlayAnimationOn`/`EmitEvent` actions. `entity_logic_demo` example project. |
| 0.5       | Deterministic Tick + Replay       |   🟡   | The gameplay logic runs on the 64 Hz fixed tick (input, rules, action executor, timers, targeting, dialogue, the control tick while paused); the same inputs reach the rules in the same order at any frame rate, and an exact tie between entities (equal distance, same step) goes to the spawn id that sorts first. Rendering, audio, particles, scene loading and the online backend stay on the frame clock (the old scene keeps running while a new one loads). Replay, the state hash and recording of scene-load and online-reply timing are not implemented. |
| 0.6       | Networking Prototype              |   ⛔   | Not implemented. |

---

## Feature Matrix (Today)

### Runtime & Logic
| Area                          | Status | Notes |
|-------------------------------|:------:|-------|
| UI → logic trigger            |   ✅   | Button press → `UiEvent` → Project Rule matched → Action(s) queued. |
| Logic → Action execution      |   ✅   | `ActionQueue` processed by `action_executor_system`. |
| Action infrastructure         |   ✅   | interpreter & executor wired. |
| State-gated bindings           |   ✅   | A state's own `on:` list only fires while `LogicState` matches that state's name; a `transitions` entry is what actually changes state. |
| FSM asset (`StateMachineAsset`) |   ✅   | `logic/state_machine.ron` — states with entry/exit/on, transitions (any-state or from-specific), `global_on`. Every project uses this format (see `docs/20_data_formats.md`'s "Removed: rules.ron" callout). |
| Live event domains            |   ✅   | `UiEvent`, `GameEvent`, `SceneEvent`, `InputAction`/`InputActionMessage` are live. Entity events (`entity.entered/exited/interacted`) live. |
| Planned event domains         |   ⛔   | (AI, dialogue, networking) are planned. Interaction events are now live. |
| Entity FSM (per-entity behavior) |   ✅   | `behavior` field on `PrefabDef`; `.behavior.ron` uses `StateMachineAsset` format; `{self}` substitution; `entity_fsm_interpreter_system` runs alongside global interpreters. |
| Scene lifecycle events        |   🟡   | `Requested/Loaded/Ready/Unloading` types exist; full lifecycle choreography is WIP. |

### Data Formats & Validation
| Area                                  | Status | Notes |
|---------------------------------------|:------:|-------|
| Top‑level `schema_version` required   |   ✅   | Project: v1/v2/v3 accepted; Scene: v2. |
| Deny unknown fields                   |   ✅   | Strict serde on top‑level assets and every `Action`/FSM/rule/dialogue variant. |
| Asset regression tests                |   ✅   | Scans `assets/**/*.ron` for schema compliance. |
| Schema migrations/diagnostics         |   ⛔   | Planned. |

### Capabilities
| Area                        | Status | Notes |
|-----------------------------|:------:|-------|
| Player movement             |   ✅   | `MovementConfig` on prefab `components.movement`; works for both primitive and GLB players. Fields: `walk_speed`, `run_speed`, `rot_speed`, `jump`, `double_jump`, `collider_radius` (GLB), `collider_height` (GLB). Emits `player.jumped` trigger on every jump — bind sounds/effects in `state_machine.ron`. |
| Camera modes                |   ✅   | Unified `ActiveCameraMode` (`camera_modes.md` v1+v2) — `Orbit`/`Follow`/`FirstPerson`/`Fixed`/`Flycam`/`Party`, authored via `components.camera_mode` (or the legacy `camera:`/`flycam:` fields, still supported unchanged). Orbit is data-configured via `player.camera`; Flycam is spawned via the `"flycam"` tag on a prefab (LMB/RMB hold to look, WASD move, Shift fast mode, optional `flycam_position` UI label). `FirstPerson` also supports right-stick and keyboard look (`look_speed`, `invert_y`), `capture_cursor` (mouse capture with the `cursor.lock_lost` event) and `hide_own_body`, together with `InputMap.controls: FirstPerson` (shooter key layout, hold-to-sprint), `aim_target` (the crosshair picks the player's target, with a line-of-sight ray) and mouse-button action-bar slots (`mouse_button`, fired only while the mouse is captured); see `first_person_starter`. The Orbit camera keeps an angle relative to the character's facing (it follows every turn; right-drag turns the character, left-drag orbits the camera only, a click still selects) an optional `recenter` swings it back, and a seat's `camera_reset` key / `gamepad_camera_reset` button (R3 by default) snaps it behind the character (`third_person_camera_controls` Phase A; demo `primitive_world`). Runtime mode-switching (v2) via `Action::SetCameraMode`, a scene-level `camera_modes:` named-preset registry, `seat:` local-coop targeting (`"p1"` to `"p4"`), and eased `CameraBlendState` transitions. |
| Local co-op camera layout   |   ✅   | One scene field, `screen_layout:` (`Split(orientation, dynamic, own_viewport_only)` one viewport per player, `Shared(zoom_margin, allow_manual_zoom)` one camera for everyone, or `Single`); the camera tuning stays on the player prefab. A leftover `split:`/`party:` on a prefab is a load error with a hint. Players are named by seat (`seat: "p1"` to `"p4"` on scene entities, `Spawn`, `ActionBar`, `CameraShake` and `SetCameraMode`; viewports follow seat order); the old numeric fields are removed (a load error with a hint). See `docs/20_data_formats.md`, "Camera layout (`screen_layout`)" and "Players and seats". |
| Open seats / hot join       |   ✅   | A scene lists the seats that start empty in `seats: [(seat: "p3", prefab: "..", spawn_point: ..)]` (replaces `join_prefab_keys`); `JoinPlayer` fills the next free one, `JoinPlayerBySeat("p3")` that seat. A hot join raises `coop.player_joined` and `coop.player_joined:p3` once the player exists, then `coop.lobby_full`; the split viewports follow seat order. `ironhold validate` checks the entries (`open_seat_*`, `join_seat_not_open`, `duplicate_seat`). Needs a `Grid` split with 2+ placed players. |
| Menu focus (pad / keyboard UI navigation) |   ✅   | Phase 1: the d-pad / arrow keys move a focus ring between `Button` / `IconButton` widgets, South / Enter / Space presses them (the same `ui.button_pressed` a click writes); menu context only (`PauseGame` or no player), overlay layer, optional scene `default_focus`, join-press consumption. Phase 2 (stick, cancel), 3 (per-owner), 4 (windows) queued. See `docs/dev/menu_focus.md`. |
| Seat input config           |   ✅   | The keys, the controller and the stick dead zones (`left_stick_deadzone`/`right_stick_deadzone`, a scaled radial filter in `runtime/stick.rs`) belong to the seat, not the prefab: `seat_inputs: [(seat: "p1", ..)]` in the project file (flat fields, one entry per seat; `gamepad:` counts from 1 and defaults to the seat number; `gamepad: None` = keyboard only). The prefab keeps `components.controls` (`ThirdPerson`/`FirstPerson`: only the `run_mode` default differs; A/D strafe and Q/E turn in both, `turn_left`/`turn_right`/`strafe_left`/`strafe_right`/`camera_*` are the seat's key fields) and `components.target_range`. `ironhold validate` checks the entries and `--strict` warns about shared keys, mouse-button slots that also steer or orbit, and join scenes whose seats keep the default controller; `ironhold query bindings` shows what each seat resolves to. |
| Animation playback          |   ✅   | Data‑configured via `player.animations`. |
| NPC AI                      |   ✅   | `NpcAgent` component; states: Idle → Patrol → Alerted → Chase/Flee/Interact → Return. FOV + optional Rapier line-of-sight check. Emits `"npc.player_spotted:{id}"`, `"npc.player_reached:{id}"`, `"npc.player_lost:{id}"` triggers. |
| Collectible triggers        |   ✅   | `Collectable` component on Rapier sensor; on player overlap emits `GameEvent::Trigger("entity.collected:{spawn_id}")`. Response (Despawn, IncrementVariable, etc.) is configured in RON. |
| Trigger zones               |   ✅   | `TriggerZone` component + Rapier sensor; emits `entity.entered:{id}` / `entity.exited:{id}` on player enter/exit. Add via `trigger_zone` field on `PrefabDef`. |
| Interactable entities       |   ✅   | `Interactable { radius, hint_text, requires_item }` component; when player is within `radius` metres and presses the interact key (`interact` in the seat's `seat_inputs:` entry, not on the player prefab, default `"KeyF"`), emits `entity.interacted:{id}` — or, if `requires_item` names an `items.ron` key the player's `PlayerInventory` lacks, `entity.interact_blocked:{id}` instead. One press acts on the **nearest** interactable in range only (tie: first id; one hidden with `SetEntityVisible` is skipped). Add via `interactable` field on `PrefabDef`. |
| Shops and inventory         |   ✅   | Player bag (shared in co-op), container panels, `AddItem`/`RemoveItem`/`TransferItem`/`BuyItem`/`TakeAllFromContainer`. `BuyItem` and an `all_or_nothing` `RemoveItem` change nothing unless they fully succeed; `TransferItem` and Take All move what fits and leave the rest where it was, so nothing is lost on a full bag. Finite `stock_count` runs down and refills on scene load, coin items credit their stat, and every outcome has an event (`shop.*`, `inventory.*_failed`). Buying shows a built-in message over the player that cannot be turned off yet. Items can be used: a `use:` block in `items.ron`, a left click on a bag item opens a Use / Sell / Destroy menu (right-click uses at once), or `UseItem`; items with a `sell_price` sell to an open shop (`SellItem`) and `destroyable: false` protects key items (`DestroyItem`). An action bar slot with `item:` shows the item's icon and bag count, dims at 0 and uses it (key, gamepad or click; `action_bar.no_item` with none left). A bar slot with `assignable: true` is filled by the player from the bag (Put on bar, move, remove; kept across scenes, lost on a page reload) or by `AssignBarSlot` / `ClearBarSlot`. Not yet: buy-back, use conditions, dragging items, assigning with keyboard or gamepad (see `docs/20_data_formats.md`, "Buying, selling and what survives a scene load", "Using items", "Selling and destroying items", "Item slots on the action bar" and "Assignable slots"). |
| Motion (rotate/bob)         |   ✅   | `Motion` component; world-space continuous rotation (per-axis rad/s) and sinusoidal vertical bob (amplitude, frequency). Runs in `FixedUpdate` (64Hz, moved from `Update` in `deterministic_fixed_timestep.md` v1 — a motion-carrying entity can also carry a collider). |
| Particle effects            |   ✅   | `Action::SpawnEffect { key, position, entity }` bursts a named effect from `AssetCatalog.effects`. CPU pool renderer: one mesh entity per (blend_mode, texture) group — O(distinct textures) draw calls. `EffectDef` fields: count (≤256), lifetime, speed/jitter, spread_deg, offset, size/size_end/size_jitter, color_start/mid/end, gravity, turbulence, sprite/sprites (billboard quads), additive blend, uv_distort + uv_scroll_speed (PoolFlameMaterial animated flame), `layers` (multi-layer: one key fires several emitters at once). Demonstrated in `particles_demo` (campfire, torch row, magic shrine, smoke tower, explosion zone, frost crystal, healing fountain, star shower) and `effect_mayhem_demo` (stress test: 15 continuous emitters + MAYHEM burst button). |
| Custom WGSL material        |   ✅   | `CustomMaterial`; designer-supplied `.wgsl` fragment shader; 4×Vec4 uniform slots + up to 4 texture slots. See `docs/25_custom_shaders.md`. |
| Primitive shapes            |   ✅   | `kind: "primitive"` prefabs; Cuboid, Sphere, Cylinder, Capsule3d, Cone, Torus, ConicalFrustum. Dimensions and color configurable per-prefab and via `primitive_default_color` in project config. |
| Terrain rendering           |   ✅   | WebGPU compatible heightmap and splatmap based terrain. |
| IBL / Environment Lighting  |   ✅   | Scene `lighting` (Ambient, Directional, Environment) & Project fallback. HDR camera mode and bloom are excluded — see `docs/20_data_formats.md`. |
| Capability registry         |   ⛔   | Planned (declare events/actions/validation per capability). |
| Online backend (v1, v2, v3a-1, v3a-2) |   🟡   | `backend.ron` + `SignIn`/`SignOut`/`SubmitScore`/`FetchLeaderboard`, results as events and engine-written variables, an in-memory `fake://` test backend and `ironhold validate` checks (see `backend.ron` in `docs/20_data_formats.md` and the `backend_demo` project). A Nakama adapter (sign-in, leaderboards) is built into the native and web runners, with `ironhold backend config` for the server module (v2); `backend.ron` can carry the server's public `server_key`; the `backend_demo` project uses the `fake://` backend, and `backend_demo_online` talks to a public demo Nakama server over https (in the hosted build since 2026-11-03). **Per-game account codes (device id binding, 2026-11-08):** the runners keep a random secret and send only `{game_id}:` plus a hash of the game and that secret, so one game's account code opens nothing in another; the server refuses the older `{game_id}:{random id}` format. **Lobbies (v3a-1, 2026-11-07):** `ListLobbies`/`CreateLobby`/`JoinLobby`/`LeaveLobby`/`StartLobby`, `lobby.*` events (with per-row and per-reason forms) and variables, a core-driven heartbeat, `lobby_names` in `backend.ron` and `ironhold validate` checks, served by the `fake://` test backend with pretend players (`backend_demo_lobby`, no shared play). **Lobbies on a real server (v3a-2):** six `ironhold_lobby_*` RPCs in the Nakama module, `ironhold backend config` writes `features` and `lobby_names`, the adapter sends them and tears a sign-out down in order; the staging playtest is pending. |

### Platforms
| Area                  | Status | Notes |
|-----------------------|:------:|-------|
| Native runner         |   ✅   | `crates/ironhold_native` (CLI can select project with `--project <name>`). |
| Web runner (WASM)     |   ✅   | `crates/ironhold_web`; project selectable via `?project=<name>` URL param. |
| Platform parity tests |   ✅   | Headless Chromium browser test suite (`test_web.py`) covering all example projects. |

---

## Engine ABI (today)

### Messages
- `UiEvent::ButtonPressed(String)` — emitted by UI buttons and key bindings; flows into the rules pipeline as `"ui.button_pressed:{trigger}"`
- `GameEvent::Trigger(String)` — emitted by gameplay capabilities (physics sensors, etc.); flows into the rules pipeline as-is (the name is already namespaced, e.g. `"entity.collected:coin_01"`)
- `SceneEvent::{Requested(String), Loaded(String), Ready(String), Unloading(String)}` — scene lifecycle
- `InputAction::{Move(Vec2), Turn(f32), Look(Vec2), Jump(bool), Run(bool)}` — abstract input (point-to-point, not pipeline)
- `InputActionMessage { entity, action: InputAction }` — input bound to a specific entity (point-to-point, not pipeline)

### Actions
- `Action::LoadScene(String)` — loads a `.scene.ron`, replaces current scene
- `Action::LoadSceneOverlay(String)` — loads a `.scene.ron` as an overlay (e.g. pause menu)
- `Action::UnloadOverlay` — despawns all overlay entities
- `Action::ToggleOverlay(String)` — opens overlay if none active, closes if one is active
- `Action::PauseGame` / `ResumeGame` / `TogglePause` — hold / release / flip the simulation (a real pause; emits `game.paused` / `game.resumed`)
- `Action::Quit` — closes the game (native); on the web it only emits `app.quit_unsupported`. `Action::ClearInventory` — empties the player's bag (run-start reset)
- `Action::Log(String)` — logs a message (debug/telemetry)
- `Action::Spawn { prefab, id, position, spawn_point, yaw_deg }` — enqueues a prefab spawn to `PendingEntitySpawns`; processed at max 2 per 1/64 s step (128 per second) by `drain_spawn_queue_system` to cap WebGPU pipeline-compile stalls on WASM; `id` auto-generated if omitted; `position` (x,y,z) takes precedence over `spawn_point` (scene-defined named point); defaults to world origin if neither is given; `yaw_deg` rotates around the Y axis
- `Action::PreloadPrefab(String)` — loads a prefab's GLB model early and stores the `Handle<Scene>` in `PreloadedGlbHandles` to prevent asset-server eviction; fire on `scene.ready` to eliminate the WASM GLB-decode stall on first spawn
- `Action::Despawn(String)` — removes a previously spawned entity by its spawn ID
- `Action::PlayAnimation(String)` — plays a named animation/clip
- `Action::PlaySound { key, volume }` — fire-and-forget sound by audio catalog key; `volume` (0.0–1.0, default 1.0) multiplies the per-entry catalog volume; warns for unsupported formats or missing keys
- `Action::PlayMusicLoop { key, volume }` — starts a looping background music track by audio catalog key; `volume` (0.0–1.0, default 1.0) multiplies the per-entry catalog volume
- `Action::StopMusic` — stops the current background music track
- `Action::SetVolume(u8)` — sets global volume 0–100; the engine mirrors the chosen preset into the `audio_volume_percent` `GameVariables` entry (live-bindable readout)
- `Action::PreloadScene(String)` — warms the asset cache for a `.scene.ron` before it is needed
- `Action::SetVariable(String, String)` — writes a named string value into `GameVariables`; readable by data-bound UI labels; `DebugState.score` is derived from the `"score"` key
- `Action::IncrementVariable(String, i32)` — parses the variable as `i32` and adds the delta; missing or unparseable values default to `0`
- `Action::PlayAnimationOn { target: String, clip: String, start_at_fraction: Option<f32>, freeze: bool }` — plays `clip` on the entity with the given spawn ID; use `"{self}"` as target inside `.behavior.ron` files; `start_at_fraction` (0.0–1.0) seeks into the clip's duration before playback, `freeze` pauses it there (or at `0.0` if `start_at_fraction` is omitted) instead of continuing — see `dynamic_animation_control` example project
- `Action::EmitEvent(String)` — emits a `GameEvent::Trigger`; `{self}` in the string is substituted with the entity's spawn ID when used inside `.behavior.ron` files
- `Action::ShowDamagePopup { entity: String, amount: f32 }` — spawns a floating `+N` / `-N` world-space label above the entity identified by spawn ID; positive amounts show in heal colour, negative in damage colour; style (font size, duration, rise speed, colours) is configured via `damage_popup_style` in `.project.ron`; `{self}` is substituted in behavior files
- `Action::SetEntityVisible { entity: String, visible: bool }` — shows or hides a spawned entity by its spawn ID; the entity stays in the ECS (stats, colliders, and behavior FSM keep running); world labels (stat bar, stat label, and per-entity `label:`) tracking the entity auto-hide; a hidden entity is skipped by interact and targeting, and a hidden NPC stands still; `{self}` substituted in behavior files
- `Action::SetUiVisible { id: String, visible: bool }` — shows or hides a scene `ui:` node (a `Group` hides its subtree) by `id` (hidden nodes take no space); every matching node (base scene and overlay), silent no-op when absent, resets on `LoadScene`; rejected by `ironhold validate` for unknown ids and for panel/`ActionBar` targets
- `Action::EmitEventAfterDelay { event: String, delay_secs: f32 }` — fires a `GameEvent::Trigger` after `delay_secs` seconds have elapsed (counted in 1/64 s steps, rounded up); cleared on `Action::LoadScene` so events do not leak across scene transitions; `{self}` substituted in behavior files
- `Action::SpawnEffect { key: String, position: Option<(f32,f32,f32)>, entity: Option<String> }` — bursts a particle effect from `AssetCatalog.effects`; `entity` wins over `position`; `EffectDef.offset` added to origin; additive blending; `{self}` substituted in behavior files

### Entity messages (Beta 0.4)
- `entity.entered:{id}` — emitted by `TriggerZone` when the player enters the sensor collider
- `entity.exited:{id}` — emitted by `TriggerZone` when the player exits the sensor collider
- `entity.interacted:{id}` — emitted by `Interactable` (the nearest one in range only) when player is within `radius` metres and presses the interact key (`interact` in the seat's `seat_inputs:` entry, not on the player prefab, default `"KeyF"`)
- `entity.interact_blocked:{id}` — emitted instead of `entity.interacted:{id}` when `interactable.requires_item` names an `items.ron` key the player's `PlayerInventory` doesn't hold (never both)
- `stat.{id}.{stat_name}.depleted` — emitted by the stat threshold system when `stat_name` on the entity with spawn ID `id` reaches a `BelowOrEqual(0.0)` threshold (pattern from `stat_templates`; `{self}` in `emit` is resolved at spawn time)

> New Messages/Actions **must** update this table and include examples + tests.

### Debug / Test Surface
- Responsive UI scale: optional `ui_scale` block in `.project.ron` (reference resolution, `Fit`/`FitWidth`/`FitHeight`, `min_scale`/`max_scale`/`snap`) drives Bevy's `UiScale`; see docs/20 "Responsive UI: `ui_scale`".
- `DebugState` resource — updated every `PostUpdate` frame; exposes `frame`, `app_state`, `last_action`, `scene`, `logic_state`, `score`, `window_size`, `ui_scale`, `sim_tick`.
- On WASM, `DebugState` is serialised as JSON into `<div id="debug-state">` by `sync_debug_state_to_dom`, making it readable by browser automation tools.
  ```json
  {"frame": 42, "app_state": "InGame", "last_action": "SetVariable(\"score\", \"10\")", "scene": "...", "logic_state": "playing", "score": 10, "window_size": [1280, 720], "ui_scale": 1, "sim_tick": 2688}
  ```

---

## Project Logic

One authoring format, `state_machine.ron` (schema v1) ✅ — see `docs/20_data_formats.md`'s
"Removed: rules.ron" callout for the older, now-removed two-dialect history and migration mapping.

- `state_machine_path: "logic/state_machine.ron"` in project config.
- Declares named states with `entry_actions`, `exit_actions`, and in-state `on` event bindings.
- `transitions` list drives state changes (`from` optional — omit for any-state transitions).
- `global_on` list fires regardless of current state without changing state.
- The engine fires exit/entry actions automatically as part of a transition — there is no action an
  author writes to force a state change directly.
- `initial_state` sets the starting `LogicState` immediately when the asset loads — but note its
  `entry_actions` do **not** fire at boot, only on an actual transition into that state.
- A flat file (no `states`/`transitions`, just `global_on`) is fully valid for simple projects.
- Example:
  ```ron
  // logic/state_machine.ron
  (
    schema_version: 1,
    initial_state: "menu",
    // Run-start actions go in a scene.ready rule, NOT in playing.entry_actions (those re-run on every unpause).
    global_on: [ ( event: "scene.ready:main", do_actions: [ PlayMusicLoop(key: "bg_music") ] ) ],
    states: [
      ( name: "menu", entry_actions: [], exit_actions: [],
        on: [ ( event: "ui.button_pressed:start_game", do_actions: [ LoadScene("scenes/main.scene.ron") ] ) ] ),
      ( name: "playing",
        entry_actions: [],
        exit_actions:  [],
        on: [ ( event: "ui.button_pressed:dance", do_actions: [ PlayAnimation("dance") ] ) ] ),
      ( name: "paused",
        // PauseGame on entry, ResumeGame on THIS state's exit (a real pause; see docs/30 "Pausing the game").
        entry_actions: [ LoadSceneOverlay("scenes/pause.scene.ron"), PauseGame ],
        exit_actions:  [ UnloadOverlay, ResumeGame ],
        on: [] ),
    ],
    transitions: [
      ( on: "scene.ready:main",       to: "playing" ),  // any-state
      ( from: "playing", on: "ui.button_pressed:toggle_pause", to: "paused" ),
      ( from: "paused",  on: "ui.button_pressed:toggle_pause", to: "playing" ),
    ],
  )
  ```

## UI v1 Scope (authoring)
- Supported elements: `Button((...))`, `Label((...))`, `Rect((...))`, `StatBar((...))`, `StatSpread((...))` — typed RON enum variants; unknown variants are rejected at parse time.
- Example:
  ```ron
  ui: [
    Button((
      id: "start_button",
      text: "Start Game",
      action: "ui.start_game",
      position: (100.0, 100.0),
      size: (300.0, 65.0),
    )),
    Label((
      id: "score_label",
      text: "Score  0",
      bind: "score",
      format: "Score  {}",
      position: (16.0, 16.0),
      size: (180.0, 32.0),
    )),
    // Stat bar auto-fills from LoadedStats[stat_key] — no event wiring needed.
    StatBar((
      id: "health_bar",
      stat_key: "player_health",
      position: (16.0, 56.0),
      size: (200.0, 18.0),
      fill_color: (0.85, 0.15, 0.15, 1.0),
      background_color: (0.20, 0.06, 0.06, 1.0),
      show_value: true,
      color_bands: [
        ( above_percent: 0.5,  color: (0.85, 0.15, 0.15, 1.0) ),
        ( above_percent: 0.25, color: (1.0,  0.55, 0.0,  1.0) ),
        ( above_percent: 0.0,  color: (0.6,  0.0,  0.0,  1.0) ),
      ],
      absolute: true,
    )),
    // Stat spread lists multiple stats as labelled minibar rows.
    StatSpread((
      id: "stat_panel",
      stats: ["player_health", "player_mana", "player_stamina"],
      position: (16.0, 84.0),
      label_width: 110.0,
      bar_width: 150.0,
      row_height: 22.0,
      show_values: true,
      absolute: true,
    )),
  ]
  ```
