# Data Formats

> **Doc type:** Reference
>
> **Status legend:**
> - ✅ **Implemented** — exists in code today
> - 🧪 **Prototype / Partial** — exists but incomplete or unstable
> - 🧭 **Planned** — intended design; not implemented yet

## Status
✅ Schema v2 implemented and in use across all example projects.

---

## Rendering philosophy

The runtime prioritises **consistent, performant rendering across all supported platforms** over per-platform visual quality upgrades.

- **Web builds are the performance baseline.** Every rendering feature must work acceptably in a WebGPU WASM build. If a feature cannot meet that bar it is not enabled on any platform.
- **All platforms look the same.** There are no native-only graphics options. A scene authored once should render identically on desktop and in the browser.
- **Performance over visual fidelity.** When a trade-off must be made the engine chooses the faster option. Developers can push visual quality within the allowed feature set, but cannot opt in to slower paths.

**Excluded features and why:**

| Feature | Why excluded |
|---------|--------------|
| `TonyMcMapface` tonemapper | Requires a LUT texture lookup — additional bandwidth, slower, and web-unfriendly |
| `BlenderFilmic` tonemapper | Same as above |
| HDR | Adds memory and bandwidth overhead; consistent non-HDR output avoids per-platform clip differences |
| Bloom | Post-processing pass; not worth the GPU cost at the web performance baseline |

---

## Color conventions ✅

All color tuples in RON files are **sRGB** — author them the same way you would in an image editor or CSS. The engine calls `Color::srgba()` / `Color::srgb()` on every color field it reads; Bevy linearises internally before the GPU. Do **not** pre-linearise values in RON — they will appear washed out.

- **3-component** `(r, g, b)` — lights and primitive mesh `color` fields.
- **4-component** `(r, g, b, a)` — UI, icon tints, stat bars, particles, and everything else.

---

## Versioning ✅

All top-level data files include `schema_version: <u32>`. The runtime validates this on load and rejects unsupported versions. Both v1 and v2 are accepted where noted.

---

## Project folder layout ✅

Each game project lives under `assets/projects/{name}/`:

```
assets/projects/{name}/
  {name}.project.ron          ← ProjectConfig (entry point)
  assets.ron                  ← AssetCatalog  (model/texture/audio/material keys)
  prefabs/prefabs.ron         ← PrefabCatalog (named entity templates)
  prefabs/animation/*.ron     ← AnimationPolicy per character type
  behaviors/*.behavior.ron    ← per-entity FSM behavior files (optional)
  dialogues/*.dialogue.ron    ← DialogueDef   (NPC conversation trees, optional)
  scenes/*.scene.ron          ← GameSceneV2   (one file per scene)
  logic/state_machine.ron     ← StateMachineAsset (event → action logic; flat, or with states/transitions)
  overrides/model_fixes.ron   ← ModelFixesAsset (per-asset transform corrections)
  stats/stats.ron             ← StatCatalog     (global named stat definitions; optional)
```

The native runner selects a project by name: `cargo run -p ironhold_native -- --project quick_scene`.
The web runner uses a URL param: `play.html?project=quick_scene`. On the web the game canvas fills the browser window below the page's top bar and follows window resizes (it is no longer a fixed 1280x720 box). UI placed with absolute pixel positions for 1280x720 can clip or crowd in smaller windows; use a [`Group`](#group) with `Percent` sizes for layouts that must adapt (a project-wide reference-resolution scale is planned).
Both default to `quick_scene` if nothing is specified. The project folder name, the file name `<name>.project.ron` inside it and the name in `?project=` (or `--project`) must all be the same; if the file is not found the error screen says so.

### File naming conventions

The engine identifies files by their path (as set in the project config) and by extension for a few special types. Here is the full convention:

| File type | Extension | Typical path |
|---|---|---|
| Project config | `.project.ron` | `{name}.project.ron` |
| Scene | `.scene.ron` | `scenes/{name}.scene.ron` |
| Entity behavior | `.behavior.ron` | `behaviors/{id}.behavior.ron` |
| Prefab catalog | `.ron` | `prefabs/prefabs.ron` |
| Animation policy | `.ron` | `prefabs/animation/{name}_policy.ron` |
| Asset catalog | `.ron` | `assets.ron` |
| State machine | `.ron` | `logic/state_machine.ron` |
| Model overrides | `.ron` | `overrides/model_fixes.ron` |
| Stat catalog | `.ron` | `stats/stats.ron` |
| Dialogue | `.dialogue.ron` | `dialogues/{name}.dialogue.ron` |
| Online backend config | `.ron` | `backend.ron` |

`.scene.ron`, `.project.ron`, `.behavior.ron`, and `.dialogue.ron` use a double extension so the engine can discover them by suffix. All other `.ron` files are found by their exact path, which is set in the project config — the filename itself is not significant to the runtime.

---

## `{name}.project.ron` — ProjectConfig ✅

Entry point for a project. References all other files.

**Fields:**

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `schema_version` | `u32` | ✅ | Must be `1`, `2`, or `3` |
| `initial_scene` | `String` | ✅ | Path to starting scene, relative to project root |
| `project_id` | `Option<String>` | v2+ | Machine-readable identifier |
| `display_name` | `Option<String>` | v2+ | Human-readable name |
| `asset_catalog` | `Option<String>` | v2+ | Path to an `assets.ron` file. When absent, no asset catalog loads for this project at all — no models/effects/audio/decals are resolvable. If the field is present but the file cannot be loaded (a parse error or a missing file), the game stops on the error screen instead (see [The error screen](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)). `ironhold_cli validate`/`query effects`/`stats` all read this field, not the `assets.ron` convention path, so relocating it is honored (falls back to checking the convention path only when this field itself is unset). |
| `prefab_catalog` | `Option<String>` | v2+ | Path to a `prefabs/prefabs.ron` file. When absent, no prefab catalog loads for this project at all. If the field is present but the file cannot be loaded (a parse error or a missing file), the game stops on the error screen instead (see [The error screen](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)). Same `ironhold_cli validate`/`query prefabs`/`query scenes`/`stats` behavior as `asset_catalog` above. |
| `state_machine_path` | `Option<String>` | v3 | Path to `logic/state_machine.ron` — every project's game logic. When absent, no logic file loads for this project at all (no convention-path fallback once a `.project.ron` exists). If the field is present but the file cannot be loaded (a parse error or a missing file), the game stops on the error screen instead (see [The error screen](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)). `ironhold_cli validate` reads this field the same way the runtime does — see `docs/15_authoring_tools.md`. |
| `model_fixes_path` | `Option<String>` | v1+ | Path to `overrides/model_fixes.ron`. When absent, only the inline `model_fixes` apply. If the field is present but the file cannot be loaded (a parse error or a missing file), the game stops on the error screen instead (see [The error screen](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)). `ironhold_cli validate` reads this field, not the convention path — see `asset_catalog` above. |
| `seat_inputs` | `Vec<SeatInputsDef>` | — | The keys and the controller of each seat, one entry per seat: `seat_inputs: [(seat: "p1", target_next: "KeyT"), (seat: "p2", forward: "ArrowUp", ..)]`. A player takes them from the entry of the seat it sits in, whichever prefab it is. Left out: an empty list (seat p1 takes the engine defaults). See [Where the keys and the controller live](#where-the-keys-and-the-controller-live) and the **`seat_inputs:` entry fields** table further down. Two entries for one seat are a parse error |
| `global_environment` | `Option<EnvironmentMapConfig>` | — | Project-wide fallback IBL lighting |
| `global_key_bindings` | `Map<String, String>` | — | Key name → trigger name (e.g. `"Escape": "toggle_pause"`; key presses are the first events the rules read in a step, see [Same-frame event order](30_runtime_events_and_logic.md#same-frame-event-order)). The value is used **as-is** — do not prefix it with `ui.` (unlike a `Button`'s `action:`, this map's value has no `ui.` stripping). Fires `ui.button_pressed:<trigger>`; `ironhold_cli validate` reports a value with no matching rule/transition/binding as `unreachable_trigger`. If several bound keys are pressed in the same frame, their triggers fire in **key-name order** (text order of the key name as written: digits before capitals before lower-case, e.g. `"Escape"` before `"KeyI"`, `"KeyE"` before `"i"`) on every machine. |
| `global_claimed_gamepad_bindings` | `Map<String, String>` | — | Gamepad button name → trigger name, fired (as `ui.button_pressed:<trigger>`) only for a pad a **live player owns** — the way a joined gamepad player reaches a pause menu (`"Start": "toggle_pause"`). Mirror image of `global_unclaimed_gamepad_bindings`; project file only. Each trigger fires at most once per rendered frame across all pads; works while paused. See [Gamepad-triggered hot join](#gamepad-triggered-hot-join) and [Pausing the game](30_runtime_events_and_logic.md#pausing-the-game). |
| `global_unclaimed_gamepad_bindings` | `Map<String, String>` | — | Gamepad button name → trigger name, project-wide. **Not a general gamepad analogue of `global_key_bindings`** — only ever fires on a gamepad not currently assigned to any live player (a player whose seat's controller hasn't resolved to a real pad yet does not reserve one), intended for join-style triggers. Every seat reads the controller with its own number by default, so **a seat's controller never fires these**: put buttons for a player's own controller (a pause button) in `global_claimed_gamepad_bindings`. Fires `ui.button_pressed:<trigger>` (value used as-is, same as `global_key_bindings`); covered by `ironhold_cli validate`'s `unreachable_trigger` check. See [Gamepad-triggered hot join](#gamepad-triggered-hot-join) below. If one pad presses several bound buttons in the same frame, only the first **by button name** is serviced (text order, e.g. `"East"` before `"South"`). Across all unclaimed pads only **one** trigger is serviced per frame (lowest pad first), so two players pressing Join together join one at a time. |
| `primitive_default_color` | `Option<(f32,f32,f32)>` | — | Default sRGB color for all `kind: "primitive"` prefabs that omit their own `color`. Falls back to grey `(0.7, 0.7, 0.7)` when absent. |
| `stats_path` | `Option<String>` | — | Path to a `stats.ron` file. When absent, the stat system is inactive for this project. If the field is present but the file cannot be loaded (a parse error or a missing file), the game stops on the error screen instead (see [The error screen](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)). `ironhold_cli validate` reads this field, not the `stats/stats.ron` convention path (falls back to checking the convention path only when this field itself is unset). |
| `items_path` | `Option<String>` | — | Path to an `items/items.ron` file. When absent, the inventory system is inactive for this project. If the field is present but the file cannot be loaded (a parse error or a missing file), the game stops on the error screen instead (see [The error screen](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)). `ironhold_cli validate` reads this field the same way — see `asset_catalog` above. |
| `player_inventory` | `( max_slots: N )` | — | Size of the player's bag, 1 to 256, default `( max_slots: 20 )` (see [The player's bag](#the-players-bag)). One bag shared by every player in local co-op. Make it equal to your `InventoryPanel`'s `columns * rows`; `ironhold_cli validate` checks this. Not the `inventory:` field on a prefab, which is a container's own inventory. A value outside 1-256 is a `validate` error; the game still starts and uses the nearest allowed value (the console says so). |
| `damage_popup_style` | `Option<DamagePopupStyle>` | — | Visual style for `Action::ShowDamagePopup` popups. Omit for built-in defaults. See [DamagePopupStyle](#damagepopupstyle) below. |
| `audio` | `AudioConfig` | — | Project-level audio settings. Omit for defaults (`max_volume: 1.0, mute_on_start: false`). See [AudioConfig](#audioconfig) below. |
| `backend_path` | `Option<String>` | — | Path to a `backend.ron` file (online sign-in and leaderboards). When absent, the project runs fully offline and the online actions answer `backend.offline` (no convention-path fallback). Unlike the catalogs above, a `backend.ron` that fails to load does **not** stop the game: it runs offline and says why (`backend.last_error`), by design. See [`backend.ron`](#backendron--backendconfig-). |
| `max_frame_delta_secs` | `Option<f32>` | — | Caps the largest per-frame time delta the whole game clock reports, in seconds. Omit for Bevy's default (0.25s). See [max_frame_delta_secs](#max_frame_delta_secs) below. |
| `ui_scale` | `Option<UiScaleConfig>` | — | Scale the whole UI against a reference resolution so one layout works on any window size. Omit to leave UI scale at exactly 1.0. See [Responsive UI: `ui_scale`](#responsive-ui-ui_scale) below. |
| `model_fixes` | `Map<String, TransformFix>` | v1 only | Inline fixes (v1 only; use `model_fixes_path` in v2+) |

**Example:**
```ron
(
    schema_version: 3,
    project_id: "my_game",
    display_name: "My Game",

    initial_scene: "scenes/start_menu.scene.ron",

    asset_catalog: "assets.ron",
    prefab_catalog: "prefabs/prefabs.ron",
    state_machine_path: "logic/state_machine.ron",
    model_fixes_path: "overrides/model_fixes.ron",

    global_key_bindings: {
        "Escape": "toggle_pause",
    },
    // global_unclaimed_gamepad_bindings: { "South": "join" },  // see Gamepad-triggered hot join
    // seat_inputs: [(seat: "p1", target_next: "KeyT")],  // keys and controller per seat, see Players and seats
    // max_frame_delta_secs: 0.25,  // default; see max_frame_delta_secs below
    // ui_scale: (reference: (1280.0, 720.0)),  // see Responsive UI: ui_scale below
)
```

---

## `scenes/*.scene.ron` — GameSceneV2 ✅

Declaratively defines a scene: entities, UI, lighting, terrain, spawn points.
File extension must be `.scene.ron`.

**Fields:**

| Field | Type | Description |
|-------|------|-------------|
| `schema_version` | `u32` | Must be `2` |
| `name` | `String` | Scene identifier (used in `SceneEvent::Ready`) |
| `tonemapping` | `TonemappingOption` | Tonemapping for all cameras in this scene. Defaults to `AcesFitted`. See below. |
| `lighting` | `Option<SceneLightingV2>` | Ambient, directional, and point light config. See below. |
| `terrain` | `Option<TerrainConfigV2>` | Heightmap-based terrain |
| `spawn_points` | `Map<String, (f32,f32,f32)>` | Named world-space positions |
| `screen_layout` | `Option<ScreenLayoutDef>` | How the screen is shared between local co-op players (2 or more `tags: ["player"]` entities): `Split(orientation: Vertical\|Horizontal\|Grid, dynamic: .., own_viewport_only: ..)`, `Shared(zoom_margin: .., allow_manual_zoom: ..)` or `Single`. Omit for a one-player scene; 2+ players with no layout is an `ironhold validate` error. See [Camera layout (`screen_layout`)](#camera-layout-screen_layout-). |
| `camera_modes` | `Map<String, CameraModeDef>` | Named, switchable camera presets `Action::SetCameraMode` can jump to at runtime (v2). Does not affect what any camera starts as, and is not the co-op layout (that is `screen_layout`). See [`camera_modes:` registry and `SetCameraMode`](#camera_modes-registry-and-setcameramode-v2-) below. |
| `entities` | `Vec<SceneEntityDef>` | Prefab instances to spawn |
| `ui` | `Vec<UiNodeDef>` | UI elements (buttons, labels, rects) to show in this scene |
| `ui_panel` | `Option<UiPanelDef>` | When set, UI elements are laid out in a centered panel box instead of absolute positioning |
| `scene_key_bindings` | `Map<String, String>` | Per-scene key overrides; same format as `global_key_bindings` (value used as-is, no `ui.` prefix). Cleared on each scene load. **Ignored when the scene is loaded as an overlay** (an overlay only contributes its UI; the engine logs a warning) — bind the key in `global_key_bindings` or the base scene instead. Also covered by `ironhold_cli validate`'s `unreachable_trigger` check. Same-frame order: as for `global_key_bindings` (the merged set is one name-sorted map). |
| `scene_unclaimed_gamepad_bindings` | `Map<String, String>` | Per-scene gamepad button overrides; same format and same unclaimed-pad-only behavior as `global_unclaimed_gamepad_bindings`. **Ignored when the scene is loaded as an overlay.** Overlays per-key on top of the project base — a key present here replaces just that entry, every other project-level binding still applies (same merge rule as `scene_key_bindings`). Cleared and rebuilt on each scene load. Also covered by `ironhold_cli validate`'s `unreachable_trigger` check. Same-frame order: as for `global_unclaimed_gamepad_bindings`. |
| `world_labels` | `Vec<WorldLabelDef>` | 3D world-space text labels that project to screen space and face the camera |
| `label_depth_scale` | `Option<LabelDepthScaleDef>` | When set, all labels shrink as camera distance increases. World labels (`world_labels:`, entity `label:`) can override per-label with `depth_scale: false` or `depth_scale: true`. Stat labels/bars (`stat_label`/`world_stat_bar` on a prefab — all four styles, `Ascii`/`Pixel`/`Icon`/`Textured`), and nameplates (`show_nameplates`/`show_player_nameplate`), have no per-widget override — they always simply inherit this scene setting, whether the entity is scene-placed or spawned at runtime via `Action::Spawn` (e.g. a wave-spawned enemy). Tune `reference_distance` to the scene's actual camera-to-widget distance range, not just `Orbit`/`Party`'s `min_radius`/`max_radius` — entities can sit elsewhere in the scene than the camera's own orbit target, so their real distance from the camera can exceed the radius range. A `reference_distance` well outside that real range means the `(reference_distance / distance)` ratio never drops below 1.0, so scaling silently never engages — `ironhold_cli validate --strict` and a scene-load `warn!` both flag this, see [Label depth scaling](#label-depth-scaling-labeldepthscaledef) below for the full field reference, tuning guidance, and validation coverage. |
| `particle_budget` | `Option<u32>` | Maximum live particle count for this scene. Default: `2000`. `Ambient` effects are dropped when full; `Npc` effects are halved; `Player` effects always fire. |
| `target_indicator` | `Option<TargetIndicatorDef>` | Ground-ring decal shown under the selected target entity. Omit to disable. Its `texture` field is an `AssetCatalog.decals` key (despite the field name) — `ironhold_cli validate` checks it exists there. See below. |
| `target_hud` | `Option<TargetHudDef>` | Per-viewport target-name HUD readout for split-screen scenes (2+ players). Omit to disable. See [Per-player split-screen targeting](#per-player-split-screen-targeting) below. |
| `show_nameplates` | `bool` | Enable the nameplate system for NPCs/props in this scene. Default: `false`. When `true`, entities tagged at spawn time display a floating name + pixel stat-bar widget above them. Individual prefabs can override this per-entity via `PrefabDef.nameplate`. Does **not** govern the player's own nameplate — see `show_player_nameplate` below. |
| `nameplate_options` | `Option<NameplateOptionsDef>` | Scene-wide nameplate display configuration. Cosmetic fields (offset, font, colors, bars) apply regardless of `show_nameplates`/`show_player_nameplate`; `faction_filter` only matters when `show_nameplates: true`. Omit to use all defaults. See [Nameplate system](#nameplate-system-nameplateoptionsdef-) below. |
| `max_view_box` | `Option<(f32,f32,f32,f32)>` | Hard XZ movement boundary `(min_x, min_z, max_x, max_z)` in world units. Every player's position is clamped inside this box each physics tick (vertical movement/jumping is unaffected); velocity on the clamped axis is zeroed so the player doesn't jitter against the edge. Intended for local co-op scenes with a shared camera, so players can't wander out of frame — but works for any scene. Omit to disable (most scenes have no boundary). |
| `seats` | `Vec<SceneSeatDef>` | The **open seats** of the scene: seats that start empty and fill by hot join. One entry per seat, `(seat: "p3", prefab: "player_male_green")`, with an optional `spawn_point: "bonus_start"` (default `player_{n}_start`, `n` = seat number from 1). `seat` and `prefab` are required; the prefab must be a GLB (`kind: Actor`) player. `Action::JoinPlayer` fills the lowest free open seat, `Action::JoinPlayerBySeat("p3")` that seat. **A seat is joinable when:** (1) the scene has `screen_layout: Split(orientation: Grid)`; (2) at least 2 players are placed in `entities:` (a single player cannot grow into a split today); (3) a key or unclaimed-pad binding and a rule run `JoinPlayer` or `JoinPlayerBySeat`; (4) the project's `seat_inputs:` has an entry for the seat; (5) the scene has the spawn point (`player_N_start`, or the name written in `spawn_point:`); (6) a seat that plays on the keyboard in such a scene writes `gamepad: None` (below), or a newcomer's controller binds to it. `ironhold validate` checks the structure (1 to 5) and warns about (6). It replaces the old positional prefab list (see "Removed" below). See [Local co-op hot join](#local-co-op-hot-join) below. |

**Example:**
```ron
(
  schema_version: 2,
  name: "main",

  lighting: (
    ambient: (0.35, 0.35, 0.4),     // a cool, fairly dark fill ...
    ambient_brightness: 300.0,      // ... so it needs a high brightness (see the table above)
    directional: (
      color: (1.0, 0.98, 0.92),
      intensity: 12000.0,
      rotation_euler_deg: (-45.0, 35.0, 0.0),
    ),
  ),

  spawn_points: {
    "player_start": (0.0, 4.0, 0.0),
  },

  entities: [
    (
      id: "player_01",
      prefab: "player_warrior",
      transform: (
        translation: (0.0, 4.0, 0.0),
        rotation_euler_deg: (0.0, 0.0, 0.0),
        scale: (1.0, 1.0, 1.0),
      ),
    ),
    (
      id: "chest_01",
      prefab: "chest_01",
      transform: (
        translation: (5.0, 0.0, 3.0),
        rotation_euler_deg: (0.0, 45.0, 0.0),
        scale: (1.0, 1.0, 1.0),
      ),
    ),
  ],

  ui: [
    Button((
      id: "dance_button",
      text: "Dance",
      action: "ui.dance",
      position: (20.0, 60.0),
      size: (150.0, 40.0),
    )),
    Button((
      id: "quit_button",
      text: "Quit",
      action: "ui.quit",
      position: (20.0, 100.0),
      size: (150.0, 40.0),
      requires_quit: true,   // left out on the web, where a tab cannot be closed
    )),
  ],
)
```

### Scene entities (`SceneEntityDef`) ✅

Each entry in the `entities` list places one prefab instance into the scene.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique spawn ID for this instance (used in rules, behaviors, and stat addressing) |
| `prefab` | `String` | required | Key into `PrefabCatalog.prefabs` |
| `transform` | `SceneTransformV2` | `()` | Position, rotation, and scale. All sub-fields optional; defaults to origin, no rotation, scale `(1,1,1)`. |
| `label` | `Option<EntityLabelDef>` | `None` | Floating text annotation above the entity. See [Label depth scaling](#label-depth-scaling-labeldepthscaledef) for per-label `depth_scale` options. |
| `seat` | `Option<SeatRef>` | `None` | Which seat this player takes: `"p1"` to `"p4"`, lowercase. Only for a prefab tagged `"player"` (on any other prefab it is an `ironhold validate` error, `seat_on_non_player`, and the engine ignores it with a warning). Left out means the lowest free seat; write it on every player in a scene with two or more. See [Players and seats](#players-and-seats). |
| `stat_overrides` | `Map<String, f32>` | `{}` | Override the initial value for named stats from the prefab's `stat_templates`. Keys are stat names; unknown keys log a warning. `min`/`max`/`regen`/`thresholds` are unchanged — only the starting value differs. |

**`stat_overrides` example** — place a wounded enemy and an inactive shrine from the same prefabs, without forking them:

```ron
entities: [
    // Full-health enemy
    ( id: "orc_01", prefab: "enemy_orc_melee", transform: ( translation: (10.0, 0.0, 5.0) ) ),

    // Already-wounded enemy — same prefab, starts at 30 HP instead of 100
    ( id: "orc_wounded", prefab: "enemy_orc_melee", transform: ( translation: (15.0, 0.0, 5.0) ),
      stat_overrides: { "health": 30 } ),

    // Inactive shrine — health starts at 0 so its "depleted" threshold fires immediately
    ( id: "shrine_inactive", prefab: "shrine", transform: ( translation: (0.0, 0.0, 10.0) ),
      stat_overrides: { "health": 0 } ),
],
```

> **Note:** `stat_overrides` only applies to scene-placed entities. Dynamically spawned entities via `Action::Spawn` always start at the template `base` value.

### Players and seats

_Used in: `SceneEntityDef.seat`, `Action::Spawn.seat`, `ActionBar.seat`, `Action::CameraShake.seat`, `Action::SetCameraMode.seat`_

A **seat** is a player's place at the table: `"p1"`, `"p2"`, `"p3"` or `"p4"` (at most 4 local players). You name the seat a player takes, and everything that belongs to one player (their viewport, their action bar, their camera actions, their corner label) names the same seat. Seats never change by themselves: p2 stays p2 whatever order the entities are listed in.

RON always writes the seat as a quoted lowercase string, `"p2"` (never `p2` or `2` without quotes). The screen shows it as `P2` (the corner label of a split-screen viewport). Anything else (`"P2"`, `"p0"`, `"p5"`, `"2"`) is a parse error that says what to write.

Viewports follow seat order, not the order of `entities:`: p1 is the left (or top) viewport, p2 the next, and so on. The player in the lowest seat (p1 in any normal scene) also supplies the camera tuning (the prefab's `camera:` block) and is the target of a `Single` layout.

```ron
// scene.ron: two players, each with a seat; their bars name the same seats
entities: [
    (id: "player_01", prefab: "hero_blue",     seat: "p1", transform: (translation: (-2.0, 0.0, 0.0))),
    (id: "player_02", prefab: "heroine_pink",  seat: "p2", transform: (translation: ( 2.0, 0.0, 0.0))),
],
ui: [
    ActionBar((id: "bar_p1", seat: "p1", position: (200.0, 560.0), slots: [(key: "KeyG", do_actions: [/* ... */])])),
    ActionBar((id: "bar_p2", seat: "p2", position: (900.0, 560.0), slots: [(key: "KeyL", do_actions: [/* ... */])])),
],
```

```ron
// logic/state_machine.ron (3rd_person_game_demo): a character-select screen puts the chosen hero into seat p1
Spawn(prefab: "player_male", id: "player_01", spawn_point: "start", seat: "p1")
// camera actions can target one seat
CameraShake(duration_secs: 0.4, intensity: 0.15, seat: "p2")
SetCameraMode(mode: "topdown", seat: "p2")
```

**What "left out" means.** A seat is optional everywhere, but each place reads a missing `seat:` differently, because each has a different job:

| Where | `seat:` left out means | Why |
|---|---|---|
| Scene entity (`entities:`) | The lowest free seat. Every player with an explicit `seat:` is placed first, then players without one fill the lowest seats still free. The engine warns only when such a player ends up anywhere but p1, so a one-player scene without `seat:` stays silent. `ironhold validate` reports `missing_seat` (an error) as soon as a scene has two or more players and one of them has no `seat:` | A scene is a fixed cast, so "who is p2" should be written down. With one player there is nothing to mix up. |
| `Spawn` | p1. The spawn is **refused** (with a warning, nothing appears) when that seat is already filled, also by a `Spawn` earlier in the same action list; `Despawn` the old player first. `ironhold validate --strict` warns (`missing_seat`) about a `Spawn` of a player without a seat when a scene already places a player | A runtime spawn is usually a character select or a respawn, which replaces the one player. It never moves to another seat by itself, because that would hide a wrong seat. |
| `ActionBar` | p1 (a bar without a seat belongs to the player in seat p1) | A single-player bar needs no seat. In a scene with two or more players, `ironhold validate --strict` warns (`action_bar_without_seat`) in case the bar was meant for someone else. |
| `CameraShake`, `SetCameraMode` | Every camera in the scene | A shake or a camera switch is usually for the whole scene. Left out, `CameraShake` shakes every orbit or shared camera, and `SetCameraMode` switches every camera except a shared (`Shared`) camera, which cannot be switched. Name a seat to affect only that player's viewport (nothing happens, with a warning, if nobody is in that seat in the scene). |

Note the difference in the last row: for an `ActionBar` the missing seat means p1, for camera actions it means everybody.

**Two players, one seat.** Give each player their own seat. If two entities in a scene ask for the same seat, `ironhold validate` reports `duplicate_seat` (an error). At run time the first one keeps the seat, the later one takes the lowest free seat instead, and the console warns `seat p2 is already taken in this scene; this player takes seat p3. Give each player its own seat.` Its label, bar and camera actions then follow the new seat, not the one you wrote.

**Ties go by seat.** When two players are equally near, p1 comes before p2 ([When two things tie](30_runtime_events_and_logic.md#when-two-things-tie)): the player a monster sees or investigates, and the order simultaneous interact presses are handled in (both players act).

**Seat gaps.** Players in p1 and p3 with nobody in p2 still get adjacent viewports (the second one is labelled P3), and a player who joins seat p2 later lands in the third quadrant; `ironhold validate --strict` warns (`seat_gap`) for a scene that places players. A seat that a `Spawn(seat: ..)` fills later does not count as a gap.

A `seat:` on a prefab that is not tagged `"player"` (or that is tagged both `"player"` and `"flycam"`, which spawns as a flycam) is an `ironhold validate` error (`seat_on_non_player`) and ignored at run time with a warning. A scene that places players and has an `ActionBar` for a seat nobody is in (and no open seat in `seats:` can fill) warns when it loads. Seat checks are listed in [15_authoring_tools.md](15_authoring_tools.md) under "Players, items and dialogue" (`duplicate_seat`, `missing_seat`, `seat_on_non_player`, `unknown_seat_ref`) and the strict-only checks (`seat_gap`, `action_bar_without_seat`).

#### Where the keys and the controller live

A seat says **who controls** a player (keys and controller); the prefab says **what is controlled** (the character, and its control scheme). The keys and the controller of each seat are written once, in the project file:

```ron
// my_game.project.ron
seat_inputs: [
    (seat: "p1", target_next: "KeyT"),   // everything else: engine defaults (WASD, Q/E turn, Space, ShiftLeft run), controller 1
    (seat: "p2", forward: "ArrowUp", backward: "ArrowDown",
     turn_left: "ArrowLeft", turn_right: "ArrowRight",       // the arrows turn this seat ...
     strafe_left: None, strafe_right: None,                  // ... and it does not strafe (A/D are p1's)
     jump: "Enter", run: "ShiftRight", target_next: "KeyM"), // controller 2; run and target_next are written because
                                                             // a key left out is the SAME default key for every seat
    (seat: "p3", forward: "KeyI", /* ... */ gamepad: None),  // keyboard only
],
```

and a prefab keeps only its trait, the control scheme: `components: ( controls: FirstPerson, .. )`. A player takes its keys and controller from the entry of the seat it sits in (`seat:` on its scene entity or `Spawn`), whichever prefab it is: the same prefab at `"p1"` and `"p2"` gets different keys. `Action::JoinPlayer` takes the joiner's keys from the entry of the seat it takes, not from the joiner prefab.

| What you write | What it means |
|---|---|
| Seat p1 has no entry | The engine defaults, silently: a single-player project writes nothing |
| Seat p2 to p4 has no entry | `ironhold validate` reports `seat_unconfigured` (an error), and at run time the seat gets the default keys, the same as seat p1, with a warning. Write one entry per seat you use |
| A key left out of an entry | The engine default, **the same default for every seat**. Give each extra seat its own `run` and `target_next` (about 7 fields for a keyboard seat), or two seats share a key (`seats_share_key`). The same goes for the strafe and turn keys: write `turn_left`/`turn_right` (and `strafe_left`/`strafe_right`, or `None` to unbind them) for every extra seat |
| `gamepad:` left out | The seat's own number, counted from 1 (p1 reads controller 1). Every project now seeds controller 1 for the player in seat p1 |
| `gamepad: None` | Keyboard only |
| `gamepad: 2` | Controller 2. `0` is a parse error. There is no upper limit: a number above the connected controllers is simply never filled |
| A seat that only fills by joining | It ignores its `gamepad:` (a joiner binds the controller that pressed the join button) |
| A hot-join scene | Keyboard seats of a scene with join slots write `gamepad: None`, or a newcomer's controller binds to them instead of joining (`ironhold validate --strict` warns: `join_scene_seat_seeds_pad`). A player that joined and is later replaced by an `Action::Spawn` into its seat is placed by seat number and does **not** keep the controller it joined with |

The entry's fields are listed in the **`seat_inputs:` entry fields** table further down; the control scheme in [Control schemes](#control-schemes); how a controller finds its player in [How a controller gets assigned to a seat](#how-a-controller-gets-assigned-to-a-seat-). One consequence of the controller default: controller 1 now belongs to the player, so `global_unclaimed_gamepad_bindings` never fire from it. Put buttons for a player's own controller (a pause button) in `global_claimed_gamepad_bindings`.

#### Changed: key roles (A/D strafe, Q/E turn) and the `camera_*` keys

Phase C of the third-person camera controls made the keys the same in every control scheme. Old project files fail to load with a hint on the seat entry (they fire only for a `seat_inputs:` entry of the project file: prefab `inputs:` is gone, and `InputMap` is never written in RON):

| Old | Now |
|---|---|
| `left`, `right` | **Removed.** They were the turn keys in `ThirdPerson` and the sideways keys in `FirstPerson`. Write `turn_left`/`turn_right` (Q/E by default) for keys that turn the character, or `strafe_left`/`strafe_right` (A/D by default) for keys that move it sideways |
| `strafe_mouse_button` | **Removed.** `strafe_left`/`strafe_right` (A/D) always strafe. Hold the right mouse button to turn the character with the camera, or the left button to orbit the camera only |
| `look_left`, `look_right`, `look_up`, `look_down` | **Renamed** `camera_left`, `camera_right`, `camera_up`, `camera_down` (`CameraConfig.look_speed` keeps its name) |
| default A/D = turn, Left mouse + A/D = strafe | A/D strafe, Q/E turn, in both control schemes; no mouse button changes a key |
| `gamepad_deadzone` | **Removed** (a leftover one fails to load with a hint). Split into `left_stick_deadzone` (0.15) and `right_stick_deadzone` (0.22), now a scaled radial zone (plus a small axial zone on the third-person right stick, so its two jobs stay apart), see [Stick dead zones](#stick-dead-zones) |

Migrating a seat: a `left`/`right` that turned becomes `turn_left`/`turn_right`; since a key left out is the same default for every seat, write `strafe_left: None, strafe_right: None` for every seat other than the one that plays on A/D.

#### Removed: `player_index` and `owner_player`

Seats replace two numeric fields. Both fail to load with a hint that names `seat:`; the number maps to a seat name by adding one (`0` was the first player, which is `"p1"`).

| Old | New |
|---|---|
| `player_index: N` on a player prefab (`prefabs.ron`) | no field on the prefab; write `seat: "p{N+1}"` on the scene entity (and on a `Spawn` of that prefab) |
| `join_prefab_keys: [None, None, "x", "y"]` on a scene | `seats: [(seat: "p3", prefab: "x"), (seat: "p4", prefab: "y")]`: list position N (from 0) is seat p{N+1}; one entry per `Some` slot, drop the `None` entries. The CLI (`ironhold validate`) prints this hint; in the browser the scene fails to load with the parse error in the console only |
| `owner_player: N` on an `ActionBar`, `CameraShake` or `SetCameraMode` | `seat: "p{N+1}"` |
| `inputs: (..)` on a player prefab (`components.inputs`) | the keys and the controller move into the project's `seat_inputs: [(seat: "p1", ..)]`; the scheme becomes `components.controls`; `target_range` becomes `components.target_range`; `gamepad_index: N` becomes `gamepad: N+1` (controllers count from 1; the seat's own number is the default). Only one prefab is reported at a time: search `prefabs.ron` for `inputs:` |
| `controls:`, `gamepad_index:` or `target_range:` inside a `seat_inputs:` entry | `controls` and `target_range` go on the prefab's `components`; `gamepad_index` is `gamepad:`, counted from 1 |

Example: `player_index: 1` becomes `seat: "p2"` on the scene entity, `owner_player: 0` becomes `seat: "p1"`.

Where you see the hint depends on the file. `ironhold validate` prints it for every file kind. The in-game error screen shows it only for the project file and the catalogs it loads (the prefab catalog, the state machine and the items); a leftover field in a scene, a behavior or a dialogue is not shown there. If a scene does not load and the error screen has no hint, run `ironhold validate` or open the browser console.

### Tonemapping (`TonemappingOption`)

Applied to **all cameras** spawned for the scene (flycam, orbit camera, and fallback camera). Omit the field to get the default.

| Value | Style | Notes |
|-------|-------|-------|
| `AcesFitted` *(default)* | Cinematic, high-contrast | No LUT. Good for most 3D scenes. |
| `None` | Raw linear | Colours clip at 1.0. For flat / stylised scenes. |
| `Reinhard` | Smooth, muted | Can look washed out at high exposures. |
| `ReinhardLuminance` | Detail-focused | Preserves hue better than plain Reinhard. |
| `SomewhatBoringDisplayTransform` | Neutral, predictable | Minimal artistic flavour. |

`TonyMcMapface` and `BlenderFilmic` are not available — they require a LUT texture which reduces performance and is not compatible with the web baseline. See [Rendering philosophy](#rendering-philosophy).

### Lighting (`SceneLightingV2`)

**`SceneLightingV2` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `ambient` | `Option<(f32,f32,f32)>` | engine default | Scene-wide ambient light colour as sRGB. Omit both `ambient` and `ambient_brightness` to get the engine default (white at brightness `80`). Components must be finite (not `NaN` or `inf`) and `>= 0`. If either `ambient` or `ambient_brightness` is invalid, it is an `ironhold validate` error, and at runtime the engine logs a warning and ignores **both** fields, using the engine default (white at brightness `80`), so a valid colour next to a bad brightness is dropped too. |
| `ambient_brightness` | `Option<f32>` | `150.0` (when `ambient` is set) | How strong the ambient fill is (a multiplier on the colour; the unit is cd/m²). Setting only this keeps a white colour. Must be finite and `>= 0` (same validate error and runtime fallback as `ambient`). **Darker colours count for much less than they look**: the engine treats colour values non-linearly (1.0 counts as 1.0, 0.7 as about 0.45, 0.5 as about 0.21, 0.35 as about 0.10, 0.25 as about 0.05), so the brightness you need is roughly `80 ÷` that number to match the default: a mid-grey `(0.5, 0.5, 0.5)` needs about `380`, a dark `(0.25, 0.25, 0.25)` about `1600`. `ambient: (1.0, 1.0, 1.0), ambient_brightness: 80.0` reproduces the default exactly. **Careful:** adding only `ambient:` uses brightness `150`, not `80`, so set `ambient_brightness` explicitly whenever you set a colour. |
| `directional` | `Option<DirectionalLightDefV2>` | none | A single directional (sun) light |
| `point_lights` | `Vec<PointLightDefV2>` | `[]` | Point (omnidirectional) lights |
| `shadow_map_size` | `Option<u32>` | `2048` | Texel resolution of the directional-light shadow atlas. Must be a power of two from `64` to `4096` (the cap is GPU memory: an 8192 map costs about 1 GiB for the directional light and 1.5 GiB per shadow-casting point light, which loses the device in a browser; anything else is an `ironhold validate` error, and at runtime it logs a warning and uses `2048`). Lower values (`512`, `1024`) improve GPU performance; higher values (`4096`) give sharper shadows on large scenes. |
| `point_shadow_map_size` | `Option<u32>` | `1024` | Texel resolution of each point-light shadow cube face. Same rule applies (a power of two from `64` to `4096`; the runtime fallback is `1024`). Only relevant when a point light has `shadows_enabled: true`. |

Ambient light and both shadow-map sizes are written on **every** base-scene load: a scene that does not set them goes back to the engine default instead of inheriting the previous scene's value. An overlay's `lighting:` block is ignored (only the base scene lights the world).

**`DirectionalLightDefV2` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `color` | `(f32,f32,f32)` | required | sRGB colour |
| `intensity` | `f32` | required | Illuminance in lux |
| `rotation_euler_deg` | `(f32,f32,f32)` | required | Euler angles in degrees (XYZ order) |
| `shadows_enabled` | `bool` | `true` | Whether this light casts shadows |
| `shadow_distance` | `Option<f32>` | engine default | Maximum world-unit distance at which shadow cascades are rendered. Must be finite and greater than `0.1` (anything else is an `ironhold validate` error; the engine would panic). Tune downward for sharper shadows on a small scene; set to the full scene depth on large showcases. |
| `cascade_overlap` | `Option<f32>` | `0.2` | Fraction of each cascade's range that overlaps the next cascade (`0.0` up to but not including `1.0`; `1.0` is an `ironhold validate` error, the engine would panic). A wider overlap blends the transition zone so the seam between cascades is invisible. `0.5` eliminates most visible seam bands on large flat surfaces. |
| `num_cascades` | `Option<u32>` | `4` | Number of shadow cascade splits, at least `1` (`0` is an `ironhold validate` error). Fewer cascades (`1`–`2`) reduce the GPU shadow pass cost significantly; more cascades give better shadow resolution over large distances. |

**`PointLightDefV2` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `position` | `(f32,f32,f32)` | required | World-space position |
| `color` | `(f32,f32,f32)` | `(1,1,1)` | sRGB colour |
| `intensity` | `f32` | `800.0` | Luminous power in lumens (≈ a bright 60 W bulb) |
| `radius` | `f32` | `0.0` | Sphere radius for specular highlights |
| `range` | `f32` | `20.0` | Maximum reach in world units |
| `shadows_enabled` | `bool` | `false` | Whether this light casts shadows (expensive — use sparingly) |

**Example (full lighting block):**
```ron
lighting: (
  ambient: (0.5, 0.6, 0.85),   // cool fill at about the default strength; darker tints need even more brightness
  ambient_brightness: 200.0,

  directional: (
    color: (1.0, 0.95, 0.85),
    intensity: 30000.0,
    rotation_euler_deg: (-45.0, 25.0, 0.0),
    shadows_enabled: true,
    shadow_distance: 450.0,
    cascade_overlap: 0.5,
  ),

  point_lights: [
    (
      position: (0.0, 15.0, -40.0),
      color: (0.5, 0.7, 1.0),
      intensity: 80000.0,
      range: 60.0,
    ),
  ],
),
```

### Label depth scaling (`LabelDepthScaleDef`)

Controls how labels scale with camera distance. Set at scene level; individual labels can opt out.

Together, `reference_distance` and `min_scale` define a **working band**: labels are full size from
`0` to `reference_distance`, shrink proportionally between `reference_distance` and
`reference_distance / min_scale`, and are flat (at `min_scale`) beyond that. For example,
`(reference_distance: 8.0, min_scale: 0.5)` means full size out to 8m, shrinking to half size by
16m, then holding at half size beyond that. **Pick `reference_distance` near where your camera
normally sits** — typically somewhere in the middle of your `Orbit`/`Party` camera's
`min_radius..max_radius` range (or, if the camera's *target* isn't at the camera's own position —
e.g. NPCs standing elsewhere in the scene — near the camera's actual distance to the entities you
care about, which can be larger than the orbit radius alone).

**This system only ever shrinks, never grows.** A label closer than `reference_distance` stays
pinned at its authored size (scale never exceeds 1.0) — so if labels look oversized when the
camera is zoomed all the way in, lowering `reference_distance` won't fix it; that's a
font-size/offset tuning problem instead, unrelated to this system.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `reference_distance` | `f32` | `20.0` | Camera distance where labels are at their authored size. Zoom closer than this and nothing changes. Zoom further and they shrink in proportion to distance — at twice this distance they are half size. `20.0` matches the engine's own fallback `Orbit` camera's `max_radius` (used when a player prefab authors no `camera`/`camera_mode` at all), so leaving this at default on an out-of-the-box camera sits right at the edge of its zoom-out range rather than outside it — but a *custom* camera range far from `20.0` (e.g. a top-down or first-person project) can still reproduce the "labels never shrink" bug if left untuned. `ironhold_cli validate --strict` and a scene-load `warn!` both flag a `reference_distance` far outside the scene's reachable camera range — see below. |
| `min_scale` | `Option<f32>` | `None` | Minimum scale floor as a fraction of authored size (0.0–1.0) — together with `reference_distance` this sets where the working band ends (see above). `0.25` means labels never shrink below 25% of their authored size. Omitting `min_scale` means no floor — labels scale toward zero at extreme distances (usually not what you want; a very small but nonzero floor like `0.2`–`0.5` keeps distant labels legible instead of vanishing). |

**Fields** — `world_labels:` (scene-level, `WorldLabelDef`) and entity `label:` (per-entity, `EntityLabelDef`) share every field except how they're positioned:

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | — (required, `WorldLabelDef` only) | Scene-unique identifier for this world label. Not present on `EntityLabelDef` — a `label:` is already scoped to the one entity it's attached to. |
| `text` | `String` | — (required) | The label's text. Supports `\n` for multiple lines. Renders in `Camera2d` screen space, projected from the label's world position each frame. See the em-dash warning below. |
| `translation` (`WorldLabelDef`) / `offset` (`EntityLabelDef`) | `(f32, f32, f32)` | required for `WorldLabelDef`; `(0.0, 7.0, 0.0)` for `EntityLabelDef` | `WorldLabelDef.translation` is an absolute 3-D world position. `EntityLabelDef.offset` is relative to the entity's own origin — the `7.0`-metre-up default is tuned for wide open-world signage, not character-scale entities; override it (e.g. `2.2`) for anything human-sized or a label floats far overhead. |
| `font_size` | `f32` | `18.0` | Font size in screen pixels at `reference_distance` (see `label_depth_scale` above). |
| `color` | `(f32, f32, f32, f32)` | near-white | Linear RGBA (0.0–1.0). |
| `depth_scale` | `Option<bool>` | `None` (inherit scene) | Per-label depth-scale override — see below. |

Entity `label:` auto-hides when its attached entity is hidden (`Action::SetEntityVisible`) — see that action's row above. `world_labels:` has no attached entity (it's a fixed world position, e.g. a room sign) and so has nothing to auto-hide against.

> **Never use a non-ASCII character (em-dash `—` U+2014, curly quotes, `→`, `×`, `·`, accented
> letters, anything outside plain ASCII) in any in-game `text:` field.** The engine's embedded UI
> font's glyph coverage is ASCII-only (`U+0020..U+007E`, confirmed by enumerating its cmap) — any
> character outside that range renders as a visible tofu box, not the intended glyph. Confirmed
> pre-existing across multiple shipped projects (e.g. `custom_materials`'s own title label, and 20
> more occurrences found in `particles_demo`/`effect_mayhem_demo` once the CLI check below was
> widened past dashes) — see `planning/backlog.md` ▸ Bugs. This applies to every `text:` field
> that renders through the game's own font: scene `ui:` `Label`/`Button` text, entity `label:`,
> `world_labels:`, dialogue `speaker`/`body`/choice `label`, `ShowFloatingText`/`ShowDamagePopup`.
> It does NOT apply to comments or documentation (including this file) — those are rendered by
> whatever markdown viewer or IDE you're reading them in, not by this engine's font.
> `ironhold_cli validate --strict` (`non_ascii_char_in_text`) catches any non-ASCII character at
> design time in `Label`/`Button`/`EntityLabel`/`WorldLabel` `text:` fields and dialogue
> `speaker`/`body`/choice `label` — but NOT in `ShowFloatingText`/`ShowDamagePopup`, since those
> strings are Action-authored and often interpolated/dynamic, not a static schema field this check
> can statically inspect.

**Per-label override** — both `WorldLabelDef` and `EntityLabelDef` accept a `depth_scale: Option<bool>` field:
- `depth_scale: false` — pin this label at its authored size regardless of scene setting
- `depth_scale: true` — force depth scaling on even if the scene has no `label_depth_scale` block (uses `reference_distance: 20.0`, no floor)
- `depth_scale` omitted — inherits the scene setting (default)

`stat_label`/`world_stat_bar` (all four styles) and nameplates have no per-widget override at all
— they always simply inherit the scene setting, so a `label_depth_scale` block affects every
floating widget in the scene at once, not just nameplates. Check your smallest `font_size`/bar
`size` against `min_scale` — e.g. a 14px stat label with `min_scale: 0.5` reads as low as 7px at
range.

> **Validation coverage.** Both silent-failure modes below get design-time *and* runtime signal —
> a CLI check alone would never reach a designer working from a prebuilt WASM build with no
> `ironhold_cli` access:
> - **`min_scale` outside `[0.0, 1.0]`** — without this check, a value `> 1.0` (e.g. `1.5`) would
>   pin every depth-scaled widget in the scene at that factor forever; a negative value is
>   silently inert (no effect on scaling) rather than doing anything useful. `ironhold_cli
>   validate` reports this as a **hard error** (not `--strict`-gated), and the engine clamps the
>   value to `[0.0, 1.0]` at scene load with a matching `warn!`.
> - **`reference_distance` far outside the scene's reachable camera range** — the exact
>   misconfiguration described above. `ironhold_cli validate --strict` reports this as a warning
>   (a heuristic band, not a provable misconfiguration — see the CLI's own message for the range it
>   compared against and a suggested value), and the engine logs a matching scene-load `warn!`. The
>   range considered is the union of every reachable player camera's radius (`Orbit`/`Party`'s
>   `min_radius`/`max_radius`, a `Follow` camera's fixed `offset` distance, the open seats' (`seats:`) prefabs
>   local-coop character-select variants, and the scene's own `camera_modes:` registry) — a scene
>   whose only cameras are `Fixed`/`FirstPerson`/`Flycam` (no radius concept), whose player cameras
>   are suppressed by a `tags: ["flycam"]` entity (spectator mode), or with no player prefabs at
>   all, is skipped rather than false-flagged.
>
>   **The two `reference_distance` checks don't see identical camera sets.** The CLI additionally
>   scans every project-wide `Action::Spawn` rule for a player-tagged prefab that might only ever
>   be spawned dynamically (not scene-placed) — `3rd_person_game_demo`'s own player is the
>   motivating example, spawned entirely from `state_machine.ron`'s entry_actions. The runtime
>   `warn!` only sees players already present when the scene finishes loading, so it has no
>   equivalent for a dynamically-spawned-only player: that scene gets **no runtime console
>   warning at all**, only the CLI check catches it. If you don't have `ironhold_cli` access and
>   your project spawns its player this way, running `ironhold_cli validate --strict` (or
>   temporarily placing a player directly in the scene to test in-browser) is the only way to
>   verify this setting.

> **Stacking multiple widgets on one entity — use `screen_offset`, not slightly different
> `offset`s.** A `stat_label` and `world_stat_bar` tracking the same entity are two independent
> `WorldLabel`s, each perspective-projected separately. If they're given close-but-not-identical
> world-space `offset`s (e.g. `2.8` vs `3.1`) to stack a number above its bar, the *world* gap
> between them projects to a *pixel* gap that grows the closer the camera gets and shrinks the
> farther out it gets — the same widget stack that looks fine at one zoom level visibly spreads
> apart or collapses at another (a real bug, caught via a playtest screenshot). Fix: give
> co-located widgets the SAME `offset`, and use each one's `screen_offset` (`StatLabelDef`/
> `WorldStatBarDef`) — a pixel-space offset applied after projection — for the stacking instead.
> `screen_offset` doesn't scale with camera distance on its own, but IS scaled by the same
> depth-scale factor as everything else here, so the whole stack still shrinks together as one
> cohesive unit rather than the gap staying a fixed size while the widgets around it shrink.
> `screen_offset` is available on `stat_label`/`world_stat_bar` only — scene `world_labels:` and
> entity `label:` don't have it yet.
>
> **The three widget types default to different `offset`s** (`nameplate_options.offset` `2.4`,
> `StatLabelDef.offset` `2.5`, `WorldStatBarDef.offset` `2.8`) — so simply omitting `offset` on a
> new prefab's `stat_label`/`world_stat_bar` re-creates this exact drift bug. You must set `offset`
> explicitly, matching whatever value your nameplate (or other reference widget) uses.
> `nameplate_options.offset` is scene-wide with no per-prefab override, so it's usually the value
> every prefab in the scene copies — if you change it, every prefab sharing it needs re-tuning.
>
> **Picking `screen_offset` values for a new creature:** you do not need to convert metres to
> pixels. `screen_offset` is in the same pixel-space unit as `font_size` and the bar's own `size`
> — just clear the number by roughly its own `font_size`, and the bar by roughly its own height,
> tuning by eye. (`3rd_person_game_demo`'s `enemy_zombie` stacks its health number ~21px above its
> bar — its `font_size` is 14, plus a few pixels of padding — a good rule of thumb to start from.)
> If a creature is much shorter/taller than the scene's nameplate offset (see `enemy_snake` in the
> same project), share a separate offset among the widgets you control instead of the nameplate's
> — there's no per-prefab nameplate offset override today, so the nameplate itself will sit apart;
> that's a distinct, known limitation, not the bug this section is about.

**Example** (a scene whose camera zooms between roughly 5m and 20m):
```ron
label_depth_scale: (
  reference_distance: 10.0,  // ~midpoint of the camera's zoom range
  min_scale: 0.4,
),

// In entities — a nearby header pinned at full size:
label: (text: "Header", depth_scale: false),
```

### Target indicator (`TargetIndicatorDef`)

A flat, double-sided, unlit ground-ring decal that tracks the selected entity's XZ position each frame.
Add a `target_indicator:` block to a scene RON to enable it; omit the field to disable silently.
The texture key must exist in the scene's `assets.ron` `decals:` map.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `texture` | `String` | *(required)* | Decal catalog key from `assets.ron` `decals:` section — **not** the `textures:` section. |
| `radius` | `f32` | `1.0` | Ring radius in metres. The quad is scaled to `radius × 2` in X and Z. |
| `color` | `(f32, f32, f32, f32)` | `(0.3, 0.8, 1.0, 0.75)` | RGBA tint — scene-level fallback used when a prefab has no `indicator_color` or `indicator_category`. |
| `offset_y` | `f32` | `0.05` | Y lift above ground to avoid z-fighting. |
| `named_colors` | `HashMap<String, (f32,f32,f32,f32)>` | `{}` | Named colour palette for per-prefab `indicator_category` lookups. Keys are arbitrary strings (e.g. `"enemy"`, `"ally"`); values are RGBA. A category key absent from this map falls through to `color`. |

**Ring colour resolution** (highest precedence first):
1. Prefab `indicator_color` — direct RGBA override on the selected entity's `PrefabDef`
2. Prefab `indicator_category` — string key looked up in `named_colors`
3. Scene-level `color` — fallback for any prefab that declares neither

> **Silent fallthrough:** if a prefab's `indicator_category` key is not present in `named_colors`
> (including a typo or case mismatch), the ring silently falls back to the scene-level `color`.
> There is no error at load time. Double-check key spelling if the wrong colour appears.

The indicator only appears when an entity is selected (via click or Tab). It disappears on `ClearTarget`,
when the target entity is hidden with `SetEntityVisible(visible: false)` (e.g. dead) or despawned, or when a new scene loads.
Entities must have `click_selectable: true` or `targetable: true` in their `PrefabDef` to be selectable.

**`assets.ron` entry** (`texture:` must be in the `decals:` section, not `textures:`):
```ron
decals: {
  "target_ring": "shared/textures/decals/ring_thick.png",
},
```

**`scene.ron` usage:**
```ron
target_indicator: (
  texture: "target_ring",  // key from assets.ron decals:, NOT textures:
  radius: 1.2,
  color: (0.3, 0.8, 1.0, 0.75),  // cyan fallback for prefabs with no category
  offset_y: 0.05,
  named_colors: {
    "enemy":    (1.0, 0.15, 0.15, 0.85),  // red
    "creature": (1.0, 0.75, 0.15, 0.85),  // gold
  },
),
```

**`prefabs.ron` usage:**
```ron
// Category-driven colour (key must match a named_colors entry in the scene):
"enemy_orc_melee": (
  targetable: true,
  click_selectable: true,
  indicator_category: "enemy",
  ...
),
// Direct per-prefab RGBA override (bypasses named_colors entirely):
"special_boss": (
  targetable: true,
  indicator_color: (0.8, 0.0, 0.9, 0.95),  // unique purple ring
  ...
),
// No fields set → uses scene-level color fallback:
"neutral_npc": (
  targetable: true,
  ...
),
```

### Per-player split-screen targeting

_Used in: local co-op / split-screen scenes with 2+ `tags: ["player"]` entities._

Each player has their own independent target — clicking or Tab-cycling as player 2 no longer
overwrites player 1's selection. This changes three things about the pre-existing targeting
feature (click-to-select, Tab-cycle, the target indicator ring, above) once **2+ players are
present**, and adds one new opt-in RON block:

**Target indicator rings are tinted per-player.** Whenever 2+ players are present (checked by
counting player entities directly — **including party/shared-camera mode**, not just real
split-screen), every ring uses the same fixed palette as the "P{n}" corner HUD label
(`PLAYER_LABEL_COLORS` — P1 blue, P2 pink, P3 green, P4 red, matching `local_coop_demo`'s room6
tints; see "Split-screen player HUD labels" below) instead of the usual
`indicator_color`/`indicator_category`/scene `color` precedence — so it's visually obvious whose
ring belongs to whom when two players are looking at different (or the same) entity at once. If
both players select the same entity, both rings render, coincident, each in its own player's
colour — there is no deduplication. **Single-player scenes are completely unaffected** — the ring
keeps the usual prefab/category/scene colour precedence exactly as documented above.

> **Restricting a ring to its owner's viewport only.** By default the tinted ring above is still
> visible in *every* split viewport, not just its owner's — a P2 ring shows up in P1's half of the
> screen too. To instead make each player's ring visible only in their own viewport, set
> `own_viewport_only: true` in the scene's `screen_layout: Split(..)` — see
> [Per-viewport target ring visibility](#per-viewport-target-ring-visibility-own_viewport_only)
> under [Split-screen camera](#split-screen-camera-screen_layout-split-) below. This only changes
> *where* a ring renders — it does not change or replace the tinting described above.

**The legacy `target_display`/`target_name`/`target_id` `GameVariables` (see "GameVariables
auto-written by capabilities" below) go blank whenever 2+ players are present** — the same
player-count check as the ring tinting above, **including a shared-camera (`Shared`) scene** — rather than showing only
one player's value with no indication that a second player's selection isn't reflected. If your
project authored a `Label` bound to `target_display` for a single-player HUD and later adds a
second player, that label will read blank once a second player is present. Use the new
`target_hud:` block below instead — **but only for split-screen scenes**: a `Shared` 2-player
scene has no `SplitViewportSlot` camera for `target_hud:` to attach to, so it gets no readout at
all today (blank legacy vars, no replacement) — a known Phase 1 gap, not yet built. **Single-player
scenes are unaffected** — the vars keep populating exactly as before.

**Only the primary player's selection drives `state_machine.ron`/behavior `do_actions`
through the shared pipeline.** The player in seat p1 is "primary". `{target}`
substitution in `state_machine.ron`/behaviors still resolves against the
primary player's target only — a second (or third, or fourth) player's selection drives their own
visual feedback (ring, HUD readout) but has no effect on those global `do_actions`.

**Action bars are the one exception, as of per-player action bars (below).** A bar tagged with
`seat:` resolves its own slots' `{target}` (the rewrite and the no-target gate) against
*that bar's own player's* selection, not the primary player's — see "Per-player action bars
(split-screen)" under `ActionBar` for the field and its scope boundaries (a rule that overrides a
slot's intent is the one path that still falls back to the primary player's target).

> **`target.clicked:{id}` fires for every player's click, unlike `target.changed`/
> `target.cleared` (primary-player only).** A rule matched on `target.clicked:{id}` already has
> the clicked entity's exact id in the event name itself — write the rule's `do_actions` against
> that id directly (or `{self}` inside a matching behavior file), not `{target}`. Using `{target}`
> in a `target.clicked:{id}`-triggered rule resolves against the *primary* player's target, which
> may be a different entity than the one just clicked if a non-primary player did the clicking.

**One physical mouse can only ever click-select for one player per click** — an unavoidable,
accepted limitation, not a bug. Tab-cycling (each player bound to their own `target_next` key —
or a gamepad button, since co-op commonly pairs one keyboard player with one gamepad player) is the
only mechanism that lets both players change their target in the same moment.

#### Per-viewport target HUD readout (`TargetHudDef`)

_Used in: `GameSceneV2.target_hud`_

Opt-in — omit this field entirely to skip the per-viewport readout (the legacy `target_display`
`GameVariables` above still exist for single-player scenes regardless). When set, each
split-screen viewport (any camera tagged `SplitViewportSlot` — `Vertical`/`Horizontal`/`Grid`)
automatically gets its own bottom-left-anchored text readout showing that viewport's own player's
currently selected target — independent of every other player's. **Fully engine-automatic
placement**, same "no opt-out, no repositioning" precedent as the "P{n}" corner label (below) —
only the text format/font/colour are configurable.

| Field | Type | Default | Description |
|---|---|---|---|
| `show` | `TargetHudDisplay` | `Full` | Which of prefab/id/name to display. `Full` = `"prefab_key id"` (matches the legacy `target_display` format, e.g. `"enemy_orc_melee orc_01"`); `NameOnly` = prefab catalog key only; `IdOnly` = per-instance spawn id only. |
| `font_size` | `f32` | `16.0` | Screen-space font size in pixels. |
| `color` | `(f32, f32, f32, f32)` | `(0.9, 0.9, 0.9, 1.0)` | Text colour (sRGB RGBA). |

```ron
// scene.ron
target_hud: (
  show: Full,
  font_size: 16.0,
  color: (0.9, 0.9, 0.9, 1.0),
),
```

`Shared` and single-player scenes never get a readout — like the corner label, there is no
`SplitViewportSlot` camera to attach one to. Has no effect if authored on a scene with 0-1 players.

### Nameplate system (`NameplateOptionsDef`) ✅

_Used in: `GameSceneV2.nameplate_options`_

Enable the nameplate system on a scene by setting `show_nameplates: true`. Each spawned NPC/prop entity that passes the faction filter and has no `nameplate: false` override receives a floating widget above it: a name line (from `PrefabDef.display_name` or the prefab key) plus any number of pixel stat bars. The widget hides automatically when the camera moves beyond `max_distance`.

The whole widget (name text + all bars) inherits the scene's [`label_depth_scale`](#label-depth-scaling-labeldepthscaledef) setting, same as `stat_label`/`world_stat_bar` — no per-widget override. Without a `label_depth_scale` block, nameplates render at a fixed screen size regardless of camera zoom, which can make two nearby entities' nameplates crowd together when zoomed far out. If your project uses an `Orbit`/`Party` camera with a wide zoom range, set `reference_distance` to somewhere inside that range (not just leaving it at the `20.0` default) so scaling actually engages — see the tuning note on `label_depth_scale` above.

The player's own nameplate is controlled independently by `show_player_nameplate` (below) — it is never subject to `show_nameplates` or `faction_filter`, since faction hostility categorization doesn't apply to "should I see my own name." A per-prefab `nameplate: true`/`false` override still wins over either scene toggle, exactly the same way for the player as for any other entity.

> **Two independent toggles:** `show_nameplates` covers NPCs/props; `show_player_nameplate` covers only your player. Setting `show_nameplates: true` does **not** show the player's own nameplate — you must also set `show_player_nameplate: true` (or a per-prefab `nameplate: true` on the player prefab) if you want it.

> **Split-screen:** a nameplate shows in only one viewport (the first one in which the entity is on screen, checking the views in the order the players are listed under `entities:`); see [Split-screen camera](#split-screen-camera-splitscreendef-) for what every player sees.

> **Runtime player toggle:** `Action::ToggleOwnNameplate` lets a player flip their own nameplate on/off at runtime (e.g. bound to a settings-menu button), independent of `show_player_nameplate`. It emits `nameplate.own_shown`/`nameplate.own_hidden` — bind these to an `IconButton`'s `bind` `GameVariable` the same way `audio.muted`/`audio.unmuted` drive the mute-button toggle (see [`IconButton((...))`](#iconbutton-) above). Has no effect on NPC/prop nameplates. If the player prefab has an explicit `nameplate: Some(true)`/`Some(false)` override, that always wins — the toggle still flips internally (and the button's bound label will still change), but the nameplate's actual visibility won't change, since the override bypasses the runtime preference entirely.
>
> ⚠️ **This preference does not persist across a scene transition.** It resets to the current scene's `show_player_nameplate` default on every scene load — including `LoadScene` to the same scene. If your project needs the choice to persist (e.g. across a portal or scene reload), that isn't built in yet; treat it as a per-scene runtime toggle, not a saved setting.

| Field | Type | Default | Description |
|---|---|---|---|
| `faction_filter` | `NameplateFactionFilter` | `HostileOnly` | Which NPC/prop entities receive a nameplate. `HostileOnly` shows nameplates on entities with NPC AI (hostile actors). `FriendlyOnly` shows them on non-NPC entities. `All` shows nameplates on every tagged entity. Individual prefabs can override this with `PrefabDef.nameplate`. Never applies to the player — see `show_player_nameplate`. |
| `show_player_nameplate` | `bool` | `false` | Whether the player's own nameplate is shown, independent of `show_nameplates`/`faction_filter`. Defaults to `false`, matching genre convention (most 3rd-person RPGs hide your own nameplate since it only occludes your own character). A per-prefab `nameplate: true`/`false` override on the player prefab still wins over this default. |
| `max_distance` | `f32` | `20.0` | Maximum camera distance in world units (metres) at which nameplates remain visible. Nameplates beyond this distance are hidden each frame. |
| `offset` | `(f32, f32, f32)` | `(0.0, 2.4, 0.0)` | World-space offset from the entity's origin to the nameplate anchor point. Adjust the Y component to place the widget above the entity's head (e.g. `2.4` for a human-scale character). |
| `name_font_size` | `f32` | `14.0` | Font size of the name text line in screen pixels. |
| `name_color` | `(f32, f32, f32, f32)` | `(0.95, 0.95, 0.95, 1.0)` | RGBA colour of the name text (sRGB). |
| `text_shadow` | `bool` | `true` | When `true`, a drop shadow is rendered behind the name text to improve legibility against bright backgrounds. |
| `stat_bars` | `Vec<NameplateBarDef>` | `[]` | Ordered list of pixel stat bars shown below the name line. Bars for stats the entity does not have are silently skipped. See `NameplateBarDef` below. |
| `bar_width` | `f32` | `100.0` | Width of each stat bar in screen pixels. |
| `bar_height` | `f32` | `6.0` | Height of each stat bar in screen pixels. |
| `bar_spacing` | `f32` | `9.0` | Vertical gap between consecutive stat bars in screen pixels. |

**Pipeline events** emitted by `Action::ToggleOwnNameplate`:

| Event | Trigger |
|-------|---------|
| `nameplate.own_shown` | `ToggleOwnNameplate` transitions the player's own nameplate to shown |
| `nameplate.own_hidden` | `ToggleOwnNameplate` transitions the player's own nameplate to hidden |

### `NameplateBarDef`

_Used in: `NameplateOptionsDef.stat_bars`_

Each entry in `stat_bars` defines one pixel bar row in the nameplate widget.

| Field | Type | Default | Description |
|---|---|---|---|
| `stat_key` | `String` | required | The stat to track. Supports `{self}` substitution — e.g. `"{self}.health"` becomes `"orc_01.health"` at spawn time for entity `orc_01`. If the entity does not have this stat in its `StatMap`, the bar is silently omitted. |
| `fill_color` | `(f32, f32, f32, f32)` | required | RGBA colour of the filled portion of the bar (sRGB). |
| `bg_color` | `(f32, f32, f32, f32)` | required | RGBA colour of the unfilled background track of the bar (sRGB). |

**`NameplateFactionFilter` variants:**

| Variant | Which entities show a nameplate |
|---|---|
| `HostileOnly` *(default)* | Entities with NPC AI (`NpcAgent` component). Note: this matches any entity with an `npc:` block, including friendly NPCs — the filter name refers to engine-side AI presence, not in-world faction. |
| `FriendlyOnly` | Entities without NPC AI — friendly characters, the player, and non-actor props. |
| `All` | Every entity that the scene marks for nameplates (subject to per-prefab overrides). |

> **Per-prefab override:** `PrefabDef.nameplate: true` always shows the nameplate regardless of faction filter (still hides beyond `max_distance`). `PrefabDef.nameplate: false` suppresses it regardless of scene settings. Both take precedence over the faction filter.

**Example:**
```ron
// In scenes/*.scene.ron
// Nameplates (and every other world label in this scene) shrink with camera distance.
// Set reference_distance somewhere inside your camera's actual zoom range — leaving this block
// out entirely (or leaving reference_distance at the 20.0 default on a camera whose range sits
// well outside it) means scaling never engages, and nearby entities' nameplates will crowd
// together when the camera zooms out.
label_depth_scale: (
    reference_distance: 8.0,   // full size at 8m camera distance and closer
    min_scale: 0.5,            // never smaller than half size (reached at 16m)
),
show_nameplates: true,
nameplate_options: (
    faction_filter: All,
    show_player_nameplate: false,  // player's own nameplate stays off (the genre-conventional default)
    max_distance: 25.0,
    offset: (0.0, 2.4, 0.0),
    name_font_size: 14.0,
    name_color: (0.95, 0.95, 0.95, 1.0),
    text_shadow: true,
    stat_bars: [
        ( stat_key: "{self}.health", fill_color: (0.20, 0.85, 0.20, 1.0), bg_color: (0.15, 0.15, 0.15, 0.80) ),
        ( stat_key: "{self}.mana",   fill_color: (0.20, 0.45, 0.90, 1.0), bg_color: (0.15, 0.15, 0.15, 0.80) ),
    ],
    bar_width: 100.0,
    bar_height: 6.0,
    bar_spacing: 9.0,
),

// In prefabs/prefabs.ron — enemy with a custom display name
"enemy_zombie": (
    kind: Actor,
    model: "zombie",
    display_name: "Zombie",   // shown in the nameplate name line
    // nameplate omitted — inherits from scene faction_filter
    ...
),

// Force this specific player prefab to always show its own nameplate, regardless of
// the scene's show_player_nameplate default (per-prefab override wins, same as any entity).
// Note: this will show a NAME ONLY, no bars — the scene's stat_bars above use "{self}.health"/
// "{self}.mana", which only resolve for entities with a matching per-entity stat_templates
// entry. This specific player prefab has none, so it falls back to global stats (e.g.
// player_health from stats/stats.ron), which are not entity-scoped and silently fail to match
// {self}.* — see the {self}.stat note below. Player prefabs CAN declare their own stat_templates
// (same field as any NPC/prop prefab) to make {self}.* resolve for them too — this also gives the
// player their own independent action-bar SlotCost pool, see "Per-player action bars" below.
"player_warrior": (
    kind: Actor,
    model: "hero",
    display_name: "Warrior",
    nameplate: true,           // always show even if show_player_nameplate: false
    ...
),

// Chest never shows a nameplate
"chest_01": (
    kind: Prop,
    model: "chest_01",
    nameplate: false,          // never show even if show_nameplates: true
    ...
),
```

> **Stat bar visibility:** bars for stats the entity does not have are silently skipped — no error is logged. For example, if `stat_bars` contains `"{self}.mana"` but a skeleton enemy has no mana stat, the skeleton only shows the health bar while mana-capable entities show both bars.
>
> **`{self}.stat` requires a per-entity `stat_templates` entry.** `{self}.health` resolves to `"spawn_id.health"` and is looked up in the entity's `StatMap`. Only entities that declare a `stat_templates` block with key `"health"` have this stat in their `StatMap`. Global stats defined in `stats/stats.ron` (such as `player_health` or `score`) are not entity-scoped and will never satisfy a `{self}.` stat key — they belong to the shared game-variable pool, not any individual entity's `StatMap`. If you want a nameplate bar on the player, add a `stat_templates` entry to the player's prefab (see [Instance stats](#instance-stats-stat_templates-) for the format) and update your logic to use `ModifyStat(key: "{self}.health", ...)` targeting the player's spawn ID — player prefabs now support `stat_templates` the same as any NPC/prop prefab (this also gives the player their own independent action-bar `SlotCost` pool, see "Per-player action bars" below).

> **Coexistence with `world_stat_bar`:** an entity can have both a nameplate (scene-managed, distance-culled) and a `world_stat_bar` (always visible, per-prefab). If the overlap is visually undesirable, remove `world_stat_bar` from the prefab and use the nameplate's `stat_bars` alone. To stack them cleanly instead, give the bar the same `offset` as `nameplate_options.offset` and separate them with `screen_offset` — see [Label depth scaling](#label-depth-scaling-labeldepthscaledef)'s stacking note.

### Terrain (`TerrainConfigV2`)

| Field | Type | Description |
|-------|------|-------------|
| `heightmap` | `String` | Path to greyscale PNG heightmap |
| `splatmap` | `String` | Path to RGBA splatmap (one channel per layer) |
| `scale` | `(f32, f32, f32)` | `(horizontal, max_height, horizontal_z)` — world units per heightmap pixel (X/Z) and max terrain elevation in world units (Y). E.g. `(5.0, 30.0, 5.0)` with a 128×128 heightmap gives a ~635×635 unit terrain with 30 units of elevation. |
| `position` | `Option<(f32,f32,f32)>` | World-space offset for the entire terrain mesh. Defaults to `(0, 0, 0)`. Set a negative Y to sink the terrain so player spawn points sit above the surface. |
| `material_paths` | `Vec<String>` | Texture paths for up to 4 terrain layers |
| `chunk_size` | `u32` | Mesh chunk size in vertices (default `64`) |
| `uv_scale` | `f32` | UV tiling scale for layer textures. Higher values tile textures more finely. Defaults to `10.0`. |

Terrain generation runs on `AsyncComputeTaskPool` — do not block the main thread.

### Heightmap files

Heightmaps live at `projects/{name}/terrain/` and consist of two files:

| File | Purpose |
|------|---------|
| `heightmap.png` | Greyscale PNG — white = maximum elevation, black = sea level. The `scale.y` value in `TerrainConfigV2` maps the full white-to-black range to world units. Any image editor can produce one. |
| `heightmap.json` | Generation manifest written by `tools/texture_gen/generate.py`. The engine does **not** read this file — it is only used by the tool to regenerate the heightmap with tweaked parameters. Do not edit it by hand. |

**Generating a heightmap with the texture tool:**
```bash
python tools/texture_gen/generate.py --project my_game --type fbm --size 128 --seed 42
```
Run `python tools/texture_gen/generate.py --help` for all options. `tools/texture_gen/CLAUDE.md` describes every noise type and parameter.

**Using a hand-painted heightmap:** copy your greyscale PNG to `terrain/heightmap.png` and create a minimal manifest next to it so the tool knows where the file lives:
```json
{ "type": "custom", "output": "assets/projects/my_game/terrain/heightmap.png" }
```
The engine only reads the PNG — the JSON is for tooling only.

### UI Elements (`UiNodeDef`) ✅

UI elements are rendered by Bevy UI inside the WebGPU canvas. They are **not** DOM elements — clicks in browser automation must use canvas pixel coordinates.

Each element is a typed RON enum variant. Typos in field names fail at parse time with a clear error message.

For rows, columns, spacing and screen-edge anchoring, wrap elements in [`Group((...))`](#group) (further down, after the panels) instead of hand-placing each one with `position:`.

#### `Button((...))`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `text` | `String` | required | Button label text |
| `action` | `String` | `""` | Trigger string; `"ui."` prefix is stripped (e.g. `"ui.dance"` → `"dance"`). You must also author a rule/transition/binding matching `ui.button_pressed:<trigger>` in `state_machine.ron`/a behavior file — a button with no matching handler renders and is clickable but does nothing; `ironhold_cli validate` reports this as `unreachable_trigger` |
| `position` | `(f32, f32)` | `(0,0)` | Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that container's box, not the screen). |
| `size` | `(f32, f32)` | `(120.0, 32.0)` | Width and height in pixels |
| `color` | `(f32,f32,f32,f32)` | `(0.15,0.15,0.15,1)` | Background colour as sRGB RGBA |
| `align` | `UiTextAlign` | `Center` | Text alignment: `Left`, `Center`, `Right` |
| `absolute` | `bool` | `false` | Inside `ui_panel:` or a `Group`: leave the flow and position absolutely, relative to that container's top-left |
| `font_size` | `f32` | `26.0` | Font size in screen pixels. `size:` sets the layout box only — it does NOT scale to fit; see the sizing note below. |
| `clip` | `bool` | `false` | When `true`, text that overflows `size` clips at the box edge (and is top-anchored, not vertically centered) instead of spilling past it. See the sizing note below for why this defaults off. |
| `requires_quit` | `bool` | `false` | In the web build the button is **not spawned at all** (a browser tab cannot close itself, so a Quit button there would do nothing); in a native build it is a normal button. Set it on every button whose rule runs `Quit`. In a `ui_panel:` or a flow `Group` the other buttons close the gap; a button placed with `position:` leaves a hole, so put Quit last. It hides the button, not a key bound to `Quit`. See [Menus on the web](30_runtime_events_and_logic.md#menus-on-the-web). |

> **Sizing text to its box.** Bevy's default font is close to monospace: budget roughly `size.0 / (font_size * 0.6)` characters per line, and at least `font_size * 1.2` of `size.1` per line of wrapped text. Text that doesn't fit **overflows visibly by default** (`clip: false`) rather than being hidden — this is deliberate, since several shipped scenes rely on a multi-line hint spilling below a short backdrop, and a hidden overflow is much harder to notice than a visible one. Set `clip: true` only where you specifically want overflow clipped instead of shown (e.g. a label whose `bind`-driven text length varies at runtime and must never spill into whatever sits below it) — clipping happens inside the button's 5px border, so the effective clip area is `size` shrunk by 10px in each dimension. A `font_size <= 0.0` renders nothing (`ironhold_cli validate` rejects it as `invalid_font_size`). Real incident this sizing guidance comes from: `3rd_person_game_demo`'s `toggle_nameplate_button` originally had to shorten its label from `"Toggle Nameplate"` to `"Nameplate"` to fit a fixed 26px font — restored to the full text with `font_size: 20.0` once this field shipped.

#### `IconButton((...))`

An icon-only button that swaps between two catalog textures depending on a bound `GameVariables` key, and fires the same click pipeline as `Button` (`UiEvent::ButtonPressed` → `action` trigger). The button itself has no background/border — only the icon (and optional drop-shadow copy) is visible. Internally it spawns a clickable root entity (hit-test surface, no image) with one or two `ImageNode` children: an optional shadow (behind) and the foreground icon (on top).

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `action` | `String` | `""` | Trigger string; `"ui."` prefix is stripped (e.g. `"ui.toggle_mute"` → `"toggle_mute"`). Same `unreachable_trigger` requirement as `Button`'s `action:` above |
| `icon_on` | `String` | required | Asset catalog texture key shown when `bind` resolves to `"true"`. `ironhold_cli validate` checks the key exists in `assets.ron`'s textures. |
| `icon_off` | `String` | required | Asset catalog texture key shown when `bind` resolves to anything else, including when the key is missing from `GameVariables`. Checked the same way as `icon_on`. |
| `bind` | `String` | required | `GameVariables` key holding `"true"`/`"false"`. Re-checked every frame. |
| `position` | `(f32, f32)` | `(0,0)` | Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that container's box, not the screen). |
| `size` | `(f32, f32)` | `(36.0, 36.0)` | Width and height in pixels |
| `absolute` | `bool` | `false` | Inside `ui_panel:` or a `Group`: leave the flow and position absolutely, relative to that container's top-left |
| `icon_color` | `Option<(f32,f32,f32,f32)>` | `None` | RGBA replacement color for the icon's resting state while `bind` is `"false"` (same convention as `ActionSlotDef.icon_color` — a multiply tint, so it works cleanly on white/greyscale source art). Omit to render the icon as-is (unmodified white). |
| `active_color` | `Option<(f32,f32,f32,f32)>` | `None` | RGBA replacement color for the icon's resting state while `bind` is `"true"` (i.e. `icon_on` is showing). Falls back to `icon_color` (or as-is) when unset — active/inactive look identical by default. |
| `hover_color` | `Option<(f32,f32,f32,f32)>` | `None` | RGBA replacement color while the cursor hovers the button (not pressed). Falls back to `icon_color` (or as-is) when unset — no hover feedback by default. |
| `click_color` | `Option<(f32,f32,f32,f32)>` | `None` | RGBA replacement color while the button is pressed. Falls back to `icon_color` (or as-is) when unset — no click feedback by default. |
| `shadow_offset` | `(f32, f32)` | `(-2.0, 2.0)` | Pixel offset `(dx, dy)` of the drop-shadow copy relative to the icon. Positive `dx` shifts right, positive `dy` shifts down. Only used when `shadow_color` is set. |
| `shadow_color` | `Option<(f32,f32,f32,f32)>` | `None` | RGBA replacement color for a drop-shadow copy of the icon, rendered behind the main icon. Omit to disable the shadow entirely (no shadow entity is spawned). The shadow always shows whichever of `icon_on`/`icon_off` the foreground is currently showing, but never reacts to hover/click. |
| `requires_quit` | `bool` | `false` | In the web build the button is **not spawned at all** (a browser tab cannot close itself, so a Quit button there would do nothing); in a native build it is a normal button. Set it on every button whose rule runs `Quit`. In a `ui_panel:` or a flow `Group` the other buttons close the gap; a button placed with `position:` leaves a hole, so put Quit last. It hides the button, not a key bound to `Quit`. See [Menus on the web](30_runtime_events_and_logic.md#menus-on-the-web). |

`bind` is not audio-specific — any bool-shaped `GameVariable` (`"true"`/`"false"`) works, so the same node can drive a settings-gear icon, a notification-bell badge, or any other two-state toggle.

```ron
// Mute/unmute toggle — see assets/projects/3rd_person_game_demo/scenes/main.scene.ron
IconButton((
  id: "hud_audio_toggle",
  action: "ui.toggle_mute",
  icon_on: "ui/audio_on",
  icon_off: "ui/audio_off",
  bind: "audio_muted",
  position: (976.0, 26.0),
  size: (36.0, 36.0),
  icon_color: (0.90, 0.75, 0.40, 1.0),   // warm brass, matches the desert HUD palette
  active_color: (0.75, 0.40, 0.30, 1.0), // dusty terracotta while muted, draws attention
  hover_color: (1.0, 0.90, 0.65, 1.0),   // lighter brass, subtle hover feedback
  click_color: (1.0, 0.60, 0.15, 1.0),   // brighter amber flash while held
  shadow_offset: (-2.0, 2.0),            // left + down
  shadow_color: (0.75, 0.75, 0.75, 0.55), // light grey, semi-transparent
)),
```

The `bind` variable is kept in sync by rules in `logic/state_machine.ron` that listen for `audio.muted` / `audio.unmuted` events and call `SetVariable("audio_muted", "true"|"false")`.

#### `Label((...))`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `text` | `String` | `""` | Static display text (overridden at runtime when `bind` is set) |
| `position` | `(f32, f32)` | `(0,0)` | Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that container's box, not the screen). |
| `size` | `(f32, f32)` | `(120.0, 32.0)` | Width and height in pixels |
| `align` | `UiTextAlign` | `Center` | Text alignment: `Left`, `Center`, `Right` |
| `bind` | `Option<String>` | `None` | `GameVariables` key — when set, label text is replaced each frame with the variable's value. **An unset key renders as an empty string**: without `format:` the label is blank, and with `format:` the text around `{}` still shows (a typo'd `bind` with `format: "Volume: {}%"` reads `Volume: %`). `ironhold validate` does not check `bind:` keys. Engine-written keys (see the table below, e.g. `audio_volume_percent`) are always present and need no initialiser. |
| `format` | `Option<String>` | `None` | Template for `bind`; `"{}"` is replaced by the value (e.g. `"Score: {}"`). Raw value used when omitted. |
| `absolute` | `bool` | `false` | Inside `ui_panel:` or a `Group`: leave the flow and position absolutely, relative to that container's top-left |
| `font_size` | `f32` | `22.0` | Font size in screen pixels. `size:` sets the layout box only — it does NOT scale to fit; see the sizing note under `Button` above (same behavior, same 26px→22px default swap, same `clip` field). |
| `clip` | `bool` | `false` | When `true`, text that overflows `size` clips at the box edge (top-anchored) instead of spilling past it. Off by default for the same reason as `Button` — see the sizing note above. Worth setting `true` on a `bind`-driven label whose runtime text length varies, since a growing value overflowing into whatever sits below is easy to miss until it happens live. |

**GameVariables auto-written by capabilities** (bind a `Label` to these — no rule wiring needed):

| Key | Written by | Value |
|-----|-----------|-------|
| `target_display` | targeting | `"<prefab> <id>"` of the current target (e.g. `"enemy_orc_melee orc_01"`); empty string when no target |
| `target_name` | targeting | prefab catalog key of the current target (e.g. `"enemy_orc_melee"`) |
| `target_id` | targeting | spawn id of the current target (e.g. `"orc_01"`) |
| `audio_volume_percent` | audio | the chosen volume preset as an integer string (`"100"` by default, `"25"` after `SetVolume(25)`), present from the first frame. It is the preset the player picked, **not** the effective volume: unaffected by `max_volume` and by mute. Reserved: bind a `Label` to it but don't `SetVariable` it — if you do, your value shows only until the next `SetVolume`/`ToggleMute`/project load, then silently reverts. **Mute is NOT auto-written** — bridge `audio.muted`/`audio.unmuted` with `SetVariable` (see `SyncAudioState`). |

`backend.*` and `leaderboard.<name>.*` (online backend: sign-in status, last error, leaderboard rows) are engine-written too: see [`backend.ron`](#backendron--backendconfig-) for the full list. Do not `SetVariable` them.

The targeting variables update on every selection change (click, Tab, or `SetTarget`) and blank on clear/`LoadScene`; `audio_volume_percent` updates on every `SetVolume`, survives scene loads, and resets to `"100"` when a project loads. (`score` is **not** engine-written: your own `IncrementVariable("score", …)` rules write it and the engine only reads it, for the debug-state readout.) Example: `Label((id: "target_label", bind: "target_display", format: "Target: {}"))` — see `assets/projects/3rd_person_game_demo`.

> **2+ players present (including a `Shared` scene):** the three targeting variables go blank whenever 2+
> players are present, rather than reflecting only one player's target with no indication a
> second player's selection isn't shown. Use the per-viewport `target_hud:` block instead for a
> **split-screen** scene's target readout — a `Shared` scene has no readout replacement today (no
> `SplitViewportSlot` camera for `target_hud:` to attach to). See
> [Per-player split-screen targeting](#per-player-split-screen-targeting) above.

#### `Rect((...))`

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `position` | `(f32, f32)` | `(0,0)` | Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that container's box, not the screen). |
| `size` | `(f32, f32)` | `(120.0, 32.0)` | Width and height in pixels |
| `color` | `(f32,f32,f32,f32)` | `(0.15,0.15,0.15,1)` | Fill colour as sRGB RGBA |
| `absolute` | `bool` | `false` | Inside `ui_panel:` or a `Group`: leave the flow and position absolutely, relative to that container's top-left |

Click coordinates for browser tests: **center = `(position.x + size.w/2, position.y + size.h/2)`**.

#### `StatBar((...))` ✅

A bar that fills proportionally to `current / max` of a named stat from `LoadedStats`. Updates automatically every frame — no event wiring or `GameVariables` binding needed.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `stat_key` | `String` | required | Key of the stat to display (must match a key in `stats.ron`) |
| `orientation` | `BarOrientation` | `Horizontal` | `Horizontal` (left→right) or `Vertical` (bottom→top) |
| `position` | `(f32, f32)` | `(0,0)` | Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that container's box, not the screen). |
| `size` | `(f32, f32)` | `(200.0, 20.0)` | Width and height in pixels |
| `fill_color` | `(f32,f32,f32,f32)` | red | Colour of the filled portion as sRGB RGBA |
| `background_color` | `(f32,f32,f32,f32)` | dark red | Colour of the unfilled portion |
| `show_value` | `bool` | `false` | Overlay `"current / max"` text centred on the bar |
| `color_bands` | `Vec<ColorBand>` | `[]` | Threshold-based colour overrides. Each band: `( above_percent: f32, color: (r,g,b,a) )`. The highest `above_percent` ≤ current fill ratio is selected. |
| `absolute` | `bool` | `false` | Inside `ui_panel:` or a `Group`: leave the flow and position absolutely, relative to that container's top-left |

```ron
StatBar((
  id: "health_bar",
  stat_key: "player_health",
  position: (16.0, 60.0),
  size: (200.0, 18.0),
  fill_color:       (0.85, 0.15, 0.15, 1.0),
  background_color: (0.20, 0.06, 0.06, 1.0),
  show_value: true,
  color_bands: [
    ( above_percent: 0.5,  color: (0.85, 0.15, 0.15, 1.0) ),  // red   (normal)
    ( above_percent: 0.25, color: (1.0,  0.55, 0.0,  1.0) ),  // orange (low)
    ( above_percent: 0.0,  color: (0.6,  0.0,  0.0,  1.0) ),  // dark red (critical)
  ],
  absolute: true,
)),
```

**Stat not found:** If `stat_key` is not present in `LoadedStats`, the bar renders as empty (0 % fill). A warning is logged in debug builds. No panic occurs.

#### `StatSpread((...))` ✅

A panel that lists multiple stats as labelled minibar rows. Each row shows the stat name, a minibar fill, and optionally the numeric value.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `stats` | `Vec<String>` | required | Ordered list of stat keys to display |
| `layout` | `StatSpreadLayout` | `Rows` | `Rows` (one row per stat) |
| `position` | `(f32, f32)` | `(0,0)` | Top-left corner in pixels. Ignored inside `ui_panel:` or a `Group` unless `absolute: true` (then measured from that container's box, not the screen). |
| `label_width` | `f32` | `80.0` | Width of the stat-name label column in pixels |
| `bar_width` | `f32` | `120.0` | Width of the minibar column in pixels |
| `row_height` | `f32` | `22.0` | Height of each row in pixels |
| `row_gap` | `f32` | `4.0` | Vertical gap between rows in pixels |
| `label_color` | `(f32,f32,f32,f32)` | near-white | Colour of the stat-name and value text |
| `bar_fill_color` | `(f32,f32,f32,f32)` | blue | Minibar fill colour |
| `bar_background_color` | `(f32,f32,f32,f32)` | dark blue | Minibar background colour |
| `show_values` | `bool` | `true` | Show `"current / max"` text after each minibar |
| `absolute` | `bool` | `false` | Inside `ui_panel:` or a `Group`: leave the flow and position absolutely, relative to that container's top-left |

```ron
StatSpread((
  id: "stat_panel",
  stats: ["player_health", "player_mana", "player_stamina"],
  position: (16.0, 88.0),
  label_width: 110.0,
  bar_width: 160.0,
  row_height: 24.0,
  row_gap: 5.0,
  bar_fill_color:       (0.35, 0.75, 0.35, 1.0),
  bar_background_color: (0.08, 0.18, 0.08, 1.0),
  show_values: true,
  absolute: true,
)),
```

#### `ActionBar((...))` ✅

A row of skill slots, each bound to a keyboard key and, optionally, a gamepad button (see `gamepad_key` below). Pressing a slot's bound key or button fires its `do_actions` through the existing `Action` pipeline. Slots show a cooldown fill overlay while on cooldown and dim when the cost stat is insufficient. Always positioned absolutely. Left-clicking the slot fires it too - see "Activating slots" below. `seat` (below) controls the *acting* player (target/cost resolution) for a slot, not *which device* may press it: `key` is genuinely shared keyboard hardware, so any player's keyboard can press it regardless of `seat` — this has always been true and isn't new. `gamepad_key` is different: it only fires from the *owning* player's own controller (`seat` → that seat's own controller), since a gamepad is not shared hardware the same way. This makes the realistic "one keyboard player + one gamepad player" split-screen pairing fully usable — see the worked example under `gamepad_key` below.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier |
| `seat` | `Option<SeatRef>` | `None` | Which seat's player this bar belongs to: `"p1"` to `"p4"` (see [Players and seats](#players-and-seats)). Left out: the bar belongs to p1 (in a scene with two or more players, `ironhold validate --strict` warns about that, `action_bar_without_seat`: write `seat: "p1"` to say it is deliberate). `seat: "p2"`: this bar's slots act on the player in seat p2 — a split-screen scene authors one `ActionBar` per player, each positioned in that player's own half and tagged with that player's seat. A slot whose seat nobody holds in the scene never fires; a seat no scene, `Spawn` or hot join in the whole project can fill is an `ironhold validate` error (`unknown_seat_ref`). Edge cases and the full RON example are under "Per-player action bars" below. **Item slots and co-op:** using an item always acts on player 1 (`{self}` in an item's `use:` is the primary player), also from a bar in seat p2, so a potion on player 2's bar heals player 1 (`ironhold validate --strict` warns). |
| `position` | `(f32, f32)` | `(0.0, 0.0)` | Top-left corner in pixels (always absolute) |
| `slot_size` | `f32` | `64.0` | Width and height of each slot square in pixels |
| `slot_gap` | `f32` | `4.0` | Pixel gap between slots |
| `background_color` | `(f32,f32,f32,f32)` | near-black 70 % | Bar container background as sRGB RGBA |
| `icon_sheet` | `Option<String>` | `None` | Catalog texture key for a shared icon atlas (4×4 grid by default). `ironhold_cli validate` checks the key exists in `assets.ron`'s textures when set and non-empty (an empty string means "no bar-level default", same as omitting the field). |
| `icon_cols` | `u32` | `4` | Columns in the icon atlas grid |
| `icon_rows` | `u32` | `4` | Rows in the icon atlas grid |
| `icon_cell_size` | `u32` | `64` | Pixel size of each square atlas cell |
| `slots` | `Vec<ActionSlotDef>` | required | Ordered list of slot definitions |

**`ActionSlotDef` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `key` | `String` | required | Key that activates the slot — see "Accepted key names" below. Also the slot's identity: cooldown tracking and every emitted `action_bar.*:{key}` event use this string verbatim, so rebinding a slot (changing `key`) also renames its event contract — update any `state_machine.ron` wired to the old key string. Stays keyboard-only and required even for a gamepad-routed slot — see `gamepad_key` below |
| `gamepad_key` | `Option<String>` | `None` | Gamepad button that **also** activates this slot, in addition to `key` — see "Valid gamepad button names" in the `InputMap` section below. Resolved against the slot's **owning player's own** controller (`seat` → that seat's own controller), never any connected pad — a gamepad is not shared hardware the way a keyboard is. An unrecognised name warns at scene load (bar + slot named) and an `ironhold_cli validate` error; the slot's `key` binding, if any, still works. Omit for a keyboard-only slot (default) |
| `mouse_button` | `Option<String>` | `None` | Mouse button that **also** activates this slot: `"Left"`, `"Right"` or `"Middle"`. A fire slot is e.g. `key: "1", mouse_button: "Left", gamepad_key: "RightTrigger2"` (`key` stays required: it is the slot's name, and also a keyboard fallback). Fires **only while the mouse is captured** (a first-person camera with `capture_cursor: true`), so a click on an in-game panel never also shoots, and the click that captures the mouse is swallowed. One shot per press, at most one per `cooldown_secs`. The mouse is shared hardware: the press acts for the bar's own `seat`. An unrecognised name warns at scene load and is an `ironhold validate` error |
| `icon` | `String` | `""` | Per-slot texture catalog key override (overrides `icon_sheet` for this slot). `ironhold_cli validate` checks the key exists in `assets.ron`'s textures when non-empty. On an [item slot](#item-slots-on-the-action-bar), `icon:` replaces the item's own picture (cell `icon_index`, read with the bar's grid). |
| `icon_index` | `u32` | `0` | Zero-based atlas cell (row-major) in the bar's `icon_sheet` or the slot's own `icon:`. On an [item slot](#item-slots-on-the-action-bar) it is used only together with `icon:`; without `icon:` the item's own icon shows and `icon_index` is ignored |
| `icon_color` | `Option<(f32,f32,f32,f32)>` | `None` | sRGB RGBA multiplicative tint for the icon. White pixels show the exact specified color; dark pixels stay dark. Omit to render the icon untinted (see note below) |
| `do_actions` | `Vec<Action>` | `[]` | Actions fired through the pipeline on activation. Leave it out on an `item:` slot |
| `item` | `Option<String>` | `None` | An `items.ron` key: makes this an [item slot](#item-slots-on-the-action-bar). The slot shows the item's icon and the number held (a grey `0` and dimmed when none) and fires `UseItem` when pressed. Do not combine with `do_actions` (`ironhold validate` errors; at load the item wins and the console says so) |
| `assignable` | `bool` | `false` | The player fills this slot from the bag ([assignable slots](#assignable-slots)): with the bag open they put an item on it, move it or remove it; `AssignBarSlot` / `ClearBarSlot` do the same from a rule. It acts like an item slot while it holds an item, shows a faint `+` when empty (pressing it emits `action_bar.empty_slot:{key}`, no cooldown). `item:` next to it is a replaceable default. Not with `do_actions` or an own `icon:` (`ironhold validate` errors). What the player assigned is kept across scenes, keyed by the bar's `id` and the slot's `key`, and lost on a page reload |
| `cooldown_secs` | `Option<f32>` | `None` | Seconds before the slot can activate again (counted in 1/64 s steps, see [Timing resolution](#timing-resolution)) |
| `cost` | `Option<SlotCost>` | `None` | Stat cost checked and deducted at activation time |
| `label` | `Option<String>` | `None` | Ability/tooltip name (e.g. `"Heavy Strike"`) — **reserved for a future hover tooltip, not yet rendered anywhere.** Does **not** affect the on-screen corner glyph — see `key_hint` |
| `key_hint` | `Option<String>` | `None` | Overrides the on-screen corner key glyph. Omit to pretty-print `key` (strips the `"Key"` prefix, so `"KeyQ"` → `"Q"`; digits and `"F2"`-style names render as-is — but modifier/arrow keys render their full raw name, e.g. `"ShiftLeft"`/`"ArrowUp"`, since only the `"Key"` prefix is stripped; set `key_hint` to a short glyph for those). Distinct from `label` — set both when you want a named ability with a custom glyph |

**Accepted key names** (`key` / any `parse_key`-recognised string): digits `"0"`-`"9"`; numpad digits `"Numpad0"`-`"Numpad9"`; bare letters (`"q"`, `"Q"`, case-insensitive) or `"KeyQ"`-style names; function keys `"F1"`-`"F12"`; `"Space"`, `"Escape"`, `"Tab"`, `"Enter"`, `"Backspace"`, `"Delete"`; arrow keys `"ArrowUp"`/`"ArrowDown"`/`"ArrowLeft"`/`"ArrowRight"`; modifier keys `"ShiftLeft"`/`"ShiftRight"`/`"ControlLeft"`/`"ControlRight"`/`"AltLeft"`/`"AltRight"`. **Not supported as a `key` string** (a mouse button cannot be bound as the slot's key - but left-clicking the slot itself always activates it, see "Activating slots"; the slot renders but never fires from keyboard — a `warn!` at scene load and an `ironhold_cli validate` error both flag this): mouse buttons, modifier chords (e.g. `"Shift+1"`). Gamepad buttons are a separate field — see `gamepad_key` above, not `key`. Two slots in the same bar resolving to the same key is also flagged (both the runtime `warn!` and `validate`) — the first-listed slot fires on a key press, the other never does from the keyboard (clicking either slot still fires it, and both share one cooldown and one set of event names - give each slot a unique key). This check is **scene-wide, not just within one bar** — two *different* action bars sharing a key are also flagged, since the intent/cooldown pipeline is keyed by `key` alone across the whole scene (see `error_type: "cross_bar_duplicate_key"`). `gamepad_key` collisions are checked separately, scoped per-player (see the worked example below) — a shared `gamepad_key` across two *different* players' bars is not a collision, since each player has their own physical pad.

> **Icon colors are sRGB** — author values the same way you would in an image editor or CSS.
> `(0.85, 0.15, 0.15, 1.0)` renders as the red you expect; no gamma conversion needed.
>
> The tint is **multiplicative**: the icon's pixel RGB is multiplied by `icon_color`.
> For white-on-transparent icons (the most common atlas style), white × color = exact color —
> so the specified value is exactly what appears. Dark outlines stay dark; the icon's shading is preserved.
> For icons with non-white art, those pixels are tinted proportionally.

**`SlotCost` fields:**

| Field | Type | Description |
|-------|------|-------------|
| `stat` | `String` | Key of the stat to check and deduct from — either a key in `stats.ron` (shared, global) **or** a key in the owning player's own `stat_templates` (per-player, see below) |
| `amount` | `f32` | Amount to deduct. Slot blocks if `current < amount` |

> **Cost/resource gating is per-player when the owning player opts in, global otherwise.** `cost`
> resolves against the acting player's own `stat_templates`-backed pool first — the exact same
> `stat_templates` field NPCs already use to declare stats like `health` — and only falls back to
> the single shared `LoadedStats` resource when that player's prefab declares no matching
> `stat_templates` entry for this stat. **Give the player prefab its own pool by adding
> `stat_templates` to it** (same field, same syntax as any NPC prefab):
> ```ron
> // prefabs.ron (from local_coop_demo; prefab keys are project-local names)
> "player_male_mana": (
>   kind: Actor,
>   model: "character_male",
>   stat_templates: [
>     ( key: "mana", base: 100.0, min: 0.0, max: 100.0, regen_rate: 5.0, regen_delay: 1.0 ),
>   ],
>   components: ( tags: ["player"], /* ... */ ),
> ),
> ```
> ```ron
> // scene.ron — this bar's cost now resolves against the "mana" pool of whoever sits in seat p1
> // (the player_male_mana prefab above, placed with seat: "p1")
> ActionBar((
>   id: "action_bar_p1",
>   seat: "p1",
>   slots: [ ( key: "KeyG", cost: (stat: "mana", amount: 20.0), do_actions: [ /* ... */ ] ) ],
> )),
> ```
> **Omit the `stat_templates` block on this player's prefab and `cost` silently falls back to the
> shared global `LoadedStats` pool instead** — spending on one player's bar would then also dim/
> block another player's bar referencing the same stat key, since both would read the same global
> stat. `ironhold_cli validate` and a scene-load `warn!` both catch the case where a player
> declares *some* `stat_templates` but not the specific key a `cost:` slot references (a likely
> authoring mistake, not an intentional shared-pool choice) — but declaring **no** `stat_templates`
> at all is the ordinary, silent fallback and is never flagged, since that's simply "this player
> doesn't have their own economy," not a mistake.

> **Gamepad-routed action bar slots.** A slot fires from its keyboard `key` or its `gamepad_key` (or a click - see "Activating slots"), but the keyboard and gamepad resolve
> differently. Keyboard is genuinely shared hardware: `key` fires from the one global keyboard
> input regardless of which player is "supposed" to press it — unchanged, pre-existing behavior.
> A gamepad is not shared the same way, so `gamepad_key` only fires from the slot's **owning
> player's own** controller (`seat` → that seat's own controller), never any other
> connected pad. Bind both on the same slot to let a mixed keyboard+gamepad local-coop pairing use
> either device. `local_coop_demo`'s `scenes/room3.scene.ron` has both halves live and working —
> copy the pairing from `action_bar_p1`/`action_bar_p2` there and `player_male_mana`/
> `player_female_mana` in `prefabs/prefabs.ron`, with the seat entries in `local_coop_demo.project.ron`:
> ```ron
> // my_game.project.ron — the player in seat p2 reads controller 2 (the default for p2; with a single
> // controller attached, give seat p1 `gamepad: None` and p2 `gamepad: 1` instead)
> seat_inputs: [ (seat: "p2", /* ...movement keys... */ gamepad: 2) ],
> ```
> ```ron
> // scene.ron
> ActionBar((
>   id: "action_bar_p2",
>   seat: "p2",
>   slots: [
>     ( key: "KeyL", gamepad_key: "RightTrigger", do_actions: [ /* ... */ ] ),
>   ],
> )),
> ```
> Pressing `L` on the keyboard **or** the right trigger (Xbox RB / PlayStation R1) on the pad bound to
> seat p2 fires this slot; the player in seat p1 pressing the same button on a *different* pad never does.
> Pick a button the owning seat's own `seat_inputs:` entry isn't already using — `gamepad_jump`/
> `gamepad_run`/`gamepad_interact`/`gamepad_target_next`/`gamepad_camera_reset` default to
> South/East/West/North and `RightThumb` (R3), and a slot sharing one of those fires the ability **and**
> the other action on a single press. `ironhold validate --strict` reports it (`pad_button_slot_collision`,
> and `duplicate_pad_button` when two of the seat's own roles share a button; the camera reset only counts
> for an Orbit camera). Write `None` for the seat's button (for example `gamepad_camera_reset: None`) to free it.
>
> **A keyboard-only seat cannot use a `gamepad_key`.** A `gamepad_key` on a bar whose seat writes
> `gamepad: None` is silently inert — no crash, no console message, the slot simply never
> fires from a controller (its `key` binding, if any, still works). This one **is** flagged: a scene-load
> warning in the browser console, and an `ironhold_cli validate` error
> (`gamepad_key_on_keyboard_seat`). A seat that writes no `gamepad:` reads the controller with its own number.
>
> `gamepad_key` has no auto-derived on-screen glyph — `key_hint` has no gamepad-button mode, so a
> gamepad-routed slot's corner glyph is still whatever `key`/`key_hint` resolves to (or author
> `key_hint` manually with a short label like `"RT"` if you want to hint the gamepad binding
> instead — avoid circled-letter glyphs like `"Ⓐ"`; the engine's default UI font likely doesn't
> cover that Unicode range and the glyph would render blank). This is a known limitation, not an
> oversight.
>
> Gamepad activations emit the identical events as keyboard ones — every `action_bar.*`/
> `intent.slot.*` event name always uses the slot's keyboard `key`, never `gamepad_key`, regardless
> of which device fired it (see the events table below).
>
> **Collision checking example** — two different players' bars sharing a `gamepad_key` is fine
> (each has their own pad); the *same* player binding it twice is a real double-fire risk. Both are
> flagged in the browser console at scene load and by `ironhold_cli validate`:
> ```ron
> // Fine — different players, different physical pads. No warning, no validate error.
> ActionBar((id: "bar_p1", seat: "p1", slots: [(key: "KeyG", gamepad_key: "RightTrigger", do_actions: [/*...*/])])),
> ActionBar((id: "bar_p2", seat: "p2", slots: [(key: "KeyL", gamepad_key: "RightTrigger", do_actions: [/*...*/])])),
> ```
> ```ron
> // Error — same player (seat: "p1" twice), same button: one press fires both slots.
> ActionBar((id: "bar_a", seat: "p1", slots: [(key: "KeyG", gamepad_key: "RightTrigger", do_actions: [/*...*/])])),
> ActionBar((id: "bar_b", seat: "p1", slots: [(key: "KeyH", gamepad_key: "RightTrigger", do_actions: [/*...*/])])),
> ```

**Same-step order** (the full picture: [Same-frame event order](30_runtime_events_and_logic.md#same-frame-event-order)): when several slots fire in the same step (e.g. two players' bars, or a chord of keys), they are processed in **slot-key text order**: the exact `key` string you wrote, compared character by character, with digits before capital letters and capital letters before lower-case. So `"0"` comes before `"1"` (a 1-2-...-9-0 hotbar processes its `"0"` slot first), `"F10"` before `"F2"`, and `"KeyQ"` before `"i"` (and `"q"` and `"KeyQ"`, the same physical key, rank differently). The order of the slots in the `slots:` list does not matter. Their events are emitted, and their `do_actions` queued relative to each other, in that order, regardless of the order the slots were authored or spawned in. This matters when actions interact, e.g. a heal (`+50`) on slot `"1"` and a sacrifice (`-60`) on slot `"2"` against a clamped stat always resolve heal first.

**Pipeline events emitted by the action bar:**

| Event | When fired |
|-------|-----------|
| `intent.slot.{key}:{entity}` | Before the slot's `do_actions` are committed — allows rules to intercept, redirect, or suppress the ability |
| `action_bar.pressed:{key}` | Slot activated (key, `gamepad_key` or click) and passed all gate checks — fires even when a rule later cancels the intent; use for unconditional UI/telemetry |
| `action_bar.activated:{key}` | Slot `do_actions` committed (not suppressed); cooldown starts at the same time — use to react to confirmed ability execution. **Note:** rules on this event fire one step after the slot's own `do_actions` (the event is emitted after the interpreter chain runs). |
| `action_bar.on_cooldown:{key}` | Slot activated (key, `gamepad_key` or click) while on cooldown |
| `action_bar.insufficient_resource:{key}` | Slot activated (key, `gamepad_key` or click) but cost stat too low |
| `action_bar.no_target:{key}` | `{target}` used in `do_actions` but no target is selected |
| `action_bar.no_item:{key}` and `action_bar.no_item:{key}:{item_key}` | An [item slot](#item-slots-on-the-action-bar) was activated with too few of its item in the bag (the second form names the item: an [assignable slot](#assignable-slots) holds whatever the player put there). No cooldown starts, no cost is spent, and `action_bar.pressed`, `intent.slot.*` and `action_bar.activated` do **not** fire (a rule on the intent never sees the press) |
| `action_bar.empty_slot:{key}` | An [assignable slot](#assignable-slots) with nothing on it was activated. No cooldown, no `pressed`, `intent.slot.*` or `activated` |
| `action_bar.slot_assigned:{key}` and `action_bar.slot_assigned:{key}:{item_key}` | `AssignBarSlot` (or the player's own Put on bar / move) put an item on the slot. `{key}` is the slot key (unique in a scene); the second form names the item |
| `action_bar.slot_cleared:{key}` | `ClearBarSlot`, Remove from bar, or the player **moving** the slot's item to another slot emptied the slot (a move emits `slot_cleared` for the slot it left and `slot_assigned` for the target) |
| `action_bar.assign_failed:{key}` | `AssignBarSlot` / `ClearBarSlot` changed nothing: no slot with that bar and key in the scenes loaded now, the slot is not `assignable`, or the item is not in `items.ron`, has no `use:` block or is a currency item |

> **Activating slots.** A slot fires from any of three sources: its keyboard `key`, its optional `gamepad_key`, or a **left-click on the slot itself** (whole slot square; only the left mouse button activates - right/middle click does nothing). Every ActionBar is clickable by default; a purely decorative bar needs slots with empty `do_actions` and no `cooldown_secs`/`cost` (a clicked slot still emits its `action_bar.*` events, starts its cooldown and deducts its cost). A click behaves exactly like a key press: same cooldown, `cost`, `{target}` gate and `intent.slot.*` override, and the same `action_bar.*` events (which always use the slot's `key` in their name, whichever device fired it). The mouse is shared hardware like the keyboard, so a click acts for the bar's own `seat` regardless of which split-screen half the cursor is in - unlike a *world* click (target selection), which uses the viewport under the cursor. Clicks are ignored while the debug inspector is enabled (debug builds only; the web release build has none), and are ignored while the game is paused (same as keyboard presses); a slot under an open panel or overlay backdrop is naturally blocked. There is no hover or pressed highlight in this version (unlike `IconButton`'s `hover_color`/`click_color`). Touch is not verified: a tap is expected to behave like a click, but confirm that tap-to-target works in your scene before relying on it for `{target}` slots.

**Intent event layer:** When a slot is activated (key, `gamepad_key` or click) and passes all checks (cooldown, cost, target), the action bar emits `intent.slot.{key}:{entity}` (e.g. `intent.slot.1:player_01`) before committing the slot's `do_actions`. If any binding in `state_machine.ron`, or a `.behavior.ron` file matches this event, its `do_actions` run **and the slot's built-in `do_actions` are suppressed — including the cooldown and `action_bar.activated` event**. If no rule matches, the slot's `do_actions` fire unchanged, the cooldown starts, and `activated` fires — so existing projects with no intent rules behave identically to before.

```ron
// logic/state_machine.ron
states: [
    (
        name: "silenced",
        on: [
            // Suppress slot 1 and show a "Silenced!" popup while in the "silenced" state
            ( event: "intent.slot.1:player_01", do_actions: [
                ShowFloatingText(entity: "player_01", text: "Silenced!"),
                // no damage action — intent is consumed with no effect
            ] ),
        ],
    ),
    (
        name: "berserk",
        on: [
            // Redirect slot 1 to a rage-strike while in the "berserk" state
            ( event: "intent.slot.1:player_01", do_actions: [
                PlayAnimation("rage_strike"),
                ModifyStat(key: "{target}.health", delta: -25.0),
                EmitEvent("combat.hit:player_01"),
            ] ),
        ],
    ),
],

// In any other state, with no matching on: binding for intent.slot.1 → slot's own do_actions
// run as normal.
```

> **In a split-screen scene with per-player `seat:` bars, a rule that intercepts a
> non-primary player's slot intent (like the "rage-strike" example above) still resolves `{target}`
> against the **primary player's** target, not the firing player's own selection.** The slot's own
> built-in `do_actions` (bypassed when a rule handles the intent) do resolve per-owning-player — only
> a *rule's replacement* `do_actions` fall back to the global, primary-player-only `{target}`
> substitution the interpreter has always used. This is a documented scope boundary (see
> `planning/features/per_player_split_screen_targeting.md`), not an inconsistency to fix — designers
> writing an intent-override rule for a non-primary player's bar should avoid `{target}` in that
> rule's `do_actions`, or expect it to affect the primary player's target instead of that bar's own
> player.

**`{target}` substitution:** Any occurrence of `{target}` in a slot's `do_actions` (and in all rule / FSM `do_actions`) is replaced with the spawn ID of the entity in `CurrentTarget`. For action bar slots, if `CurrentTarget` is `None` the slot emits `action_bar.no_target:{key}` and does not fire. `CurrentTarget` is populated by the targeting system — set `click_selectable: true` or `targetable: true` on a `PrefabDef` to enable.

```ron
ActionBar((
  id: "skill_bar",
  position: (16.0, 580.0),
  slot_size: 64.0,
  background_color: (0.05, 0.05, 0.08, 0.85),
  icon_sheet: "icons_basic_skills",  // optional; 4x4 atlas, 64 px cells
  icon_cols: 4,
  icon_rows: 4,
  icon_cell_size: 64,
  slots: [
    (
      key: "1",
      icon_index: 0,
      icon_color: (0.3, 0.5, 1.0, 1.0),  // blue; omit to render icon as-is
      do_actions: [
        PlayAnimationOn(target: "player_01", clip: "heal"),
        SpawnEffect(key: "heal_burst", entity: "player_01"),
        ModifyStat(key: "player_health", delta: 30.0),
      ],
      cooldown_secs: 5.0,
      cost: (stat: "player_mana", amount: 15.0),
      label: "Heal",
    ),
    (
      key: "2",
      icon_index: 1,
      do_actions: [ ApplyModifier(modifier_key: "speed_boost") ],
      cooldown_secs: 12.0,
      cost: (stat: "player_mana", amount: 20.0),
    ),
    // Non-digit key — `label` (tooltip name, not yet rendered anywhere) and `key_hint`
    // (the corner glyph the player actually sees) are independent fields, shown together
    // here so the distinction is unambiguous.
    (
      key: "KeyG",  // not Q/E (turn), A/D (strafe), W/S (move) or F (interact): those are the default movement and interact keys
      icon_index: 2,
      label: "Dodge Roll",
      key_hint: "Dash",  // <- this is what renders in the slot's corner, not `label`
      do_actions: [ PlayAnimationOn(target: "player_01", clip: "roll") ],
      cooldown_secs: 2.0,
    ),
  ],
))
```

Wire feedback events in `state_machine.ron` to surface cooldown or low-mana messages:

```ron
( event: "action_bar.on_cooldown:1",           do_actions: [ SetVariable("status", "Skill on cooldown") ] ),
( event: "action_bar.insufficient_resource:1", do_actions: [ SetVariable("status", "Not enough mana") ] ),
```

**Per-player action bars (split-screen):** *(clicking a bar's slot acts for that bar's `seat`, whichever half of the screen the cursor is in - see "Activating slots".)* Author one `ActionBar` block per player, each tagged

> **Item slots on a player-2 bar.** An `item:` slot (see [Item slots](#item-slots-on-the-action-bar)) on a bar in seat p2 or higher still acts on player 1: `{self}` in an item's `use:` is always the primary player, so a potion on player 2's bar heals player 1 (`ironhold validate --strict` warns); the same goes for [assignable slots](#assignable-slots). Item slots are fine on player 1's bar.
with that player's `seat:` and positioned in that player's own half of the screen. No new engine
duplication mechanism is involved — `position` is always absolute, so this is manual authoring
the same way a split-screen scene already authors two corner-label-adjacent UI elements per
player. Give each bar's slots disjoint `key`s — two bars sharing a key are flagged by both a
runtime `warn!` at scene load and an `ironhold_cli validate` error, since the intent/cooldown
pipeline (`CooldownMap`/`PendingIntentActions`/`HandledIntentSlots`) is keyed by the slot key
string alone, scene-wide — a collision silently suppresses the *other* bar's pending slot, not
just picks the wrong target. To let a gamepad player fire their own bar (the realistic "one
keyboard player + one gamepad player" pairing), add `gamepad_key` to their slots — see "Gamepad-
routed action bar slots" above.

```ron
ActionBar((
  id: "action_bar_p1",
  seat: "p1",                // the player placed with seat: "p1" (left out means p1 too, but write it in a co-op scene)
  position: (200.0, 560.0),  // left half of a vertical split
  slot_size: 56.0,
  slots: [
    (
      key: "KeyG",           // disjoint from action_bar_p2's key below
      key_hint: "P1",
      do_actions: [
        ModifyStat(key: "{target}.health", delta: -10.0),
        ShowDamagePopup(entity: "{target}", amount: -10.0),
      ],
    ),
  ],
)),
ActionBar((
  id: "action_bar_p2",
  seat: "p2",                // the player placed with seat: "p2"
  position: (900.0, 560.0),  // right half of a vertical split
  slot_size: 56.0,
  slots: [
    (
      key: "KeyL",
      key_hint: "P2",
      do_actions: [
        ModifyStat(key: "{target}.health", delta: -10.0),
        ShowDamagePopup(entity: "{target}", amount: -10.0),
      ],
    ),
  ],
)),
```

Each bar's `{target}` resolves against **that bar's own player's** `PlayerTarget` (their own
Tab-cycle/click selection, independent of the other player's) — not the global `CurrentTarget` —
so player 1 pressing `G` only ever affects whichever entity player 1 has selected, regardless of
what player 2 currently has targeted. A `cost:`-gated slot resolves per-player too, as long as the
owning player's own prefab declares a matching `stat_templates` entry (see `SlotCost` above) —
otherwise it falls back to the shared global pool. See the rule-override caveat above for the one
thing that stays *not* per-player even with `seat:` set.

#### `DialoguePanel((...))` ✅

A full-width conversation panel that displays NPC speaker name, body text, and dynamically spawned choice buttons. Always positioned absolutely. Hidden by default; shown when `StartDialogue` executes, hidden when `EndDialogue` fires or `LoadScene` occurs.

Each scene that needs NPC dialogue must include exactly one `DialoguePanel`. If multiple NPCs share a scene, they all use the same panel.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `position` | `(f32, f32)` | `(0, 0)` | Top-left corner in pixels (always absolute) |
| `size` | `(f32, f32)` | `(1200.0, 200.0)` | Width and height in pixels |
| `background_color` | `(f32,f32,f32,f32)` | dark blue-black | Panel background as sRGB RGBA |
| `speaker_font_size` | `f32` | `18.0` | Font size for the speaker name label |
| `body_font_size` | `f32` | `15.0` | Font size for the body text |
| `choice_font_size` | `f32` | `13.0` | Font size for each choice button label |
| `initially_hidden` | `bool` | `true` | Whether the panel starts hidden. Should always be `true` in practice. |

```ron
DialoguePanel((
    id: "npc_dialogue_panel",
    position: (16.0, 440.0),
    size: (1220.0, 200.0),
    background_color: (0.04, 0.04, 0.07, 0.93),
    speaker_font_size: 18.0,
    body_font_size: 15.0,
    choice_font_size: 13.0,
)),
```

#### `InventoryPanel((...))` ✅

A grid of item slots that displays the player's `PlayerInventory`. Always positioned absolutely. Hidden by default; toggled by `ToggleInventory` or shown/hidden explicitly with `OpenInventory`/`CloseInventory`. Slot icons and count labels update automatically via change detection whenever `PlayerInventory` changes. Requires `items_path` to be set in `project.ron`. Its embedded close button fires `ui.button_pressed:close_inventory` — `ironhold_cli validate` cross-checks this against `state_machine.ron`/behavior files whenever an `InventoryPanel` is present in a scene (`unreachable_trigger`). Click or tap an item to open its menu (Use / Sell / Destroy, see [Selling and destroying items](#selling-and-destroying-items)), or right-click it to use it at once (see [Using items](#using-items)); an empty slot does nothing. Slots can only be used with the mouse or touch: there is no gamepad or keyboard cursor in the bag. The footer shows `Slots: 12/20` (occupied bag slots over the bag's size; a stack is one slot) on the left and the gold on the right; the count turns orange when every slot is taken (a partly filled stack can still take more of its item). The footer is one line: on a panel narrower than about 3 columns the two labels crowd each other. The panel should show exactly as many slots as the bag holds (`columns * rows` = `player_inventory.max_slots`, default 20; the default 5x4 panel already matches). Fewer cells than the bag: items in the extra bag slots are invisible and unusable (`validate` error, console warning). More cells than the bag: the extra cells are drawn faded and do nothing (the faded look is fixed for now).

When `icon_sheet` is set, each non-empty slot shows the icon at the item's `icon_index` (from `items.ron`); a small count label (`x3`) appears in the corner for stacks greater than 1.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `position` | `(f32, f32)` | required | Top-left corner in pixels (always absolute) |
| `columns` | `u32` | `5` | Number of slot columns |
| `rows` | `u32` | `4` | Number of slot rows |
| `slot_size` | `f32` | `48.0` | Width and height of each slot in pixels |
| `slot_gap` | `f32` | `4.0` | Gap between slots in pixels |
| `background_color` | `(f32,f32,f32,f32)` | dark semi-transparent | Panel background as sRGB RGBA |
| `font_size` | `f32` | `11.0` | Font size for slot count labels |
| `icon_sheet` | `Option<String>` | `None` | Catalog texture key for the item icon atlas (default sheet; items can override per-item with `ItemDef.icon_sheet`). `ironhold_cli validate` checks the key exists in `assets.ron`'s textures when set. |
| `icon_cols` | `u32` | `8` | Columns in the icon atlas grid |
| `icon_rows` | `u32` | `8` | Rows in the icon atlas grid |
| `icon_cell_size` | `u32` | `64` | Pixel size of each square icon cell |
| `initially_hidden` | `bool` | `true` | Whether the panel starts hidden |

```ron
InventoryPanel((
    id: "bag_panel",
    position: (20.0, 100.0),
    columns: 5,
    rows: 4,
    slot_size: 52.0,
    slot_gap: 4.0,
    icon_sheet: "icons_items",   // 8×8 grid, 64 px cells — set in assets.ron
    icon_cols: 8,
    icon_rows: 8,
    icon_cell_size: 64,
)),
```

#### `ShopPanel((...))` ✅

A scrollable list of merchant stock entries. Always positioned absolutely. Hidden by default; shown by `OpenShop(merchant_id)` and hidden by `CloseShop`. Stock is repopulated from the merchant's `MerchantDef` every time `OpenShop` fires. Requires `items_path` to be set in `project.ron`.

> **What shops do:** `Action::BuyItem` checks stock, gold and bag room together and changes nothing unless all three work (see [Buying, selling and what survives a scene load](#buying-selling-and-what-survives-a-scene-load)). Players sell from the bag menu, or with `SellItem` (see [Selling and destroying items](#selling-and-destroying-items)). See "MerchantDef fields" below.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `position` | `(f32, f32)` | required | Top-left corner in pixels (always absolute) |
| `size` | `(f32, f32)` | `(320.0, 400.0)` | Width and height of the panel in pixels |
| `background_color` | `(f32,f32,f32,f32)` | dark semi-transparent | Panel background as sRGB RGBA |
| `font_size` | `f32` | `13.0` | Font size for stock entry labels |
| `initially_hidden` | `bool` | `true` | Whether the panel starts hidden |

```ron
ShopPanel((
    id: "shop_panel",
    position: (400.0, 100.0),
    size: (320.0, 400.0),
)),
```

> **Close button**: the ShopPanel now spawns its own close button as an embedded child (header row). No standalone `Button` is needed alongside the panel. The button fires `ui.button_pressed:close_shop` → `CloseShop`. `ironhold_cli validate` cross-checks `close_shop` against `state_machine.ron`/behavior files whenever a `ShopPanel` is present in a scene (`unreachable_trigger`). The Buy buttons need no rule: the engine runs `BuyItem` itself for a `buy_item:{item_key}` click unless your `state_machine.ron` binds that exact event (see [Using items](#using-items)) — see "MerchantDef fields" below for the reference wiring.

#### `ContainerPanel((...))` ✅

A slot grid that displays a container entity's `Inventory` (chest, crate, etc.). Always positioned absolutely. Hidden by default; shown by `OpenContainer(entity_id)` and hidden by `CloseContainer`. Includes an embedded close button and a "Take All" button. Requires `items_path` to be set in `project.ron`. The close button fires `ui.button_pressed:close_container`, the take-all button fires `ui.button_pressed:take_all_from_container` — `ironhold_cli validate` cross-checks both against `state_machine.ron`/behavior files whenever a `ContainerPanel` is present in a scene (`unreachable_trigger`).

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | required | Unique identifier within the scene |
| `position` | `(f32, f32)` | required | Top-left corner in pixels (always absolute) |
| `columns` | `u32` | `3` | Slot grid columns |
| `rows` | `u32` | `3` | Slot grid rows |
| `slot_size` | `f32` | `52.0` | Size of each slot square in pixels |
| `slot_gap` | `f32` | `4.0` | Gap between slots in pixels |
| `background_color` | `(f32,f32,f32,f32)` | dark semi-transparent | Panel background as sRGB RGBA |
| `font_size` | `f32` | `11.0` | Font size for count labels inside slots |
| `icon_sheet` | `Option<String>` | `None` | Catalog key for the item icon atlas. `ironhold_cli validate` checks the key exists in `assets.ron`'s textures when set. |
| `icon_cols` | `u32` | `8` | Columns in the icon atlas grid |
| `icon_rows` | `u32` | `8` | Rows in the icon atlas grid |
| `icon_cell_size` | `u32` | `64` | Pixel size of each icon cell |

```ron
ContainerPanel((
    id: "chest_panel",
    position: (230.0, 80.0),
    columns: 3,
    rows: 3,
    slot_size: 52.0,
    icon_sheet: "icons_items",
    icon_cols: 8,
    icon_rows: 8,
    icon_cell_size: 64,
)),
```

#### Panels, interact and pickup

While a `ShopPanel` or a `ContainerPanel` is open, exactly three things are switched off: the interact key (no `entity.interacted` or `entity.interact_blocked` fires), walking over pickups, and Tab targeting. Those panels belong to the thing the player is interacting with. The `InventoryPanel` does not switch anything off: the player can keep the bag open while walking, picking things up, targeting and opening doors. The dialogue panel does not switch these off either, and neither does clicking an entity or crosshair aiming (`aim_target`): only the three above are affected. The rest of the world keeps running: NPCs keep moving, physics and timers keep ticking, and action bar skills still fire.

To freeze the world while a panel is open, add `PauseGame` to the rule that opens it and `ResumeGame` to the rule that closes it (see `PauseGame` / `ResumeGame` in the action list). Note that `PauseGame` also fires `game.paused`, so a project that opens its pause menu from `game.paused` would open it here too.

This is fixed per panel type; there is no RON setting to make the inventory block the world too. It applies to every player in a local co-op scene (there is one shop and one container panel per scene). If F suddenly does nothing, check whether a shop or container panel is still open. Because the bag can stay open next to a shop or a container, pressing the interact key near a merchant while the bag is open opens the shop next to it, so place the panels where they do not overlap.

Opening a panel that is already open, or closing one that is already closed, does nothing, so a rule that runs `CloseShop` when the player walks away from a merchant is safe even when the shop is not open.

#### `Group((...))` ✅ <a id="group"></a>

A nestable flexbox container. A `Group` holds its own `children:` (any `ui:` node, including more `Group`s) and lays them out the way CSS flexbox would, so a row of buttons inside a column inside another row needs no hand-computed pixel positions. Examples to copy from: `assets/projects/ui_demo/` and `assets/projects/3rd_person_game_demo/scenes/options.scene.ron`. If you know CSS flexbox, the names below are the same; [MDN's flexbox guide](https://developer.mozilla.org/en-US/docs/Web/CSS/CSS_flexible_box_layout/Basic_concepts_of_flexbox) applies directly.

```ron
ui: [
  Group((
    flex_direction: Row,
    justify_content: SpaceBetween,
    width: Percent(100.0),      // SpaceBetween needs a definite width to spread across
    padding: 16.0,
    children: [
      Label((id: "title", text: "Inventory")),
      Group((
        gap: 8.0,
        children: [
          Button((id: "sort_btn", text: "Sort",  action: "ui.sort")),
          Button((id: "close_btn", text: "X",    action: "ui.close")),
        ],
      )),
    ],
  )),
]
```

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `children` | `[UiNodeDef]` | required | Laid out inside this group. Groups nest up to 16 levels deep (a top-level node is level 1); deeper content is not spawned and `ironhold validate` reports it as `ui_depth_exceeded`. |
| `id` | `String` | `""` | Optional. A pure layout wrapper needs no id. Ids that are set must be unique across the whole scene, including nested nodes. |
| `flex_direction` | `Row` / `Column` / `RowReverse` / `ColumnReverse` | `Row` | Main axis. |
| `justify_content` | `Start` / `Center` / `End` / `SpaceBetween` / `SpaceAround` / `SpaceEvenly` | `Start` | Distribution along the main axis. `Start`/`End` are CSS `flex-start`/`flex-end`, so they follow a reversed direction. |
| `align_items` | `Start` / `Center` / `End` | `Start` | Alignment on the cross axis. (No `Stretch` in v1: every leaf has a fixed pixel size.) |
| `flex_wrap` | `NoWrap` / `Wrap` / `WrapReverse` | `NoWrap` | Wrap children onto more lines when they overflow the main axis. |
| `gap` | `f32` | `0.0` | Space between children in pixels, on both axes (like CSS `gap`). |
| `padding` | `f32` | `0.0` | Inner padding on all four sides, in pixels. Sizes are border-box: padding eats into a `Px` width/height. |
| `width`, `height` | `Auto` / `Px(f32)` / `Percent(f32)` | `Auto` | Size of the group. `Auto` sizes to content. Write `width: Px(380.0)`, not a bare `380.0` like `ui_panel:` uses, and `width`/`height`, not `size:` (a `size:` field is a parse error on a `Group`). |
| `background_color` | `Option<(f32,f32,f32,f32)>` | `None` | sRGB RGBA fill, `None` = transparent. |
| `clip` | `bool` | `false` | Clip children to the group's box. Only meaningful when `width`/`height` are not both `Auto`. |
| `position` | `(f32, f32)` | `(0,0)` | Top-left corner in pixels. With no `ui_panel:`, a top-level group's position is measured from the screen. Inside `ui_panel:` or another `Group` it is ignored unless `absolute: true`. |
| `absolute` | `bool` | `false` | Leave the parent's flow and position with `position:` instead. |

**Things that trip people up**

1. **Pick the right mechanism.** `ui_panel:` = one centered column with a background (simple menus). `Group` = anything with rows, nesting, edge alignment or spacing. Plain `position:` = a single element at a fixed spot. `ActionBar` and the four panels (`DialoguePanel`, `InventoryPanel`, `ShopPanel`, `ContainerPanel`) always position themselves absolutely; leave those top-level (see 6). `Label`, `Button`, `IconButton`, `Rect`, `StatBar`, `StatSpread` and `StatRadar` flow inside a `Group` like any other child, so a health bar can sit in a HUD row.
2. **Spreading needs space.** `SpaceBetween`, `SpaceAround` and `SpaceEvenly` distribute *free* space, and an `Auto`-sized group has none. Give the main axis a `Px` or `Percent` size (`width` for a `Row`, `height` for a `Column`). `ironhold validate --strict` warns (`inert_justify_content`); the browser console also logs a `UI layout [...]` warning whenever the scene loads.
3. **Anchoring to a screen edge.** A top-level `position:` is always a top-left offset; there is no `right:`/`bottom:`. To pin something to the bottom or right, make a full-screen root group and put a top row and a bottom row in it (`ui_demo` shows this):
   ```ron
   Group((
     width: Percent(100.0), height: Percent(100.0),
     flex_direction: Column, justify_content: SpaceBetween,
     children: [
       Group((width: Percent(100.0), justify_content: SpaceBetween, children: [ /* top bar */ ])),
       Group((width: Percent(100.0), justify_content: End,          children: [ /* bottom-right buttons */ ])),
     ],
   )),
   ```
   `Percent` on a top-level group is measured against the window.
4. **A `Group` never blocks clicks.** Clicks on its empty area, even with a `background_color`, reach the world behind it and camera drags still work. Buttons inside it still capture their own clicks. A coloured group is decoration, not a dialog box.
5. **Sizes fit the boxes, not the text.** `Auto` sizes a group to its children's `size:` boxes. Text longer than a `Label`'s `size:` still spills into the next sibling; see the sizing note under `Button`. Children never shrink below their `size:` (a group narrower than its content overflows instead).
6. **`position:` changes meaning inside a group.** An `absolute: true` child is positioned from the group's box (its padding box, so `padding` does not offset it), not the screen. `ActionBar`, `DialoguePanel`, `InventoryPanel`, `ShopPanel` and `ContainerPanel` are always absolute and are single-instance panels: keep them top-level (`ironhold validate --strict` warns `panel_nested_in_group`; the browser console logs it on every load). A group whose children are *all* absolute and whose size is `Auto` collapses to nothing (`collapsed_group`).
7. **`Percent` needs a definite parent.** Under an `Auto`-sized parent, `Percent(50.0)` resolves against the parent's final content size, which is rarely what you meant. A `Percent` group directly inside `ui_panel:` has the same problem unless the panel sets `width`/`height` (a bare number there, e.g. `width: 380.0`). `ironhold validate --strict` warns (`percent_under_auto`), but only about the *direct* parent: a `Percent` group inside a `Percent` parent that itself sits in an `Auto` grandparent is not flagged separately, so fix the outermost `Auto` first.
8. **Spacers.** To add extra space between two children, put an empty group between them: `Group((height: Px(20.0), children: []))` in a column, `Group((width: Px(20.0), children: []))` in a row.
9. **Migrating from `ui_panel:`.** The defaults do not carry over: a `Group` has no padding, no gap, no background and no clipping unless you set them.
10. **Hiding.** Use [`SetUiVisible`](#setuivisible) to show or hide a `Group` (and everything in it) at runtime; give the group a non-empty `id`. A hidden group takes up no space, so its siblings close the gap (in a centre-justified row the rest re-centre). Try it in `ui_demo` with the Hide B / Show B buttons. A group that contains an `ActionBar` or a panel cannot be hidden (see trip-up 6).
11. **Reversed directions.** `RowReverse`/`ColumnReverse` flip the children's order *and* what `Start`/`End` mean, exactly like CSS.

Other things to know: a top-level `Group` in a scene with `ui_panel:` flows like any other child of the panel; without `ui_panel:` it sits at its `position:`. Layout mistakes are reported both by `ironhold validate` and by a `UI layout [...]` warning in the console when the scene loads.

#### Gamepad and keyboard navigation

A game can be played from a gamepad or the keyboard through its menus with **no RON**. In a menu, the d-pad (or the arrow keys) moves a yellow **focus ring** between the `Button` / `IconButton` widgets, and `A` (South) or `Enter` presses the focused one (Space does not: it is jump and the flycam's up key). The press is exactly what a mouse click produces, `ui.button_pressed:<trigger>`, so every state machine works unchanged (the focused button's own `action`).

- **The ring.** It is hidden until the first pad or keyboard navigation input; that first input (a direction or a press) only shows the ring and does nothing else (a player's first `A` does nothing visible except show the ring; the second activates). The next direction moves it (nothing wraps around); a press activates and the ring flashes (thicker and white for about 0.1 s). Moving or clicking the mouse hides the ring; hovering a button moves the focus to it. Layout decides the neighbours: the nearest button in the pressed direction.
- **Where it works.** Only in a menu: while the game is paused by `PauseGame` (the pause and game-over overlays), or when the scene has no live player and no live flycam camera (start menu, character select, lobbies). While a player is in play, or a flycam is flying, the d-pad, `A` and the arrow keys stay gameplay input and no ring appears. A scene can override this with the optional `menu_navigation: Auto | On | Off` (written without `Some`; `Auto` is the default and the rule above; `On` always navigates, `Off` never does). An overlay's own `menu_navigation` applies while it is open, otherwise the base scene's; an `On` overlay with no buttons still has nothing to navigate. A non-pausing overlay with buttons can use `On`.
- **Overlays.** While an overlay (`LoadSceneOverlay` / `ToggleOverlay`) is open only its buttons can be reached (an open overlay with no buttons makes nothing reachable, and the pad presses then act as in gameplay); when it closes the focus goes back to the button that had it.
- **Keys bound in the scene.** A key bound in `scene_key_bindings` / `global_key_bindings` to Enter or an arrow also presses or moves the focused button in a menu: use other keys for those bindings (`validate --strict` warns, `menu_key_binding_overlap`).
- **Which button starts focused.** The scene's optional `default_focus: "<button id>"` (the `id` of a `Button` or `IconButton` of that scene, written without `Some`):

  ```ron
  (schema_version: 2, name: "character_select",
   default_focus: "select_male_button",   // a character, not "< Back"
   ui: [ ... ])
  ```

  Left out: the button that was focused before (after an overlay closes), else the top-left-most button. An overlay scene has its own field. `ironhold validate` errors on an id that is not a button of the scene.
- **Join and the pad.** In a menu, a pad press the menu uses (`A` on a focused button, or the press that only shows the ring) does not also fire `scene_unclaimed_gamepad_bindings` / `global_unclaimed_gamepad_bindings` (for example a `South: "join"`) or a `global_claimed_gamepad_bindings` entry on that button. Outside a menu, join works as before.

**Mouse-only in this version** (the d-pad, `A` and the arrows do nothing there): HUD buttons while a player is in play; non-pausing overlays such as the `map` and `character_stats` panels; the shop, inventory and container panels and their close buttons; dialogue choices; the slot menu. Interim exit for a pad player: bind a button of a joined pad to the panel's own close trigger in the project file, for example `global_claimed_gamepad_bindings: { "Select": "close_shop" }` (`close_inventory` and `close_container` for the other two). East is the default run button, so the example uses Select. Phase 2 adds `cancel` (East / Escape), stick navigation and per-button overrides.

### UI Panel (`UiPanelDef`) ✅

When a scene includes a `ui_panel` block, all `ui` elements are arranged in a vertically-flowing centered panel instead of using absolute positioning. Elements with `absolute: true` are still positioned relative to the panel's top-left corner.

For anything beyond one centered column - rows, columns inside rows, right-aligned or spread-out bars - nest [`Group((...))`](#group) nodes instead; `ui_panel:` is unchanged and still the quickest way to get a simple centered menu.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `background_color` | `(f32,f32,f32,f32)` | `(0.1,0.1,0.1,0.95)` | Background colour as sRGB RGBA (0.0–1.0) |
| `padding` | `f32` | `20.0` | Inner padding around panel contents in pixels |
| `gap` | `f32` | `12.0` | Vertical gap between child elements in pixels |
| `width` | `Option<f32>` | `None` | Fixed panel width in pixels; auto-sized when omitted |
| `height` | `Option<f32>` | `None` | Fixed panel height in pixels; auto-sized when omitted (required for panels with absolutely-positioned children such as maps) |

```ron
ui_panel: (
  background_color: (0.08, 0.08, 0.08, 0.95),
  padding: 24.0,
  gap: 14.0,
  width: 380.0,
),
```

---

## `assets.ron` — AssetCatalog ✅

Named registry of all assets available to prefabs and scenes.

> **Every `path:` field here (and every raw file path elsewhere in this schema — `MaterialDef`'s
> texture/shader/splatmap fields, `ProjectConfig.global_environment`'s IBL paths, a scene's
> `terrain.heightmap`/`.splatmap`/`.material_paths`) is relative to the `assets/` folder itself,
> not the project folder — and must use forward slashes and the file's exact on-disk casing.**
> `ironhold_cli validate` checks both (`missing_file`/`path_case_mismatch`); a wrong-cased path
> can validate clean on a local Windows/macOS machine while 404ing over the case-sensitive HTTP
> path a real WASM/browser build serves assets from.

```ron
(
  models: {
    "hero": ( path: "shared/models/character-01.glb#Scene0" ),
    "orc":  ( path: "shared/models/creatures/orc.glb#Scene0" ),
  },
  textures: {
    "grass": "shared/terrain/grass.png",
  },
  audio: {
    "click": (path: "shared/audio/menu-button-click.wav"),
    "bg_music": (path: "shared/audio/theme.ogg", volume: 0.6),
  },
  effects: {
    "hit_spark": (
      particle_count: 12,
      lifetime_secs: 0.45,
      speed: 3.5,
      speed_jitter: 0.8,
      spread_deg: 180.0,
      offset: (0.0, 1.0, 0.0),
      size: 0.055,
      size_end: Some(0.0),
      color_start: (1.0, 0.8, 0.2, 1.0),
      color_end: (1.0, 0.1, 0.0, 0.0),
      gravity: -5.0,
    ),
  },
  materials: {
    "wood_crate": (
      kind: Standard((
        base_color_texture: "shared/textures/wood_crate_albedo.png",
        metallic: 0.0,
        perceptual_roughness: 0.85,
      )),
      alpha_mode: Opaque,
      double_sided: false,
    ),
  },
)
```

**EffectDef fields** (used inside `effects: { "key": ( … ) }`):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `particle_count` | `u32` | `12` | Number of particles per burst. Must be ≤ 256 (validated at catalog load). Unused when `layers` is non-empty. |
| `lifetime_secs` | `f32` | `1.0` | How long each particle lives. Provide a meaningful value for single-layer effects; unused when `layers` is non-empty. |
| `speed` | `f32` | `0.0` | Initial outward speed in metres/second along each particle's direction. |
| `speed_jitter` | `f32` | `0.0` | Per-particle speed variation in `[−jitter, +jitter]` — deterministic, index-based. |
| `spread_deg` | `f32` | `180.0` | Cone half-angle in degrees (0 = straight up column, 90 = hemisphere, 180 = full sphere). |
| `offset` | `(f32, f32, f32)` | `(0.0, 1.0, 0.0)` | World-space offset from the entity origin or explicit position (e.g. chest height). |
| `size` | `f32` | `0.06` | Particle radius in metres at birth. |
| `size_end` | `Option<f32>` | `None` | If set, particle radius lerps from `size` to `size_end` over the lifetime. |
| `size_jitter` | `f32` | `0.0` | Per-particle size variation in `[−jitter, +jitter]` at birth. |
| `color_start` | `(f32, f32, f32, f32)` | `(1,1,1,1)` | RGBA colour at birth (linear, 0.0–1.0). Provide a value for single-layer effects; unused when `layers` is non-empty. |
| `color_mid` | `Option<(f32,f32,f32,f32)>` | `None` | Optional midpoint colour for a three-stop gradient (start → mid → end). |
| `color_end` | `(f32, f32, f32, f32)` | `(1,1,1,0)` | RGBA colour at death. Provide a value for single-layer effects; unused when `layers` is non-empty. |
| `gravity` | `f32` | `0.0` | Vertical acceleration in m/s² (negative = falls, positive = rises). |
| `turbulence` | `f32` | `0.0` | Per-frame lateral noise strength; creates billowing and swirling motion. |
| `sprite` | `Option<String>` | `None` | Asset key for a sprite texture (from `AssetCatalog.textures`). When set, particles are camera-facing quads instead of sphere meshes. |
| `sprites` | `Vec<String>` | `[]` | Multiple sprite keys; each particle picks one by deterministic hash. Takes precedence over `sprite`. |
| `additive` | `bool` | `false` | `true` → `AlphaMode::Add` (fire, glow); `false` → `AlphaMode::Blend` (smoke). Has no effect without a sprite. |
| `uv_distort` | `f32` | `0.0` | UV distortion for the flame shader. Non-zero switches the particle to `PoolFlameMaterial` (animated WGSL). Range 0.0–1.0; typical: 0.4–0.6. |
| `uv_scroll_speed` | `f32` | `0.0` | Upward UV scroll in texture-heights per second. Combine with `uv_distort` for flowing flame. |
| `emit_radius` | `f32` | `0.0` | Disc scatter radius. Deprecated in favour of `emitter: Disc(radius: …)` — kept for backward compatibility. |
| `rotation_start_deg` | `f32` | `0.0` | Billboard quad rotation at spawn, in degrees. |
| `rotation_end_deg` | `f32` | `0.0` | Rotation at end of lifetime (lerped from `rotation_start_deg`). Ignored when `rotation_speed_deg` is non-zero. |
| `rotation_speed_deg` | `f32` | `0.0` | Constant angular velocity in degrees/second. When non-zero, overrides `rotation_start_deg` / `rotation_end_deg`. |
| `size_x` | `Option<f32>` | `None` | Independent billboard width in metres. Overrides `size` for the X axis. Use `size_x < size_y` for tall narrow shapes. |
| `size_y` | `Option<f32>` | `None` | Independent billboard height in metres. Overrides `size` for the Y axis. |
| `size_x_end` | `Option<f32>` | `None` | End-of-life billboard width. Falls back to `size_end` when not set. |
| `size_y_end` | `Option<f32>` | `None` | End-of-life billboard height. Falls back to `size_end` when not set. |
| `emitter` | `EmitterShape` | `Point` | Spawn-position distribution — see "Emitter shapes" section below. |
| `velocity_curve` | `VelocityCurve` | `Linear` | Speed envelope over lifetime — see "Velocity curves" section below. |
| `layers` | `Vec<LayerDef>` | `[]` | Multi-layer emitter list — see section below. When non-empty, all flat fields above are unused. |
| `light` | `Option<EffectLightDef>` | `None` | Dynamic point light spawned at the effect origin — see section below. |
| `priority` | `EffectPriority` | `Npc` | Budget shedding bucket. `Ambient` = dropped when full; `Npc` = halved (min 1); `Player` = always fires. See "Quality & Budget" below. |
| `quality` | `Option<QualityOverride>` | `None` | Explicit per-tier counts. Bypasses the global multiplier when set. `high` is optional — omit to use `particle_count` at High. Example: `quality: (minimal: 1, low: 3, medium: 6)`. |
| `flipbook` | `Option<FlipbookDef>` | `None` | Sprite-sheet animation — see "Flipbook animation" section below. Cannot be combined with `uv_distort > 0`. |

**Emitter shapes (`emitter`)**

Controls where particles are spawned relative to the effect origin. All shapes are deterministic (no RNG).

| Variant | Example RON | Description |
|---------|-------------|-------------|
| `Point` | `emitter: Point` | All particles at origin (with optional `emit_radius` disc). Default. |
| `Disc` | `emitter: Disc(radius: 0.5)` | Uniform disc — particles scattered across a horizontal circle. |
| `Ring` | `emitter: Ring(radius: 1.5)` | All particles evenly spaced around the ring circumference. |
| `Sphere` | `emitter: Sphere(radius: 0.3)` | Uniform sphere surface via Fibonacci point distribution. |
| `Line` | `emitter: Line(length: 2.0, axis: Y)` | Particles spaced along a segment. `axis` is `X`, `Y` (default), or `Z`. |
| `Arc` | `emitter: Arc(radius: 1.0, angle_deg: 120.0)` | Partial ring subtending `angle_deg` degrees, centred on the origin. |

```ron
// orbiting rune particles — Ring emitter + rotation_speed_deg, flat single-layer effect
// (emitter: and rotation_* work at the top level, not only inside layers:[])
"magic_orbit": (
    particle_count: 14,
    lifetime_secs: 1.8,
    speed: 0.4,
    speed_jitter: 0.10,
    spread_deg: 12.0,
    emitter: Ring(radius: 0.8),
    offset: (0.0, 0.4, 0.0),
    size: 0.16,
    size_end: 0.0,
    rotation_speed_deg: 180.0,
    color_start: (0.80, 0.55, 1.0, 1.0),
    color_end:   (0.25, 0.08, 0.70, 0.0),
    gravity: 0.08,
    turbulence: 0.3,
    sprite: "particle/magic_03",
    additive: true,
),
```

**Velocity curves (`velocity_curve`)**

Scales the per-frame position delta over the particle's lifetime. The stored velocity vector is unmodified; only the step size changes.

| Variant | Scale at t=0 | Scale at t=1 | Use for |
|---------|-------------|-------------|---------|
| `Linear` | 1.0 | 1.0 | Constant speed (default). |
| `EaseOut` | 1.0 | 0.0 | Fast burst that decelerates to a stop — impact shards, explosions. |
| `EaseIn` | 0.0 | 1.0 | Slow start that accelerates — rising energy, charge-up. |
| `Pulse` | 1.0 | 1.0 | Fast → slow → fast (trough at mid-life) — orbit-like bob. |

```ron
// explosion shards: fast burst that coasts to a stop
"explosion_burst": (
    particle_count: 60, lifetime_secs: 1.1, speed: 7.0, spread_deg: 180.0,
    velocity_curve: EaseOut,
    color_start: (1.0, 0.98, 0.55, 1.0), color_end: (0.55, 0.04, 0.0, 0.0),
),

// tall narrow ice shards that tumble as they fly
"frost_shard": (
    particle_count: 20, lifetime_secs: 1.2, speed: 4.0, spread_deg: 75.0,
    size_x: 0.07, size_y: 0.30, size_y_end: 0.0,
    velocity_curve: EaseOut,
    rotation_speed_deg: 270.0,
    color_start: (0.85, 0.95, 1.0, 1.0), color_end: (0.25, 0.55, 1.0, 0.0),
    sprite: "particle/trace_01", additive: true,
),
```

**Field interactions**

These rules apply to both flat `EffectDef` fields and fields inside a `LayerDef` entry.

| Rule | Detail |
|------|--------|
| `rotation_speed_deg` overrides start/end | When non-zero, `rotation_start_deg` and `rotation_end_deg` are silently ignored. Only `rotation_speed_deg` takes effect. |
| `size_x` / `size_y` override `size` per axis | `size_x` replaces `size` for the X axis only; `size_y` replaces `size` for Y only. Unset axes still use the uniform `size`. |
| `size_x_end` / `size_y_end` fall back to `size_end` | If `size_x_end` is omitted it falls back to `size_end`; if that is also omitted the axis holds constant at its birth size. Same rule applies to `size_y_end`. |
| Non-`Point` emitter overrides `emit_radius` | When `emitter` is `Disc`, `Ring`, `Sphere`, `Line`, or `Arc`, `emit_radius` is ignored. Only `emitter: Point` (the default) honours `emit_radius` as a legacy disc-scatter fallback. |
| `layers:` makes all flat fields unused | When `layers` is non-empty, every field at the `EffectDef` level is ignored **except `light`**. Each `LayerDef` entry carries its own complete set of fields. |

**Dynamic effect lights (`light`)**

When `light` is set, a temporary `PointLight` is spawned at the effect origin the moment the effect fires. It fades in over `fade_in_secs`, holds at `intensity`, then fades out over `fade_out_secs` and despawns automatically. `LevelEntity` ensures cleanup on scene transitions.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `color` | `(f32, f32, f32)` | — | RGB light colour (linear, 0.0–1.0). |
| `intensity` | `f32` | — | Peak luminous power in lumens. 4000 ≈ torch, 8000 ≈ campfire, 30000 ≈ explosion. |
| `range` | `f32` | — | Radius of influence in metres. |
| `fade_in_secs` | `f32` | — | Seconds to reach full intensity. Use `0.0` for an instant flash. |
| `fade_out_secs` | `f32` | — | Seconds to fade out before despawn. |
| `duration_secs` | `Option<f32>` | `None` | Total lifetime. When omitted, defaults to the longest layer lifetime (or `lifetime_secs` for single-layer effects). |

```ron
"explosion_burst": (
    // ... particle fields ...
    light: (
        color: (1.0, 0.85, 0.40),
        intensity: 30000.0,
        range: 12.0,
        fade_in_secs: 0.0,
        fade_out_secs: 0.60,
    ),
),
```

The engine caps simultaneous fading lights at 16. When the cap is full, new light spawns are silently skipped — the particles still fire. This keeps within WebGPU mobile cluster limits (~32 total lights including authored scene fixtures).

**Flipbook animation (`flipbook`)**

Animates a sprite sheet by selecting UV sub-rectangles from a single texture over the particle's lifetime. Each particle advances through frames independently based on its own `elapsed` time.

```ron
// In EffectDef or LayerDef:
"sheet_explosion": (
    particle_count: 8,
    lifetime_secs: 1.4,
    sprite: "particle/explosion_4x4",   // 512×512 sprite sheet, 4 cols × 4 rows
    additive: true,
    flipbook: (
        cols: 4,    // number of columns in the sheet
        rows: 4,    // number of rows
        fps: 12.0,  // frame rate; at 12 fps a 16-frame sheet plays in 1.33 s
        loop: false,  // false: hold last frame until lifetime_secs expires (default)
                      // true: loop continuously for the full lifetime
    ),
),
```

**Sheet authoring conventions:**
- Row order: top-to-bottom, left-to-right (standard Aseprite / Photoshop export).
- Power-of-two PNGs recommended (256×256, 512×512, 1024×1024).
- White-on-transparent; tint via `color_start`/`color_end` gradient as usual.
- Place shared sheets in `assets/shared/textures/particles/sheets/`; register in the project's `assets.ron` textures section.

**Constraint:** `flipbook` and `uv_distort > 0` cannot be combined on the same layer. `uv_distort` animates UVs in the flame shader; flipbook bakes UV sub-rects into vertex data — they are mutually exclusive. Validation raises an error at catalog load time.

**No new pipeline variant:** flipbook particles use the existing `Additive` or `Blend` group key (same `StandardMaterial` pipeline). The sprite sheet is just a texture, so no additional WebGPU pipeline warmup is needed beyond the standard pattern for any new texture.

**Quality tiers & particle budget**

The engine supports a global quality level and a per-scene live-particle cap to keep frame times stable across hardware.

*Quality level* — set via `Action::SetParticleQuality`:

| Level | Multiplier | RON example |
|-------|-----------|-------------|
| `High` | 1.0× (default) | `SetParticleQuality(High)` |
| `Medium` | 0.75× | `SetParticleQuality(Medium)` |
| `Low` | 0.50× | `SetParticleQuality(Low)` |
| `Minimal` | 0.25× (min 1) | `SetParticleQuality(Minimal)` |

The multiplier is applied to each `particle_count` at spawn time. When `quality: (minimal: N, low: N, medium: N)` is set on an `EffectDef` or `LayerDef`, those explicit counts are used instead of the multiplier. The optional `high: N` field overrides the count at High quality too; when omitted, High uses `particle_count` directly.

```ron
// state_machine.ron — downgrade quality on scene load for mobile-class builds, as a global_on entry
( event: "scene.ready:main", do_actions: [ SetParticleQuality(Low) ] ),
```

`SetParticleQuality` persists across scene transitions (the `ParticleQuality` resource is never reset on `LoadScene`). Explicitly call `SetParticleQuality(High)` to restore full counts.

*Particle budget* — configured in the scene file:

```ron
// scene.ron — raise the cap for a particle-heavy boss arena
(
    schema_version: 2,
    particle_budget: 5000,
    entities: [ … ],
)
```

Default is 2000 when `particle_budget` is omitted. The cap is re-applied from the scene file on every scene load.

When the live count approaches `max_count`, effects are shed by `priority`:
- `Ambient` — silently skipped. Use for background fog, ambient embers, non-critical atmosphere.
- `Npc` (default) — particle count halved (minimum 1). The effect still fires with reduced density.
- `Player` — always fires at full count; may briefly exceed the budget.

> **Migration note**: effects defined without a `priority` field inherit `Npc` (the default). In a scene with a tight `particle_budget`, existing effects may now be halved when the budget is under pressure. If you observe effects being cut unexpectedly after adding `particle_budget` to a scene, add `priority: Player` to player-driven burst effects or `priority: Ambient` to background emitters.

```ron
// assets.ron
effects: {
    "campfire_smoke": (
        priority: Ambient,       // shed first when budget is full
        particle_count: 6, …
    ),
    "hit_spark": (
        priority: Player,        // always fires
        particle_count: 12, …
    ),
    // per-tier explicit counts override the global multiplier
    "ability_burst": (
        priority: Player,
        particle_count: 20,
        quality: ( minimal: 3, low: 8, medium: 14 ),
        …
    ),
}
```

**Multi-layer effects (`layers`)**

When `layers` is non-empty, each entry is spawned independently at the same origin. All flat fields on the parent `EffectDef` are ignored. Use this to compose complex effects — fire body + hot core, smoke + rising sparks — in a single catalog key and a single `SpawnEffect` call.

Each `LayerDef` accepts every field in the table above except `layers` itself. Fields work identically inside a layer. Example:

```ron
"campfire_fire": (
    layers: [
        // body — 4 large orange flame quads
        ( particle_count: 4, lifetime_secs: 1.00, spread_deg: 0.0, emit_radius: 0.16,
          offset: (0.0, 0.22, 0.0), size: 0.65, size_jitter: 0.08,
          color_start: (1.0, 0.52, 0.08, 0.0), color_mid: (1.0, 0.42, 0.05, 1.0),
          color_end: (0.55, 0.06, 0.0, 0.0),
          sprites: ["particle/flame_01", "particle/flame_02"], additive: true,
          uv_distort: 0.50, uv_scroll_speed: 0.55 ),
        // core — 2 bright white-hot quads
        ( particle_count: 2, lifetime_secs: 0.80, spread_deg: 0.0, emit_radius: 0.06,
          offset: (0.0, 0.26, 0.0), size: 0.28,
          color_start: (1.0, 1.0, 0.88, 0.0), color_mid: (1.0, 0.80, 0.18, 1.0),
          color_end: (1.0, 0.28, 0.0, 0.0),
          sprites: ["particle/flame_05", "particle/flame_06"], additive: true,
          uv_distort: 0.35, uv_scroll_speed: 1.00 ),
    ],
),
```

Full canonical example: `assets/projects/particles_demo/assets.ron` → `"campfire_fire"`.

Particles use `AlphaMode::Add` (additive blending) by default when no sprite is set — overlapping spheres glow brighter, no depth-sorting artefacts in WASM. Directions are sampled deterministically via a spherical-cap golden-angle spiral so the same effect always produces the same pattern.

**Particle material paths** — the engine selects one of three implementations at spawn time:

| Condition | Material | Notes |
|-----------|----------|-------|
| `sprite` is `None` | `StandardMaterial` + `AlphaMode::Add` | Sphere mesh, colour gradient only |
| `sprite` set, `uv_distort == 0` and `uv_scroll_speed == 0` | `StandardMaterial` + configurable alpha | Quad billboard, static sprite |
| `sprite` set, `uv_distort > 0` or `uv_scroll_speed > 0` | `FlameParticleMaterial` | Quad billboard, animated WGSL shader (`custom_flame_particle.wgsl`) |

`FlameParticleMaterial` is an engine-internal material — it is not available as a `Custom(…)` shader key. Its uniforms (`color`, `elapsed_time`) are updated every frame by the particle system.

#### Warming up particle pipelines (web builds)

On the web build, the first time each kind of particle is drawn, the browser compiles a GPU pipeline and the game
stalls for roughly 0.3 to 1 second. Particle groups are created on first use, so the engine cannot warm them up on its
own. Each of these three kinds compiles separately, and you need **one warmup per kind, not per effect**:

1. **Additive**: `additive: true` (sparks, glows), and no `uv_distort` / `uv_scroll_speed`.
2. **Blend**: `additive` left out or `false`, which is the default, with or without a `sprite` (smoke, clouds, soft auras).
3. **Flame**: `uv_distort` or `uv_scroll_speed` above 0 (campfires, torches), whatever `additive` says.

To find which kinds your project uses, scan `effects:` in `assets.ron` (and every entry under `layers:`) for those three fields.

Fire one `SpawnEffect` for each kind you use as soon as the scene is ready, off-screen (`y = -100`), next to your
`PreloadScene` / `PreloadPrefab` calls, so the stall happens during the natural loading pause:

```ron
// logic/state_machine.ron, inside global_on: [ ... ]
( event: "scene.ready:main", do_actions: [
    SpawnEffect(key: "hit_spark",      position: (0.0, -100.0, 0.0)),  // additive
    SpawnEffect(key: "campfire_smoke", position: (0.0, -100.0, 0.0)),  // blend
    SpawnEffect(key: "campfire_fire",  position: (0.0, -100.0, 0.0)),  // flame
]),
```

Use `scene.ready` in `global_on`: the `entry_actions` of the project's starting state do not run when the first scene
loads ([the `initial_state` entry-actions gotcha](30_runtime_events_and_logic.md#the-initial_state-entry-actions-gotcha)), so a
warmup placed there does nothing and gives no error. If the scene uses ground decals, also fire one
`ProjectDecal` off-screen. Working examples: `assets/projects/particles_demo/logic/state_machine.ron` (top of
`global_on`) and `assets/projects/3rd_person_game_demo/logic/state_machine.ron`; all three keys above exist in
`assets/projects/primitive_world/assets.ron`.

> **Budget footgun:** warmup effects are real particles and count against `particle_budget`. In a tight scene (for
> example `particle_budget: 100`) three or four warmups can each use their full `particle_count`. Best practice: add
> dedicated warmup keys to `assets.ron` with `particle_count: 1` and `priority: Player` (`Player` effects always fire;
> `Ambient` ones are silently skipped when the pool is full, so an `Ambient` warmup may warm nothing). Fire them on
> `scene.ready`, before continuous emitters fill the pool.

---

**Ground decals (`decals`)**

The `decals` map in `assets.ron` registers texture paths for flat ground-projected quads. Decals are spawned by `Action::ProjectDecal` from `state_machine.ron` or behavior files. All decal textures are white-on-transparent PNGs — colour comes from the `color` field in the action.

```ron
// assets.ron
decals: {
  "aoe_fire_circle": "shared/textures/decals/ring_thick.png",
  "cast_indicator":  "shared/textures/decals/circle_filled.png",
},
```

**`Action::ProjectDecal` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `key` | `String` | required | Decal key from the `decals` map in `assets.ron`. |
| `entity` | `Option<String>` | `None` | If set, the decal XZ position tracks this entity each frame. Wins over `position`. Use `"{self}"` in behavior files. |
| `position` | `Option<(f32, f32, f32)>` | `None` | World-space origin. Y is ignored; decals always float at y=0.02. |
| `radius` | `f32` | required | Decal radius in metres. |
| `duration_secs` | `f32` | required | Lifetime in seconds. The decal fades out over the last 20 % and then despawns. |
| `color` | `(f32, f32, f32, f32)` | `(1,1,1,1)` | RGBA tint in linear 0–1 range. |
| `pulse_speed` | `f32` | `0.0` | Opacity heartbeat cycles per second (`0.0` = no pulse). |

**Shared decal textures** (`assets/shared/textures/decals/`):

| Key prefix | File | Shape |
|------------|------|-------|
| `circle_filled` | `circle_filled.png` | Solid disc with hard edge |
| `ring_thin` | `ring_thin.png` | Thin 10 px ring |
| `ring_thick` | `ring_thick.png` | Thick 28 px ring |
| `splat_01` | `splat_01.png` | Soft-edged disc (feathered) |
| `shockwave` | `shockwave.png` | Two concentric thin rings |

Example `global_on` binding:

```ron
( event: "entity.entered:explosion_pad_01", do_actions: [
    SpawnEffect(key: "explosion_burst", entity: "explosion_pad_01"),
    ProjectDecal(key: "aoe_fire_circle", entity: "explosion_pad_01",
                 radius: 3.5, duration_secs: 3.0,
                 color: (1.0, 0.40, 0.10, 0.75), pulse_speed: 0.6),
]),
```

Decals use `LevelEntity` — they are automatically cleaned up on scene transitions.

---

**Audio format recommendations:**

| Format | Use for | Notes |
|--------|---------|-------|
| `.wav` | Short SFX (jumps, clicks, pickups) | Uncompressed PCM — zero decode overhead, instant playback. OGG/MP3 decoding adds a noticeable delay the first time a sound plays in a web build, so use WAV for anything that must feel instant |
| `.ogg` | Music and long ambient loops | Compressed; smaller files, minor decode cost acceptable for long audio |
| `.mp3` | Music only (avoid for new work) | Worse quality/size ratio than OGG; use OGG instead |

Do not use `.aiff` or `.flac` — these formats are not supported and will produce a warning when the sound is played (and a loader error if it is preloaded), with no audio playing.

Trim any leading silence from SFX files before exporting — silence baked into the file adds perceived latency on every play.

**MaterialDef top-level fields** (apply to all kinds):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `kind` | `MaterialKind` | — | Required. `Standard(…)`, `Terrain(…)`, or `Custom(…)` |
| `alpha_mode` | `AlphaModeDef` | `Opaque` | `Opaque`, `Mask(f32)`, `Blend`, `Premultiplied`, `Add`, `Multiply` |
| `double_sided` | `bool` | `false` | Disables back-face culling. Use for geometry that must be visible from the inside (sky spheres, double-sided leaves, portals). Creates a separate GPU pipeline from the single-sided variant. |
| `unlit` | `bool` | `false` | Bypasses the lighting pipeline entirely — output colour is the raw shader result. Automatically adds `NotShadowCaster` to the entity so it cannot cast shadows. Required for additive emissive effects. |
| `uv_transform` | `Option<UvTransformDef>` | `None` | Offset, scale, and rotation applied to UVs before sampling |
| `tags` | `Vec<String>` | `[]` | Arbitrary string tags for runtime filtering |

**MaterialDef kinds:**
- `Standard(StandardMaterialDef)` — PBR material (base colour, textures, metallic, roughness, etc.)
- `Terrain(TerrainMaterialDef)` — splatmap + layer textures (WebGPU 16-byte alignment required)
- `Custom(CustomMaterialDef)` — shader path + arbitrary texture/float/colour uniforms

**`TerrainMaterialDef` fields** (used inside `kind: Terrain(…)`):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `splatmap` | `String` | required | Path to RGBA splatmap (one channel per layer) |
| `layers` | `Vec<String>` | `[]` | Texture paths for terrain layers (R, G, B channels). Fewer than 3 logs a warning and missing slots render as magenta. A 4th path (A channel) is accepted but unused by the current shader. |
| `uv_scale` | `f32` | `10.0` | UV tiling scale for layer textures. Higher values tile textures more finely. |

---

## `prefabs/prefabs.ron` — PrefabCatalog ✅

Named entity templates. Scenes reference prefabs by key; the runtime resolves the model via the AssetCatalog.

```ron
(
  prefabs: {
    "player_warrior": (
      kind: Actor,
      model: "hero",               // key in AssetCatalog.models
      animation_policy: "prefabs/animation/player_policy.ron",
      components: (
        tags: ["player"],
        movement: (
          walk_speed: 4.0,
          run_speed: 8.0,
          double_jump: true,
          collider_radius: 0.35,
          collider_height: 1.75,
        ),
      ),
    ),
    "prop_anvil": (
      kind: Prop,
      model: "anvil",
      material: "wood_crate",      // overrides embedded material
      components: (
        tags: ["prop"],
      ),
    ),
  }
)
```

**PrefabDef fields:**

| Field | Type | Description |
|-------|------|-------------|
| `kind` | `PrefabKind` | `Actor`, `Prop`, `Primitive`, or `Foliage` (bare enum variant, no quotes) |
| `model` | `String` | Key into `AssetCatalog.models` for `Actor`/`Prop`. Must be `""` (empty) for `Primitive` and `Foliage` — use `shape` or `foliage.trunk` instead. |
| `shape` | `Option<PrimitiveShapeKind>` | Required for `Primitive` prefabs. Write the bare variant: `Cuboid`, `Sphere`, etc. (`implicit_some` is active; no `Some()` wrapper needed). Omit for `Actor`/`Prop`/`Foliage`. See [Primitive shapes](#primitive-shapes-) below. |
| `foliage` | `Option<FoliageDef>` | Required for `Foliage` prefabs. Defines the trunk model, cluster distribution, and leaf card material. See [kind: Foliage](#kind-foliage-) below. |
| `animation_policy` | `Option<String>` | Path to `.ron` animation policy, relative to project root. `ironhold_cli validate` checks it exists on disk with the exact on-disk case — a 404 here leaves the entity invisible (spawned hidden, pending the policy load that then never completes). It still acts: interact, Tab targeting and NPC behaviour do not wait for the model, but click and crosshair selection skip it while it is invisible, so it can never be clicked or aimed at. |
| `material` | `Option<String>` | Key into `AssetCatalog.materials` to override the model's material |
| `components.tags` | `Vec<String>` | Runtime-meaningful tags: `"player"` and `"flycam"` affect spawning; others are design-time only |
| `components.movement` | `MovementConfig` | Movement tuning for player prefabs. See [Special tag: `"player"`](#special-tag-player-) below. |
| `components.controls` | `ThirdPerson` \| `FirstPerson` | `ThirdPerson` | The player's control scheme: how a seat's keys are used by this character (see [Control schemes](#control-schemes)). The keys and the controller themselves belong to the seat: `seat_inputs:` in the project file (see [Players and seats](#players-and-seats)). Only read for `"player"` prefabs |
| `components.target_range` | `f32` | `30.0` | Maximum world-space distance (units) for the player's `target_next` targeting. Entities beyond this range are excluded. Only read for `"player"` prefabs |
| `components.flycam` | `Option<FlyCamDef>` | Speed and sensitivity tuning for the free-fly camera. Only read for `"flycam"` prefabs. Omit to use defaults. See [Special tag: `"flycam"`](#special-tag-flycam-) below. |
| `components.camera` | `Option<CameraConfig>` | Orbit camera settings (offset, zoom, orbit speed, radius limits). Only read for `"player"` prefabs. Omit to use engine defaults. See [Special tag: `"player"`](#special-tag-player-) below. |
| `components.npc` | `Option<NpcDef>` | NPC AI configuration. When set, the entity gets a dynamic physics body and an NPC behaviour driver. See [NPC behaviour](#npc-behaviour-componentsnpc-) below. |
| `components.sounds` | `HashMap<String, String>` | Informational map from event name to `AssetCatalog` audio key. Not auto-wired — reference these keys in `state_machine.ron` to bind sounds to events (e.g. `player.jumped → PlaySound(key: "sfx_jump")`). |
| `primitive` | `Option<PrimitiveParams>` | Shape dimensions and appearance; only used when `kind: Primitive` |
| `children` | `Vec<ChildPrimitiveDef>` | Sub-meshes composing a composite primitive (e.g. lamp post + orb). Only used when `kind: Primitive`. See below. |
| `colliders` | `Vec<ColliderDef>` | One or more static physics colliders for `kind: Actor` / `kind: Prop`. All shapes are combined into a single Rapier compound body — use multiple entries to approximate curved geometry or multi-part shapes. Empty list = no physics. See below. |
| `behavior` | `Option<String>` | Path to a `.behavior.ron` file relative to the project root. Loads an independent per-entity FSM; `{self}` in event patterns and action keys is replaced with the entity's spawn ID. Works for all `kind` values, including composite `Primitive` prefabs with `children`. See `docs/30_runtime_events_and_logic.md`. |
| `trigger_zone` | `Option<TriggerZoneDef>` | Spawns a Rapier sphere sensor. Emits `entity.entered:{id}` / `entity.exited:{id}` when the player overlaps. Field: `radius: f32`. Works on all prefab kinds, including composite primitives (`model: ""` + non-empty `children`). Ghost collider — excluded from player ground detection, so however large the radius, it can never be stood on and never suppresses grounding on the real floor beneath/near it. The sensor is massless, so it is safe on any prefab, including one with a Dynamic rigid body such as `components.npc`. |
| `interactable` | `Option<InteractableDef>` | Emits `entity.interacted:{id}` when the player is within `radius` metres and presses the interact key (default `"KeyF"`); `radius` is the 3D distance from the middle of the player's capsule, and one press acts on the **nearest** interactable in range only (measured to the entity's origin, its pivot; at an equal distance the id that sorts first wins; two co-op players each act on their own nearest, so one keystroke shared by two players acts once per player). Interactables may overlap: stand closest to the one you want. An entity hidden with `SetEntityVisible(visible: false)` is skipped, and a press with only hidden ones in range is a miss (`player.attack_missed`). To fire a group from one press, wire the group from one interactable's `.behavior.ron`. See [When two things tie](30_runtime_events_and_logic.md#when-two-things-tie). Fields: `radius: f32`; `hint_text: Option<String>` (shown near the entity when the player is in range — not yet rendered, reserved for a future UI pass); `requires_item: Option<String>` — an `items.ron` catalog key the player's `PlayerInventory` must hold; when set and the player doesn't have it, emits `entity.interact_blocked:{id}` instead of `entity.interacted:{id}` (the interact still "lands" — `player.attack_missed` does not fire, see the `entity.*` event list in `docs/30_runtime_events_and_logic.md`). The item is **never consumed automatically** — possession alone unlocks it, every time; add your own `RemoveItem(entity: "player", item_key: "...", count: 1)` to the `entity.interacted:{id}` handler to make it single-use. `PlayerInventory` is a single shared resource, not per-player, so in a local co-op scene any one player carrying the item unlocks it for everyone. Worked example: the `seal_door` prefab in `3rd_person_game_demo` (buy `old_key` from `merchant_01`, then interact with the gate) — wiring in that project's `logic/state_machine.ron`. Does nothing while a shop or container panel is open (the inventory panel does not block it); see [Panels, interact and pickup](#panels-interact-and-pickup). |
| `click_selectable` | `bool` | `false` | When `true`, left-clicking near this entity on screen sets it as `CurrentTarget` and emits `target.clicked:{id}`, `target.changed:{id}`, and `target.changed`. Selection is screen-space proximity (the entity nearest the cursor within ~70px; an exact tie goes to the spawn `id` that sorts first: [When two things tie](30_runtime_events_and_logic.md#when-two-things-tie)), so it works for animated/skinned GLB characters as well as primitives. Clicking empty space clears the target. The click counts on release, if the pointer moved less than about 5 logical pixels since the press (see "Click versus drag" under [Camera behind the character and `recenter`](#camera-behind-the-character-and-recenter)). An entity hidden with `SetEntityVisible(visible: false)`, or not shown yet (its model is still loading), cannot be click-selected. |
| `targetable` | `bool` | `false` | When `true`, this entity participates in targeting: Tab-cycle, and the crosshair of a camera with `aim_target`. Pressing Tab selects the nearest `targetable` entity within `target_range` units (an exact tie in distance goes to the spawn `id` that sorts first: [When two things tie](30_runtime_events_and_logic.md#when-two-things-tie)) and emits `target.changed:{id}` and `target.changed`. Tab does nothing while a shop or container panel is open. An entity hidden with `SetEntityVisible(visible: false)` is skipped by Tab and a target held on it clears; one with an `animation_policy` that is only waiting for its model to load can still be Tab-targeted (click and crosshair skip it until it is shown). |
| `indicator_color` | `Option<(f32,f32,f32,f32)>` | `None` | Direct RGBA override for the target-indicator ring colour when this entity is selected. Takes precedence over `indicator_category` and the scene-level `target_indicator.color`. Only meaningful when the prefab is selectable. |
| `indicator_category` | `Option<String>` | `None` | Category key (e.g. `"enemy"`, `"ally"`) looked up in the scene's `target_indicator.named_colors` map. Used only when `indicator_color` is unset; falls through to scene-level `color` if the key is absent. |
| `select_aim_height` | `f32` | `1.0` | Vertical offset (metres) from the entity world origin used when projecting to screen space for click-selection. Default `1.0` is correct for human-scale characters (~1.8 m capsule). Lower this for ground-hugging creatures: `0.4` for a snake (`collider_height: 0.8`), `0.6` for a spider (`collider_height: 1.2`). Used for click-selection (`click_selectable: true`) and for crosshair aiming (`targetable: true` with a camera `aim_target`): for a prefab whose origin is its centre (a primitive capsule), use `0.0`. |
| `stat_templates` | `Vec<StatTemplateDef>` | Per-entity stat shapes. Every spawned instance gets an independent `StatMap` component; stats are addressed as `"spawn_id.stat_name"` in `ModifyStat`/`SetStat`. Works on player prefabs too — a player prefab that declares this gets an independent action-bar `SlotCost` pool instead of sharing the global one. See [Instance stats](#instance-stats-stat_templates-) below. |
| `stat_label` | `Option<StatLabelDef>` | Floating world-space numeric stat label above the entity. Tracks a live stat and updates every frame. See [World-space stat widgets](#world-space-stat-widgets-stat_label-and-world_stat_bar-) below. |
| `world_stat_bar` | `Option<WorldStatBarDef>` | Floating world-space stat bar above the entity. Style is configurable: `Ascii` (two overlapping `Text2d` entities), `Pixel` (a `Mesh2d` quad hierarchy), `Icon` (a row of per-cell `Sprite` icons, e.g. hearts), or `Textured` (a 9-sliced continuous fill bar from designer art) — all rendered by the 2D camera and updated every frame. See [World-space stat widgets](#world-space-stat-widgets-stat_label-and-world_stat_bar-) below. |
| `dialogue` | `Option<String>` | Project-relative path to a `.dialogue.ron` conversation file. When combined with `interactable`, pressing the interact key auto-fires `StartDialogue`. See [`dialogues/*.dialogue.ron`](#dialoguesnamedialogueron--dialoguedef-). |
| `display_name` | `Option<String>` | `None` | Human-readable name shown in the nameplate widget above this entity. Falls back to the prefab catalog key (e.g. `"enemy_orc_melee"`) when absent. Only meaningful when the nameplate system is active. |
| `nameplate` | `Option<bool>` | `None` | Per-prefab nameplate visibility override. `true` = always show (bypasses scene faction filter; still respects `max_distance`). `false` = never show, even when the scene has `show_nameplates`/`show_player_nameplate: true`. Absent = inherit from the scene default — `show_nameplates` + `faction_filter` for NPCs/props, or `show_player_nameplate` for the player prefab (whichever the entity is). |

### Special tag: `"flycam"` ✅

A prefab with `components.tags: ["flycam"]` and any `kind` spawns a free-flying camera instead of a model. Any body-defining field — `model`, `shape`/`primitive`, or `children` (the latter two for a `Primitive` prefab) — is ignored, and warns if you set one, see below. The engine creates a `Camera3d` + `ActiveCameraMode::Flycam` component (plus a `FlycamCameraMode` marker) at the entity's transform.

**Controls:**
- **W/S** — forward / back
- **A/D** — strafe left / right
- **E / Space** — ascend
- **Q / LCtrl** — descend
- **LShift / RShift** — fast mode
- **Hold LMB or RMB + move mouse** — rotate view (mouse is free for UI when no button is held)

**`FlyCamDef` fields** (`components.flycam`, all optional — defaults apply when omitted):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `speed` | `f32` | `100.0` | Normal movement speed in units/second |
| `fast_speed` | `f32` | `200.0` | Movement speed while Shift is held, in units/second |
| `sensitivity` | `f32` | `0.002` | Mouse look sensitivity in radians per pixel |
| `forward` | `String` | `"KeyW"` | Key for moving forward. An unrecognised key silently falls back to `"KeyW"` with no runtime warning at all — `ironhold_cli validate` catches this at design time, along with the same 5 fields below. |
| `backward` | `String` | `"KeyS"` | Key for moving backward |
| `left` | `String` | `"KeyA"` | Key for strafing left |
| `right` | `String` | `"KeyD"` | Key for strafing right |
| `up` | `String` | `"Space"` | Key for ascending |
| `down` | `String` | `"KeyQ"` | Key for descending |
| `look_button` | `String` | `"Either"` | Mouse button that activates look mode: `"Left"`, `"Right"`, or `"Either"`. An unrecognised value warns and falls back to `"Either"` at runtime; `ironhold_cli validate` also checks it. |

To display the camera's world position in the UI, add a label element with `id: "flycam_position"` to the scene's `ui` array. The engine will update it every frame.

```ron
// In prefabs/prefabs.ron — minimal (all defaults)
"flycam": (
  kind: Prop,
  model: "",
  components: ( tags: ["flycam"] ),
),

// In prefabs/prefabs.ron — with custom speed tuning
"flycam_slow": (
  kind: Prop,
  model: "",
  components: (
    tags: ["flycam"],
    flycam: (
      speed:       20.0,
      fast_speed:  80.0,
      sensitivity: 0.001,
    ),
  ),
),

// In scenes/main.scene.ron — entity
(
  id: "camera_01",
  prefab: "flycam",
  transform: (
    translation: (0.0, 12.0, 0.0),
    rotation_euler_deg: (-25.0, 0.0, 0.0),
    scale: (1.0, 1.0, 1.0),
  ),
),

// In scenes/main.scene.ron — ui label
(
  kind: "label",
  id: "flycam_position",
  text: "",
  position: (16.0, 16.0),
  size: (300.0, 24.0),
),
```

**Duplicate flycam entities.** A scene should have at most one `tags: ["flycam"]` entity. If two or
more are authored, only the last one in `entities:` order is actually spawned — the rest are
silently discarded except for a console `warn!` naming both. Delete all but one to silence it.

**A flycam-tagged prefab's body-defining fields never render.** A flycam is camera-only — it has no
body to attach a visible mesh to, so `model:`, `shape:`/`primitive:`, or (for a `Primitive` prefab)
non-empty `children:` are all silently dropped at spawn time. Setting any of these now fires a
`warn!` **in the browser console** (the only diagnostic channel available if you're working from a
prebuilt WASM build with no `ironhold_cli` access) and fails `ironhold_cli validate` as a hard
error, naming the field(s) and prescribing the fix. This only covers entities placed directly in a
scene's `entities:` list — a flycam prefab spawned dynamically via `Action::Spawn` is not checked.

```ron
// ❌ never renders — a flycam has no body
"flycam_with_body": ( kind: Prop, model: "anvil", components: ( tags: ["flycam"] ) ),
// ✅ camera-only, as intended
"flycam":           ( kind: Prop, model: "",      components: ( tags: ["flycam"] ) ),
```

If you actually want a flying character with a visible body, this isn't the way — see "Two
authoring paths" below.

**Two authoring paths for a flycam, not one.** `tags: ["flycam"]` on its own standalone entity (this
section) is one way to get a free-flying camera. The other is `camera_mode: Flycam(...)` authored
directly on a **player** prefab (see [Unified camera modes (`camera_mode:`)](#unified-camera-modes-camera_mode-)
below) — that gives a `tags: ["player"]` entity itself free-fly controls instead of an orbit camera,
with no separate camera entity at all. Don't confuse the two: a standalone flycam entity is a
camera with no character behind it (no stats, no movement systems, no CharacterController); a
player prefab with `camera_mode: Flycam` is a full player character whose camera happens to fly
freely.

**Don't put both tags on the same prefab.** `components.tags: ["player", "flycam"]` on one prefab
doesn't combine the two — the flycam tag takes priority at scene load, so the entity spawns as a
camera-only flycam and its player components (movement, stats, `CharacterController`, everything)
never spawn at all. This is also a scene-load `warn!` and an `ironhold_cli validate` hard error. If
you want a flying player character, use `camera_mode: Flycam(...)` on a `"player"`-only prefab
(above) instead; if you wanted a plain camera-only flycam, remove the `"player"` tag.

#### Spectator mode: `"player"` + `"flycam"` in one scene

A scene can combine a normal `tags: ["player"]` entity with a standalone `tags: ["flycam"]` entity.
When both are present, **the flycam takes priority**: it becomes the scene's sole active camera,
and the player entity spawns and plays normally alongside it — movement, stats, targeting, AI
reactions, and nameplates all keep working exactly as if the player had its own camera — but the
player gets **no camera of its own**. A console `warn!` confirms this is intentional, not a bug,
and tells you how to get the player's camera back (remove the flycam entity).

This is useful for a spectator/debug view over live gameplay: watching NPC AI without controlling
the camera yourself, free-flying around a scene while the player (and anything scripted to react to
it) keeps running, or framing a screenshot/cinematic shot independently of the player's own camera
rig.

```ron
// In scenes/main.scene.ron — both entities in the same `entities:` list
(
  id: "player_01",
  prefab: "player_orbit_demo",   // any normal `tags: ["player"]` prefab
  transform: ( translation: (0.0, 0.5, 0.0), rotation_euler_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0) ),
),
(
  id: "camera_01",
  prefab: "flycam_demo",         // any normal `tags: ["flycam"]` prefab
  transform: ( translation: (0.0, 6.0, 12.0), rotation_euler_deg: (-15.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0) ),
),
```

What still works / what doesn't, compared to a normal player scene:
- ✅ Player movement, stats, targeting, AI reactions, nameplates, HUD — all unaffected.
- ✅ Free-fly camera controls (WASD + mouse look) on the flycam, independent of the player.
- ❌ The player gets no camera of its own — nothing follows it. If the scene has 2+ players and
  also authors `screen_layout: Split(..)`/`Shared(..)`, that's ignored too (a second `warn!` names this
  specifically); split-screen is fully suppressed, not downgraded to a single camera. (A layout is
  already "local co-op only" and inert with a single player, flycam or not, so this
  doesn't change anything for the 1-player case — see [Camera layout](#camera-layout-screen_layout-).)
- ❌ The flycam entity's own body-defining fields still never render (see **A flycam-tagged
  prefab's body-defining fields never render** above) — a flycam is camera-only, with or without a
  player also present — and now warns at scene load / fails `ironhold_cli validate` either way.
- ❌ `Action::CameraShake` still no-ops on the flycam (it has neither an orbit nor a shared camera to
  shake) — same as a flycam-only scene.
- ❌ Both entities read input independently, so the player's default WASD/Space/Q keys and the
  flycam's default WASD/Space/Q fly controls fire from the same keypresses at once — neither system
  knows the other exists. Re-bind one side if you want them separate: give the flycam prefab its
  own `flycam: (forward: "ArrowUp", backward: "ArrowDown", left: "ArrowLeft", right: "ArrowRight",
  ...)`, or change the seat's keys in `seat_inputs:`.

See `assets/projects/camera_modes/scenes/flycam_spectator_test.scene.ron` for a working example
(reachable from that project's hub scene via the "Spectator" pad).

**Known limitations** (not yet handled by this priority rule):
- Dynamically spawning a `tags: ["player"]` prefab at runtime (`Action::Spawn`, e.g. character
  select or hot-join) always gives that player its own full-window camera, even in a scene that
  started in spectator mode — this priority rule only applies to entities present at scene load.
- `Action::SetCameraMode` with `seat` omitted targets every camera in the scene, including
  the flycam itself — it's possible to accidentally convert the flycam into a targetless `Orbit`
  camera this way. Use `"default"` to recover, or pass an explicit `seat` targeting only
  the player's own camera when one exists.
- Once suppressed, the player's camera has no in-scene way back — there's no action that re-spawns
  a player's own camera mid-scene. The only way to restore it is `LoadScene` (removing the flycam
  entity from the scene first).

### Special tag: `"player"` ✅

A prefab with `components.tags: ["player"]` spawns a third-person character controller with an orbit camera. Works on both `kind: "actor"` (GLB model) and `kind: "primitive"` (capsule shape). Movement is tuned via `components.movement`; the control scheme is `components.controls` and the aim range `components.target_range`; the key bindings and the controller belong to the seat (`seat_inputs:` in the project file, see [Where the keys and the controller live](#where-the-keys-and-the-controller-live)).

**Which top-level `PrefabDef` fields take effect on a `tags: ["player"]` prefab** (same for `kind: "actor"` and `kind: "primitive"`, except where noted):

- **Work:** `material` (visual override, applies after the body is built regardless of model source — **note:** it replaces the material on *every* mesh under the player, including any `children:` parts, so combining `material:` with `children:` flattens all of them to one uniform tone; give the composed parts their own distinct look via each child's own `primitive.color`/`roughness`/`metallic` instead, and put the body's own tone on the top-level `primitive.color` rather than a `material:` key), `stat_templates` (per-player `StatMap`, see "Per-player stat pools" below), `stat_label`/`world_stat_bar` (floating widgets bound to `{self}.<stat>`), `children` (cosmetic composed-body parts on a `kind: "primitive"` player — the physics capsule still comes entirely from `primitive.radius`/`primitive.height`, unaffected by `children`; a child with `physics: true` or `sensor: true` is rejected with a load-time error and skipped rather than spawned, since it would conflict with the player's own `RigidBody`).
- **Still silently no-op regardless of `kind`:** `behavior`, `interactable`, `dialogue`, `inventory`, `trigger_zone` — none of these are wired onto either player spawn path; this is a deliberate scope boundary (a player is input-driven, not state-machine-driven like an NPC), not a bug, and not blocked on anything above.
- **`kind: "primitive"` only, not yet supported at all:** a primitive-shaped player prefab combined with `scene.terrain: Some(...)` (validate error + runtime warning, not silent), referenced from a character-select `Action::Spawn` call (runtime warning, not silent), or named by a scene's `seats:` entry for gamepad/keyboard hot-join (runtime warning, not silent — hot-join only supports GLB/`Actor`-kind players as of this writing) — only a scene placed directly in a scene's `entities:` list spawns a primitive player today.

Both player model sources now get the same collider `Friction` (`combine_rule: Min` to still avoid catching hard on cube/step edges) — previously primitive-only, a GLB player's capsule sat at Rapier's default 0.5/`Average` friction. The coefficient is `0.15`, not `0.0` — a real hillside playtest (`quick_scene`) with `0.0` showed a visible, permanent downhill creep for an idle player on sloped terrain; `0.15` holds a slope while still avoiding noticeable edge-catching. **This coefficient is only ever live while grounded and idle — `0.0` the instant the player *commands* movement (holds a movement input — not necessarily actual velocity; a rooted/snared player with a zeroed `player_speed` stat but movement input still held counts as "moving" here) or leaves the ground**, so a wall contact can never crush jump/fall velocity (Coulomb friction at a wall resists motion across its full contact-tangent plane, which in 3D includes vertical). No separate friction field exists on `MovementConfig` — this is a fixed engine value, not per-prefab-authorable (see the backlog for a possible future physics-material field).

See `local_coop_demo`'s `player_capsule_blue`/`player_capsule_red` prefabs (`prefabs/prefabs.ron`) and `scenes/room7.scene.ron` for a minimal working example — two bare-capsule primitive-shaped players in one split-screen scene, each with its own tint, mana pool, and overhead bar (mana there is decorative; nothing spends it, so both bars stay full). For a **mixed** pairing — one GLB player and one composed-multi-part-body primitive player side by side, sharing per-player targeting, a live spendable action-bar mana pool, and own-viewport-only target rings — see `scenes/room10.scene.ron` and its `player_composed_steel` prefab.

**`seat_inputs:` entry fields** (one entry per seat in the project file: `seat: "p2"` plus any of these; everything is optional, a field you leave out is the engine default, and **the same default for every seat**, so an extra seat writes its own `jump`, `run` and `target_next`):

> **Every keyboard key field can be unbound** (the `gamepad_*` button fields cannot). A field you leave out takes its default; write a bare `None` to unbind it (`forward: None`), or a key name to rebind it (`forward: "ArrowUp"`, no `Some(...)` needed). `ironhold validate` rejects an unrecognised key name (it would be silently ignored) and, with `--strict`, warns on an empty `""` (use `None`), on one key bound to two actions in the same `seat_inputs:` entry (e.g. `turn_left` and `strafe_left` on one key), and on a movement key that is also an action-bar slot key or a `scene_key_bindings`/`global_key_bindings` entry in a scene that uses the player.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `seat` | `"p1"` to `"p4"` | required | The seat this entry configures. Two entries for one seat are a parse error. The control scheme is **not** here: it is the character's trait, `components.controls` on the prefab (see [Control schemes](#control-schemes)) |
| `forward` | `Option<String>` | `"KeyW"` | Move forward |
| `backward` | `Option<String>` | `"KeyS"` | Move backward |
| `strafe_left` | `Option<String>` | `"KeyA"` | Strafe left, relative to the character's facing. **Always** strafes, whatever mouse button is held, in every control scheme. |
| `strafe_right` | `Option<String>` | `"KeyD"` | Strafe right, relative to the character's facing. Always strafes. |
| `turn_left` | `Option<String>` | `"KeyQ"` | Turn the character left. **Always** turns, in every control scheme (a first-person character is also turned by the mouse and the right stick). |
| `turn_right` | `Option<String>` | `"KeyE"` | Turn the character right. Always turns. |
| `jump` | `Option<String>` | `"Space"` | Jump |
| `run` | `Option<String>` | `"ShiftLeft"` | The run key. What it does depends on `run_mode` |
| `run_mode` | `Toggle` \| `Hold` | `Toggle` (`FirstPerson`: `Hold`) | `Toggle`: each press switches between walking and running. `Hold`: run only while the key (or the gamepad run button) is held |
| `interact` | `Option<String>` | `"KeyF"` | Interact with the nearest `interactable` in range |
| `target_next` | `Option<String>` | `"Tab"` | Key to cycle to the next nearest `targetable: true` entity (an exact tie in distance goes to the spawn `id` that sorts first; Shift reverses the whole order, ties included). Hold Shift while pressing to cycle in reverse. `None` turns keyboard cycling off (the gamepad button still works); an unrecognised name falls back to `"Tab"`. **Note:** `"Tab"` is intercepted by browsers for focus navigation in WASM builds — prefer another key such as `"KeyT"` (as `3rd_person_game_demo` does). |
| `gamepad` | `Option<u8>` | the seat's own number | The controller this seat reads, **counted from 1** (`gamepad: 1` is the first controller). Left out: the seat's own number (p1 reads controller 1, p2 controller 2, ...). `None` makes the seat keyboard-only for good. When a controller is read, this seat's player **additionally** reads movement/camera input from it: left stick = move/strafe, right stick X = turn, right stick Y = camera pitch (through a `FirstPerson` camera the right stick instead looks: X turns the player, Y pitches the camera), jump/run/interact/target-cycle use the buttons below (all overridable), and any `ActionSlotDef.gamepad_key` on a bar for this seat resolves against this same controller. **Additive, not a replacement** — the keyboard bindings stay fully active. `0` is a parse error (`controllers count from 1: write gamepad: 1 for the first controller, or None for keyboard only`). A seat that only fills by a hot join (`JoinPlayer`, `JoinPlayerBySeat`) ignores its `gamepad:` (a joiner binds the controller that pressed the join button), and there is no upper limit: a number above the connected controllers is simply never filled. **Note:** a one-time *seed*, not a live slot — see "How a controller gets assigned to a seat" below. |
| `gamepad_jump` | `Option<String>` | `"South"` (`None` = unbound) | Gamepad button for jump — Xbox **A** / PlayStation **Cross**. |
| `gamepad_run` | `Option<String>` | `"East"` (`None` = unbound) | Gamepad button to run (toggle or hold, see `run_mode`) — Xbox **B** / PlayStation **Circle**. |
| `gamepad_interact` | `Option<String>` | `"West"` (`None` = unbound) | Gamepad button to interact with the nearest `interactable` in range — Xbox **X** / PlayStation **Square**, the genre-conventional "use/interact/action" face button. Works in local co-op (each player's own gamepad button is checked independently). |
| `gamepad_target_next` | `Option<String>` | `"North"` (`None` = unbound) | Gamepad button to cycle Tab-targeting — Xbox **Y** / PlayStation **Triangle**, the genre-conventional "cycle/secondary" face button. To rebind to a shoulder button instead (some games' convention), use `"RightTrigger"` — see the valid button names below. (`"RightThumb"`, R3, is the default of `gamepad_camera_reset`: use it here only after writing `gamepad_camera_reset: None`.) |
| `left_stick_deadzone` | `f32` | `0.15` | Dead zone of the **left** stick (movement), a **radial** zone measured from the stick's centre in raw stick units (0 to 1). Inside it the stick reads zero; above it the output ramps smoothly from 0. See [Stick dead zones](#stick-dead-zones). Replaces the old `gamepad_deadzone`. Set per seat. |
| `right_stick_deadzone` | `f32` | `0.22` | Dead zone of the **right** stick (camera look, character turn and first-person look), same shape. A worn Xbox 360 stick rests up to about 0.15 off centre, hence the larger default. Set per seat: write it in the entry of the seat whose pad is worn. |
| `camera_left` | `Option<String>` | `None` | Keyboard-held camera yaw (orbit left). Unbound by default. Renamed from `look_left`. See the "Keyboard camera look" note below `CameraConfig`'s `look_speed` field. |
| `camera_right` | `Option<String>` | `None` | Keyboard-held camera yaw (orbit right). |
| `camera_up` | `Option<String>` | `None` | Keyboard-held camera pitch (toward overhead). |
| `camera_down` | `Option<String>` | `None` | Keyboard-held camera pitch (toward horizontal). |
| `camera_reset` | `Option<String>` | `None` | Key that snaps this seat's Orbit camera back behind the character (see [Resetting the camera](#resetting-the-camera)). Unbound by default; `primitive_world` writes `"KeyV"`. |
| `gamepad_camera_reset` | `Option<String>` | `"RightThumb"` (`None` = unbound) | Gamepad button for the same reset: **R3**, the right stick click, by default. Write `None` to free the button (for example for a sprint toggle or an action-bar slot); `validate --strict` flags it when another role or a slot of the seat uses the same button (`duplicate_pad_button`, `pad_button_slot_collision`; Orbit cameras only). |

#### Control schemes

`components.controls` on the prefab picks how a seat's keys are used by this character (`ThirdPerson` by default). **Resolution order for each field: the seat's entry in `seat_inputs:`, then the prefab's scheme, then the engine default.** The scheme changes **no key**: **A/D strafe and Q/E turn in both schemes** (so one `seat_inputs:` entry is right for every prefab the seat plays), and the mouse buttons never change what the keys do. The scheme only picks the `run_mode` default (`ThirdPerson`: `Toggle`, `FirstPerson`: `Hold`), and a first-person camera owns the right stick (see below). Keys are physical key positions (`KeyQ` is the key above `KeyA` on a QWERTY keyboard), so Q/E sit next to the movement keys on an AZERTY keyboard too; only the printed labels differ. One sentence to remember: *leave a field out to get the default; write `None` to unbind it; write a key name to replace it.*

| Field | `ThirdPerson` (default) | `FirstPerson` |
|-------|-------------------------|---------------|
| `strafe_left` / `strafe_right`, `turn_left` / `turn_right` | the same keys in both schemes: `"KeyA"` / `"KeyD"` strafe, `"KeyQ"` / `"KeyE"` turn | the same keys |
| `run_mode` | `Toggle` | `Hold` |
| right stick (gamepad) | turns the character | looks: X turns, Y pitches (owned by the `FirstPerson` camera, see below) |
| everything else | engine defaults | engine defaults |

```ron
// prefabs.ron: the character's trait
components: ( tags: ["player"], controls: FirstPerson, /* ... */ ),

// my_game.project.ron: the seat's keys and controller (controller 1 is the default for p1)
seat_inputs: [(
  seat: "p1",              // A/D strafe, Q/E turn (the defaults), mouse + right stick look, hold Shift to sprint
  run_mode: Toggle,        // anything you write beats the scheme
  turn_left: None,         // ... including the keys: with no turn keys the mouse and the right stick turn the character
  turn_right: None,
)],
```

`SideScroll` is not a scheme yet: side-scrolling needs different movement, not just different keys.

Which camera owns the right stick is decided by the **live camera**: while a `FirstPerson` camera targets a player the right stick looks (it never also turns the character), and when a `SetCameraMode` switches that camera away the stick turns the character again. `ironhold validate --strict` warns when `controls: FirstPerson` is used on a prefab whose authored `camera_mode` is not `FirstPerson(...)` (a runtime `SetCameraMode` switch is invisible to `validate`); `ThirdPerson` with a first-person camera is valid. `ironhold query bindings <project>` prints every player's effective bindings and where each came from (`authored`, `scheme:FirstPerson`, `default`).

<a id="firstperson-camera-fields"></a>**`FirstPerson` camera fields** (`camera_mode: FirstPerson((...))`):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `eye_offset` | `(f32, f32, f32)` | required | Camera position relative to the player's origin (its feet), in metres, e.g. `(0.0, 1.65, 0.0)` |
| `sensitivity` | `f32` | `0.002` | Mouse look, radians per pixel moved |
| `min_pitch` / `max_pitch` | `f32` | `-1.4` / `1.4` | How far you can look down / up, in radians |
| `fov` | `f32` | `90.0` | **Vertical** field of view in degrees (the engine uses the vertical angle: 90 is about 120 degrees horizontal on a 16:9 screen, 75 about 100). `first_person_starter` uses 75 |
| `look_speed` | `f32` | `2.5` | Right-stick and keyboard-look speed, radians per second (the mouse uses `sensitivity`) |
| `invert_y` | `bool` | `false` | Flip the vertical look direction for the mouse, the stick and the look keys |
| `capture_cursor` | `bool` | `false` | Grab and hide the mouse on the first click, release it while paused (see below) |
| `hide_own_body` | `bool` | `false` | Hide the player's own body so the camera does not look inside the head. Applied when this first-person camera actually spawns (a scene that falls back to another camera keeps the body) and by a `SetCameraMode` onto it; the player's nameplate, stat label and world stat bar are not created at spawn (they float free of the body, so hiding it would not hide them) and a runtime `SetCameraMode` neither adds nor removes them. A `SetEntityVisible` on the player overrides it (last writer wins), and the body casts no shadow |
| `aim_target` | `Option<AimTargetDef>` | `None` | Aim with the crosshair: the player's target follows what the centre of the screen points at (see "Aim targeting" below). Left out, targets are picked with the mouse cursor / the Tab key as before |
| `transition` | `Option<CameraTransition>` | `None` | Blend when a `SetCameraMode` switches onto this mode |

Look comes from the mouse, the right stick (X turns the player, Y pitches the camera) and the seat's `camera_left/right/up/down` keys (Q/E turn the character too), all behind the pause gate. Stick and keyboard look are scaled by time; the mouse is not.

**`capture_cursor` and pointer lock.** With `capture_cursor: true` the first click on the game grabs and hides the mouse (a browser needs that click as a gesture), mouse look only turns the player while the mouse really is captured, and the mouse is released while the game is paused (so the pause menu is clickable) and when the camera leaves first person. After a pause, one click captures it again. In a browser the lock can also be taken away without the game's say-so: pressing **Escape** while the mouse is captured releases it, and the page never sees that key press. The engine then raises the **`cursor.lock_lost`** event (a game event, so a `global_on` rule can react to it) and shows the cursor again; `first_person_starter` maps it to `PauseGame`. The event only exists on the web (the web runner, `ironhold_web`, reports the browser's real lock state; a native build knows its own grab and never loses it that way). With no rule bound to it nothing else happens: the game keeps running with the cursor visible and mouse look off until the next click captures again. The capturing click is always the **left** mouse button, and any left click while unpaused captures, including a click on an in-game HUD button.

**Aim targeting (`aim_target`).** A first-person game has no mouse cursor to pick a target with, so `aim_target: (range: 40.0, radius_deg: 3.0, require_line_of_sight: true)` makes the **crosshair** pick it: every frame the player's target (`PlayerTarget`, the thing `{target}` means) becomes the `targetable: true` entity nearest the centre of the screen that is within `radius_deg` of the view axis (an angle, so it covers the same share of the view on a phone and on a 4K screen) and `range` metres away, and, with `require_line_of_sight`, only if a ray from the camera reaches it (a wall in between hides it; sensors and the player's own body are ignored). All three fields are optional (the values shown are the defaults). Nothing else changes: `{target}`, the `target.changed` / `target.cleared` events, the `target_name` / `target_id` variables (bind a `Label` to `target_name` for a crosshair readout) and the action-bar slots' `{target}` gating all follow the crosshair target. While a camera has `aim_target`, mouse-click and Tab selection are off for its player (a left click is a shot, not a selection). The aim point is the entity's origin plus its `select_aim_height` (default 1.0 m: right for a character whose origin is at its feet; give a prefab whose origin is its centre `select_aim_height: 0.0`). A target hidden with `SetEntityVisible` (a dead one), or not shown yet (its model is still loading), is skipped. A hidden target keeps its collider, so with `require_line_of_sight` it still blocks the ray to anything behind it. `radius_deg` is an angle from the view axis to the entity's aim point, so a tall target stood very close can be missed at its feet or head: raise the radius or the aim height. A slot with `mouse_button` ignores clicks on its own HUD box. `ironhold validate --strict` warns when a scene has an `aim_target` camera but no placed `targetable` entity. A complete example (the camera, a fire slot, a target with health that goes down and respawns): `assets/projects/first_person_starter`.

#### Stick dead zones

A stick never rests exactly at its centre. Every stick read goes through one **scaled radial** filter: the zone is a circle around the stick's centre (not a cut on each axis), measured in **raw stick units** (a stick at full tilt is 1.0). Inside the zone the stick reads exactly zero. Above it the output ramps smoothly from 0, so there is no jump at the edge of the zone, and the direction is kept. A tilt of 0.95 or more reads as full tilt (1.0), so a worn stick that cannot reach the rim still gets full speed. `left_stick_deadzone` (default 0.15) is the movement stick; `right_stick_deadzone` (default 0.22) is the right stick. The camera look (orbit pitch and first-person look) additionally eases small tilts (finer aim near the centre, full speed at the rim); the character turn on the right stick uses the zone only, so steering stays responsive. In third person the right stick's two jobs are kept apart: small sideways slop does not turn the character while you tilt the camera, and small vertical slop does not tilt the camera while you turn (a small extra zone of about 0.15 on the axis each job uses; a deliberate diagonal push does both). The zones are values in the seat's entry (a worn pad in seat p2 only needs a larger zone in p2's entry). A zone is clamped at 0.99, and `validate --strict` and the runtime warn about a zone of 0.5 or more (it leaves less than half of the stick's travel, so the stick barely responds).

How to fix drift: you do not need to measure. If the camera or the character keeps turning after you let go, raise `right_stick_deadzone` in 0.05 steps until it stops; if the character creeps on its own, do the same with `left_stick_deadzone`. To see the exact resting value, open any browser gamepad tester (or Windows "Set up USB game controllers") and set the zone a little above the largest value you see at rest. The old `gamepad_deadzone` field was removed (a leftover one fails to load with a hint); write its value into both new fields to keep about the same zone.

#### How a controller gets assigned to a seat ✅

> A seat's `gamepad:` is read only **once**, at the moment a matching gamepad has been continuously
> connected for about half a second — not re-checked every frame, and not the very instant a
> controller appears. That brief delay is deliberate: some controllers (a confirmed real-hardware
> case) can briefly register as two separate entries before the browser/OS settles on one, and
> without the delay a player could permanently lock onto the wrong, short-lived one. Until a
> controller has been stably connected long enough, the player simply plays on keyboard — this is
> the ordinary, ongoing "no gamepad plugged in for this seed yet" case and is completely silent, no
> matter how long it lasts. Once a controller is assigned, it stays assigned to that same seat
> for the rest of the session, no matter what happens to any *other* controller — unplugging and
> replugging a different pad, or even a whole session's worth of other players joining and leaving,
> never reassigns an already-assigned seat's controller out from under it. If a seat's own
> controller is unplugged, their gamepad input simply pauses (their keyboard bindings, if any,
> keep working) — plugging the **same** controller back into the **same** USB port/slot resumes
> their gamepad input automatically, no reload or rejoin needed. Plugging it into a *different*
> port is not guaranteed to be recognized as the same device (platform-dependent), so prefer
> reconnecting to the same port. This is a one-way assignment: there is no way to move an
> already-assigned controller to a different player without restarting the scene — in
> `local_coop_demo`, walking through a portal and back is enough; a full page reload also works.
>
> **Connect every controller before loading the scene, or press seat p1's controller first.**
> `gamepad:` counts controllers in the order the game sees them connect — and in the browser,
> a controller isn't visible at all until its first button press (see below), so on the web
> "connection order" really means **press order**. If the player of a second seat plugs in and presses a
> button *after* the first seat has already been assigned, the two can end up swapped for the
> session, or — if two seats read controllers 1 and 2 and only one pad is present so
> far — the second seat can end up simply unable to claim a real controller once one is already
> taken by someone else's seed. In that case they are **not** automatically moved onto whatever pad
> is left free: they stay on keyboard for the rest of the session, and after a few seconds the
> browser console logs a one-time reminder naming them (e.g. `Seat p2: controller 2 is already bound
> to another seat; seat p2 stays on the keyboard`) — this is informational, not an error, and it
> doesn't repeat. If this happens, restart the scene (see above) with every controller already
> connected and pressed once, in seat order.
>
> **Two seats must not read the same controller** (both write the same `gamepad:`, or one writes
> another seat's default number). One physical controller would then drive both characters. Seats
> of a scene get both a scene-load warning and an `ironhold_cli validate` error (`duplicate_gamepad`).
> A seat that only fills by a hot join (`JoinPlayer`, `JoinPlayerBySeat`) ignores its `gamepad:` (a joiner binds the controller that
> pressed the join button), so it is left out of that check. Give each seat its own number, or
> `gamepad: None` for the seat that plays on the keyboard.
>
> **Controller 1 is the default for seat p1.** A project that writes no `gamepad:` anywhere now seeds the
> first controller for its player (before, a player read no controller unless the prefab named one). The
> consequence: that controller is *claimed* by the player, so `global_unclaimed_gamepad_bindings` no longer
> fire from it; put in-game buttons for a player's own controller in `global_claimed_gamepad_bindings`.
> Write `gamepad: None` on the seat to stay keyboard-only. **The couch recipe:** p1 on the keyboard (`gamepad: None`)
> and p2 on the first controller (`gamepad: 1`).
>
> **Troubleshooting: `gamepad: 1` set (or left out) but the controller does nothing.** On some Windows +
> Chrome/Edge + controller combinations (confirmed with an Xbox 360 controller), one physical
> controller can appear in the browser as **two separate gamepad entries** — one live, one an
> inert duplicate that always reports zero for every axis/button. Since `gamepad:` is just
> "connection order," controller `1` can land on the dead duplicate while the real controller sits at
> number `2`. If a controller is visibly connected (check the browser console for a
> `Gamepad ... connected` log line) but nothing responds, try `gamepad: 2` (or `3`) before
> assuming the feature itself is broken. This is a real, reproducible platform quirk, not a
> hypothetical. **Note:** since a controller is now assigned once and locked in, if the dead
> duplicate happens to get assigned first, don't expect it to later "fix itself" if the duplicate
> disappears — the affected player stays on keyboard for the rest of the session; restart the
> scene to re-attempt assignment.

**Valid gamepad button names** — governs `InputMap`'s `gamepad_jump`/`gamepad_run`/
`gamepad_interact`/`gamepad_target_next`/`gamepad_camera_reset` fields, `global_unclaimed_gamepad_bindings`/
`scene_unclaimed_gamepad_bindings` (see [Gamepad-triggered hot join](#gamepad-triggered-hot-join) below),
and `ActionSlotDef.gamepad_key` (see `ActionBar` above) — same Xbox / PlayStation physical mapping
in every case. An unrecognized name is `warn!`-logged (and, for the bindings maps and
`gamepad_key`, also flagged by `ironhold validate`) and treated as unbound (no crash), mirroring
keyboard key-name validation:

| Name | Xbox | PlayStation |
|------|------|--------------|
| `"South"` | A | Cross |
| `"East"` | B | Circle |
| `"North"` | Y | Triangle |
| `"West"` | X | Square |
| `"LeftTrigger"` | LB | L1 |
| `"LeftTrigger2"` | LT | L2 |
| `"RightTrigger"` | RB | R1 |
| `"RightTrigger2"` | RT | R2 |
| `"Select"` | View/Back | Share |
| `"Start"` | Menu/Start | Options |
| `"LeftThumb"` | L3 (left stick click) | L3 |
| `"RightThumb"` | R3 (right stick click) | R3 |
| `"DPadUp"` / `"DPadDown"` / `"DPadLeft"` / `"DPadRight"` | D-pad | D-pad |

> **`"LeftTrigger"`/`"RightTrigger"` are the shoulder *bumpers* (LB/RB, L1/R1) — the digital
> click, not the analog trigger.** `"LeftTrigger2"`/`"RightTrigger2"` are the analog *triggers*
> (LT/RT, L2/R2) themselves, read here as a digital press/release past a threshold. Easy to get
> backwards from the name alone — the table above lists the correct physical button for each.

Example `seat_inputs:` entry wiring every gamepad field (movement/turn are always active when a controller is read; the fields below only change which button/dead zone is used):
```ron
seat_inputs: [(
  seat: "p2",
  forward: "KeyW", backward: "KeyS", left: "KeyA", right: "KeyD",
  jump: "Space", run: "ShiftLeft",
  gamepad: 2,
  gamepad_jump: "South",
  gamepad_run: "East",
  gamepad_interact: "West",
  gamepad_target_next: "North",
  gamepad_camera_reset: "RightThumb",   // R3; every gamepad_* button can be `None` to unbind it
  left_stick_deadzone: 0.15,    // radial zones, raw stick units, see "Stick dead zones"
  right_stick_deadzone: 0.22,
)],
```

> **Camera pitch via right-stick-Y reuses `CameraConfig.look_speed`** (the same dial governing the keyboard-held `camera_up`/`camera_down` — see below), so a gamepad-only player's `camera:` block referencing `look_speed` isn't a keyboard-only leftover left in by mistake. A full stick deflection reproduces the keyboard-hold rate; partial deflection scales proportionally.

> **Standing keyboard/gamepad parity gap: no gamepad camera yaw.** Right-stick-X already drives character turning; reusing it to *also* orbit the camera (full twin-stick free-look) is a deeper control-feel redesign, not attempted here. A keyboard split-screen player can freely yaw their camera (`camera_left`/`camera_right`); a gamepad player can only pitch. This is a permanent, deliberate limitation until a twin-stick vs. auto-face-on-move redesign is decided from real playtest feedback — not an oversight.

> **Gamepad camera pitch (like keyboard camera look) only reaches a per-player `OrbitCamera`** — a scene using the shared camera (`screen_layout: Shared(..)`) or a dynamic-split scene while still merged has no single per-player camera to attribute the pitch to, so right-stick-Y does nothing there, silently, exactly like `camera_up`/`camera_down` already do today. Not a gamepad-specific gap — switch to `Split` (or wait for a dynamic scene to actually split) for either input method's camera control to take effect.

> **Selection is proximity-based, not a pixel-perfect mesh hit.** Left-clicking selects the `click_selectable` entity whose on-screen position is nearest the cursor (within a fixed radius), resolved from the entity's transform — so thin or animated/skinned characters are easy to click and never "fall through" to the geometry behind them. Clicking with nothing nearby clears the current target. A left click selects and a left drag orbits the camera (under the default `orbit_button: "Either"`); the selection happens on release and only if the cursor barely moved, see [Camera behind the character and `recenter`](#camera-behind-the-character-and-recenter) ("Click versus drag").

**Valid key name strings** — both the canonical form (`"KeyW"`) and the shorthand (`"W"`) are accepted for letters and digits:

| Category | Valid strings |
|----------|--------------|
| Letters | `"KeyA"`–`"KeyZ"` (or bare `"A"`–`"Z"`) |
| Digits | `"Digit0"`–`"Digit9"` (or bare `"0"`–`"9"`) |
| Numpad | `"Numpad0"`–`"Numpad9"` — physical numeric-keypad keys, unaffected by NumLock state |
| Function | `"F1"`–`"F12"` |
| Modifiers | `"ShiftLeft"`, `"ShiftRight"`, `"ControlLeft"`, `"ControlRight"`, `"AltLeft"`, `"AltRight"` |
| Common | `"Space"`, `"Escape"`, `"Enter"`, `"Tab"`, `"Backspace"`, `"Delete"` |
| Arrows | `"ArrowUp"`, `"ArrowDown"`, `"ArrowLeft"`, `"ArrowRight"` |
| Punctuation | `"Comma"`, `"Period"`, `"Semicolon"`, `"Quote"`, `"Slash"`, `"BracketLeft"`, `"BracketRight"`, `"Minus"`, `"Equal"` |

An unrecognised key string never fires. `ironhold validate` reports it as `invalid_key` for action-bar slots, flycam keys and `seat_inputs:` keys (the runtime itself does not warn for player keys). Case is significant for multi-character names — `"space"` and `"shiftleft"` are not valid. **Exception:** a single bare letter (e.g. `"q"`) is case-insensitive and resolves the same as `"Q"`; only letter keys get this leniency.

**`MovementConfig` fields** (all optional — defaults apply when omitted):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `walk_speed` | `f32` | `5.0` | Walking speed in m/s |
| `run_speed` | `f32` | `10.0` | Running speed in m/s (hold Shift) |
| `rot_speed` | `Option<f32>` | `3.0` | Yaw rotation speed in rad/s |
| `jump` | `Option<JumpConfig>` | own height | Jump height; see below |
| `double_jump` | `bool` | `false` | Enable a second jump while airborne |
| `double_jump_height` | `Option<JumpConfig>` | same as `jump` | Second-jump height |
| `collider_radius` | `Option<f32>` | `0.4` | Capsule collider radius (**GLB players only** — primitive players use `primitive.radius`) |
| `collider_height` | `Option<f32>` | `1.8` | Capsule total height (**GLB players only** — primitive players use `primitive.height`) |
| `idle_drag` | `f32` | `0.8` | Velocity decay multiplier on the XZ plane per physics tick when no input is given (0 = instant stop, 1 = no friction). The player collider's own `Friction` (`0.15` for every player regardless of model source, not per-prefab-authorable — **but only while grounded and idle**; `0.0` the instant the player *commands* movement (holds a movement input — not necessarily actual velocity; a rooted/snared player with a zeroed `player_speed` stat but movement input still held counts as "moving" here) or leaves the ground, so a wall contact can never crush jump/fall velocity — see `max_walkable_slope_deg`'s row below) is the primary defense against downhill creep on sloped terrain while genuinely idle; lowering `idle_drag` further bounds any residual creep but cannot zero it on its own. Applies in the air as well as on the ground (no grounded check) — a very low value also cancels horizontal momentum immediately after releasing input mid-jump |
| `linear_damping` | `f32` | `0.5` | Rapier `linear_damping` on the player capsule rigid body |
| `angular_damping` | `f32` | `0.5` | Rapier `angular_damping` on the player capsule rigid body |
| `ground_cast_length` | `f32` | `0.3` | Distance (metres) the ground-detection sphere is swept downward each frame — increase for uneven terrain or fast vertical movement, but keep it well below your jump's apex height (see the note below) or the jump will stop cleanly detaching from the ground |
| `max_walkable_slope_deg` | `f32` | `45.0` | Maximum surface angle (degrees from horizontal) treated as walkable "floor". A surface steeper than this never counts as grounded — the player cannot jump from it (falls back to `double_jump` if enabled, otherwise jump does nothing) and plays airborne/falling animation while on it. **This does not add slope physics** (no slowdown, no slide force) — any actual sliding is an incidental side effect of the player's `Friction` (`0.15` while grounded and idle, `0.0` while moving or airborne — see `idle_drag`'s row above for why it's conditional), not something this field controls. Valid range `(0, 90]`; `90.0` disables this check entirely (every hit counts as ground regardless of angle — this project's original pre-fix proximity-only behavior, restored exactly: the ground cast's underfoot-candidate loop always accepts its very first candidate at `90.0`, with zero exclusions, since any hit is "walkable" at that limit). A value at/below `0` or above `90` is flagged by a console `warn!` and `ironhold_cli validate --strict` (`invalid_walkable_slope_limit`) — it silently breaks grounding rather than just mis-tuning it. **Known limitation:** a solid prop/wall pressed directly against the player no longer blocks jump (fixed — the ground cast now finds the real floor beneath it instead, and a walkable slope of any steepness is still recognized as ground even where its contact point isn't strictly underfoot). One narrower case remains, tracked as its own bug rather than a residual footnote since it reproduces the *identical* full-jump-lock symptom this fix closes: a wall that's part of the **same collider entity** as the walkable floor beneath it — not just "a raised terrain edge carved into one `TriMesh`", but *any* prop authored with a compound collider (e.g. two stacked shapes under one `RigidBody`, same as this engine's own `chest_01` fixture) — still vetoes grounding entirely, since the cast can only exclude a whole collider's *entity*, not part of its geometry. See `planning/backlog.md` ▸ Bugs. Separately, a spot boxed in by 4 or more simultaneous non-underfoot-and-unwalkable contacts falls through to "not grounded" (the cast gives up after `MAX_GROUND_CAST_CANDIDATES` candidates without trying a 5th) — not expected to come up in ordinary level layout |
| `coyote_time_secs` | `f32` | `0.1` | How long (seconds) the player is still treated as grounded — for animation and *first*-jump availability only — after the ground sensor genuinely stops reporting contact. Absorbs single-tick ground-sensor noise from walking over uneven terrain/small ledges (a real-world "coyote time" buffer, the standard fix for false-positive falling states on bumpy geometry) and gives a brief forgiving jump window right after leaving a platform edge. Refreshed to the full value every tick the sensor genuinely reports ground. Does **not** affect `jumps_used` reset timing (still governed by the physically-derived grace/velocity/liftoff-height checks above) — a very large value cannot reintroduce the hover/pogo exploit those checks close, though it can make an ordinary jump's airborne/landing animation disappear entirely (not just delayed) if it's large enough relative to the jump's own airtime, since the sensor never gets a chance to report "ungrounded" before the player lands again — physics itself is unaffected either way. There is no fixed safe upper bound (it scales with how high the authored `jump` actually goes); no shipped project is anywhere near it at the 0.1s default. A value longer than the time the ground sensor actually reports "ungrounded" during the jump — narrower than the jump's raw ballistic airtime, since the sensor keeps reading "grounded" for as long as the player's height is at or below `collider_radius + ground_cast_length`, both on the way up and down — is flagged by `ironhold_cli validate --strict` (`coyote_time_exceeds_jump_airtime`) — no console `warn!` counterpart yet, CLI-only. Also does **not** affect `double_jump`'s own availability — that always keys off the real sensor, never this buffer, so raising this value can't delay or block a second jump. `0.0` disables the buffer entirely (exact pre-coyote-time behavior). A negative value silently also means "disabled" (same as `0.0`) rather than doing anything with the negative number — flagged by a console `warn!` and `ironhold_cli validate --strict` (`negative_coyote_time_secs`) since it's far more likely a typo than an intentional way to spell "off" |

**`JumpConfig` variants:**
- `Fixed(height: <f32>)` — absolute world-space height in metres (e.g. `Fixed(height: 2.5)`)
- `RelativeToHeight(percent: <f32>)` — fraction of the player's own height (e.g. `RelativeToHeight(percent: 100)`)

> **A jump must clear `collider_radius + ground_cast_length`, or it re-arms on a delay instead of
> instantly.** The ground-detection sensor (a downward sphere-cast from the player's feet) can
> report "grounded" for as long as the player is within `collider_radius + ground_cast_length`
> of a surface — so a jump whose apex (`v² / 2·gravity`, i.e. roughly the authored `jump` height)
> doesn't clear that combined distance may never register a clean "left the ground" moment, on a
> steep slope *or* on perfectly flat ground with a too-short `jump`/too-long `ground_cast_length`.
> The engine still lets you jump again — a small internal fallback re-arms it — but that fallback
> only kicks in on a short delay rather than the instant you actually land, and holding a
> non-detaching-slope character in place can produce a slower, "stepped" re-jump cadence instead
> of an ordinary responsive jump. `ironhold_cli validate --strict` (`jump_cannot_clear_ground_sensor`)
> and a console warning both flag this at design time — if you see either, raise `jump` (or
> `double_jump_height`) or lower `ground_cast_length` rather than relying on the fallback. This
> only applies to slopes at or below `max_walkable_slope_deg` — anything steeper is never treated
> as ground at all (see that field above), so it doesn't hit this fallback in the first place; it
> just slides.

**`CameraConfig` fields** (`components.camera` — omit the entire block to use engine defaults, or write only the fields you want to change: every field has its own default, so `camera: ( recenter: ( when: Moving ) )` is a complete block):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `offset` | `(f32, f32, f32)` | `(0, 5, 10)` | Camera position relative to the player (right, up, back) |
| `look_at_offset` | `(f32, f32, f32)` | `(0, 2, 0)` | Point the camera looks at, relative to the player origin (use `(0, 1.5, 0)` to look at chest height) |
| `zoom_speed` | `f32` | `10.0` | Scroll-wheel zoom speed, in world units per second per normalized wheel "notch". One notch is one notch regardless of platform/browser/OS scroll settings — the engine normalizes the raw `MouseWheel` event before applying this multiplier, so a single click never blows past `min_radius`/`max_radius` in one step (see `capabilities/camera.rs`'s `normalized_wheel_delta`). Trackpad swipes still scroll continuously and proportionately, just below the one-notch clamp. |
| `orbit_speed` | `f32` | `0.5` | Mouse orbit speed (radians per pixel) |
| `min_radius` | `f32` | `2.0` | Minimum zoom distance in metres |
| `max_radius` | `f32` | `20.0` | Maximum zoom distance in metres |
| `min_pitch` | `f32` | `0.1` | Minimum pitch in radians (looking up limit) |
| `max_pitch` | `f32` | `0.9` | Maximum pitch in radians (looking down limit) |
| `orbit_button` | `String` | `"Either"` | Mouse button(s) that orbit the camera: `"Left"`, `"Right"`, `"Either"`, or `"None"` to disable manual mouse-orbit entirely (the camera then only follows the character, at its start angle). A button that is **not** also `character_rotate_button` swings the camera around the character without turning it (see the mouse table below); the vertical mouse movement of any orbit button always tilts the camera. An unrecognised value warns and falls back to `"Either"` at runtime; `ironhold_cli validate` also checks it. See the `"None"` note below. |
| `character_rotate_button` | `Option<String>` | `Some("Right")` | Mouse button that turns the **character** while held and dragged (the camera turns along with it, so the camera angle relative to the character does not change). Set to `None` to disable. Same accepted values and validation as `orbit_button` above when set. |
| `initial_pitch` | `f32` | `0.5` | Camera pitch at scene start in radians |
| `initial_yaw` | `f32` | `0.0` | Camera angle around the character at scene start in radians, **relative to the character's facing** (`0` = directly behind it, `3.14` = in front of it). It is an offset, not a world angle: the camera keeps this angle to the character as the character turns. |
| `look_speed` | `f32` | `2.0` | Speed of the `camera_*` keys (`camera_left`/`camera_right`/`camera_up`/`camera_down`) and the right stick, in radians/sec — roughly a full turn every ~3s at the default. A **separate** dial from `orbit_speed`, which is tuned as a mouse-pixel-delta multiplier and would be far too slow if reused as a keyboard-hold rate. Authored per-player, same as every other `CameraConfig` field. |
| `fov` | `f32` | `45.0` | Field of view in degrees — matches Bevy's own `PerspectiveProjection` default exactly, so omitting this field reproduces the framing every project had before this field existed. Applied once at spawn (see [Unified camera modes](#unified-camera-modes-camera_mode-) above); a `SetCameraMode` switch (v2) with a `transition:` interpolates it smoothly instead — see [`camera_modes:` registry and `SetCameraMode`](#camera_modes-registry-and-setcameramode-v2-) below. Note `Follow`/`Fixed`'s own `fov` default is `60.0`, not `45.0` — a different struct with its own default, not an inconsistency in this one. |
| `recenter` | `RecenterDef` | off (`when: Never`) | Swing an orbited camera back behind the character. See [Camera behind the character and `recenter`](#camera-behind-the-character-and-recenter) below. |
| `transition` | `Option<CameraTransition>` | `None` | **v2.** Has **no effect at spawn** — a camera has nothing to blend from on its first frame. Only takes effect later, when `Action::SetCameraMode(mode: "default")` restores this mode and finds a `transition:` authored here to blend with. See [`camera_modes:` registry and `SetCameraMode`](#camera_modes-registry-and-setcameramode-v2-) below for the field's shape (`duration_secs`, `ease: EaseKind`). |

#### Camera behind the character and `recenter`

An `Orbit` camera sits at an angle **relative to the character's facing** (`initial_yaw` at the start). Whenever the character turns, by any means (turn keys, the right stick, right-drag), the camera turns with it and stays behind. Only a look input changes the angle itself:

| Input | What it does |
|---|---|
| No mouse button held | The mouse is free (UI mode); nothing moves. |
| Hold `character_rotate_button` (default **Right**) and move | Turns the character; the camera turns with it. The angle to the character does not change. |
| Hold another `orbit_button` button (default `"Either"`, so **Left**) and move | Orbits the camera around the character; the character does **not** turn. Use it to look at the character from all sides. If both this and the rotate button are held, the rotate button wins. |
| A/D and Q/E (`strafe_*`, `turn_*`), whatever mouse button is held | A/D always strafe, Q/E always turn. A mouse button never changes what a key does. |
| The camera keys (`camera_left`/`camera_right`) | Orbit the camera like a left-drag. |
| Right stick up/down on a pad | Tilts the camera (right stick left/right turns the character, as before). |

A scene camera with `orbit_button: "None"` and `character_rotate_button: None` (split-screen) keeps its angle to the character and follows the character's turning.

**Click versus drag.** The left button also selects targets, so a click selects on **release**, and only if the cursor ended within about 5 logical pixels of where it was pressed (cursor position at press versus at release). A left-drag orbits the camera and never changes the selected target; neither does a press made while the game is paused, a press or release on a UI panel, or a click with the cursor outside the window. Because selection happens on release, an ability on a **left-button** action-bar slot fires on press and still sees the previous target.

**`recenter`** swings an orbited camera back behind the character. It is off unless you write it:

```ron
camera: ( recenter: ( when: Moving, delay_secs: 1.5, speed_deg: 180.0 ) ),
```

| Field | Type | Default | Description |
|---|---|---|---|
| `when` | `Never` / `Moving` / `Always` | `Never` | `Moving`: only while the character is moving (checked every frame, so starting to walk during the delay recenters once the delay has passed). `Always`: also when standing still. |
| `delay_secs` | `f32` | `1.5` | Seconds since the last look input before recentering starts. Look input is any held mouse drag with the mouse moving (an orbit drag **or** right-drag steering, including its tilt), the camera look keys, and the right stick up/down. Turn keys and right stick left/right alone do not count. Must be 0 or more. |
| `speed_deg` | `f32` | `180.0` | Degrees per second the camera swings back at, along the shortest way round, never overshooting. Must be greater than 0. |

#### Resetting the camera

The seat's `camera_reset` key (unbound by default) and `gamepad_camera_reset` button (**R3**, the right stick click, by default) snap an `Orbit` camera back to where it started relative to the character: the angle offset goes to 0 (directly behind) and the pitch returns to `initial_pitch`. The zoom (radius) is left alone. The reset counts as look input, so a `recenter` delay starts over. It is instant, and **ignored while the game is paused**: a press during a pause is dropped, not saved for later. Only `Orbit` cameras have it: first-person, flycam, fixed, shared (party) and follow cameras ignore both inputs. It resets only the camera of the seat that pressed it (each pad belongs to one seat); two seats writing the same `camera_reset` key would reset both, which `validate` reports as `seats_share_key`. To free R3 for something else write `gamepad_camera_reset: None` in the seat's entry; an action-bar slot `gamepad_key` or a `global_claimed_gamepad_bindings` button on a seat's reset button is flagged by `validate --strict` (`pad_button_slot_collision`, `claimed_gamepad_collision`). This reset only turns the **orbit angle** back. To restore a different camera *mode* (after a `SetCameraMode`), use `SetCameraMode(mode: "default")`. The reset is presentation only (not part of the simulation, not recorded in a replay). Demo: `primitive_world` (V or R3).

`recenter` only applies to an `Orbit` camera. A `Shared` screen layout's party camera and a `FirstPerson` camera ignore it (`validate --strict` warns, `recenter_ignored`). `ironhold_cli validate` errors on a negative `delay_secs` or a `speed_deg` of 0 or less. Demo: `primitive_world`.

> **The co-op layout is not on the prefab.** `camera:` is camera **tuning** only. Whether a 2+ player scene gets one viewport per player, one shared camera or one camera on the first player is the scene's `screen_layout:` field — see [Camera layout](#camera-layout-screen_layout-) below. A leftover `split:`/`party:` in a `camera:` block is a load error (see [Removed: split/party on the player prefab](#removed-splitparty-on-the-player-prefab)).

> **`orbit_button: "None"`** — unlike an actually-unrecognized string (which warns and falls back to `"Either"`), `"None"` is a deliberate, silent opt-out: no left-click or right-click binding at all. This exists for local co-op split-screen player cameras, where a single shared mouse would otherwise rotate/zoom every player's camera identically — `camera_orbit_system` has no per-viewport cursor check; it reads the mouse/keyboard state once per frame and applies it identically to every active `Orbit`-mode camera in its query, regardless of which viewport the cursor is actually over (confirmed via a live playtest diagnostic during `camera_modes.md` v1). Split-screen scenes must pair this with **both** `zoom_speed: 0.0` (scroll × 0 has no effect) **and** `character_rotate_button: None` (see below — easy to forget, since it's a separate switch from `orbit_button`) on every player's `camera` block, giving each player a fixed-angle camera with no **mouse** control at all. Each player can still independently turn their own camera via keyboard — see "Keyboard camera look" below.
>
> **`character_rotate_button` must also be set to `None` for split-screen — it is a separate switch from `orbit_button`.** `orbit_button: "None"` only disables the camera's own mouse-orbit; `character_rotate_button` (default `Some("Right")`) independently rotates the **character model** on RMB-drag, gated only on the global right-mouse-button state, with the same no-per-viewport-check limitation as `orbit_button`. Missing this on a split-screen prefab means holding RMB and moving the mouse spins **every** split player's character at once, from either viewport — a real bug found live during `camera_modes.md` v1 (all `local_coop_demo` split prefabs were missing this and have been fixed as part of that feature; any *new* split-screen project must set it explicitly).

> **Keyboard camera look for split-screen.** Since split-screen disables *mouse* orbit per camera (immediately above), each player's own `InputMap.camera_left`/`camera_right`/`camera_up`/`camera_down` (see the `InputMap` table above) is the per-player alternative — bound to that player's own camera only, independent of every other player's. A worked example, matching `local_coop_demo`'s actual per-scheme bindings (each pair chosen to sit near that scheme's own movement cluster, and disjoint across every scheme so a 4-way grid scene has no key collisions):
>
> | Scheme | Movement keys | `camera_left` / `camera_right` |
> |---|---|---|
> | WASD | W/A/S/D | `"KeyZ"` / `"KeyX"` |
> | Arrows | ↑/↓/←/→ | `"Comma"` / `"Period"` |
> | IJKL | I/J/K/L | `"KeyH"` / `"KeyY"` |
> | Numpad | 5/1/2/3 | `"Numpad7"` / `"Numpad9"` |
>
> ```ron
> seat_inputs: [
>   (seat: "p1", camera_left: "KeyZ", camera_right: "KeyX"),
>   // Pitch is also supported (same mechanism) - bind if wanted:
>   // camera_up: "KeyC", camera_down: "KeyV",
> ],
> ```
>
> A `Shared` scene (`screen_layout: Shared(..)`, one shared camera for every player) has no per-player
> viewport to attribute a look binding to — the look keys sit on the seat, and a shared-camera room simply ignores them. See
> `local_coop_demo.project.ron`'s `seat_inputs:` for the reference example.

**Jump sound** — the player system emits `GameEvent::Trigger("player.jumped")` on every jump. Wire a sound to it in `logic/state_machine.ron`:
```ron
on: [
  (event: "player.jumped", do_actions: [PlaySound(key: "sfx_jump")]),
]
```

### Unified camera modes (`camera_mode:`) ✅

Added in `planning/features/camera_modes.md` v1. `components.camera_mode` is **the mode a camera
starts in** — it replaces the implicit "orbit if `tags: ["player"]`, flycam if `tags: ["flycam"]`"
dispatch with an explicit, designer-chosen mode, and is the modern way to author any of the camera
behavior documented on this page and below. **The legacy `camera:`/`flycam:` fields below still
work unchanged and are not deprecated** — every existing project keeps working with zero migration
required (see "Backward compatibility" below). New authoring should prefer `camera_mode:`.

> **Not to be confused with the plural `camera_modes:` registry** (a *scene-level* field, v2, see
> below) — that's the list of **switchable presets** `Action::SetCameraMode` can jump to at
> runtime. This singular field never changes at runtime on its own; it only describes the mode a
> camera has the moment it spawns.

**`CameraModeDef` variants** (`components.camera_mode`, one prefab authors exactly one):

| Variant | What it does | Payload | Valid in `camera_modes:` registry? (v2) |
|---|---|---|---|
| `Orbit` | Mouse/keyboard/gamepad-orbitable camera following a target at a variable radius — the same behavior `camera:` below describes | Reuses `CameraConfig` (the same struct `camera:` uses) | Yes |
| `Follow` | Fixed-offset follow camera, no free orbit — good for top-down/side-scrollers | `offset`, `look_at_offset`, `smoothing`, `rotation_smoothing`, `fov` | Yes |
| `FirstPerson` | Camera locked to the target's head position; mouse look controls pitch, yaw rotates the character directly | `eye_offset`, `sensitivity`, `min_pitch`, `max_pitch`, `fov`, `look_speed`, `invert_y`, `capture_cursor`, `hide_own_body` (see [`FirstPerson` fields](#firstperson-camera-fields)) | Yes |
| `Fixed` | Static camera at a world position, looking at a fixed point or a named tracked entity (re-resolved every frame) | `position`, `look_at` or `look_at_entity`, `fov` | Yes — the mode most `camera_modes:` presets will use |
| `Flycam` | Free-flying, keyboard + mouse look, no target — the same behavior `flycam:` above describes | Reuses `FlyCamDef` (the same struct `flycam:` uses) | Yes |
| `Party` | Shared camera framing every local-coop target at once — in practice always spawned internally by the scene's `screen_layout:` (`Shared`, or the merged state of a `dynamic` split), not authored directly (see note) | `look_at_offset`, `zoom_margin`, `min_radius`, `max_radius`, `orbit_speed`, `zoom_speed`, `orbit_button`, `allow_manual_zoom` | **No** — rejected with a load-time `warn!` and an `ironhold_cli validate` error; no per-camera meaning under a `SetCameraMode` fired at one camera. Authoring it directly on a player prefab's `camera_mode:` is also an `ironhold_cli validate` error for the same reason — the runtime silently falls back to `Orbit`. |

A `tags: ["flycam"]` prefab's `camera_mode:` must be `Flycam(...)` — any other variant is rejected by the flycam-spawn code itself (a runtime `warn!` + fallback to `FlyCamDef::default()`) and is also an `ironhold_cli validate` error, the design-time counterpart to that warn.

**RON syntax gotcha (verified, not just written from the schema):** a `CameraModeDef` variant
wrapping a named-field struct (`Orbit`, `Follow`, `FirstPerson`, `Fixed`, `Flycam`) needs a
**double** layer of parens — `Orbit((field: value, ...))`, not `Orbit(field: value, ...)`. The
single-paren form fails `ironhold_cli validate` with `Expected struct CameraConfig but found
"offset"`. This is a real RON rule (a newtype enum variant deserializes its single value as one
complete RON value, and a struct's own RON form is itself `(field: value, ...)`), not a project
typo — every example below already has it right.

```ron
// Single-player orbit camera, camera_mode: form (equivalent to the legacy camera: block below)
components: (
  tags: ["player"],
  camera_mode: Orbit((
    offset:         (0.0, 2.5, 8.0),
    look_at_offset: (0.0, 1.0, 0.0),
    zoom_speed:     8.0,
    orbit_speed:    0.4,
    min_radius:     3.0,
    max_radius:     18.0,
    orbit_button:   "Right",
  )),
),
```

**Where the co-op layout lives.** The local-coop layout (split-screen, shared camera) is **not** part of
a player prefab at all, neither nested in `camera_mode:`'s payload nor as a sibling field: it is the scene's
`screen_layout:` field (see [Camera layout (`screen_layout`)](#camera-layout-screen_layout-)), because it is a
property of the screen, not of one player. A prefab's `camera_mode:` / `camera:` is only that player's camera
**tuning**. A leftover `split:`/`party:` on a prefab is a load error with a hint (see
[Removed: split/party on the player prefab](#removed-splitparty-on-the-player-prefab)).

```ron
// Local-coop split-screen player: only the tuning is on the prefab (see
// local_coop_demo/prefabs/prefabs.ron's player_male for the live shipped example);
// the layout is the scene's `screen_layout: Split(orientation: Horizontal, own_viewport_only: true)`.
components: (
  tags: ["player"],
  camera_mode: Orbit((
    offset: (0.0, 4.5, 9.0), look_at_offset: (0.0, 1.2, 0.0),
    zoom_speed: 0.0, orbit_speed: 0.4, min_radius: 4.5, max_radius: 9.0,
    orbit_button: "None",
  )),
),
```

Applies identically to `kind: "primitive"` players (`local_coop_demo/room10`'s
`player_composed_steel` already authors a full camera block this way) — the
`camera:` -> `camera_mode:` change is not limited to `kind: "actor"` players.

**`Party` is not normally authored directly.** In practice, a designer switches on the shared
camera via the scene's `screen_layout: Shared(..)` (or the merged state of `Split(.., dynamic: ..)`) —
the engine builds the internal `Party`-mode camera from that dispatch. Authoring `camera_mode: Party(...)`
directly has no wired spawn path for a single player (it will warn and fall back to `Orbit`); it
exists in the schema for completeness and for a future scene-level `Cinematic`-style direct framing
use, not as the everyday co-op switch.

**Backward compatibility:** a prefab with no `camera_mode:` field falls back to the legacy fields —
keyed on the prefab's **tag**, not on whether `camera:`/`flycam:` are present (both are optional
tuning blocks that were *already* fully defaulted when omitted, before this feature existed):
`tags: ["player"]` synthesizes `Orbit` from `camera:` (or engine defaults if omitted); `tags:
["flycam"]` synthesizes `Flycam` from `flycam:` (or engine defaults if omitted). An explicit
`camera_mode:` always overrides both. `3rd_person_game_demo` (all three player prefabs) and
`local_coop_demo`'s `player_male`/`player_female` (rooms 4 and 11) are migrated to the new
syntax as living proof; every other project and room deliberately keeps the legacy form as the
compat path's own regression test.

**`fov:` at spawn is static** — applied once when a camera first spawns/resolves its mode, on every
variant that has the field (`Orbit` via `CameraConfig.fov`, `Follow`, `FirstPerson`, `Fixed`;
`Party`/`Flycam` have no `fov:` field). *Interpolating* `fov` smoothly during a **runtime** mode
switch is handled by `SetCameraMode`'s `transition:` — see the next section.

### `camera_modes:` registry and `SetCameraMode` (v2) ✅

Added in `planning/features/camera_modes.md` v2. `components.camera_mode` (above) is *the mode a
camera starts in* — this section is a different, plural thing: `GameSceneV2.camera_modes` is a
scene-level, named list of **switchable presets** that `Action::SetCameraMode` can jump a camera to
at runtime, from a `state_machine.ron` rule or FSM state. It does not change what any
camera starts as.

```ron
// In a .scene.ron file, alongside spawn_points: (same map shape, same nesting level)
spawn_points: {
  "hero_start": (0.0, 0.5, 0.0),
},
camera_modes: {
  "cutscene_fixed": Fixed((
    position: (20.0, 10.0, 0.0),
    look_at_entity: "boss_01",   // an id from this scene's entities: list, not a prefab key
    fov: 50.0,
    transition: (duration_secs: 0.6, ease: EaseIn),
  )),
  "topdown": Follow((
    offset: (0.0, 18.0, 0.1),
    look_at_offset: (0.0, 1.0, 0.0),
    smoothing: 10.0,
    fov: 55.0,
    transition: (duration_secs: 0.3, ease: EaseInOut),
  )),
},
```

```ron
// logic/state_machine.ron — global_on entries
( event: "ui.button_pressed:enter_cutscene", do_actions: [SetCameraMode(mode: "cutscene_fixed")] ),
( event: "dialogue.ended:dialogue/boss_intro.ron", do_actions: [SetCameraMode(mode: "default")] ),
// Local co-op: retarget only player 2's viewport — player 1 keeps playing uninterrupted.
( event: "entity.entered:puzzle_room", do_actions: [SetCameraMode(mode: "topdown", seat: "p2")] ),
```

**`"default"` is a reserved key, not a preset you define.** `SetCameraMode(mode: "default")`
restores a camera to its *own* scene-authored starting mode (whatever `components.camera_mode` —
or the legacy `camera:`/`flycam:` tag-driven fallback — resolved to when that camera spawned). A
`camera_modes:` entry literally named `"default"` is rejected: a load-time `warn!` and an
`ironhold_cli validate` error, since it would never be reachable under that name anyway.

**`seat`** (`SetCameraMode`, and `CameraShake` — see the actions table below) targets one
local-coop player's camera instead of every active camera. It names the seat the player takes
(`"p1"` to `"p4"`, see [Players and seats](#players-and-seats)) — `local_coop_demo` room11
puts its `player_male` prefab in seat p1, so that player is exactly what
`SetCameraMode(mode: "cinematic_fixed", seat: "p1")` targets:

| `seat` | Behavior |
|---|---|
| omitted | Every active camera except a shared (`Shared`) camera (it can never round-trip back to `"default"`, so it's simply left alone — see the last row for why) |
| a seat whose player has a single-owner camera of their own | Only that camera (even in a `Split(.., dynamic: ..)` scene, where the same player is also a member of the merged camera's ownership — that shared camera is skipped, not the whole action) |
| a seat nobody has joined yet | `warn!` + no-op (`ironhold validate` reports a seat that nothing in the project can fill, `unknown_seat_ref`) |
| a seat whose player owns only a shared (`Shared`) camera | `warn!` + no-op — no single per-player camera to retarget |

**`transition:`** (present on every `CameraModeDef` variant except `Party`) blends the switch
instead of cutting instantly:

```ron
transition: (
  duration_secs: 0.4,
  ease: EaseInOut,   // Linear | EaseIn | EaseOut | EaseInOut — unquoted, see note below
),
```

Absent `transition:` on the *target* mode is an instant cut. When present, the camera's position,
rotation, and FOV all blend from wherever it was the moment `SetCameraMode` fired toward the new
mode's live behavior over `duration_secs`, eased by `ease`. Recommended: keep blends ≤0.4s for
gameplay transitions — player input to the newly-active mode is not suppressed during the blend
(a deliberate simplification; see `planning/claude_suggestions.md` ▸ Camera), so a long blend risks
the player's own mouse/keyboard visibly perturbing the destination camera mid-transition.

> **`ease:` is a real enum, written unquoted** (`ease: EaseInOut`), matching every other
> designer-facing enum on this page (`velocity_curve: EaseOut`, `orientation: Vertical`) — not a
> quoted string. It is a **separate type from `assets.ron`'s `EffectDef`/`LayerDef` `velocity_curve`
> enum** despite sharing `Linear`/`EaseIn`/`EaseOut`: camera transitions need `EaseInOut` (no
> particle use for it) and particles need `Pulse` (no camera use for it), so the two enums don't
> fully overlap and stay distinct rather than one type carrying unused variants on either side.

**Validation:** `ironhold_cli validate` checks `SetCameraMode(mode:)` against `"default"` or a key
present in *some* scene's `camera_modes` (project-scoped rules vs. scene-scoped registries, so a
rule that only makes sense while a *different* scene is loaded isn't caught — the dominant real
mistake, a typo'd key, is), and checks a `Fixed` preset's `look_at_entity` against that same
scene's `entities:` list. (`split`/`party` inside an `Orbit(...)` payload are no longer a check of their own: `CameraConfig` rejects unknown fields, so they fail the parse, see [Removed: split/party on the player prefab](#removed-splitparty-on-the-player-prefab).) Also checked, on both a player prefab's `camera_mode:` and every
`camera_modes:` registry entry: a `Fixed`
mode with both `look_at`/`look_at_entity` set or neither (`--strict` only — both are a working
fallback/hold-current-rotation behavior, not broken config).

**Worked examples:** `entity_logic_demo/scenes/main.scene.ron` (single-player — press C/V to
round-trip through a `"birdseye"` `Fixed` preset and back to `"default"`) and
`local_coop_demo/scenes/room11.scene.ron` (split-screen — `Digit1`/`Digit2` retarget only player
1's camera via `seat: "p1"`, proving the switch is per-player, not scene-wide, while the
split viewport layout stays unaffected).

### Camera layout (`screen_layout`) ✅

This is **local, same-machine co-op** — all players share one keyboard/gamepad set on one screen. It is unrelated to (and does not require) networked multiplayer, which is a separate, planned system (`planning/features/networking_multiplayer.md`) not covered by anything on this page.

A scene says how its screen is shared between its players with **one top-level scene field**, `screen_layout:`. It only matters when the scene has two or more `tags: ["player"]` entities.

```ron
// scenes/room3.scene.ron
screen_layout: Split(orientation: Vertical),     // one viewport per player
// screen_layout: Shared(zoom_margin: 6.0),      // one camera follows everyone
// screen_layout: Single,                        // one camera on the p1 player, on purpose
entities: [ (id: "player_01", prefab: "player_male", seat: "p1", ..), (id: "player_02", prefab: "player_female", seat: "p2", ..) ],
```

(The prefab keys in these examples come from `local_coop_demo`. A prefab key is a project-local name: `3rd_person_game_demo` has its own, unrelated `player_male` and `player_female`.)

| Variant | Fields | What it does |
|---------|--------|--------------|
| `Split(..)` | `orientation: Vertical \| Horizontal \| Grid` (default `Vertical`), `dynamic: Option<DynamicSplitDef>` (default none), `own_viewport_only: bool` (default `false`) | One real camera per player, each in its own part of the window. See [Split-screen camera](#split-screen-camera-screen_layout-split-) below. |
| `Shared(..)` | `zoom_margin: f32` (**required**), `allow_manual_zoom: bool` (default `false`) | One camera that frames every player and zooms with their distance. See [Shared camera](#shared-camera-screen_layout-shared-) below. |
| `Single` | none | One camera, following the player in the lowest seat (p1) only, deliberately. No warning. |

The variants use **single parentheses** (`Split(orientation: Vertical)`, never `Split((orientation: Vertical))`) and reject unknown fields: `Split(orientaton: Horizontal)` or `Shared(min_radius: 4.0)` is a scene load error, not a silently applied default, and an unknown variant name lists the valid ones.

**Where each thing is authored.** The layout lives in the scene; the camera tuning stays on the player prefab:

| In the scene (`screen_layout:`) | On the player prefab (`camera:` / `camera_mode:`) |
|---|---|
| The layout: `Split`, `Shared`, `Single` | The camera tuning: `offset`, `look_at_offset`, `min_radius` / `max_radius`, `zoom_speed`, `orbit_speed`, `orbit_button`, `character_rotate_button`, pitch limits, `fov`, `look_speed` |
| `Split`: `orientation`, `dynamic` (`split_distance`, `merge_distance`, `merged_zoom_margin`, `merged_allow_manual_zoom`), `own_viewport_only` | `Split`: every player's own prefab tuning drives that player's own camera |
| `Shared`: `zoom_margin`, `allow_manual_zoom` | `Shared` and the merged camera of a `dynamic` split: the prefab of the player in the lowest seat (p1) |

**Leaving it out.** A scene with one player needs no layout. A scene with **two or more players and no `screen_layout:`** keeps one orbit camera on the p1 player and logs a warning naming `screen_layout:`; `ironhold validate` reports it as an error (`missing_screen_layout`; a scene with a flycam entity is exempt). Write `Single` if one camera on the p1 player is what you want.

**Checks (`ironhold validate`).** `missing_screen_layout` (2+ players, no field; error), `open_seat_needs_grid` (open seats on a scene whose layout is not `Split(orientation: Grid, ..)`; error), `grid_with_dynamic` (`Split(orientation: Grid, dynamic: ..)`; error, dynamic split is always 2-way) and, with `--strict`, `screen_layout_needs_two_players` (a `Split` or `Shared` layout on a scene with fewer than 2 players: the runtime ignores it). A typo inside the field is a scene parse error.

> **Scene parse errors are console-only today.** A typo in `screen_layout:` fails the scene load and is reported by `ironhold validate` and the console, but a scene is not on the on-screen error panel yet (only the project, catalogs and the state machine are; see [docs/15_authoring_tools.md](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)).

> **The layout is a static scene input.** It is not part of the simulation digest or the replay key.

#### Removed: split/party on the player prefab

Before the `screen_layout:` field, the layout was authored on the **first player's prefab** as `split:` / `party:` (as `components: (split: .., party: ..)` or inside the legacy `camera: (split: .., party: ..)` / `camera_mode: Orbit((.., split: ..))`). Those fields are gone: a prefab that still has one fails to load with a hint that points here, and `ironhold validate` prints the same hint. Move the block to the top level of **every scene that uses this prefab as its first player**:

| Old (on the first player's prefab) | New (in the scene) |
|---|---|
| `split: (orientation: Vertical)` | `screen_layout: Split(orientation: Vertical)` |
| `split: (orientation: Vertical, dynamic: (..), own_viewport_only: true)` | `screen_layout: Split(orientation: Vertical, dynamic: (..), own_viewport_only: true)` |
| `party: (zoom_margin: 6.0, allow_manual_zoom: true)` | `screen_layout: Shared(zoom_margin: 6.0, allow_manual_zoom: true)` |
| no `split` / `party` on a 2+ player scene (one camera) | `screen_layout: Single` |

The field names inside the block are unchanged, so the move is a mechanical rewrite. Two things changed on the way: "both `split` and `party` set" can no longer be written (one variant), and a layout on any player but the first is no longer silently ignored (it is an error). The RON loader and `ironhold validate` both stop at the first error in a file, so only one stale prefab is reported at a time (the hint says to search `prefabs.ron` for `split:` and `party:`). Work in two passes: first clear the prefabs (one error at a time, or search the file), then run `ironhold validate`, which lists every scene that now needs a `screen_layout:` (`missing_screen_layout`). A `split:` / `party:` written at the top level of a scene is a parse error too; `validate` prints a hint for it (the on-screen error panel does not cover scenes yet).

### Shared camera (`screen_layout: Shared(..)`) ✅

For local co-op scenes with two or more `"player"`-tagged entities, `screen_layout: Shared(..)` switches from one-orbit-camera-per-player to a single shared camera. The shared camera looks at the midpoint of all players and automatically zooms out as they spread apart: its distance is `clamp(max_pairwise_separation + zoom_margin, min_radius, max_radius)`, using the `min_radius`/`max_radius` of the `camera` block of the player in seat p1.

**`Shared` fields** (`screen_layout: Shared(..)`, in the scene):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `zoom_margin` | `f32` | required | Extra distance (metres) added on top of the players' current maximum separation, so they aren't framed edge-to-edge. Larger values keep more headroom around both players as they split apart. |
| `allow_manual_zoom` | `bool` | `false` | When `true`, the scroll wheel still nudges the camera distance as an offset on top of the distance-derived radius. When `false` (default), the radius is fully derived from player separation and manual scroll input has no effect — this matches "the camera zooms based on how far apart the players are" with no player fighting that behavior. |

> **Dynamic split-screen (`Split(.., dynamic: ..)`) reuses these same two fields** under the names `merged_zoom_margin`/`merged_allow_manual_zoom` — dynamic split spawns its own internal shared camera for its merged state, tuned identically to `zoom_margin`/`allow_manual_zoom` above. See [Dynamic split-screen](#dynamic-split-screen-dynamicsplitdef-) below.

> **The shared camera's tuning comes from the p1 player's prefab.** The player in the lowest seat (p1 in any normal scene) supplies the offset, radii and speeds of the shared camera (and of a dynamic split's merged camera). Give the player whose prefab you tuned `seat: "p1"`; the order of `entities:` does not matter. Only seat p1's camera tuning (`camera_mode: Orbit(..)`, else `camera:`) is read; other players' blocks are ignored in a `Shared` layout.

**Example** — two-player scene with one shared camera:

```ron
// local_coop_demo, scenes/main.scene.ron
screen_layout: Shared(zoom_margin: 6.0),
// allow_manual_zoom: true  // add inside Shared(..) to let the scroll wheel nudge the auto-zoom
entities: [ (id: "player_01", prefab: "player_male_shared_camera", seat: "p1", ..), (id: "player_02", prefab: "player_female", seat: "p2", ..) ],
```

```ron
// local_coop_demo, prefabs/prefabs.ron
"player_male_shared_camera": (
  kind: Actor,
  model: "character_male",
  display_name: "Player 1",
  components: (
    tags: ["player"],
    camera: (   // the shared camera's tuning: radius = clamp(max player separation + zoom_margin, min, max)
      offset:         (0.0, 7.0, 14.0),
      look_at_offset: (0.0, 1.2, 0.0),
      zoom_speed:     8.0,
      orbit_speed:    0.4,
      min_radius:     8.0,
      max_radius:     28.0,
      orbit_button:   "Right",
    ),
  ),
),

// player_female — in a Shared layout only seat p1's camera tuning (`camera_mode: Orbit(..)`, else `camera:`)
// is read; the other players' blocks are ignored. The demo's player_female carries a fixed split camera (used by its split rooms) and
// that block does nothing here, so one prefab serves both layouts.
"player_female": (
  kind: Actor,
  model: "character_female",
  display_name: "Player 2",
  components: (
    tags: ["player"],
    camera_mode: Orbit(( /* the fixed split camera: ignored in a Shared layout */ )),
  ),
),
```

A full working example lives in `assets/projects/local_coop_demo/` (`scenes/main.scene.ron`, `scenes/room2.scene.ron`).

### Split-screen camera (`screen_layout: Split(..)`) ✅

This is **local, same-machine co-op** — same scope note as the layout section above: unrelated to (and does not require) networked multiplayer.

For local co-op scenes with two or more `"player"`-tagged entities, `screen_layout: Split(..)` switches from "one shared camera framing everyone" to **one real camera per player**, each locked to its own rectangle of the window. Unlike `Shared`, split-screen does not derive a shared midpoint/zoom — every player gets a fully independent `OrbitCamera` built from their **own** `camera` block, so `offset`, `zoom_speed`, `orbit_button`, etc. need to be authored correctly on **every** player's prefab, not just player 1's.

> **What each player sees in a split-screen scene.** These appear in **every** viewport that can see the entity: portal room-name labels (`world_labels:`), per-entity `label:`, `stat_label`, all four `world_stat_bar` styles, `ShowDamagePopup` and `ShowFloatingText`. **Nameplates are the one exception:** a nameplate shows in only one viewport, the first one in which the entity is on screen, checking the views in seat order (the view of the player in seat p1 first), so the second player will often not see a nameplate on an enemy both players are looking at. For a readout every player must see, use a `world_stat_bar` or `stat_label` on the prefab. Target rings appear in every viewport by default (see [`own_viewport_only`](#per-viewport-target-ring-visibility-own_viewport_only)).

**`Split` fields** (`screen_layout: Split(..)`, in the scene):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `orientation` | `SplitOrientation` | `Vertical` | **Dual meaning, depending on `dynamic`.** When `dynamic` is **unset**, this is the fixed split axis used for the whole scene (`Vertical`/`Horizontal`/`Grid`). When `dynamic` **is** set (`Vertical`/`Horizontal` only — `dynamic` does not support `Grid`; combining them is an `ironhold validate` error), the live split axis is instead chosen automatically every time the view splits, from the players' actual relative position — `orientation` becomes only a rare tie-break hint, used on the exact frame the two players are equally separated on both axes. Optional either way — omit it to get `Vertical`. |
| `dynamic` | `Option<DynamicSplitDef>` | `None` | When set, the view starts **merged** into one shared camera (like `Shared`) and automatically switches to a two-camera split once the players separate far enough, merging back when they come close again. See [Dynamic split-screen](#dynamic-split-screen-dynamicsplitdef-) below. |
| `own_viewport_only` | `bool` | `false` | When `true`, each player's target-indicator ring (see [Target indicator](#target-indicator-targetindicatordef) above) is visible only in **that player's own** split viewport, instead of every ring being visible in every viewport (today's default). See [Per-viewport target ring visibility](#per-viewport-target-ring-visibility-own_viewport_only) below. |

**`SplitOrientation` variants:**
- `Vertical` — the window is split down the middle into a left half and a right half, one player per half. Always exactly 2-way.
- `Horizontal` — the window is split down the middle into a top half and a bottom half, one player per half. Always exactly 2-way.
- `Grid` — N-way split for 2 to `MAX_SPLIT_PLAYERS` (4) players, laid out in a grid computed from the actual player count. Static only (no `dynamic` support). See [Grid split-screen](#grid-split-screen--n-way-splitorientationgrid-) below.
- All three variants recompute every frame from the window's actual size, so they stay correct across resizes and on HiDPI displays.

> **Every player's own `camera` block matters here — not just the first player's.** With `Shared`, only player 1's `camera` fields are used, because there is only one shared camera. With `Split`, each player gets their own real `OrbitCamera` built from their own config, so `offset`, `look_at_offset`, `zoom_speed`, `min_radius`/`max_radius`, `orbit_button`, etc. must be set on **every** player's `camera` block.

> **Disabling manual mouse camera control.** A single shared mouse would otherwise orbit/zoom every split-screen player's camera identically, which looks wrong. Split-screen scenes should set `orbit_button: "None"` (see the `CameraConfig` table above), `zoom_speed: 0.0` and `character_rotate_button: None` on **every** player's `camera` block, giving each player a fixed-angle camera at their configured offset with no mouse control — each player can still independently turn their own camera via keyboard (the seat's `camera_left`/etc. keys), see the "Keyboard camera look" note above.

**Example** — two-player scene with a vertical split, both cameras fixed (no manual mouse control):

```ron
// local_coop_demo, scenes/room3.scene.ron
screen_layout: Split(orientation: Vertical),
entities: [ (id: "player_01", prefab: "player_male_mana", seat: "p1", ..), (id: "player_02", prefab: "player_female_mana", seat: "p2", ..) ],
```

```ron
// local_coop_demo, prefabs/prefabs.ron
"player_male_mana": (
  kind: Actor,
  model: "character_male",
  display_name: "Player 1",
  components: (
    tags: ["player"],
    camera: (
      offset:         (0.0, 4.5, 9.0),
      look_at_offset: (0.0, 1.2, 0.0),
      zoom_speed:     0.0,
      orbit_speed:    0.4,
      min_radius:     4.5,
      max_radius:     9.0,
      orbit_button:   "None",
      character_rotate_button: None,
    ),
  ),
),

// player_female_mana — its OWN camera block fully matters: split-screen spawns one real camera
// per player from their own config, unlike `Shared`'s single camera.
"player_female_mana": (
  kind: Actor,
  model: "character_female",
  display_name: "Player 2",
  components: (
    tags: ["player"],
    camera: (
      offset:         (0.0, 4.5, 9.0),
      look_at_offset: (0.0, 1.2, 0.0),
      zoom_speed:     0.0,
      orbit_speed:    0.4,
      min_radius:     4.5,
      max_radius:     9.0,
      orbit_button:   "None",
      character_rotate_button: None,
    ),
  ),
),
```

A full working example lives in `assets/projects/local_coop_demo/` — see `prefabs/prefabs.ron` (`player_male_mana`/`player_female_mana`) and `scenes/room3.scene.ron`.

#### Per-viewport target ring visibility (`own_viewport_only`)

By default (`own_viewport_only: false`, the implicit default when the field is omitted), every
split-screen player's target-indicator ring is visible in **every** player's viewport — a P2 ring
still shows up in P1's half of the screen and vice versa. Each ring is still tinted per-owner via
`PLAYER_LABEL_COLORS` whenever 2+ players are present (see [Per-player split-screen
targeting](#per-player-split-screen-targeting) above), so whose ring is whose is still visually
distinguishable — `own_viewport_only` is a separate, additional restriction on top of that tinting,
not a replacement for it.

Setting `own_viewport_only: true` in the scene's `screen_layout: Split(..)` changes this: each
player's ring becomes visible only in their own viewport. Applies to `Vertical`/`Horizontal`/`Grid`/`dynamic`
split — anything with real per-player cameras. The field only exists on `Split`, so a `Shared`
scene has nothing to restrict (there is one camera). The reachable inert case is a scene whose
`Split` layout (with `own_viewport_only: true`) ends up with fewer than 2
`"player"`-tagged entities at load (`ironhold validate --strict` warns about that): it's simply never
read, no warning is logged at runtime, and this is a documented no-op, not a bug.

> **With `dynamic` split, the restriction only applies while the view is actually split.** In the
> merged state (one shared camera, players close together) every player's ring is visible in that
> single shared view again — there are no separate viewports left to restrict them to. Expect rings
> to appear and disappear as the view merges and splits; this is correct, not a bug.

> **This does not change ring colour/tint.** `own_viewport_only` only restricts *where* a ring
> renders. The `PLAYER_LABEL_COLORS` tinting described in [Per-player split-screen
> targeting](#per-player-split-screen-targeting) above (whenever 2+ players are present) and the
> single-player `indicator_color`/`indicator_category`/scene `color` precedence are completely
> unaffected either way. If you want each player to *only* see their own ring, set this field; if
> you want rings to stay visually distinguishable across viewports, that tinting already happens
> automatically once 2+ players are present — no extra field needed for that part.

> **Every player has their own seat, so every player has their own ring layer.** Ring/camera visibility is
> keyed on the player's seat (p1 to p4), and the engine gives each seat its own layer. Two players can
> never share a seat in one scene (a second player asking for a taken seat is moved to the lowest free
> seat, and `ironhold validate` reports `duplicate_seat`), so two players can never share a viewport layer
> and silently defeat this field. A hot join never duplicates a seat: it takes a free open seat (`seats:`). `own_viewport_only: true` combined
> with a non-hot-join `Action::Spawn` of a new `"player"`-tagged prefab is warned rather than
> silently mishandled: that spawn path's camera never restricts its own viewport, so the new player
> would otherwise see no rings at all, not even their own. `duplicate_seat` also covers the open
> seats: a `seats:` entry for a seat a placed player holds, and two `seats:` entries for one seat, are errors
> (the prefab of an open seat is free to repeat across seats: the check is on the seat, never the prefab).

**Example** — same two-player vertical split as above, with rings restricted to each player's own viewport. Only the scene changes; the prefabs are the same `player_male_mana`/`player_female_mana` as above (`local_coop_demo`):

```ron
// local_coop_demo, scenes/room9.scene.ron
screen_layout: Split(
  orientation: Vertical,
  own_viewport_only: true,  // P1 no longer sees P2's ring, and vice versa
),
entities: [ (id: "player_01", prefab: "player_male_mana", seat: "p1", ..), (id: "player_02", prefab: "player_female_mana", seat: "p2", ..) ],
```

A full working example lives in `assets/projects/local_coop_demo/` — see `scenes/room9.scene.ron`
(it is room3 plus the `own_viewport_only` line). For the same
`own_viewport_only` setup with a primitive-bodied P2 instead, see `scenes/room10.scene.ron` and
its `player_composed_steel` prefab.

### Dynamic split-screen (`DynamicSplitDef`) ✅

This is **local, same-machine co-op** — same scope note as the two sections above: unrelated to (and does not require) networked multiplayer.

`screen_layout: Split(.., dynamic: ..)` makes the view start **merged** — one shared camera framing both players, just like `Shared` — and automatically **split** into two independent per-player cameras once the players separate beyond `split_distance`. It automatically **merges back** once they come within `merge_distance` of each other. The two thresholds are deliberately different (hysteresis) so the view doesn't flicker back and forth for players hovering right at one boundary.

Dynamic mode is self-contained: it is one `Split` layout, not a `Split` plus a `Shared`. Internally it spawns its own shared camera for the merged state, tuned by `merged_zoom_margin`/`merged_allow_manual_zoom` — these mirror `Shared`'s `zoom_margin`/`allow_manual_zoom` exactly (see [Shared camera](#shared-camera-screen_layout-shared-) above). The merged camera's tuning (offset, radii) comes from the prefab of the player in seat p1.

**`DynamicSplitDef` fields** (`screen_layout: Split(.., dynamic: (..))`, in the scene):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `split_distance` | `f32` | required | Distance (metres) between the two players beyond which the merged view splits into two independent cameras. No built-in default — the right value depends on room size and player `walk_speed`, so it must be tuned per scene. |
| `merge_distance` | `f32` | required | Distance (metres) below which a split view merges back into the single shared camera. Must be smaller than `split_distance` — the gap between the two is what prevents flicker right at the boundary. If authored backwards, a warning is logged and the value is clamped just below `split_distance`. |
| `merged_zoom_margin` | `f32` | required | Extra distance (metres) added beyond the players' current separation while merged, so they aren't framed edge-to-edge. Same meaning as `Shared`'s `zoom_margin`. |
| `merged_allow_manual_zoom` | `bool` | `false` | When `true`, the scroll wheel still nudges the merged camera's distance as an offset on top of the distance-derived radius. When `false` (default), the radius is fully derived from player separation while merged. Same meaning as `Shared`'s `allow_manual_zoom`. |

> **The split axis is chosen automatically, not authored.** Unlike fixed-orientation `Split` (where you set `orientation: Vertical` or `orientation: Horizontal` up front), dynamic mode picks the axis itself every time the view transitions from merged to split, based on whether the players are further apart left-right or front-back at that moment. It then holds that axis fixed for the rest of the split period — it will not flip mid-split even if the players' relative position changes. `orientation` on `Split` is only consulted as a tie-break on the rare frame where the separation is exactly equal on both axes.

> **All three cameras exist for the whole scene.** Dynamic mode does not spawn or despawn cameras as the view merges/splits — the shared camera and both per-player cameras are created once, up front, and the engine simply toggles which ones are active. This avoids any pop or snap when switching: the inactive cameras keep tracking their targets in the background the entire time.

> **Every player's own `camera` block still matters**, same as fixed-orientation `Split` — each player needs their own `offset`, `zoom_speed`, `orbit_button`, etc. authored, since those drive the per-player cameras used once the view splits (`orbit_button: "None"` disables *mouse* orbit only — the seat's `camera_left`/etc. keys still works per player, see "Keyboard camera look" above). The merged camera's tuning (offset, radii) comes from the prefab of the player in seat p1.

**Example** — two-player scene that starts merged and splits once the players are more than 10 m apart, merging back under 6 m:

```ron
// scenes/room5.scene.ron
screen_layout: Split(
  orientation: Vertical,   // only a tie-break hint, see above
  dynamic: (
    split_distance:           10.0,
    merge_distance:           6.0,
    merged_zoom_margin:       6.0,
    merged_allow_manual_zoom: false,
  ),
),
entities: [ (id: "player_01", prefab: "player_male_wide_zoom", seat: "p1", ..), (id: "player_02", prefab: "player_female_wide_zoom", seat: "p2", ..) ],
```

```ron
// local_coop_demo, prefabs/prefabs.ron  (player_female_wide_zoom is the same shape with the female model)
"player_male_wide_zoom": (
  kind: Actor,
  model: "character_male",
  display_name: "Player 1",
  components: (
    tags: ["player"],
    camera: (
      offset:         (0.0, 4.5, 9.0),
      look_at_offset: (0.0, 1.2, 0.0),
      zoom_speed:     0.0,
      orbit_speed:    0.4,
      min_radius:     4.5,
      max_radius:     15.0,   // the merged camera zooms within min_radius..max_radius (the other demo prefabs use 9)
      orbit_button:   "None",
      character_rotate_button: None,
    ),
  ),
),
```

### Grid split-screen — N-way (`SplitOrientation::Grid`) ✅

This is **local, same-machine co-op** — same scope note as the sections above: unrelated to (and does not require) networked multiplayer.

`screen_layout: Split(orientation: Grid)` generalizes fixed-orientation `Split` (`Vertical`/`Horizontal`, always exactly 2-way) to any player count from 2 up to `MAX_SPLIT_PLAYERS` (4). Quadrant/cell layout is computed automatically from however many `"player"`-tagged entities the scene has: `cols = ceil(sqrt(count))`, `rows = ceil(count / cols)`. For `count == 4` this produces a clean 2×2 quadrant grid — the only player count this engine's example content actually ships. **Static only** — `Grid` does not support `dynamic` (no merge/split-by-distance for 3+ players).

**Quadrant assignment follows the seats.** The player in seat p1 gets the first cell, p2 the second, and so on, whatever the order of `entities:`. Cells fill row-major: for a 4-player grid, p1 = top-left, p2 = top-right, p3 = bottom-left, p4 = bottom-right.

> **`count == 3` leaves one grid cell empty.** There is no special-cased 3-way layout (e.g. one wide top pane + two bottom panes) — a 3-player `Grid` scene still computes a 2×2 grid and simply never assigns a camera to the 4th cell, which renders as the window's clear color.

> **More than `MAX_SPLIT_PLAYERS` (4) players spawn cameraless.** Consistent with the existing (pre-`Grid`) behavior when a 3rd player exists in a `Vertical`/`Horizontal` scene — extra players beyond the cap simply don't get a `SplitViewportSlot` camera, they still spawn and can still move, just without their own rendered view.

> **Every player's own `camera` block matters**, same as fixed-orientation `Split` — each of the (up to 4) players needs their own `offset`, `zoom_speed`, `orbit_button`, etc. authored, disabling manual *mouse* control the same way (`orbit_button: "None"`, `zoom_speed: 0.0`, `character_rotate_button: None`) so one shared mouse doesn't move every camera at once — each player can still turn their own camera via keyboard (the seat's `camera_left`/etc. keys, see "Keyboard camera look" above).

**Example** — 4-player scene with a grid split, all 4 cameras fixed (no manual mouse control):

```ron
// local_coop_demo, scenes/room6.scene.ron
screen_layout: Split(orientation: Grid),   // the player count is read from the entities, not authored here
entities: [ (id: "player_01", prefab: "player_male_blue", seat: "p1", ..), /* ... player_02 .. player_04 with seat: "p2" .. "p4" */ ],
```

```ron
// local_coop_demo, prefabs/prefabs.ron
"player_male_blue": (
  kind: Actor,
  model: "character_male",
  material: "tint_blue",   // solid-color tint — see `PrefabDef.material` / `AssetCatalog.materials` above
  display_name: "Player 1",
  components: (
    tags: ["player"],
    camera: (
      offset:         (0.0, 4.5, 9.0),
      look_at_offset: (0.0, 1.2, 0.0),
      zoom_speed:     0.0,
      orbit_speed:    0.4,
      min_radius:     4.5,
      max_radius:     9.0,
      orbit_button:   "None",
    ),
  ),
),

// player_male_green — the prefab of seat p3, whose keys (IJKL, a THIRD keyboard scheme) are in the project's
// `seat_inputs:`, sharing the same physical keyboard as seat p1's WASD and seat p2's arrow keys. This player's own
// `camera` block still matters: split-screen spawns one real camera per player from their own config.
"player_male_green": (
  kind: Actor,
  model: "character_male",
  material: "tint_dark_green",
  display_name: "Player 3",
  components: (
    tags: ["player"],
    camera: (
      offset:         (0.0, 4.5, 9.0),
      look_at_offset: (0.0, 1.2, 0.0),
      zoom_speed:     0.0,
      orbit_speed:    0.4,
      min_radius:     4.5,
      max_radius:     9.0,
      orbit_button:   "None",
    ),
  ),
),

// player_female_red — the prefab of seat p4, whose keys use a FOURTH scheme on the numeric keypad (`Numpad0`-`Numpad9` — see the
// "Valid key name strings" table above). Deliberately the lower half of the numpad (5/2/1/3 + 0 + 4), not
// the more common 8/4/6/2 cluster — 8-and-2-with-5-in-the-middle is uncomfortable to play.
"player_female_red": (
  kind: Actor,
  model: "character_female",
  material: "tint_red",
  display_name: "Player 4",
  components: (
    tags: ["player"],
    camera: (
      offset:         (0.0, 4.5, 9.0),
      look_at_offset: (0.0, 1.2, 0.0),
      zoom_speed:     0.0,
      orbit_speed:    0.4,
      min_radius:     4.5,
      max_radius:     9.0,
      orbit_button:   "None",
    ),
  ),
),
```

A full working example (all 4 players, including `player_female_pink`) lives in `assets/projects/local_coop_demo/` — see `prefabs/prefabs.ron` and `scenes/room6.scene.ron`.

### Local co-op hot join ✅

Lets a new player join an **already `Grid`-split** running scene at runtime — no scene reload,
and the existing players' cameras/state are completely untouched. Growing *into* split-screen
from a single-player scene, or hot-**leaving**, are not supported in v1 — see
`planning/features/local_coop_hot_join_leave.md`.

**Only `Grid`-split scenes support hot-join.** `Shared`, `dynamic` split, fixed `Vertical`/
`Horizontal` split, and ordinary single-camera scenes all no-op (with a `warn!`) on
`Action::JoinPlayer` — the scene's `screen_layout: Split(orientation: Grid)` is what enables it, and the
scene must place at least 2 players in `entities:` (below 2 the runtime uses one camera). `ironhold validate` reports a
scene with open seats and no such layout as an error (`open_seat_needs_grid`, `open_seat_unjoinable`), because no player could ever join.

**`seats: Vec<SceneSeatDef>`** (scene-level field, see the fields table above) lists the scene's **open seats**:
each entry names the seat and the prefab a joiner in that seat plays. A scene's `entities:`-declared players
already hold their own seats, so a 2-player scene that wants a 3rd/4th hot-join seat writes:

```ron
// scenes/my_scene.scene.ron
seats: [
    (seat: "p3", prefab: "player_male_green"),
    (seat: "p4", prefab: "player_female_red", spawn_point: "bonus_start"),   // spawn_point: optional, default player_4_start
],
```

Every entry is an open seat: **empty when the scene loads**, filled by a hot join. Only free seats need an
entry (p1 and p2 are placed, so they have none). The list is resolved once when the scene loads (a Replace load; an
overlay never changes it): an entry whose prefab is missing, is no player or is primitive-shaped is dropped with one
load warning and does not hide the valid entries behind it, and an entry for a seat a placed player holds (or a
second entry for the same seat) is ignored with a warning. A join into a seat the scene does not open is a no-op with a
`warn!`. A free seat with no entry is **skipped**, not a stop: with players in p1 and p3 and an entry only for p4, a join takes p4 (it shows as `P4`). Add an entry for p2 if you want the gap filled first. The viewports follow the seats (see below).

**`Action::JoinPlayer`** (no payload) fills the **next free open seat**:

1. Takes the **lowest free open seat**: the lowest seat of `seats:` that no live player and no already-queued player spawn holds. A gap that has an entry is filled before the count grows (scene players in p1 and p3, entries for p2 and p4: a join gives p2). A join never duplicates a seat, and two joins processed in one step never collide.
2. No-ops with a `warn!` if the scene is not `Grid`-split, if the split cameras are already at `MAX_SPLIT_PLAYERS` (4), or if no open seat is free (the warning says which). A join that arrives while a scene load is pending is dropped quietly (the old scene is on its way out). Emits `coop.player_joined`, `coop.player_joined:p3` and, when nobody can join any more, `coop.lobby_full` (see below).
3. Resolves the joiner's prefab from the `seats:` entry of that seat. The joiner's spawn id is `{prefab_key}_{counter}` (for example
   `player_male_green_7`: the id follows the joiner's prefab key and changes when the prefab is renamed, so do not address a joiner by it in rules; a seat-based address is planned) and is only an address: ties between players go by seat first ([When two things tie](30_runtime_events_and_logic.md#when-two-things-tie)), so a join prefab's name or the spawn counter never beats an earlier player.
4. Resolves the joiner's spawn position from the entry's `spawn_point:`, else `spawn_points["player_{N}_start"]`, where `N` is the seat
   number (p1 is `1`, p3 is `3`), matching the `player_1_start"`.."player_4_start"` naming `room6.scene.ron` already
   uses. Falls back to the primary player's current position + a small
   `(1.5 * (seat number - 1), 0, 0)` offset if that spawn point isn't defined. `ironhold_cli validate` checks
   this at design time for every open seat — a missing spawn point is a hard error (`open_seat_spawn_point_missing`), not just a runtime fallback discovered during a playtest.

**`Action::JoinPlayerBySeat("p3")`** fills exactly that seat, so a scene can bind one join button per seat (the name sits next
to `JoinPlayer`: same action, a seat chosen by the designer). It is refused with a `warn!` (and no event) when the seat is not open in this
scene or is already taken; every other refusal is the same as for `JoinPlayer`. Bind it like `JoinPlayer`, one trigger per seat:

```ron
// scenes/my_scene.scene.ron
scene_key_bindings: { "KeyG": "join", "Digit3": "join_p3", "Digit4": "join_p4" },
```
```ron
// logic/state_machine.ron
( event: "ui.button_pressed:join",    do_actions: [ JoinPlayer ] ),                  // the next free open seat
( event: "ui.button_pressed:join_p3", do_actions: [ JoinPlayerBySeat("p3") ] ),      // exactly p3
( event: "ui.button_pressed:join_p4", do_actions: [ JoinPlayerBySeat("p4") ] ),
```

**Events.** A hot join raises two events **once the player exists** (not when the join is queued): `coop.player_joined` (any seat) and
`coop.player_joined:p3` (that seat; the seat is spelled as everywhere else in RON). A rule that reacts can reach the joiner through **seat-keyed**
actions only (`CameraShake` and `SetCameraMode` with `seat: "p3"`); the joiner's spawn id (`{prefab}_{counter}`), entity-targeted actions and per-player
stat keys cannot address it yet. Bind one rule per seat, for example a label that says who joined (ASCII text only):

```ron
( event: "coop.player_joined:p3", do_actions: [ SetVariable("join_msg", "P3 joined") ] ),
( event: "coop.player_joined:p4", do_actions: [ SetVariable("join_msg", "P4 joined") ] ),
// scene ui:
Label((id: "join_msg", bind: "join_msg", text: "", position: (20.0, 136.0), size: (600.0, 32.0))),
```

`coop.lobby_full` follows **once per burst**, after the last `coop.player_joined`, when nobody can join any more (the viewport cap is reached or no open seat is free; a scene that is not
`Grid`-split was never joinable, so it is not "full"): a rule sees "joined", then "full".
A character-select `Spawn(.., seat: "p3")` into an open seat is also allowed: it fills the seat like a join (in a `Grid` scene the new player takes a split
viewport, not a full-window camera), after which the seat is no longer open, but it raises **no** `coop.player_joined` (the rule that ran the `Spawn` already knows) — only `coop.lobby_full` is re-evaluated. A `Spawn` is a placed fill, so
the player reads the seat's own `gamepad:` (by default its seat number), unlike a hot join, which binds only the pad that pressed join.

**Viewport order follows the seats.** The quadrants read in seat order, not in join order: if p4 joins first and p3 second, the grid still reads p1, p2, p3, p4
(the p3 camera takes the quadrant before p4's, the corner labels and rings follow the seat).

**Leaving is not supported yet.** A player removed with `Despawn` leaves its split camera behind until the scene reloads (there is no hot-leave): the empty
viewport stays, and the camera still counts against the cap of 4, so a rejoin can be refused with `ViewportCap` (the warning says so). Hot-leave is future work.

**Pad recipe.** A controller belongs to a player only if a seat claims it, and a seat reads the controller with its own number unless its `seat_inputs:` entry says
otherwise. In a scene with open seats, a keyboard-playing seat must write `gamepad: None`, or a newcomer's controller binds to that seat instead of joining
(`ironhold validate --strict` warns: `join_scene_seat_seeds_pad`). `local_coop_demo` writes `gamepad: 1` / `gamepad: 2` for p1 and p2: that states on purpose that these seats play with a controller. It matches the default
(a seat reads the controller with its own number) and only silences the strict `join_scene_seat_seeds_pad` warning; a free controller joins p3 or p4 either way.

Typically bound via a scene-scoped key and a binding:

```ron
// scenes/my_scene.scene.ron
scene_key_bindings: {
  "KeyG": "join",   // avoid any key a joining seat's seat_inputs: entry binds, e.g. "KeyJ" if p3's left is KeyJ (see below)
},
```
```ron
// logic/state_machine.ron
( event: "ui.button_pressed:join", do_actions: [ JoinPlayer ] ),
```

> **Pick a join key that no joining seat's `seat_inputs:` entry also binds** (`ironhold validate --strict` warns: `join_key_collides_with_seat`). `global_input_system`
> reads the physical key unconditionally, independent of any player's keys — so if a scene's
> join key collides with an already-joined player's own movement/action key (e.g. binding join to
> `"KeyJ"` in a scene whose IJKL-scheme player uses `KeyJ` for `left`), that player's
> ordinary movement input will *also* re-trigger `Action::JoinPlayer` (or `JoinPlayerBySeat`) every time they press it —
> harmless once the lobby is full (a spurious `warn!` each press), but a real join can accidentally
> fire early otherwise. `assets/projects/local_coop_demo/scenes/room8.scene.ron` uses `"KeyG"` for
> exactly this reason.

> **`SetEntityVisible` only works on spawned 3D entities, not on `ui:` nodes** — UI nodes are never registered in
> the spawn registry. To hide a "press to join" prompt when the lobby fills, give the `Label` an `id` and bind
> `( event: "coop.lobby_full", do_actions: [SetUiVisible(id: "join_prompt", visible: false)] )` (see
> [`SetUiVisible`](#setuivisible)). `room8.scene.ron` does this. If no open seat is free from the moment the scene loads, `coop.lobby_full` never fires (it fires only after a fill of an open seat).

A full working example (2-player start, grows to 4 via hot-join) lives in
`assets/projects/local_coop_demo/scenes/room8.scene.ron`.

#### Gamepad-triggered hot join ✅

A new player can also join by pressing a button on an **unclaimed** physical gamepad — the
gamepad equivalent of the keyboard trigger above. `global_unclaimed_gamepad_bindings`/
`scene_unclaimed_gamepad_bindings` (see the fields tables above) map a gamepad button name to a
trigger name, same format and same project-base/scene-override merge rule as `global_key_bindings`/
`scene_key_bindings`:

```ron
// {name}.project.ron
global_unclaimed_gamepad_bindings: {
  "South": "join",   // Xbox A / PlayStation Cross
},
```
```ron
// scenes/my_scene.scene.ron — same shape as a scene_key_bindings override
scene_unclaimed_gamepad_bindings: {
  "South": "join",
},
```
```ron
// logic/state_machine.ron — same binding as the keyboard trigger, no gamepad-specific one needed
( event: "ui.button_pressed:join", do_actions: [ JoinPlayer ] ),
```

> **These maps are for join-style triggers only — not a general gamepad analogue of
> `global_key_bindings`.** A button press is only ever detected on a pad **not currently assigned
> to** any live player — so binding something like
> `"Start": "toggle_pause"` here will simply never fire for an actual playing player; it only
> fires from a pad nobody is using yet. For an already-joined player's own in-game gamepad
> actions, use that player's own `InputMap` fields (`gamepad_jump`/`gamepad_run`/
> `gamepad_interact`/`gamepad_target_next`) instead — this pair of maps exists specifically so an
> unclaimed pad can signal "a new player wants in," nothing more general.
>
> **To let a *joined* player pause, use `global_claimed_gamepad_bindings`** (project file only, no
> per-scene override): `global_claimed_gamepad_bindings: { "Start": "toggle_pause" }`. It is the
> mirror image: a match only fires on a pad a live player **owns**, as `ui.button_pressed:<trigger>`,
> and keeps working while the game is paused (so the button that pauses also resumes). A pad is
> claimed or unclaimed on any given frame, never both, so `"Start": "join"` in `global_unclaimed_gamepad_bindings` and
> `"Start": "toggle_pause"` in `global_claimed_gamepad_bindings` never conflict. Each trigger fires **at most once per rendered frame**
> however many players press it, so two players pressing Start together do not toggle twice. Avoid
> buttons the player's own `InputMap` or an action-bar slot already uses. See
> [Pausing the game](30_runtime_events_and_logic.md#pausing-the-game).

Binding `"South"` here is safe despite it being `gamepad_jump`'s own default — an already-joined
player's own South-button jump is on a *claimed* pad and never reaches this trigger, so there's no
collision the way there can be with the keyboard collision warning above. No separate "is this pad
actually live" prefilter exists or is needed — a phantom/dead duplicate gamepad entry (see the
phantom-pad troubleshooting note above) reports zero for every button forever, so it can never
produce the button-press edge this trigger requires; requiring that edge already excludes it.

**At most one (pad, button) match is serviced per step, full stop.** If two unclaimed pads happen
to press within the same step (1/64 s: in the same frame, or in two frames that run no step between them), only the one sorted first (or the first to arrive) joins —
the other's press is not serviced at all (not queued, not delayed) and simply
needs a second press. This is a hard cap, not just a "which pad gets bound" tiebreak: it exists
because nothing downstream can tell which of two same-frame join presses a bound pad belongs to,
so allowing both through could produce a second player with no pad bound at all, permanently (v1
has no hot-leave to fix a bad join after the fact).

**The join trigger must be produced synchronously, in the same step's binding match** — i.e. a
direct `( event: "ui.button_pressed:<trigger>", do_actions: [ JoinPlayer ] )` (or `JoinPlayerBySeat(..)`) binding, not a chain
that routes through `EmitEvent` into a second binding or a delayed event. The pad identity is only valid
for the one step that reads the trigger (a join through a chain keeps no pad: bind the join **directly**); a `JoinPlayer` that fires a step later still joins, just with
no gamepad bound (a keyboard join binds no pad: the seat's configured `gamepad:` is ignored for a joiner), which can look like a
confusing "sometimes gamepad join doesn't work" bug if a project's rules aren't wired directly.

**The first press counts — no priming press or hold needed.** A pad's very first button press
after connecting can be the join itself. One browser-specific caveat: Chrome/Edge don't expose a
freshly-connected gamepad to the page at all until it sends some input, so on a brand-new
controller the very first press may be consumed just making the pad visible to the browser rather
than reaching this system. That's a browser platform rule, not an engine behavior — if the very
first press seems to do nothing, press again.

**A gamepad only ever binds to a player at the moment they join by pressing it.** There is no way
to hand a controller to an already-joined player, or to a player placed directly in a scene's
`entities:` list — give the seat its `gamepad:` in `seat_inputs:` instead (a placed seat reads
the controller with its own number by default; see the `seat_inputs:` entry fields table above). A seat that only
fills by joining **ignores its `gamepad:`**: a joiner binds only the controller that pressed the join button, and a
keyboard-triggered join binds none.

**A hot join (`JoinPlayer` or `JoinPlayerBySeat`) additionally binds the pressing pad directly to the new player** when
triggered by a gamepad (a keyboard-triggered join never inherits a pad identity from an earlier
step — the identity is reset every step it isn't freshly captured) — mirrors the
slot-assignment behavior above (step 5), but for the controller instead. This is the exact
same controller that pressed the join button, assigned immediately with no extra step of delay —
not merely a controller-number seed that gets re-resolved later. **This does not disable that
player's keyboard scheme** — gamepad and keyboard input are checked additively (`||`), never
exclusively, everywhere in this engine, so a gamepad-joined player can freely mix their join
seat's configured keys (the `seat_inputs:` entry of the seat it takes) and the bound pad (confirmed against source during implementation,
not assumed). Unplugging and replugging this controller into the **same** port later resumes this
player's gamepad input automatically — see [How a controller gets assigned to a seat](#how-a-controller-gets-assigned-to-a-seat-) above.

A full working example (gamepad join alongside the keyboard one) lives in
`assets/projects/local_coop_demo/scenes/room8.scene.ron`.

### Split-screen player HUD labels ✅

**Fully engine-automatic — no RON field to author.** Whenever a scene has real split-screen
cameras (`Vertical`/`Horizontal`/`Grid` — i.e. any camera tagged `SplitViewportSlot`), each one
automatically gets a colored "P1"/"P2"/"P3"/"P4" corner label in its own cell, top-right anchored,
that updates live as the window resizes and hides/shows correctly across a `dynamic` split's
merge/split transitions. `Shared` and single-player scenes never get a label — they have no
`SplitViewportSlot` camera to attach one to.

> **The label shows the player's seat, not the order of `entities:`.** The label reads
> each split camera's target's seat (`seat: "p2"` shows as `P2`; RON writes the lowercase name,
> the screen shows the capital letter) — it is NOT derived from the order entities appear in the scene's
> `entities:` list. Write `seat:` on every player so each one lands in the quadrant you intend
> (as every `local_coop_demo` scene does); a player without `seat:` takes the lowest free seat and the
> engine warns when that is not p1. Keep the seats contiguous (p1, p2, ...) if you want the P-number to
> match the quadrant (`ironhold validate --strict` warns about a gap, `seat_gap`): a hot-joined player takes the
> lowest free seat that has a join entry and shows it in the next free quadrant (with authored players in p1 and p3 and an
> entry for p2, the joiner shows as `P2` in the third quadrant).

> **Label color is a fixed engine palette, independent of `material:`.** The four label colors are
> hardcoded (`PLAYER_LABEL_COLORS` in `capabilities/camera.rs`) to visually match
> `local_coop_demo`'s room6 tints (`tint_blue`/`tint_pink`/`tint_dark_green`/`tint_red`), but they
> are **not** read from a player's actual `material:` field — rooms 3/4/5 use plain untinted
> models and still get colored labels. Re-tinting a player's `material` in RON does **not** move
> the label's color; the two are deliberately independent.

No other configuration exists for this feature today — no opt-out, no repositioning, no
controller-icon variant. (Engine developers: see [split-screen cameras and widgets](dev/split-screen-cameras-and-widgets.md#split-screen-player-hud-labels-pn).)

> The per-viewport **target HUD readout** (`target_hud:`, see
> [Per-player split-screen targeting](#per-player-split-screen-targeting) above) follows this exact
> same "no opt-out, no repositioning" placement precedent, anchored bottom-left instead of
> top-right so the two never collide.

### NPC behaviour (`components.npc`) ✅

Set `components.npc` on any prefab to attach NPC AI. The engine spawns a dynamic Rapier capsule body and runs the behaviour system each physics tick.

> **GLB Actor capsule size:** For `kind: Primitive` NPCs the physics capsule is sized from the primitive's `radius`/`height` parameters. For `kind: Actor` (GLB model) NPCs the capsule defaults to **0.35 m radius, 1.6 m total height**; set `collider_radius` and `collider_height` in the `npc:` block to override these for non-humanoid creatures.

Events emitted:

- `npc.player_spotted:{id}` — player entered detection range and the alerted pause has elapsed
- `npc.player_reached:{id}` — NPC is within `approach_distance` of the player
- `npc.player_lost:{id}` — player left `chase_radius`; NPC enters the Return state
- `npc.investigating:{id}` — the NPC was hit from outside its detection range and starts walking toward the attacker (it fires again if it is hit again from out of sight)
- `npc.investigation_failed:{id}` — the investigation ended without the NPC spotting a player: `investigate_timeout_secs` ran out, or it reached the attacker's last-known position

**Hidden NPCs.** An NPC hidden with `SetEntityVisible(visible: false)` stands still and ignores the hits, `npc.dead` and `npc.revive` signals sent to it while hidden; NPCs still detect a player who is hidden this way. See the `SetEntityVisible` row under Actions for the trap (a hidden NPC cannot leave its attack state). An NPC whose model is still loading is not hidden in this sense: it acts at once, and on a slow load it can miss its first `npc.player_reached`.

**Reacting to hits.** Emit `EmitEvent("entity.attacked:{target}")` from a skill slot's `do_actions`, next to the `ModifyStat` (see `3rd_person_game_demo`). An NPC with `on_player_near: Chase` or `Interact` that is hit while outside its detection range goes to the Investigating state; `Flee` and `Alert` NPCs ignore it. The event does not say who hit the NPC, so in co-op the NPC walks toward the player standing nearest to it when the hit lands, which is not necessarily the shooter (at exactly equal distances the lower seat wins (p1 before p2), here and when an NPC picks which player to detect: [When two things tie](30_runtime_events_and_logic.md#when-two-things-tie)).

**`NpcDef` fields** (`components.npc`):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `faction` | `NpcFaction` | — | `Friendly`, `Hostile`, or `Neutral` |
| `on_player_near` | `NpcOnPlayerNear` | — | `Chase`, `Interact`, `Flee`, or `Alert` |
| `detection_radius` | `f32` | — | Metres inside which the NPC enters the Alerted state |
| `chase_radius` | `f32` | — | Metres beyond which the NPC gives up and returns to patrol |
| `fov_degrees` | `Option<f32>` | `None` (360°) | Half-angle forward cone in degrees; `None` = no blind spot |
| `requires_los` | `bool` | `false` | Rapier ray cast must confirm unobstructed line of sight before detecting the player |
| `approach_distance` | `f32` | `2.0` | Stop approaching at this distance (interact / attack range) |
| `patrol_speed` | `f32` | `2.0` | m/s while walking the patrol route or returning to origin |
| `chase_speed` | `f32` | `4.5` | m/s while chasing or fleeing |
| `patrol_waypoints` | `Vec<(f32,f32,f32)>` | `[]` | Offsets relative to spawn position; empty = idle in place |
| `eye_height` | `f32` | `0.9` | Metres above the entity origin used for LOS ray origin (tune for short/tall NPCs) |
| `alerted_duration` | `f32` | `0.3` | Seconds the NPC pauses in the Alerted state before acting |
| `drag` | `f32` | `0.8` | Velocity decay multiplier per physics tick when not actively moving (0 = instant stop, 1 = no decay) |
| `waypoint_reach_radius` | `f32` | `0.5` | Metres from a waypoint at which the NPC advances to the next one |
| `interact_leave_factor` | `f32` | `1.5` | Multiplier on `approach_distance` defining the leave-interact threshold (`distance > approach_distance * factor` exits Interact state) |
| `home_arrival_radius` | `f32` | `0.5` | Metres from spawn origin at which the NPC considers itself home and ends Return state |
| `linear_damping` | `f32` | `0.5` | Rapier `linear_damping` on the NPC capsule rigid body |
| `angular_damping` | `f32` | `0.5` | Rapier `angular_damping` on the NPC capsule rigid body |
| `collider_radius` | `Option<f32>` | `None` (0.35 m) | Radius of the NPC's physics capsule; tune up for large creatures (e.g. dragon) or down for small ones (e.g. imp). Omit to keep the humanoid default. |
| `collider_height` | `Option<f32>` | `None` (1.6 m) | Total height of the NPC's physics capsule; tune for creatures significantly taller or shorter than a humanoid. Omit to keep the humanoid default. |
| `investigate_timeout_secs` | `f32` | `5.0` | Seconds the NPC walks toward the player chosen as the attacker (see *Reacting to hits* above) before giving up and returning to spawn. Resets on each subsequent hit — enabling kiting. See `npc.investigating` / `npc.investigation_failed` events. |

```ron
// Hostile patrol guard — full configuration
"orc_guard": (
  kind: Actor,
  model: "orc_glb",
  components: (
    npc: (
      faction: Hostile,
      on_player_near: Chase,
      detection_radius: 8.0,
      chase_radius: 20.0,
      fov_degrees: 110.0,
      requires_los: true,
      approach_distance: 1.5,
      patrol_speed: 2.5,
      chase_speed: 5.0,
      patrol_waypoints: [
        (5.0, 0.0, 0.0),
        (5.0, 0.0, 10.0),
      ],
      // alerted_duration / drag / waypoint_reach_radius omitted — use defaults
    ),
  ),
),

// Small creature — custom physics feel and tight waypoint radius
"rat": (
  kind: Primitive,
  model: "",
  shape: Capsule3d,
  primitive: ( radius: 0.15, height: 0.3 ),
  components: (
    npc: (
      faction: Neutral,
      on_player_near: Flee,
      detection_radius: 3.0,
      chase_radius: 8.0,
      eye_height: 0.15,
      drag: 0.5,
      waypoint_reach_radius: 0.2,
    ),
  ),
),
```

### Primitive shapes ✅

When `kind: Primitive`, no GLB model is loaded. Instead the runtime generates a procedural Bevy mesh from the `shape` field and the optional `primitive` parameters block. The `model` field must be `""` (empty string) for primitive prefabs.

**Supported `PrimitiveShapeKind` variants:**

| `shape` value | Shape | Key dimension fields |
|---|---|---|
| `Cuboid` | Box | `size: (x, y, z)` |
| `Sphere` | Sphere | `radius` |
| `Cylinder` | Cylinder | `radius`, `height` |
| `Capsule3d` | Capsule | `radius`, `height` (used as half_length) |
| `Cone` | Cone | `radius`, `height` |
| `Torus` | Torus / donut | `radius` (outer), `radius_top` (inner) |
| `ConicalFrustum` | Truncated cone | `radius` (bottom), `radius_top` (top), `height` |
| `Plane` | Flat plane | `size: (x, _, z)` (Y ignored) |

> **Physics collider support:** `Cuboid`, `Sphere`, `Cylinder`, and `Capsule3d` support physics/sensor colliders. `Cone`, `Torus`, `ConicalFrustum`, and `Plane` are visual-only — `physics: true` / `sensor: true` is ignored for these shapes.

**`PrimitiveParams` fields** (all optional — defaults apply when omitted):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `size` | `Option<(f32,f32,f32)>` | `(3,3,3)` | Cuboid XYZ extents |
| `radius` | `Option<f32>` | shape-specific | Sphere/Cylinder/Capsule/Cone/Torus outer/Frustum bottom |
| `radius_top` | `Option<f32>` | shape-specific | ConicalFrustum top radius; Torus inner radius |
| `height` | `Option<f32>` | shape-specific | Cylinder/Capsule/Cone/ConicalFrustum height |
| `color` | `Option<(f32,f32,f32)>` | project default | Linear sRGB. Priority: this field → `primitive_default_color` in project → grey `(0.7,0.7,0.7)` |
| `roughness` | `Option<f32>` | `0.5` | PBR perceptual roughness (0 = mirror, 1 = fully rough) |
| `metallic` | `Option<f32>` | `0.0` | PBR metallic factor (0 = dielectric, 1 = full metal) |
| `physics` | `bool` | `false` | Spawn a static `RigidBody::Fixed` Rapier collider (supported: Cuboid, Sphere, Cylinder) |
| `sensor` | `bool` | `false` | Spawn a ghost `Sensor` collider that fires `GameEvent::Trigger` on overlap (takes precedence over `physics`; supported: same shapes). Excluded from player ground detection — can never be stood on and never suppresses grounding on the real floor beneath/near it. |

**Example:**
```ron
(
  prefabs: {
    "marker_cube": (
      kind: "primitive",
      model: "Cuboid",
      components: (),
      primitive: (
        size: (2.0, 2.0, 2.0),
        // color omitted — uses project primitive_default_color
        roughness: 0.4,
      ),
    ),
    "beacon_sphere": (
      kind: "primitive",
      model: "Sphere",
      components: (),
      primitive: (
        radius: 1.5,
        color: (0.9, 0.2, 0.2),  // red override
        roughness: 0.2,
        metallic: 0.3,
      ),
    ),
  }
)
```

### GLB prop colliders (`colliders`) ✅

To make a GLB prop solid (so the player can stand on it or bump into it), add a `colliders` list to the prefab. All shapes are combined into a single Rapier compound `RigidBody::Fixed` — one entry for simple props, multiple entries to approximate curved geometry (arches, barrels) or multi-part shapes (chest base + lid). Works identically whether the prefab is a top-level scene entity or nested inside a composite prefab; in either case the prop's collider is an independent static body.

**`ColliderDef` fields** (each entry in the `colliders` list):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `shape` | `ColliderShapeKind` | — | `Cuboid`, `Sphere`, or `Cylinder` (bare enum variant, no quotes) |
| `size` | `Option<(f32,f32,f32)>` | `(1,1,1)` | Full extents (width, height, depth) for Cuboid |
| `radius` | `Option<f32>` | `0.5` | Radius for Sphere / Cylinder |
| `height` | `Option<f32>` | `1.0` | Total height for Cylinder |
| `offset` | `(f32,f32,f32)` | `(0,0,0)` | Local-space offset of this shape from the entity origin |
| `rotation_euler_deg` | `(f32,f32,f32)` | `(0,0,0)` | Euler rotation in degrees (XYZ order) for this shape's local orientation |

```ron
// Simple single-shape prop
"barrel": (
  kind: Prop,
  model: "barrel",
  components: (),
  colliders: [
    (shape: Cylinder, radius: 0.35, height: 0.9),
  ],
),

// Multi-shape prop: chest with separate base and lid colliders
"chest_01": (
  kind: Prop,
  model: "chest_01",
  components: (tags: ["loot"]),
  colliders: [
    (shape: Cuboid, size: (0.70, 0.55, 1.00), offset: (0.0, -0.125, 0.0)),
    (shape: Cuboid, size: (0.68, 0.28, 0.98), offset: (0.0,  0.275, 0.0)),
  ],
),

// Archway approximated with three boxes — diagonal brace uses rotation_euler_deg
"archway": (
  kind: Prop,
  model: "archway",
  components: (),
  colliders: [
    (shape: Cuboid, size: (0.4, 3.0, 0.4), offset: (-1.5, 1.5, 0.0)),
    (shape: Cuboid, size: (0.4, 3.0, 0.4), offset: ( 1.5, 1.5, 0.0)),
    (shape: Cuboid, size: (3.4, 0.4, 0.4), offset: ( 0.0, 3.2, 0.0)),
    (shape: Cuboid, size: (0.3, 2.0, 0.3), offset: ( 0.0, 1.5, 0.0), rotation_euler_deg: (0.0, 0.0, 45.0)),
  ],
),
```

**For composite primitive prefabs**, child shapes that have `physics: true` in their `PrimitiveParams` automatically add a collider to that child mesh and `RigidBody::Fixed` to the parent anchor — no `colliders` field is needed on the parent `PrefabDef`.

**Nested GLB props inside a composite** use their own `PrefabDef.colliders` field independently. The parent composite anchor gets `RigidBody::Fixed` only from inline primitive children that have `physics: true`; nested GLB props build their own separate static body. In practice both are `Fixed`, so the player interacts with each surface correctly.

### Composite prefabs (`children`) ✅

A primitive prefab with a non-empty `children` list spawns multiple child meshes under a single parent entity. Each child is a `ChildPrimitiveDef`, which is either an **inline primitive shape** or a **nested prefab reference** — set exactly one of `shape` or `prefab` per child.

**`ChildPrimitiveDef` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `shape` | `Option<PrimitiveShapeKind>` | `None` | Inline primitive shape — write the bare variant: `Cuboid`, `Sphere`, etc. (`implicit_some` active). Leave omitted when using `prefab`. Mutually exclusive with `prefab`. |
| `primitive` | `PrimitiveParams` | defaults | Shape dimensions and colour. Only used when `shape` is set. |
| `offset` | `(f32,f32,f32)` | `(0,0,0)` | Translation offset from the parent entity's origin |
| `rotation_euler_deg` | `(f32,f32,f32)` | `(0,0,0)` | Euler rotation in degrees (XYZ order) |
| `scale` | `(f32,f32,f32)` | `(1,1,1)` | Scale for this child |
| `material` | `Option<String>` | `None` | Key into `AssetCatalog.materials` for the child's material (inline primitives only). |
| `prefab` | `Option<String>` | `None` | **Nested prefab reference** — key into `PrefabCatalog.prefabs`. Mutually exclusive with `shape`. See below. |

The `material` field accepts the same custom/standard/terrain keys as the top-level `material` field, including `Custom` materials with WGSL shaders.

### Nested prefab references ✅

A child can reference another named prefab by key instead of defining an inline shape. All three prefab kinds are supported as nested children — `kind: Primitive` (both composite and single-shape), `kind: Actor`, and `kind: Prop` (GLB meshes). Transforms compose **multiplicatively** (standard Bevy hierarchy), so rotation and scale inherit correctly at every nesting level.

```ron
"village": (
  kind: Primitive,
  model: "",
  components: (),
  children: [
    // Inline primitive
    (
      shape: Cuboid,
      material: "mat_stone_cobble",
      primitive: (size: (18.0, 0.02, 14.0)),
      offset: (0.0, 0.01, 0.0),
    ),
    // Nested composite prefab (kind: Primitive with children)
    (
      prefab: "well",
      offset: (5.0, 0.0, 0.0),
      rotation_euler_deg: (0.0, 45.0, 0.0),
    ),
    // Nested GLB prop (kind: "prop" — loads a .glb file)
    (
      prefab: "rock_deco",
      offset: (3.0, 0.0, -2.0),
      rotation_euler_deg: (0.0, 35.0, 0.0),
    ),
    // Nested single-shape primitive (kind: "primitive" with no children, just a model)
    (
      prefab: "beacon",
      offset: (-6.0, 0.0, -4.0),
    ),
  ],
),
```

**What spawns for each nested prefab kind:**

| Nested prefab `kind` | Has `children`? | Result |
|---|---|---|
| `Primitive` | yes | Anchor + all children spawned recursively |
| `Primitive` | no (single `shape`) | Anchor + one mesh child |
| `Actor` / `Prop` | — | GLB loaded via `spawn_prefab_instance`; the GLB root entity sits at the child `offset` |

**Rules and constraints:**

- `shape` and `prefab` are mutually exclusive. Setting both is a validation error.
- Every child must set exactly one of `shape` or `prefab`. Setting neither is a validation error.
- The referenced prefab key must exist in the same catalog — forward references are validated when the catalog loads.
- Circular references (`a → b → a`) are detected at validation time and rejected with an error.
- Nesting depth is capped at 8 levels in the spawner. Exceeding this logs an error and skips the deep child.
- If a nested `"actor"` / `"prop"` prefab's `model` key is missing from the asset catalog, a `load_errors` entry is emitted and the prefab is skipped — no panic.

**Transform composition (multiplicative):**

When a `well` prefab at `offset: (5, 0, 0)` has its own children (a cylinder at local `(0, 0.4, 0)` and a torus at `(0, 0.82, 0)`), those children land in the world at:
- cylinder → `village_origin + (5, 0, 0) + (0, 0.4, 0)` = `(5, 0.4, 0)` relative to village
- If the village anchor is rotated 45° around Y, all of the above rotates with it — including the well's inner parts.

**Scale inheritance caveat:**  Non-uniform scale on a parent entity (e.g., `scale: (2, 1, 1)`) combined with a rotation on a nested child causes shearing — the same limitation that applies in every 3D scene hierarchy. Keep scale uniform (or leave it at `(1, 1, 1)`) on any prefab that contains nested children.

---

### kind: Foliage ✅

A procedural foliage prefab: no GLB geometry is loaded for the canopy. Instead the engine builds leaf-card cluster meshes at scene load from the parameters below. An optional trunk GLB is loaded as a child entity. Leaf cards are camera-facing billboards (always face the player) shaded with a cel/toon lighting model.

```ron
// Minimal foliage — bush with no trunk
"my_bush": (
    kind: Foliage,
    foliage: (
        clusters: (
            count: 5,
            emitter_radius: 0.7,
            leaves_per_cluster: 20,
            leaf_scale_min: 0.25,
            leaf_scale_max: 0.45,
        ),
        material: (
            leaf_texture: "textures/foliage/leaf_brush_01",
            color_highlight: (0.38, 0.65, 0.20),
            color_midtone:   (0.22, 0.48, 0.10),
            color_shadow:    (0.08, 0.25, 0.04),
            toon_bands: 3,
            ao_intensity: 0.4,
        ),
    ),
),

// Full tree with trunk
"oak_tree": (
    kind: Foliage,
    foliage: (
        trunk: "models/plants/trunk_with_branches_01",
        clusters: (
            count: 7,
            emitter_radius: 1.6,
            leaves_per_cluster: 28,
            leaf_scale_min: 0.35,
            leaf_scale_max: 0.65,
            height_bias: 0.75,
            seed: 42,
        ),
        material: (
            leaf_texture: "textures/foliage/leaf_brush_01",
            color_highlight: (0.45, 0.72, 0.25),
            color_midtone:   (0.28, 0.55, 0.15),
            color_shadow:    (0.10, 0.30, 0.06),
            toon_bands: 3,
            ao_intensity: 0.45,
        ),
    ),
),
```

**`FoliageDef` fields:**

| Field | Type | Default | Description |
|---|---|---|---|
| `trunk` | `Option<String>` | `None` | Asset catalog model key for the trunk GLB. Omit for bushes or pure foliage. |
| `clusters` | `FoliageClustersDef` | see below | Controls how many clusters spawn and how leaf cards are sized. |
| `material` | `FoliageMaterialDef` | see below | Leaf card texture and toon shading colours. |
| `cast_shadows` | `bool` | `true` | `true` = alpha-clipped depth prepass produces leaf-shaped shadows. `false` = `NotShadowCaster` inserted — no shadows at all (cheaper; useful for dense bushes). |

**`FoliageClustersDef` fields:**

| Field | Type | Default | Description |
|---|---|---|---|
| `count` | `u32` | `6` | Number of foliage clusters to spawn. |
| `emitter_radius` | `f32` | `1.2` | Crown radius in metres — how far apart clusters are spread (not a particle emitter). |
| `crown_height` | `f32` | `0.0` | Lifts the emitter sphere above the entity origin, in metres. Set this to roughly where the trunk meets the branches. Bushes use `0.0`; trees typically need `1.5`–`2.5`. |
| `leaves_per_cluster` | `u32` | `24` | Number of leaf cards baked into each cluster mesh. Must be > 0. |
| `leaf_scale_min` | `f32` | `0.3` | Minimum leaf card size in metres. |
| `leaf_scale_max` | `f32` | `0.6` | Maximum leaf card size in metres. Cards are randomly sized between min and max. |
| `height_bias` | `f32` | `0.7` | Biases cluster placement toward the top of the sphere. `0.0` = full sphere (clusters appear below the trunk base); `1.0` = upper hemisphere only. `0.7` is a good default for trees; `0.5` works well for bushes. |
| `seed` | `u32` | `0` | Rotates the Fibonacci placement pattern. Two trees of the same prefab with different `seed` values will have different cluster arrangements. Change the seed to get a different silhouette. |

**`FoliageMaterialDef` fields:**

| Field | Type | Description |
|---|---|---|
| `leaf_texture` | `String` | Asset catalog texture key. Must be an **RGBA PNG** where the leaf shapes are opaque and the background is transparent (alpha = 0). RGB images have no transparency and render as solid rectangles. |
| `color_highlight` | `(f32, f32, f32)` | RGB colour for the brightest lit areas (facing the sun). Linear sRGB 0–1. Note: **RGB, not RGBA** — no alpha component. |
| `color_midtone` | `(f32, f32, f32)` | RGB colour for the mid-tone transition zone. |
| `color_shadow` | `(f32, f32, f32)` | RGB colour for the darkest shadowed areas (facing away from the sun). |
| `toon_bands` | `u8` | Number of discrete shading bands. **Must be 2, 3, or 4.** 3 is the standard anime look; 2 is more graphic; 4 adds a subtle extra highlight band. |
| `ao_intensity` | `f32` | How much ambient occlusion darkens the shadow side. `0.0` = no AO; `1.0` = maximum darkening. Values around `0.4`–`0.5` look natural. |

> **Validation:** the engine rejects a Foliage prefab at load time if `leaf_texture` is empty, `leaves_per_cluster` is 0, or `toon_bands` is outside 2–4.

See `assets/projects/foliage_demo/` for a working demo with oak trees, autumn trees, and bushes.

---

## `prefabs/animation/*.ron` — AnimationPolicy ✅

Defines the locomotion clips and override animations for a character type.

> **GLB animation requirement** — Bevy creates an `AnimationPlayer` on a GLTF scene root only
> when the GLB contains at least one animation clip. Every character model GLB **must** include
> at least one embedded clip (typically `Idle_Loop`). Without it, `animation_sources` retargeting
> silently does nothing — the character will load visually but will never animate.

> **Reserved override IDs — `jump_enter` / `jump_exit`.** `player_movement_system` fires these
> two override IDs automatically on every jump takeoff/landing, for **every** player prefab,
> regardless of policy. If your policy has no `overrides` entry for one of them, the resolver
> falls through to treating the ID as a literal glTF clip name, doesn't find it, and logs a
> `WARN ... falling back to idle` — harmless, but noisy console spam on every jump. A minimal
> locomotion-only policy (no combat/emotes) still needs these two overrides; see
> `assets/projects/local_coop_demo/prefabs/animation/player_locomotion.ron` for the smallest
> working example (just `jump_enter`/`jump_exit`, nothing else).

```ron
(
    default_transition_ms: 150,

    // Extra GLB catalog keys whose clips are merged into this character's animation graph.
    // A clip referenced in `clips:` or `overrides[].clip` must come from a GLB listed here,
    // or it silently won't play. The model GLB is always included automatically.
    // Last source wins on duplicate clip names. See player_policy_human.ron for a live example.
    animation_sources: [
        "anim_locomotion",
        "anim_melee",
        "anim_magic",
    ],

    base: (
        idle:      "Idle_Loop",
        walk:      "Walk_Loop",
        run:       "Sprint_Loop",
        jump_loop: "Jump_Loop",
    ),

    clips: {
        "dance": "Dance_Loop",   // semantic alias → glTF clip name
        "sit":   "Sitting_Idle_Loop",
    },

    overrides: [
        (
            id: "dance",
            clip: "Dance_Loop",
            priority: 50,
            looping: true,
            cancel_on_move: true,
            stop_action: "stop_dance",
        ),
        (
            id: "attack_light",   // semantic override id — use this in PlayAnimationOn(clip: "attack_light")
            clip: "Sword_Regular_A",  // exact glTF clip name from one of the animation_sources
            priority: 100,
            looping: false,
            duration: 0.4,
            cancel_on_move: false,
        ),
        (
            id: "attack_magic",
            clip: "Two-hand Blast",
            priority: 100,
            looping: false,
            duration: 0.5,
            cancel_on_move: false,
        ),
    ],
)
```

**Adding a new combat animation (step-by-step):**

1. Add the animation GLB to `assets.ron` as a catalog key: `"anim_magic": ( path: "shared/models/characters/character-animations/magic.glb#Scene0" )`
2. Add the catalog key to `animation_sources` in the character's `.ron` policy file
3. Add an `overrides` entry with a semantic `id` and the exact glTF clip name (check with `ironhold inspect glb <path>`)
4. Reference the semantic `id` in action RON: `PlayAnimationOn(target: "player_01", clip: "attack_magic")`

**`PlayAnimationOn(clip:)` resolution order:** override `id` → `clips:` alias → raw glTF clip name. The `clip:` argument is matched first against `overrides[].id`, then against `clips:` keys, then as a literal glTF animation name. Always use an override `id` for one-shot skills — only overrides support `duration` and `cancel_on_move`.

**AnimationOverrideDef fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | `String` | — | Semantic ID used by `PlayAnimation("<id>")` |
| `clip` | `String` | — | glTF animation clip name |
| `priority` | `i32` | `0` | Higher priority wins |
| `looping` | `bool` | `true` | Whether to loop |
| `cancel_on_move` | `bool` | `false` | Cancel this override when the player moves |
| `stop_action` | `Option<String>` | — | `PlayAnimation` ID that cancels this override |
| `duration` | `Option<f32>` | — | Auto-expire after N seconds (one-shots). Omit to hold the last frame indefinitely. |
| `transition_ms` | `Option<u64>` | — | Per-override blend duration; overrides `default_transition_ms` |

> **Death-pose pattern** — to keep an NPC frozen in its death pose until it respawns, omit `duration` and set `stop_action` to the clip ID that fires on respawn. With `looping: false` and no `duration`, the override plays once and holds the final frame forever. The `stop_action` clip cancels it when the revive happens:
>
> ```ron
> // spider_policy.ron — death override holds pose until "npc_revive" is played
> (
>     id: "death",
>     clip: "Death",
>     priority: 150,
>     looping: false,
>     cancel_on_move: false,
>     stop_action: "npc_revive",
> ),
> ```
>
> ```ron
> // enemy_spider.behavior.ron — "alive" entry_actions clear the death pose on respawn
> entry_actions: [
>     PlayAnimationOn(target: "{self}", clip: "npc_revive"),
>     EmitEvent("npc.revive:{self}"),
>     SetEntityVisible(entity: "{self}", visible: true),
>     ...
> ],
> ```
>
> The `"npc_revive"` clip does not need to exist in the GLB — if it resolves to nothing, the animation system simply clears the override with no visual transition, which is the intended result for an instant-revive effect.

> **Spawn-already-posed pattern** — the death-pose pattern above is for an entity that's *already
> playing* the clip and will later revive. A different, common need is spawning an entity
> **already at a specific point in a clip**, with no live playthrough at all — e.g. a lootable
> corpse prop that should appear already lying dead, not stand in bind pose and then play a
> multi-second death animation the player already watched on the original monster. Use
> `PlayAnimationOn`'s `start_at_fraction`/`freeze` fields for this:
>
> ```ron
> // lootable_corpse.behavior.ron — "fresh" state entry_actions
> PlayAnimationOn(target: "{self}", clip: "death", start_at_fraction: 1.0, freeze: true),
> ```
>
> `start_at_fraction: 1.0` seeks straight to the final frame instead of playing from `0.0`;
> `freeze: true` holds it there instead of letting playback continue (which would matter for a
> looping clip, or for a one-shot clip started mid-way rather than at its very end). `freeze:
> true` with no `start_at_fraction` at all is also valid — it holds the clip's first frame (`0.0`)
> rather than doing nothing. Any fraction in `[0.0, 1.0]` works, not just `1.0` — this is a
> general animation-scrubbing primitive, not a death-pose-specific one; see the
> `dynamic_animation_control` example project for a full fraction/freeze/continue matrix.
> `ironhold_cli validate` rejects a `start_at_fraction` outside `[0.0, 1.0]` outright (it's a
> fraction of the clip's duration, not seconds — a value like `1.5` is almost certainly a typo,
> not an intentional out-of-range seek). If a bad value does reach the runtime anyway (e.g.
> `validate` was never run), it's clamped into `[0.0, 1.0]` with a warning rather than ignored —
> so `1.5` behaves as `1.0` at runtime, but is a hard validate error at design time.
>
> To resume a frozen clip, re-issue `PlayAnimationOn` with an explicit `start_at_fraction` and
> `freeze: false` — `freeze: false` alone, with no fraction, does not restart playback on its own
> if the clip is already current (the resolver only replays on a genuine clip change or an
> explicit seek).
>
> If the resolved override also has its own `duration: Some(_)` (see `AnimationOverrideDef`
> below), that timer still auto-expires on schedule regardless of `freeze` — the override clears
> and playback falls back to the base/idle clip. `freeze` does not cancel or extend an override's
> own expiry.
>
> A corpse prop needs its own `animation_policy` pointing at a **corpse-specific** policy file
> (not the live monster's full one) with `base.idle`/`walk`/`run`/`jump_loop` all set to the death
> clip — see `corpse_policy_zombie.ron` for the pattern. This means any resolver fallback (no
> active override, a clip missing from the graph, etc.) lands back on the death pose instead of a
> standing idle loop, which would be a strictly worse degraded state for something meant to look
> dead.

---

## Actions reference ✅

The full set of actions any `state_machine.ron` binding's (or a behavior/dialogue file's) `do_actions` can use. See `logic/state_machine.ron` below for how events map to these actions — flat `global_on` bindings first, states/transitions once you need modes.

**Event name format:** `"<domain>.<event_type>:<payload>"`. Available event names:

| Event name | Source |
|-----------|--------|
| `ui.button_pressed:<trigger>` | `UiEvent` — UI button or key binding; `<trigger>` is the button's `action` field with the `"ui."` prefix stripped |
| `<name>` (as-is) | `GameEvent::Trigger(name)` — gameplay capability (e.g. `"entity.collected:coin_01"`); the string is the full rule key, no prefix added |
| `scene.requested:<stem>` | Scene load initiated |
| `scene.loaded:<stem>` | RON asset deserialized; entities not yet spawned |
| `scene.ready:<stem>` | All entities spawned |
| `scene.unloading:<stem>` | Before a full scene replace |

`<stem>` is the filename without `.scene.ron` (e.g. `"main"` for `scenes/main.scene.ron`).

`GameEvent` naming convention: `"<category>.<verb>:<id>"` — e.g. `"entity.collected:coin_01"`, `"zone.entered:checkpoint_1"`.

**Available actions:**

**Syntax:** an action shown with named fields (`ModifyStat(key: ..., delta: ...)`) must be written with named fields, and an action shown positionally (`SetVariable("score", "0")`, `IncrementVariable("score", 1)`) must be written positionally. Named fields on a positional action (`SetVariable(key: "score", value: "0")`) are a RON parse error.

**Typos in action fields are now hard errors.** Every `Action` rejects field names it doesn't
recognise. Writing `start_at_fracton` instead of `start_at_fraction` no longer silently does
nothing — it stops the **whole file** from loading. This applies wherever `Action`s are authored:
`state_machine.ron`, `.behavior.ron` files, dialogue choices' `do_actions`, `scenes/*.scene.ron`
UI button and action-bar slot `do_actions`, and `prefabs/prefabs.ron`. What happens next depends on
the file:

- `logic/state_machine.ron` and the other catalogs the `.project.ron` names (asset, prefab, stats,
  items, model fixes): the game stops on an **error screen** that names the file, the line and
  column and the parser message (see
  [The error screen](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)). The game
  does not run without them.
- a `.behavior.ron` file: that entity never runs its behavior at all, and the browser console
  (F12) has the error.
- a `.dialogue.ron` file: the file is ignored and the console has the error.
- a scene: one that a `LoadScene` action loads and that cannot be loaded stops the game on the error screen too (see [The error screen](15_authoring_tools.md#the-error-screen-project-file-and-catalogs)); a scene file the game never loads is not read at all, so run `ironhold validate`.

The error screen and the console message name the file, the line, the action, and the fields
that action actually accepts. The console prints the whole message:

```
Failed to load asset 'projects/my_game/logic/state_machine.ron' with asset loader
'...ImplicitRonLoader<StateMachineAsset>': RON parse error: 34:41: Unexpected field
named `start_at_fracton` in `PlayAnimationOn`, expected one of `target`, `clip`,
`start_at_fraction`, or `freeze` instead
```

The error screen shows the same position and parser message as `line 34, col 41: Unexpected field named
...`, but it cuts a message after 200 characters (`...`), so only the console (or `ironhold validate`) lists
every accepted field of a long one.

To catch these before you run the game, use `ironhold validate <project_dir>` or
`ironhold watch <project_dir>` (see `docs/15_authoring_tools.md`) — same message, same line and
column.

| Action | Description |
|--------|-------------|
| `LoadScene("path")` | Load a `.scene.ron` file relative to the project root. `ironhold_cli validate` checks this path exists on disk (same for `LoadSceneOverlay`/`PreloadScene`/`ToggleOverlay` below, and for the project's own `initial_scene`). A Replace-mode load also **releases a designer pause** (`PauseGame`), so a Retry button in a paused state never boots the new scene frozen |
| `LoadSceneOverlay("path")` | Load a `.scene.ron` as an overlay on top of the current scene (e.g. a menu; it does **not** pause the game, add `PauseGame` to the state's `entry_actions` for that) without unloading it; only the UI section spawns, tagged `OverlayEntity`; a transparent full-screen backdrop blocks clicks through to the base scene |
| `UnloadOverlay` | Remove all `OverlayEntity` entities (dismiss the current overlay) |
| `ToggleOverlay("path")` | If an overlay is active, unload it; otherwise load `path` as an overlay. Use for an ESC-style toggle bound to one key/button |
| `Spawn { prefab, id, position, spawn_point, yaw_deg, at_entity, seat }` | Enqueue a prefab spawn (max 2 per 1/64 s step, up to 128 per second on every machine; a `"player"`-tagged prefab takes the seat named by `seat:` (`"p1"` to `"p4"`), p1 when it is left out, and the spawn is **refused with a warning** if that seat is already filled by a live, queued or reserved player: `Despawn` the old player first, or give the spawn another seat. A `seat:` on a prefab that is not a player is an `ironhold validate` error and is ignored at run time. See [Players and seats](#players-and-seats)); `id` auto-generated if omitted (`{prefab}_{counter}`, which sorts like any id: see [When two things tie](30_runtime_events_and_logic.md#when-two-things-tie)); supports `{self}`/`{target}` substitution (`{target}` is not resolved inside a dialogue choice's `do_actions` yet; `{self}` is) plus `{new_id}` — a fresh, monotonically increasing counter value resolved at spawn time (e.g. `id: "{self}_corpse_{new_id}"` avoids reusing the same id per spawn even when `{self}` repeats). `{new_id}` only guarantees no collision against other `{new_id}`/auto-generated ids — it can still collide with a hand-authored literal id of the same shape, and an id built with it can't be referenced by another RON file afterward (only via that entity's own `{self}`, or `{target}`). A `warn!` fires if the resolved id collides with an already-registered one, or if it still contains an unresolved `{...}` token. Resets on `LoadScene`, same as the auto-generated fallback — safe since no spawned entity survives a scene transition anyway. `spawn_point` looks up a scene-defined named point; `yaw_deg` rotates around Y axis; `at_entity: "id"` spawns using a live entity's full current transform — position, rotation, **and scale** (resolved via `SpawnRegistry` → `GlobalTransform::compute_transform()`, same registry lookup `SpawnEffect`'s `entity` field uses) — takes precedence over `position`/`spawn_point` for position and over `yaw_deg` for rotation, supports `{self}`/`{target}`, and **skips the spawn with a warning** (never falls back to the origin) if the named entity can't be resolved and no `position`/`spawn_point` was also given |
| `PreloadPrefab("key")` | Load a prefab's GLB early and cache the handle; fire on `scene.ready` to eliminate the first-spawn WASM decode stall |
| `PreloadGlb("key")` | Load a **model catalog** GLB (from `assets.ron` `models:`) early — use for animation-source GLBs that have no prefab entry. The full GLTF including all clips is decoded and cached; the handle is kept alive in `PreloadedGlbHandles` until the next scene load. Validates that the key exists in `assets.ron` |
| `Despawn("id")` | Remove a previously spawned entity by its spawn ID |
| `SetDespawnTimer(entity: "id", delay_secs: f32)` | Arm a self-contained despawn on the named entity — after `delay_secs` of game time (frozen while the game is paused) it despawns automatically, no paired event/`on:` handler needed. Re-arming (calling it again on the same entity) overwrites the previous countdown rather than stacking. Uses `{self}`/`{target}` substitution. Prefer this over `EmitEventAfterDelay` + a `Despawn` reacting to a global string event for any timer whose derived spawn id might later be reused by an unrelated entity — the timer lives on the entity itself, so it's inert once that entity is gone and can never affect a different entity that later reuses the same id. |
| `PlayAnimation("id")` | Broadcast an animation to **all** animated entities. Use for global emotes (dance). Resolves via AnimationPolicy — see override `id` / `clips:` alias / raw clip name order above |
| `PlayAnimationOn(target: "id", clip: "name", start_at_fraction: f32, freeze: bool)` | Play an animation on a **specific** spawned entity by spawn ID. Use this from skill-bar `do_actions`, FSM rules, and behavior files whenever you want to target one entity. `{self}` / `{target}` substitution applies in `target`. Clip resolves via the entity's AnimationPolicy (override `id` → `clips:` alias → raw glTF name). `start_at_fraction` (optional, `0.0`–`1.0`) seeks into the clip's duration before playback starts — `1.0` starts at the final frame; omit for the pre-existing "start at 0.0" behavior. `freeze` (optional, default `false`) pauses the clip exactly at `start_at_fraction` instead of letting it continue playing. Only available on `PlayAnimationOn`, not the broadcast `PlayAnimation` below (a tuple-form action — adding fields would break every existing call site) — target the player explicitly if you need to seek/freeze there |
| `PlaySound(key: "key")` | Play a sound by audio catalog key (`.wav`, `.ogg`, `.mp3`); warns on missing key or unsupported format; optional `volume: f32` (0.0–1.0, default 1.0) multiplies the per-entry catalog volume |
| `PlayMusicLoop(key: "key")` | Start a looping background track by audio catalog key; stops any currently playing music; optional `volume: f32` multiplies the per-entry catalog volume (in a browser it starts at the player's first click or key press, see [Sound in the browser](#sound-in-the-browser)) |
| `Log("message")` | Emit an `info!` log line |
| `Quit` | Close the game window (native build). A browser tab cannot close itself, so in the web build `Quit` does nothing except emit `app.quit_unsupported` (once per action), which a rule may bind, for example to `LoadScene` the start menu; do not run `Quit` from that rule (it would repeat). Put `requires_quit: true` on a Quit button so the web build leaves it out; `ironhold validate --strict` warns about a Quit button with neither. See [Menus on the web](30_runtime_events_and_logic.md#menus-on-the-web) |
| `PreloadScene("path")` | Warm the asset cache for a `.scene.ron` before it is needed |
| `EmitEvent("name")` | Fire a `GameEvent::Trigger(name)` other bindings/transitions can react to. The idiomatic way to drive a state change — see [`logic/state_machine.ron`](#logicstate_machineron--statemachineasset-) below for the recipe. `{self}` substituted in behavior files. |
| `SetVariable("key", "value")` | Write a named string variable into `GameVariables`; readable by data-bound UI labels |
| `IncrementVariable("key", i32)` | Parse the variable as `i32` and add the delta; missing or unparseable values default to `0` |
| `ModifyStat(key: "key", delta: f32)` | Add `delta` to a stat and clamp. **Dot-routing:** `"spawn_id.stat_name"` targets that entity's `StatMap`; no dot targets global `LoadedStats`. In behavior files, `{self}` in `key` is substituted with the entity's spawn ID. |
| `SetStat(key: "key", value: f32)` | Set a stat to an absolute value and clamp. Same dot-routing and `{self}` substitution as `ModifyStat`. |
| `ClearInventory` | Empty the player's bag. Emits no event. Keeps stats (including gold), action bar assignments and chests. Use it in the run-start rule; see [A fresh run](30_runtime_events_and_logic.md#starting-a-fresh-run). |
| `ShowDamagePopup(entity: "id", amount: f32)` | Spawns a floating `+N` / `-N` label above the entity with the given spawn ID. Positive amounts show in heal colour, negative in damage colour. Uses `{self}` substitution in behavior files. Style (font size, duration, colours) is set via `damage_popup_style` in `.project.ron`. In split-screen scenes it appears in every viewport that can see the entity. |
| `ShowFloatingText(entity: "id", text: "msg")` | Spawns a floating text label above the entity with the given spawn ID. Rises and fades using the same animation as `ShowDamagePopup`. Colour is warm yellow; use `ShowDamagePopup` for numeric health feedback. Uses `{self}` and `{target}` substitution. Optional `offset: (x, y, z)` overrides the default spawn height set by `damage_popup_style.spawn_offset` — useful when multiple floating texts fire at the same time and would otherwise overlap. Example: `ShowFloatingText(entity: "player_01", text: "You killed {self}!", offset: (0.0, -0.02, 0.0))` In split-screen scenes it appears in every viewport that can see the entity. |
| `SetEntityVisible(entity: "id", visible: bool)` | Shows (`true`) or hides (`false`) a spawned entity by its spawn ID. The entity stays in the ECS — colliders and behavior FSM keep running. World-space labels tracking that entity (stat bar, stat label, and per-entity `label:`) auto-hide automatically — all three spawn as the same underlying `WorldLabel` component, which hides whenever its tracked entity is not shown (hidden by this action, or still loading). A hidden entity is also skipped by the interact key (it no longer answers F; a press with only hidden interactables in range is a `player.attack_missed`), by Tab, click and crosshair targeting (a target held on it clears), and an NPC hidden this way stands still and stops reacting: the hits, `npc.dead` and `npc.revive` signals sent to it while it is hidden are dropped (not kept for later), though its `.behavior.ron` keeps running. It stays hidden when its model finishes loading. `visible: true` shows the entity at once, even if its model is still loading (it may flash in its rest pose). **Scope:** colliders, `trigger_zone`s, collectibles and an NPC's detection of a hidden player ignore it. **Trap:** a hidden NPC cannot emit `npc.player_lost`, so a behaviour sitting in an attack state keeps running its repeating actions (a zombie keeps hurting the player from an invisible, frozen body), and a death or revive sent while it is hidden is lost. Hide an NPC only after its death has taken effect, and show it in the same entry list that emits `npc.revive:{self}` (as the shipped monsters' `alive` entries do). Uses `{self}` in behavior files. For `ui:` nodes use [`SetUiVisible`](#setuivisible). |
| `SetUiVisible(id: "ui_id", visible: bool)` | Shows (`true`) or hides (`false`) a scene `ui:` node by its `id`; a `Group` hides its whole subtree and its siblings close the gap. See [SetUiVisible](#setuivisible) below for start-hidden, overlays and what it cannot hide. Example: `SetUiVisible(id: "station_b", visible: false)` (`assets/projects/ui_demo`, the Hide B / Show B buttons). |
| `PauseGame` / `ResumeGame` / `TogglePause` | Hold / release / flip the simulation (physics, NPCs, the player, timers, particles, animations and gameplay input freeze; the UI, your rules and audio keep running). `PauseGame` is a **request** — `game.paused` / `game.resumed` fire only when your pause takes effect or ends. No-ops if already in that state (no counting). A Replace-mode `LoadScene` automatically resumes; overlay actions never do. Put `PauseGame` in a state's `entry_actions` and `ResumeGame` in the same state's `exit_actions`. See [Pausing the game](30_runtime_events_and_logic.md#pausing-the-game). |
| `EmitEventAfterDelay(event: "name", delay_secs: f32)` | Fires a `GameEvent::Trigger("name")` after `delay_secs` seconds (counted in 1/64 s steps, see [Timing resolution](#timing-resolution)). One-shot — fires once then is removed. Thrown away when the scene is replaced, so delayed events do not leak across scene transitions (also one queued after the `LoadScene` in the same list). Uses `{self}` substitution in behavior files. The delay is frozen while the game is paused (see [Pausing the game](30_runtime_events_and_logic.md#pausing-the-game)) but keeps counting in any other FSM state, so a rule that must catch it belongs in the top-level `global_on:`, not a state's `on:` list (a state-scoped rule silently misses an event that lands while that state is not active). A delayed event cannot be cancelled; for a per-entity despawn timer prefer `SetDespawnTimer`. |
| `SpawnEffect(key: "key", position/entity)` | Spawn a particle burst from `assets.ron effects`. Quality multiplier and budget gating are applied at spawn time. See the Particle System section. |
| `ProjectDecal(key: "key", …)` | Spawn a flat ground-projected texture quad. See the Ground Decals section. |
| `SetParticleQuality(Level)` | Set the global quality tier (`High`, `Medium`, `Low`, `Minimal`). Persists across scene transitions. Affects all subsequent `SpawnEffect` calls. |
| `SetVolume(0–100)` | Set the global audio volume (percent). Scales against the project's `max_volume` ceiling — `SetVolume(100)` equals `max_volume`. Emits `audio.volume_changed` and updates the engine-written `audio_volume_percent` variable (bind a `Label` to it for a live readout, e.g. `format: "Volume: {}%"`). |
| `ToggleMute` | Toggle muted state. Muting emits `audio.muted`; unmuting restores the previous volume and emits `audio.unmuted`. |
| `SyncAudioState` | Re-emit the current mute state (`audio.muted` or `audio.unmuted`) without changing it. Use in state `entry_actions` to initialise bound **mute** labels on first load — combine with a `global_on` bridge that maps the event to `SetVariable`. Not needed for `audio_volume_percent`, which is always present. |
| `ToggleOwnNameplate` | Toggle the local player's own nameplate visibility as a runtime preference, independent of the scene's `show_player_nameplate` default. Does not persist across scene transitions (resets to the new scene's authored default). Has no effect on NPC/prop nameplates or when the player prefab has an explicit `nameplate: Some(true)`/`Some(false)` override (that always wins). Emits `nameplate.own_shown`/`nameplate.own_hidden`. |
| `ApplyModifier(modifier_key: "key")` | Apply a named stat modifier template to its target stat. |
| `RemoveModifier(modifier_key: "key")` | Remove all active instances of a named modifier. |
| `SetTarget("spawn_id")` | Set `CurrentTarget` to the given spawn ID. Emits `target.changed:{id}` and `target.changed`. |
| `ClearTarget` | Clear `CurrentTarget`. Emits `target.cleared`. Also cleared automatically on `LoadScene`. |
| `ResetToSpawn("{self}")` | Teleport an NPC entity to its scene-placed origin and zero its velocity. Call before `SetEntityVisible(visible: true)` in respawn entry_actions so the entity appears at its spawn point instead of where it died. Warns and no-ops for non-NPC entities. `{self}` is substituted in behavior files. |
| `CameraShake(duration_secs: f32, intensity: f32, seat: Option<SeatRef>)` | Apply a procedural position shake to every active `Orbit`- or `Party`-mode camera (both split-screen's per-player cameras and a shared party camera shake correctly). `duration_secs` is the shake duration in seconds (typical range 0.2–0.8). `intensity` is the peak camera displacement in world-space metres (typical range 0.05–0.25 — scale with enemy weight: a snake might use 0.10, a heavy boss 0.25). Re-triggering while a shake is active replaces it with the new parameters. No-op (warning logged) in scenes that use a flycam instead — an orbit camera is created by a prefab tagged `"player"` (see the `player` tag description above). `seat` (v2, omit for the pre-v2 behavior: every active camera) targets the camera of the player in that seat (`"p1"` to `"p4"`, see [Players and seats](#players-and-seats)) — see the `seat` targeting table under [`camera_modes:` registry and `SetCameraMode`](#camera_modes-registry-and-setcameramode-v2-) above, which this field follows identically. Examples: `CameraShake(duration_secs: 0.4, intensity: 0.15)`, `CameraShake(duration_secs: 0.4, intensity: 0.15, seat: "p2")` |
| `SetCameraMode(mode: "preset_or_default", seat: Option<SeatRef>)` | Switch a camera's active mode at runtime (v2). `mode` is either the reserved key `"default"` (restore the camera's own scene-authored starting mode) or a key from the current scene's `camera_modes:` registry. `seat` targets the camera of the player in that seat; omitted targets every active camera. See [`camera_modes:` registry and `SetCameraMode`](#camera_modes-registry-and-setcameramode-v2-) above for the full targeting table, `transition:` blending, and validation rules. Examples: `SetCameraMode(mode: "cutscene_fixed")`, `SetCameraMode(mode: "default", seat: "p2")` |
| `StartDialogue(npc_id: "id", dialogue_path: "dialogues/npc.dialogue.ron")` | Open the `DialoguePanel` UI for the given NPC and begin playing the `.dialogue.ron` conversation. Emits `dialogue.started:{npc_id}`. Auto-fired when the player interacts with an entity that has `PrefabDef.dialogue` set; can also be fired from `state_machine.ron`. |
| `AdvanceDialogue` | Advance the current dialogue to the next node. No-op when the current node has visible choices (player must click a choice button). |
| `EndDialogue` | Close the dialogue panel immediately. Emits `dialogue.ended:{path}`. Cleared automatically on `LoadScene`. |
| `JoinPlayer` | Hot-join a new player into an already `Grid`-split local co-op scene, growing the split-screen layout live (up to `MAX_SPLIT_PLAYERS`) with no scene reload. The joiner takes the **next free open seat** (the lowest free entry of the scene's `seats:`). No-ops with a `warn!` outside a `Grid`-split scene, at the cap, or when no open seat is free. Emits `coop.player_joined` and `coop.player_joined:p3` once the player exists, then `coop.lobby_full` when nobody can join any more. See [Local co-op hot join](#local-co-op-hot-join) above. |
| `JoinPlayerBySeat("p3")` | Like `JoinPlayer`, but fills exactly that open seat (one join button per seat). Refused with a `warn!` and no event if the scene does not open the seat or it is taken. Same events as `JoinPlayer`. `ironhold validate` errors when no scene of the project opens the seat (`join_seat_not_open`). |
| `SignIn` | Start the online session defined in `backend.ron`. Answers `backend.signed_in`, `backend.sign_in_failed` or `backend.unreachable` later; `backend.status` and `backend.display_name` keep Labels up to date. With no backend it answers `backend.offline`. See [`backend.ron`](#backendron--backendconfig-). |
| `SignOut` | End the online session. Answers `backend.signed_out`. |
| `SubmitScore(leaderboard: "id", score_var: "var")` | Send the whole number held in the variable `score_var` to a leaderboard declared in `backend.ron`. Answers `score.submitted:{leaderboard}` or `score.submit_failed:{leaderboard}` (reason in `backend.last_error`). Fails rather than sending 0 if the variable is not a whole number or the leaderboard is not declared. Example: `SubmitScore(leaderboard: "best", score_var: "score")` |
| `FetchLeaderboard(leaderboard: "id", count: u32)` | Fetch the top rows of a leaderboard into the `leaderboard.<name>.*` variables. `count` is optional, `1`-`10`, default `10` (larger values are capped at 10). Answers `leaderboard.listed:{leaderboard}` or `leaderboard.list_failed:{leaderboard}`. Example: `FetchLeaderboard(leaderboard: "best", count: 5)` |
| `ListLobbies` | Ask for the open lobbies (needs `Lobbies` in `features`). Writes `lobby.count` and `lobby.<n>.*` (n = 1-10), then answers `lobby.listed`, one `lobby.row_filled:<n>` / `lobby.row_empty:<n>` per row (n = 1-10) and `lobby.list_empty` when there is nothing; or `lobby.list_failed` then `lobby.list_failed:<reason>`. A second call within 5 seconds shows the last list again without asking the server. |
| `CreateLobby(name: "Demo lobby", max_players: 4)` | Open a lobby and join it as host. `name` must be one of `lobby_names` in `backend.ron`; `max_players` is 2-8. Answers `lobby.created` or `lobby.create_failed` then `lobby.create_failed:<reason>`. |
| `JoinLobby(row: 3)` | Join the lobby in row `row` (1-10) of the last `ListLobbies`. Answers `lobby.joined` or `lobby.join_failed` then `lobby.join_failed:<reason>` (an empty row answers `no_lobby`). |
| `LeaveLobby` | Leave the current lobby (also when the game has lost track of it, for example after a page reload). Answers `lobby.left`. `SignOut` leaves too; `LoadScene` does not. |
| `StartLobby` | Host only, with at least 2 players. Marks the lobby started: answers `lobby.started` (the other members get it on their next heartbeat) or `lobby.start_failed` then `lobby.start_failed:<reason>`. |

#### `SetUiVisible` <a id="setuivisible"></a>

`SetUiVisible(id: "x", visible: false)` hides the `ui:` node whose `id:` is `"x"`; `visible: true` shows it again. A hidden node takes up no space and cannot be clicked. `id` is the UI `id:` written in the scene, not a spawn id, and `{self}`/`{target}` are not substituted.

- **Start hidden:** bind it to `scene.ready:<scene file name>`, e.g. `( event: "scene.ready:main", do_actions: [SetUiVisible(id: "hud_landscape", visible: false)] )` for `scenes/main.scene.ron`. The nodes are spawned just before that event, so a visible flash on the first frame is not expected; it has not been measured.
- **Not in the same list as `LoadScene` / `LoadSceneOverlay`:** the new scene's UI does not exist yet, so the action finds nothing and does nothing. Use the `scene.ready` binding above.
- **Overlays:** overlays do not fire `scene.ready`, so an overlay node cannot be started hidden yet; keep optional parts in the base scene or show them from a button.
- **Every matching node:** if a base scene and an open overlay both have a node with the same `id` (say `title`), both are hidden. Prefix overlay ids (`pause_title`) to keep them apart.
- **No match is fine:** an `id` that is not in the currently loaded scene or overlay does nothing (`global_on` rules are project-wide). `ironhold validate` still errors if the id exists in no scene or overlay at all, which catches typos. It also errors on an empty id.
- **Resets on `LoadScene`:** a reloaded scene, or an overlay you reopen, comes back fully visible.
- **A hidden button's action can still fire** from a `scene_key_bindings` / `global_key_bindings` entry that emits the same `ui.button_pressed:<trigger>`; hiding only stops clicks.
- **Cannot hide panels or the `ActionBar`:** dialogue, inventory, shop and container panels open and close with their own actions (`StartDialogue`, `OpenInventory`, ...), and an `ActionBar`'s keys would keep firing while hidden. `validate` rejects a target that is, or contains, one of them. An `ActionBar` cannot be hidden at runtime yet.
- **Not a toggle:** use two bound events (or buttons), one `visible: true` and one `visible: false`.

---

## `dialogues/*.dialogue.ron` — DialogueDef ✅

Defines a branching NPC conversation tree. File extension must be `.dialogue.ron`.
Reference from a `PrefabDef` via the `dialogue` field (project-relative path); pair with `interactable` so the player can trigger the conversation.

**Fields:**

| Field | Type | Description |
|---|---|---|
| `schema_version` | `u32` | Must be `1` |
| `nodes` | `Vec<DialogueNodeDef>` | Ordered list of conversation nodes |

**`DialogueNodeDef` fields:**

| Field | Type | Default | Description |
|---|---|---|---|
| `id` | `String` | required | Stable node identifier used as a `jump_to` target. Must be unique within this file — `ironhold_cli validate` enforces this (`duplicate_node_id`); a duplicate is otherwise silently unreachable by jump. |
| `speaker` | `String` | required | Display name shown in the speaker label. `{self}` is replaced with the NPC's spawn ID. |
| `portrait` | `Option<String>` | `None` | Reserved — parsed and stored but not yet rendered in v1. |
| `body` | `String` | required | Dialogue body text shown to the player. `{self}` is replaced with the NPC's spawn ID. |
| `advance_delay_secs` | `Option<f32>` | `None` | When set and the node has **no choices**, auto-advances after this many seconds. Ignored when choices are present. |
| `choices` | `Vec<DialogueChoiceDef>` | `[]` | Player response buttons. Empty = auto-advance node (waits for `advance_delay_secs` or an `AdvanceDialogue` action). |

**`DialogueChoiceDef` fields:**

| Field | Type | Default | Description |
|---|---|---|---|
| `label` | `String` | required | Button text shown to the player. `{self}` is replaced with the NPC's spawn ID. |
| `condition` | `Option<DialogueCondition>` | `None` | Choice is hidden if the condition evaluates to false. |
| `do_actions` | `Vec<Action>` | `[]` | Actions queued when this choice is selected. `{self}` is substituted with the NPC's spawn ID before each action is pushed. |
| `jump_to` | `Option<String>` | `None` | Node `id` to jump to after `do_actions` fire. `None` = advance to the next node. `"__end__"` = close the dialogue. `ironhold_cli validate` checks a set `jump_to` names a real node (or `"__end__"`) — otherwise the dialogue silently closes when this choice is picked. |

**`DialogueCondition` variants:**

| Variant | Description |
|---|---|
| `HasVariable { key, value }` | Choice visible only when `GameVariables[key] == value`. |
| `VariableGte { key, min }` | Choice visible only when `GameVariables[key]` parses as `i32` and is `>= min`. |
| `StatAtLeast { stat_key, min }` | Choice visible only when the named global stat's effective value is `>= min`. `stat_key` must exist in `stats.ron` — `ironhold_cli validate` checks this; a typo silently hides the choice forever with no runtime message. |

**Pipeline events emitted:**

| Event | When |
|---|---|
| `dialogue.started:{npc_id}` | `StartDialogue` executed — panel opened |
| `dialogue.ended:{dialogue_path}` | `EndDialogue` executed or dialogue closed — panel hidden |

**Example:**

```ron
// dialogues/npc_intro.dialogue.ron
(
    schema_version: 1,
    nodes: [
        (
            id: "greeting",
            speaker: "Guard",
            body: "Hail, traveller! The undead are restless — stay sharp.",
            choices: [
                ( label: "Tell me more.", jump_to: "lore" ),
                ( label: "Any reward?",   jump_to: "reward" ),
                ( label: "Thanks.",       jump_to: "__end__" ),
            ],
        ),
        (
            id: "lore",
            speaker: "Guard",
            body: "A sorcerer was spotted near the northern ruins three nights ago.",
            choices: [
                ( label: "I'll investigate.",
                  do_actions: [ SetVariable("quest_ruins", "accepted") ],
                  jump_to: "accepted" ),
                ( label: "Good luck.", jump_to: "__end__" ),
            ],
        ),
        (
            id: "reward",
            speaker: "Guard",
            body: "The elder offers gold for proof the sorcerer has been dealt with.",
            // condition: only shows if the quest isn't already accepted
            choices: [
                ( label: "Consider it done.",
                  condition: HasVariable(key: "quest_ruins", value: ""),
                  do_actions: [ SetVariable("quest_ruins", "accepted") ],
                  jump_to: "accepted" ),
                ( label: "I'll think about it.", jump_to: "__end__" ),
            ],
        ),
        (
            id: "accepted",
            speaker: "Guard",
            body: "Good luck, warrior. The ruins lie north-east, past the stone bridge.",
            advance_delay_secs: 3.0,  // auto-closes after 3 s; no choices needed
        ),
    ],
)
```

**Wiring in `prefabs/prefabs.ron`:**

```ron
"guard_npc": (
    kind: Actor,
    model: "character_male",
    interactable: ( radius: 3.0, hint_text: "Talk" ),
    dialogue: "dialogues/npc_intro.dialogue.ron",
),
```

**Placing the panel in `scenes/main.scene.ron`:**

```ron
ui: [
    DialoguePanel((
        id: "npc_dialogue_panel",
        position: (16.0, 440.0),
        size: (1220.0, 200.0),
        background_color: (0.04, 0.04, 0.07, 0.93),
        speaker_font_size: 18.0,
        body_font_size: 15.0,
        choice_font_size: 13.0,
    )),
],
```

The panel is `Visibility::Hidden` at spawn (`initially_hidden: true` is the default). It becomes visible when `StartDialogue` is processed and returns to hidden on `EndDialogue` or `LoadScene`.

**Reacting to dialogue events in `state_machine.ron`:**

```ron
( event: "dialogue.started:npc_guard_01", do_actions: [ SetVariable("talking_to_guard", "true") ] ),
( event: "dialogue.ended:dialogues/npc_intro.dialogue.ron", do_actions: [ SetVariable("talking_to_guard", "") ] ),
```

---

## `overrides/model_fixes.ron` — ModelFixesAsset ✅

Per-asset transform corrections applied to every spawned instance of a model. Use to fix off-centre pivots, wrong-axis imports, or scale mismatches.

```ron
(
    schema_version: 2,
    model_fixes: {
        "shared/models/character-01.glb#Scene0": (
            pivot_offset: (0.0, 0.0, 0.0),
            rotation_deg: (0.0, 180.0, 0.0),
            scale: (1.0, 1.0, 1.0),
        ),
    },
)
```

**TransformFix fields** (all optional, sane defaults):

| Field | Default | Description |
|-------|---------|-------------|
| `pivot_offset` | `(0,0,0)` | Metres; applied as child local translation |
| `rotation_deg` | `(0,0,0)` | Euler degrees, order **YXZ** |
| `scale` | `(1,1,1)` | Local scale |

Instances are spawned with a parent (instance transform) + child (GLB scene). The fix is applied to the child so gameplay transforms remain clean.

**Convention — 180° Y rotation for Blender-origin character models**

Character models exported from Blender (and most other DCCs) face **+Z** by default. The engine moves characters in the **-Z** direction (Bevy's internal "forward"), so Blender-origin characters need a 180° Y flip to appear facing the right way in-game:

```ron
"shared/models/characters/character-male-01.glb#Scene0": (
    rotation_deg: (0.0, 180.0, 0.0),
),
```

This is expected and normal — nearly every character model in `shared/models/characters/` carries this fix. Props and creatures may differ (e.g. a treasure chest at 90° because it was authored facing sideways in the DCC).

---

## `logic/state_machine.ron` — StateMachineAsset ✅

Every project's game logic — set via `state_machine_path` in the project config. Start flat with
just `global_on`; add `states`/`transitions` once you need modes (menu vs. playing vs. paused). See
`docs/30_runtime_events_and_logic.md` for detailed FSM semantics, and the "Removed: rules.ron"
callout below if you're migrating an older two-dialect project.

**Top-level fields:**

| Field | Type | Description |
|-------|------|-------------|
| `schema_version` | `u32` | Must be `1` |
| `initial_state` | `String` | Starting logic state; set immediately when the asset loads |
| `states` | `Vec<FsmState>` | Named states |
| `transitions` | `Vec<FsmTransition>` | State-change triggers |
| `global_on` | `Vec<FsmEventBinding>` | Event bindings that fire from any state without changing state |

**`FsmState` fields:**

| Field | Type | Description |
|-------|------|-------------|
| `name` | `String` | State identifier |
| `entry_actions` | `Vec<Action>` | Queued when entering this state |
| `exit_actions` | `Vec<Action>` | Queued when leaving this state |
| `on` | `Vec<FsmEventBinding>` | In-state event bindings (do not change state) |

**`FsmTransition` fields:**

| Field | Type | Description |
|-------|------|-------------|
| `from` | `Option<String>` | Source state; omit to match any current state |
| `on` | `String` | Event that triggers this transition |
| `to` | `String` | Target state |

Execution order on transition: `exit_actions` of old state → state change → `entry_actions` of new state.

A `ui.button_pressed:{trigger}`-shaped `on:`/`event:` (an `FsmState.on[].event`, an `FsmTransition.on`, or `global_on[].event` — including inside a `behaviors/*.behavior.ron` file) that no button, key binding, or gamepad binding anywhere in the project can ever fire is reported by `ironhold_cli validate --strict` as `orphan_binding` — the reverse of `unreachable_trigger`.

### Removed: `rules.ron`

Before 2026-09, projects could author game logic in either of two dialects: `logic/rules.ron`
(flat event → action rules, with an optional `when: "state"` guard) or `logic/state_machine.ron`
(the FSM format above). `rules.ron` has been removed — every project now uses
`state_machine.ron` alone, flat (`global_on` only) or with `states`/`transitions`. If you're
migrating an old project, or just recognize the old syntax, this section is for you.

**Mapping table:**

| Old `rules.ron` | New `state_machine.ron` |
|---|---|
| A rule with no `when:` guard | A `global_on` entry |
| A rule with `when: "some_state"` | An entry inside `states: [ ( name: "some_state", on: [...] ) ]`'s `on:` list |
| `EnterState("some_state")` in a rule's `do_actions` | `EmitEvent("some_event")` in the `do_actions`, plus a `transitions` entry: `( from: ..., on: "some_event", to: "some_state" )` — see the worked example below for why |

**The `on:` field means three different things — this is the easiest thing to get wrong migrating
by muscle memory.** Old `rules.ron` syntax (`( on: "x", do_actions: [...] )`) produces a
plausible-looking `state_machine.ron` file that fails to parse, because in the new format:
- A **state's** `on:` is a *list of bindings*, each with its own `event:` field.
- A **transition's** `on:` is an *event-name string*.
- A **binding** itself (inside `global_on` or a state's `on:` list) uses `event:`, never `on:`.

```ron
// WRONG — old rules.ron syntax, fails to parse in state_machine.ron
( on: "ui.button_pressed:start", do_actions: [ LoadScene("scenes/main.scene.ron") ] ),

// RIGHT — as a global_on entry
( event: "ui.button_pressed:start", do_actions: [ LoadScene("scenes/main.scene.ron") ] ),
```

**Why there's no direct "set state" action.** The old `EnterState("name")` changed `LogicState`
directly from a rule's `do_actions`, without going through a transition — which meant **neither**
the old state's `exit_actions` **nor** the new state's `entry_actions` ran. That's a silent-desync
bug class: any side effect you'd expect from "entering" a state (a music swap, a UI variable
update) simply wouldn't happen if something called `EnterState` directly instead of triggering a
transition. Emitting an event and reacting to it with a `transitions` entry is the only way to
change state now, and it always runs the correct exit/entry actions. Worked example — a dialogue
choice that starts a quest:

```ron
// dialogues/npc_quest_giver.dialogue.ron — a choice's do_actions
do_actions: [
    SetVariable("quest_started", "true"),
    EmitEvent("quest.started"),
],
```
```ron
// logic/state_machine.ron
(
    schema_version: 1,
    initial_state: "exploring",
    states: [
        (
            name: "exploring",
            on: [ ( event: "quest.started", do_actions: [ Log("Quest offered") ] ) ],
        ),
        (
            name: "on_quest",
            entry_actions: [
                Log("Quest started"),
                SetVariable("quest_label", "Quest: find the crystal"),
                PlayMusicLoop(key: "quest_theme"),
            ],
            exit_actions: [ StopMusic ],
        ),
    ],
    transitions: [
        ( from: "exploring", on: "quest.started", to: "on_quest" ),
    ],
)
```

The dialogue choice never names a state directly — it only emits an event. The transition is what
actually changes `LogicState`, and only the transition's firing runs `on_quest`'s `entry_actions`
(the music swap, the `quest_label` UI variable a `Label` widget can bind to) and `exploring`'s
`exit_actions`. (`entry_actions`/`exit_actions` at the project level have no `{self}` to resolve —
that substitution only applies inside a per-entity `.behavior.ron` file — which is why this example
uses `Log`/`SetVariable`/`PlayMusicLoop` rather than an entity-targeted action.)

**What you'll see if a stale `rules_path:` or `rules:` field is left in a `.project.ron`.** Both
fields were removed from `ProjectConfig`, and every RON asset in this engine rejects unknown
fields — so a leftover `rules_path:` doesn't get ignored, it fails the whole file to parse:

```
line 4, col 5: Unexpected field named `rules_path` in `ProjectConfig`, expected one of
`schema_version`, `initial_scene`, `state_machine_path`, `model_fixes`, `model_fixes_path`,
`project_id`, `display_name`, `asset_catalog`, `prefab_catalog`, `global_environment`,
`global_key_bindings`, `global_unclaimed_gamepad_bindings`, `primitive_default_color`,
`stats_path`, `items_path`, `damage_popup_style`, or `audio` instead
```

(the `rules` field, if present instead, produces the same shape of error, naming `rules` in place
of `rules_path`). `ironhold_cli validate` reports this clearly with the file and line, as shown
above. At runtime a `.project.ron` that fails to parse this way stops the game on the error screen,
which shows the same file, line, column and message (and, for `rules_path` / `rules`, the hint that it
was renamed to `state_machine_path`). Before the error screen existed the symptom was a black canvas,
because `play.html` hides its loading overlay as soon as the engine draws its first frame. `validate`
(or `ironhold watch`) before you ever open the browser still catches this fastest.

**One more thing:** `schema_version: 1` in a migrated `state_machine.ron` file is not a downgrade
from a `rules.ron` file's `schema_version: 2` — they're independent per-file schema versions for
two different asset types. `state_machine.ron` has always been schema v1.

---

## `stats.ron` — StatCatalog ✅

Named stat definitions for a project. Referenced via `stats_path` in `{name}.project.ron`. Optional — omitting it means no stat system for that project.

Stats persist across scene transitions (the `LoadedStats` resource is not cleared on scene load).

**Order matters in two places.** (1) *Between stats:* the global stats in this file are kept in the order you write them. If two stats cross a threshold in the same step, their events reach `state_machine.ron` in file order — what counts is the stat's position in the file, not the event name (`emit` strings are free-form). (2) *Within one stat:* its `thresholds:` fire in the order listed, so health dropping from 30 to 0 crosses `low` and `depleted` in one frame — list `depleted` before `low` (all shipped `stats.ron` files do). Each event is matched against the state the previous one left behind (a transition taken for the first event can change which transitions the next one still matches; `global_on` reactions always run). **Scope:** this covers the global stats in this file only — a modifier expiring is read in the step it happens, while any threshold crossing it causes is read in the next step (see [Same-frame event order](30_runtime_events_and_logic.md#same-frame-event-order)); per-entity `stat_templates` stats come after the global ones (their relative order between entities is not yet guaranteed).

**Fields:**

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `schema_version` | `u32` | ✅ | Must be `1` |
| `stats` | `Map<String, StatDef>` | ✅ | Named stats keyed by stat ID (Written order is kept — see above.) |

**`StatDef` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `base` | `f32` | ✅ | Starting value (must be within `[min, max]`) |
| `min` | `f32` | `0.0` | Minimum allowed value |
| `max` | `f32` | ✅ | Maximum allowed value |
| `regen_rate` | `f32` | `0.0` | Units per second added when regen is active. `0` = no regen (counted in 1/64 s steps, see [Timing resolution](#timing-resolution)) |
| `regen_delay` | `f32` | `0.0` | Seconds after a decrease before regen resumes (counted in 1/64 s steps, see [Timing resolution](#timing-resolution)) |
| `thresholds` | `Vec<StatThreshold>` | `[]` | Events to emit when a threshold is crossed |

**`StatThreshold` fields:**

| Field | Type | Description |
|-------|------|-------------|
| `when` | `ThresholdCondition` | Condition that triggers the event |
| `emit` | `String` | Event name emitted as `GameEvent::Trigger` on false→true crossing |

**`ThresholdCondition` variants:**

| Variant | Example | Fires when… |
|---------|---------|-------------|
| `BelowOrEqual(f32)` | `BelowOrEqual(0.0)` | `current <= value` |
| `AboveOrEqual(f32)` | `AboveOrEqual(80.0)` | `current >= value` |
| `BelowPercent(f32)` | `BelowPercent(0.25)` | `current / max < fraction` |
| `AtOrAbovePercent(f32)` | `AtOrAbovePercent(1.0)` | `current / max >= fraction` |

Threshold events are **edge-triggered**: they fire once when the condition transitions from false to true. They do not re-fire every frame while the condition remains true.

**Example:**
```ron
// stats/stats.ron
(
    schema_version: 1,
    stats: {
        "health": (
            base: 100.0,
            min: 0.0,
            max: 100.0,
            regen_rate: 0.0,
            regen_delay: 0.0,
            thresholds: [
                ( when: BelowOrEqual(0.0),    emit: "stat.health.depleted" ),
                ( when: BelowPercent(0.25),   emit: "stat.health.low" ),
                ( when: AtOrAbovePercent(1.0),emit: "stat.health.full" ),
            ],
        ),
        "mana": (
            base: 50.0,
            min: 0.0,
            max: 50.0,
            regen_rate: 2.0,
            regen_delay: 3.0,
            thresholds: [
                ( when: AtOrAbovePercent(1.0), emit: "stat.mana.full" ),
            ],
        ),
    },
)
```

**Project config reference:**
```ron
// {name}.project.ron
(
    schema_version: 2,
    ...
    stats_path: "stats/stats.ron",
)
```

**Reacting to threshold events (`global_on` entries in `state_machine.ron`):**
```ron
( event: "stat.player_health.depleted", do_actions: [ LoadScene("scenes/game_over.scene.ron") ] ),
( event: "stat.player_health.low",      do_actions: [ PlaySound(key: "heartbeat") ] ),

// Play a death animation when the player's health hits zero (global stat, no {self}):
( event: "stat.player_health.depleted", do_actions: [ PlayAnimationOn(target: "player_01", clip: "death") ] ),
```

> The global-stat event name is `stat.<key>.<threshold-emit-value>` — no `{self}` substitution since
> global stats are not owned by a specific entity. Per-entity stat events (from `stat_templates`) do
> include `{self}` in the `emit` string; see the Instance Stats section below.

---

## Instance stats (`stat_templates`) ✅

While `stats.ron` holds **global** stats that persist across scene transitions (e.g. player health, score), `stat_templates` on a `PrefabDef` declare **per-entity** stats. Every spawned instance gets its own independent `StatMap` component — there is no shared state between instances of the same prefab.

**Player prefabs support `stat_templates` too**, exactly the same field and syntax as any NPC/prop prefab (`tags: ["player"]` doesn't change anything about how `stat_templates` is read). This is the mechanism behind per-player action-bar resource pools in split-screen: give each player prefab its own `stat_templates` entry (e.g. `"mana"`) and that player's `ActionBar` `SlotCost` checks resolve against their own pool instead of the shared global `LoadedStats` resource — see `SlotCost` and "Per-player action bars" above.

### Authoring

```ron
// prefabs/prefabs.ron
"goblin_guard": (
  kind: "primitive",
  model: "Capsule3d",
  behavior: "behaviors/goblin_guard.behavior.ron",
  stat_templates: [
    (
      key: "health",
      base: 60.0,
      min:  0.0,
      max:  60.0,
      thresholds: [
        ( when: BelowOrEqual(0.0), emit: "stat.{self}.health.depleted" ),
      ],
    ),
  ],
),
```

`{self}` in `emit` strings is replaced with the entity's spawn ID at spawn time, so two instances `goblin_01` and `goblin_02` get independent events `"stat.goblin_01.health.depleted"` and `"stat.goblin_02.health.depleted"`.

### StatTemplateDef fields

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `key` | `String` | — | Stat name within the entity (the key inside `StatMap`) |
| `base` | `f32` | — | Starting value |
| `min` | `f32` | `0.0` | Minimum allowed value |
| `max` | `f32` | — | Maximum allowed value |
| `regen_rate` | `f32` | `0.0` | Units per second added when regen is active (counted in 1/64 s steps, see [Timing resolution](#timing-resolution)) |
| `regen_delay` | `f32` | `0.0` | Seconds after a decrease before regen resumes (counted in 1/64 s steps, see [Timing resolution](#timing-resolution)) |
| `thresholds` | `Vec<StatThreshold>` | `[]` | Events to emit on threshold crossings (same schema as `stats.ron`; `{self}` is substituted) |

### Addressing instance stats in rules

Use **dot notation** to address instance stats: `"spawn_id.stat_name"`.

```ron
// In a behavior file — {self} is substituted with the entity's spawn ID
( event: "entity.interacted:{self}", do_actions: [
    ModifyStat(key: "{self}.health", delta: -35.0),
]),
( event: "stat.{self}.health.depleted", do_actions: [
    Despawn("{self}"),
    IncrementVariable("score", 50),
]),
```

```ron
// In state_machine.ron — address a specific instance by ID
ModifyStat(key: "goblin_01.health", delta: -10.0)
```

**Routing rules for `ModifyStat` / `SetStat`:**

| Key format | Routed to |
|---|---|
| `"player_health"` (no dot) | `LoadedStats` resource (global stat) |
| `"goblin_01.health"` (dot present) | `StatMap` component on the entity with `SpawnId("goblin_01")` |

---

## World-space stat widgets (`stat_label` and `world_stat_bar`) ✅

These fields on `PrefabDef` attach floating UI to a spawned entity. Both widgets track a live stat and update every frame via `resolve_stat` — the same routing that drives `StatBar` and `StatSpread`.

**Auto-hide:** When the tracked entity is hidden (`SetEntityVisible(visible: false)`), both widgets automatically hide. They restore automatically when the entity is shown again. A per-entity `label:` (see `EntityLabelDef` below) behaves identically — all three are the same underlying `WorldLabel` mechanism.

**Player prefabs support `stat_label`/`world_stat_bar` too**, exactly the same fields and syntax as any NPC/prop prefab (`tags: ["player"]` doesn't change anything about how they're read) — see `planning/features/player_stat_widgets.md`. A player-authored widget is queued through the same `DynamicStatUiQueue` mechanism `Action::Spawn`-created entities use, so it appears one frame after the player spawns; in split-screen it duplicates across viewports exactly like any other entity's widget (see the split-screen visibility note below).

**Stat key routing:**
- `"{self}.health"` — entity-local stat (requires `stat_templates`; `{self}` is resolved to the spawn ID at scene load)
- `"player_health"` — global stat (from `stats.ron`)

> **Global vs. `{self}` in local co-op.** A **global** key (no dot, e.g. `"player_health"`) reads the single shared `LoadedStats` resource — in a split-screen scene with 2+ players, every player's widget using that key shows and moves **identically**, which reads as a bug (both players sharing one value) rather than the intentional shared-state case it's meant for. Use `"{self}.<stat>"`, paired with a `stat_templates` entry on that specific player's own prefab (see [Instance stats](#instance-stats-stat_templates-) above), to give each player an independent readout — the same global-vs-per-player distinction `SlotCost` already has (see "Per-player action bars" above).

> **`{self}.<stat>` requires a matching `stat_templates` entry on that SAME prefab, or the widget silently renders empty forever with no further warning.** This is the identical footgun already documented above for nameplates (`{self}.stat` requires a per-entity `stat_templates` entry) — it applies the same way to `stat_label`/`world_stat_bar`, on any prefab kind including players. A scene-load `warn!` and an `ironhold_cli validate` check (`missing_stat_widget_template`) both catch this misconfiguration so it's never silent — the widget still renders empty (unchanged runtime behavior), but the mistake is now diagnosable instead of invisible.

### `StatLabelDef` fields (`stat_label`)

A numeric text label (e.g. `"85 / 100"`).

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `stat_key` | `String` | — | Stat key; supports `{self}` substitution |
| `offset` | `(f32,f32,f32)` | `(0, 2.5, 0)` | World-space offset from the entity's origin in metres |
| `screen_offset` | `(f32,f32)` | `(0, 0)` | Screen-space offset in pixels, applied AFTER projection. It does not grow/shrink with perspective the way a world-space `offset` does — but it IS multiplied by the scene's `label_depth_scale` factor when one is set, so a widget stack shrinks together as one unit (a 20px gap becomes 10px at `min_scale: 0.5`). Use this, not a slightly different `offset`, to stack this label against another widget tracking the same entity (e.g. a nameplate or `world_stat_bar`) — give them the SAME `offset` and use `screen_offset` for the pixel gap between them instead. Two widgets with nearly-but-not-quite-identical world `offset`s drift apart/together as the camera zooms, since perspective magnifies a fixed world gap more the closer the camera gets — this was a real bug (see [Label depth scaling](#label-depth-scaling-labeldepthscaledef)'s `screen_offset` note). Positive Y is up (matches `offset`'s own up-axis convention), negative Y stacks below. Available on `stat_label`/`world_stat_bar` only — scene `world_labels:` and entity `label:` have no `screen_offset` yet. |
| `font_size` | `f32` | `16.0` | Screen-space font size in pixels |
| `color` | `(f32,f32,f32,f32)` | `(0.2, 0.9, 0.2, 1.0)` | sRGB RGBA text colour |
| `show_max` | `bool` | `true` | When `true`, shows `"current / max"`; when `false`, shows `"current"` |

```ron
stat_label: (
  stat_key: "{self}.health",
  offset: (0.0, 2.1, 0.0),
  font_size: 14.0,
  color: (0.8, 0.8, 0.8, 0.85),
  show_max: true,
),
```

### `WorldStatBarDef` fields (`world_stat_bar`)

A floating stat bar above an entity. The visual style is set by the `style` field — `Ascii` (text characters), `Pixel` (solid-colour mesh quads), `Icon` (a row of per-cell sprite icons, e.g. hearts), or `Textured` (a 9-sliced continuous fill bar built from designer art). All four styles update every frame and auto-hide when the tracked entity is hidden.

**Shared top-level fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `stat_key` | `String` | — | Stat key; supports `{self}` substitution |
| `offset` | `(f32,f32,f32)` | `(0, 2.8, 0)` | World-space offset from the entity origin in metres |
| `screen_offset` | `(f32,f32)` | `(0, 0)` | Screen-space offset in pixels, applied AFTER projection — see `StatLabelDef.screen_offset` above for why this exists and how to use it (same convention, same purpose: stack this bar against another widget on the same entity using a shared `offset` plus a distinct `screen_offset`, instead of slightly different `offset`s that drift apart with zoom). |
| `fill_color` | `(f32,f32,f32,f32)` | bright green | Base fill colour; used when `color_bands` is empty or no band matches |
| `bg_color` | `(f32,f32,f32,f32)` | dark red-brown | Background track colour |
| `color_bands` | `Vec<(f32,(f32,f32,f32,f32))>` | `[]` | Threshold-based fill colour overrides. Each entry is `(above_ratio, (r,g,b,a))`. The **highest** `above_ratio` ≤ the current fill ratio wins. Ratios are 0.0–1.0. When empty, the `Ascii` style falls back to built-in adaptive green/yellow/red; `Pixel`/`Textured` use `fill_color` directly. Ignored by `Icon` (its filled/empty look comes from the atlas cells, not a colour). |
| `style` | `WorldStatBarStyle` | `Ascii()` | Visual style; see variants below |

`fill_color`, `bg_color`, and `color_bands` all have **no effect** on the `Icon` style — there is no fill tint and no background quad; the filled/empty look comes entirely from `filled_index`/`empty_index` in the atlas art itself. `Textured` reuses both colour fields as **multiply-tints**: `fill_color`/`color_bands` tint the fill layer, `bg_color` tints the empty/track layer — see the `Textured` section below.

**`WorldStatBarStyle::Ascii` fields** (use `style: Ascii(...)` or omit `style` entirely for the default):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `cells` | `u8` | `10` | Total character width. Practical range: 1–32. |
| `font_size` | `f32` | `14.0` | Screen-space font size in pixels |

**`WorldStatBarStyle::Pixel` fields** (use `style: Pixel(...)`):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `size` | `(f32,f32)` | `(64.0, 8.0)` | Bar width × height in screen pixels, at full size. Shrinks with camera distance when the scene sets `label_depth_scale` — Pixel bars used to be excluded from depth scaling (a v1 limitation), that's no longer true. |
| `border` | `f32` | `1.5` | Border thickness in pixels. Set to `0.0` to disable. |
| `border_color` | `(f32,f32,f32,f32)` | near-black `(0.05,0.05,0.05,1.0)` | Border quad colour |

**`WorldStatBarStyle::Icon` fields** (use `style: Icon(...)`):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `icon_sheet` | `String` | — (required) | Catalog key into `AssetCatalog.textures` — the sprite sheet both `filled_index`/`empty_index` come from. Same convention as `ActionBarDef`/`ItemDef`. |
| `icon_cols` | `u32` | `8` | Columns in the icon atlas grid. The `8`×`8` default matches the engine's status-effect/item atlases; a dedicated pip sheet (like the shipped hearts) is usually smaller (e.g. `2`×`1`) — set both `icon_cols`/`icon_rows` to match your actual sheet, or the wrong cells will be sampled with no error. |
| `icon_rows` | `u32` | `8` | Rows in the icon atlas grid — see `icon_cols` note |
| `icon_cell_size` | `u32` | `64` | Pixel size of each square cell **in the source atlas image** |
| `filled_index` | `u32` | — (required) | Row-major index (`col + row * icon_cols`) of the "filled" cell, e.g. a solid heart |
| `empty_index` | `u32` | — (required) | Row-major index of the "empty" cell, e.g. a hollow heart outline |
| `cells` | `u8` | `5` | Total number of cells (pips) the bar represents. Practical range: 1–20. |
| `spacing` | `f32` | `4.0` | Gap between adjacent cell **edges**, in screen pixels — same convention as `ActionBarDef.slot_gap` (not centre-to-centre distance) |
| `size` | `(f32,f32)` | `(24.0, 24.0)` | Per-cell size in screen pixels |

Texture dimensions for `icon_sheet` do **not** need to be power-of-2 — that was a WebGL1-era constraint, not a WebGPU/WebGL2 one. Power-of-2 (matching the engine's other shipped icon sheets, e.g. 512×512) is still a reasonable default for mip-mapping/compression parity, but not required.

**`Icon` fill rounding — `ceil`, not `round`:** the number of filled cells is `filled = 0` only at exactly `ratio == 0.0`; otherwise `filled = max(1, ceil(ratio * cells))`. On a 5-cell bar this means 1% health always shows **at least 1** filled cell (never reads as dead while the entity is alive), and anything above 80% shows as **full** (`ceil(0.81 * 5) = 5`) — this is expected/idiomatic for a discrete pip display, not a bug. There is no partial-cell (half-heart) rendering.

**`WorldStatBarStyle::Textured` fields** (use `style: Textured(...)`):

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `texture_sheet` | `String` | — (required) | Catalog key into `AssetCatalog.textures` — ONE sheet containing both the fill and empty frames (see `fill_rect`/`empty_rect` below). Same catalog convention as `Icon.icon_sheet`. Both the fill and empty-track `Sprite` layers share this one image handle (resolved/loaded once, not twice). |
| `fill_rect` | `(f32,f32,f32,f32)` | — (required) | `(x, y, w, h)` in **texture pixels** — the sub-rect of `texture_sheet` containing the FULL/fill frame (the solid, "100% health" art). Cropped via `Sprite.rect`. |
| `empty_rect` | `(f32,f32,f32,f32)` | — (required) | `(x, y, w, h)` in **texture pixels** — the sub-rect of `texture_sheet` containing the EMPTY/track frame (the "0% health" / background art). |
| `size` | `(f32,f32)` | `(64.0, 12.0)` | Bar width × height in **screen pixels**, at full size. Shrinks with camera distance when the scene sets `label_depth_scale` — Textured bars used to be excluded from depth scaling (a v1 limitation, same as Pixel), that's no longer true. |
| `slice_border` | `(f32,f32,f32,f32)` | `(6.0, 6.0, 6.0, 6.0)` | 9-slice cap insets `(left, right, top, bottom)` in **texture pixels**, relative to each rect's own origin — the fixed corner/cap regions of your art that must not stretch as the fill grows/shrinks. Applied identically to both `fill_rect` and `empty_rect` (both frames are assumed to share one cap geometry). For a stadium/pill shape, cap width ≈ frame height / 2. **`left + right` must be less than the rect's own `w`, and `top + bottom` less than its own `h`** — for *both* `fill_rect` and `empty_rect` — or Bevy logs a console error and renders that layer un-sliced (a plain stretched quad, caps included) instead. There is no engine-side validation of this today; check it yourself when authoring. |

**What "9-slice" means, briefly:** the source rect is divided into a 3×3 grid — four fixed-size corners, four edges that stretch along one axis, and a center that stretches along both. As the bar resizes, only the edges/center stretch; the corners (and therefore your rounded caps/border) stay a constant pixel size. `slice_border` is what defines where those corner boundaries sit within your source art.

**Two different pixel spaces — don't mix them up:** `size` is on-screen pixels (how big the bar renders in the game); `fill_rect`/`empty_rect`/`slice_border` are all source-image pixels (where things live inside your sheet file). A 72×14 on-screen bar can crop from a 96×40 source sheet just fine — the two numbers are unrelated. Coordinates are measured from the sheet's **top-left corner**, with X increasing right and Y increasing **down** — the same readout your image editor shows when you hover the cursor. In the shipped sheet, `fill_rect` starts at `(0, 0)` (the top of the file) and `empty_rect` at `(0, 17)` (the frame directly below it).

**Getting the numbers for your own art:** open your sheet in any image editor and, for each frame, read off the pixel coordinates of its top-left corner and its width/height — those four numbers are the rect. There's no in-engine tool for this; it's manual measurement against the source file.

**Corners don't stay pixel-perfect if `size` doesn't match your source rect's dimensions.** The claim "corners stay round" means corners are scaled *uniformly* (never stretched into an oval) — not that they're rendered at a fixed pixel size regardless of `size`. Concretely: Bevy computes a single scale factor from the smaller of the horizontal and vertical fit ratios and applies it to both corner axes together. If your `size` height doesn't equal the source rect's height, corners will render slightly smaller than "native" even at 100% fill (matching whichever axis is more cropped) — round, not stretched, just not 1:1. This compounds at low fill, where the corners shrink further as the fill's on-screen width drops below the summed cap widths (documented below). For the tightest fidelity, pick `size` so its height matches your source rect's height at the render scale you're using.

**One sheet, two frames — not two separate textures.** Unlike an early draft of this feature, `Textured` does **not** take separate `fill_texture`/`empty_texture` catalog keys. Both layers crop from one shared `texture_sheet` via `Sprite.rect` — e.g. the shipped `rounded-healthbar-texture-sheet.png` is a single 48×48 PNG: rows 0–16 hold a solid filled pill, rows 17–33 hold a hollow track outline (with a couple of rows of transparent padding at the bottom to keep both frames the same 17px height — matching heights avoids the corner-scale mismatch described above). Author your own sheets the same way (any layout — top/bottom, side-by-side — as long as `fill_rect`/`empty_rect` point at the right sub-regions); matching frame heights isn't required, but makes the corner math simpler to reason about.

**Default tints are not neutral.** `Textured` reuses the shared `fill_color` (default bright green) and `bg_color` (default dark red-brown) as *multiply*-tints over your art — a bar that omits both will render as `art × green` (fill) and `art × dark-red-brown` (track), not your art's own colours. If your art is already fully coloured, set both to `(1.0, 1.0, 1.0, 1.0)` (white = no tint); if your art is greyscale/white, set your own `fill_color`/`color_bands`/`bg_color` for the look you want — don't rely on the defaults being neutral.

**Colour tinting — reuses `fill_color`/`bg_color`, no `Textured`-only field.** Both frames in the shipped reference sheet are flat, colourless mid-grey, authored specifically to be recoloured by multiply-tint: the fill layer's `Sprite.color` is set from `fill_color`/`color_bands` (identical selection logic to `Pixel`), and the empty/track layer's `Sprite.color` is set **once at spawn** from `bg_color` (it never changes after that, since the track doesn't animate). If you supply pre-coloured, opaque art instead and want zero tint, set both `fill_color: (1.0, 1.0, 1.0, 1.0)` and `bg_color: (1.0, 1.0, 1.0, 1.0)` (white = no tint).

**Low-fill behavior:** when the fill's on-screen width shrinks below the summed cap widths (very low health on a small bar), Bevy's 9-slicer scales the corner slices down proportionally rather than clipping or overlapping them — so near-empty, the rounded caps get tighter (a smaller effective radius) instead of glitching. This is benign and often looks fine; just be aware the corners "un-round" slightly at very low ratios on a tightly-sized bar.

> **Pixel/Icon/Textured bar depth scaling:** these three styles render at a fixed screen-pixel size regardless of camera distance. Depth-based scaling is not yet implemented for any of them (only `Ascii`/`stat_label` support it).

> **Split-screen visibility:** `stat_label` and all four `world_stat_bar` styles (`Ascii`, `Pixel`, `Icon`, `Textured`) correctly duplicate across simultaneously-visible split viewports (local co-op scenes with a `screen_layout: Split(..)`) — each active viewport gets its own correctly-positioned copy, same as portal room-name labels. `ShowDamagePopup` and `ShowFloatingText` popups duplicate too (in split-screen scenes they appear in every viewport that can see the entity). **This applies to co-op players too**: any `world_stat_bar` style works correctly on a split-screen player prefab — pick whichever look you want, duplication is not a factor in that choice. **Nameplates are the exception:** an entity's nameplate shows in only one viewport (see [Split-screen camera](#split-screen-camera-splitscreendef-)).
>
> **`Ascii` is a prototyping/debug style; `Pixel`, `Icon`, and `Textured` are the production-quality choices.** `Ascii` is the silent default when `style` is omitted, so a `world_stat_bar` that doesn't set `style` explicitly is using the prototyping look by default — set `style: Pixel(...)` for a solid-fill bar, `style: Icon(...)` for a discrete pip/heart display, or `style: Textured(...)` for an art-directed continuous bar with rounded caps/borders. `Ascii` may be retired in a future version; existing bars with no `style` set will keep working until then.

```ron
// Minimal — omit style to get the default Ascii bar.
world_stat_bar: (
  stat_key: "{self}.health",
),

// Ascii bar — full configuration.
world_stat_bar: (
  stat_key: "{self}.health",
  offset: (0.0, 2.4, 0.0),
  fill_color: (0.15, 0.85, 0.15, 0.95),
  bg_color: (0.25, 0.08, 0.08, 0.75),
  color_bands: [
    (0.6,  (0.15, 0.85, 0.15, 0.95)),  // ≥ 60 % → green
    (0.3,  (1.0,  0.75, 0.10, 1.0)),   // ≥ 30 % → yellow
    (0.0,  (0.85, 0.10, 0.10, 1.0)),   // ≥  0 % → red
  ],
  style: Ascii( cells: 12, font_size: 14.0 ),
),

// Pixel bar — size and border are in screen pixels.
world_stat_bar: (
  stat_key: "{self}.health",
  offset: (0.0, 2.5, 0.0),
  fill_color: (0.15, 0.85, 0.15, 1.0),
  bg_color:   (0.20, 0.05, 0.05, 0.85),
  color_bands: [
    (0.0, (0.85, 0.12, 0.12, 1.0)),
    (0.3, (0.95, 0.75, 0.10, 1.0)),
    (0.6, (0.15, 0.85, 0.15, 1.0)),
  ],
  style: Pixel( size: (48.0, 6.0) ),
),

// Icon bar — a 5-heart lives/health display, reusing the standard icon-atlas convention.
world_stat_bar: (
  stat_key: "player_health", // a global LoadedStats key here, illustratively — {self}.health works too
  offset: (0.0, 2.3, 0.0),
  style: Icon(
    icon_sheet: "icons_hearts",
    icon_cols: 2, icon_rows: 1,
    filled_index: 0, empty_index: 1,
    cells: 5,
  ),
),

// Textured bar — a rounded, 9-sliced continuous health bar cropped from one shared sheet.
// This is the shipped 3rd_person_game_demo player bar (prefabs/prefabs.ron).
world_stat_bar: (
  stat_key: "player_health",
  offset: (0.0, 2.3, 0.0),
  bg_color: (0.15, 0.15, 0.15, 0.6),  // dim neutral track tint
  color_bands: [
    (0.0, (0.85, 0.12, 0.12, 1.0)),  // < 30% -> red
    (0.3, (0.95, 0.75, 0.10, 1.0)),  // >= 30% -> yellow
    (0.6, (0.15, 0.85, 0.15, 1.0)),  // >= 60% -> green
  ],
  style: Textured(
    texture_sheet: "healthbar_sheet",
    fill_rect:  (0.0, 0.0, 48.0, 17.0),   // solid pill frame, top of the sheet
    empty_rect: (0.0, 17.0, 48.0, 17.0),  // hollow outline frame, below it
    size: (72.0, 14.0),
    slice_border: (8.0, 8.0, 8.0, 8.0),
  ),
),
```

> **Tip:** Use `stat_label` for a compact numeric readout, `world_stat_bar` for a graphical bar. All three styles can coexist on the same prefab (useful for demos), but in production most designs pick one style per entity.

**Migration from the pre-style schema:** The old flat fields `cells` and `font_size` at the top level of `WorldStatBarDef` are no longer supported. Move them inside `style: Ascii(...)`:

```ron
// Old (no longer valid)
world_stat_bar: ( stat_key: "…", cells: 10, font_size: 16.0 )

// New
world_stat_bar: ( stat_key: "…", style: Ascii( cells: 10, font_size: 16.0 ) )
```

Entries with no `style` field continue to parse correctly — the default is `Ascii` with `cells: 10` and `font_size: 14.0`.

---

## `DamagePopupStyle`

Optional block in `{name}.project.ron` that controls how `Action::ShowDamagePopup` popups look. All fields have built-in defaults — omit the block entirely to use them. In split-screen scenes each popup appears in every viewport that can see the entity (see [Split-screen camera](#split-screen-camera-splitscreendef-)).

```ron
// {name}.project.ron
(
    schema_version: 3,
    ...
    damage_popup_style: (
        font_size:     22.0,             // default
        duration_secs:  1.2,             // default
        rise_speed:     1.5,             // default — metres/second the label rises
        spawn_offset:  (0.0, 1.2, 0.0), // default — world-space offset from entity origin
        damage_color:  (0.95, 0.25, 0.20, 1.0),  // default red (RGBA)
        heal_color:    (0.20, 0.90, 0.20, 1.0),  // default green (RGBA)
    ),
)
```

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `font_size` | `f32` | `22.0` | Screen-space font size in pixels |
| `duration_secs` | `f32` | `1.2` | Seconds the popup is visible before fully fading |
| `rise_speed` | `f32` | `1.5` | Metres per second the label rises during its lifetime |
| `spawn_offset` | `(f32,f32,f32)` | `(0.0, 1.2, 0.0)` | World-space offset from the entity origin where the popup appears. Increase Y for tall entities. |
| `damage_color` | `(f32,f32,f32,f32)` | `(0.95, 0.25, 0.20, 1.0)` | sRGB RGBA colour for negative amounts (damage) |
| `heal_color` | `(f32,f32,f32,f32)` | `(0.20, 0.90, 0.20, 1.0)` | sRGB RGBA colour for positive amounts (healing) |

---

## `AudioConfig`

Optional block in `{name}.project.ron` that controls project-level audio volume. All fields have built-in defaults — omit the block entirely to use them.

```ron
// {name}.project.ron
(
    schema_version: 3,
    ...
    audio: (
        max_volume:    0.8,    // project ceiling; 0.0–1.0, default 1.0
        mute_on_start: false,  // default false
    ),
)
```

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `max_volume` | `f32` | `1.0` | Master volume ceiling (0.0–1.0). `SetVolume(100)` equals this value, not 1.0. Lets you tune overall project volume without touching individual audio source files. |
| `mute_on_start` | `bool` | `false` | Start the project muted. Equivalent to firing `ToggleMute` once immediately on project load. |

**Pipeline events** emitted by audio actions:

| Event | Trigger |
|-------|---------|
| `audio.muted` | `ToggleMute` transitions to muted, or `SyncAudioState` while already muted |
| `audio.unmuted` | `ToggleMute` transitions to unmuted, or `SyncAudioState` while not muted |
| `audio.volume_changed` | `SetVolume` changes the active fraction |

**`GameVariables` written by the audio system:** `audio_volume_percent` (the chosen preset as an integer string, `"100"` at start) — see "GameVariables auto-written by capabilities" under `Label`. It does not follow mute or `max_volume`, so a `mute_on_start: true` project correctly reads `Volume: 100%` next to a bridged `Audio: Muted` label; show both with two `Label`s (a `Label` binds one key). Mute is not auto-written: bridge the events above to a variable yourself.

### Sound in the browser

Browsers keep a page silent until the player clicks, taps or presses a letter or space key in it once (Escape and other keys the browser reserves do not count). The engine's page (`play.html`) starts audio on that first input, so you do not need a start menu just to unlock sound. Sound requested before that moment (for example `PlayMusicLoop` on the first scene's `scene.ready`) is expected to start at the first input rather than being lost. A gamepad button does not count as that first input: a player using only a gamepad hears nothing until they click or press a key once. The console warning "The AudioContext was not allowed to start" can still appear once on load; you can ignore it.

---

## Responsive UI: `ui_scale`

Optional block in `{name}.project.ron`. Author your UI at one **reference resolution** (for example 1280x720) and the engine scales every fixed-pixel UI value and every text size by "how much bigger or smaller the window is than the reference", so the same layout stays readable on a big monitor, a tablet or a phone. Leave the block out and the UI stays at exactly 1.0 (every existing project behaves as before).

```ron
// {name}.project.ron
(
    schema_version: 3,
    ...
    ui_scale: (
        reference: (1280.0, 720.0),   // required: the resolution you authored the UI at
        fit: Fit,                     // Fit (default) | FitWidth | FitHeight
        min_scale: 0.5,               // default 0.5
        max_scale: 2.0,               // default 2.0
        snap: 0.25,                   // default 0.25; 0.0 turns snapping off
    ),
)
```

Write the block exactly like the other optional blocks: no `Some(...)` around it, and no quotes around `Fit`.

| Field | Type | Default | Meaning |
|---|---|---|---|
| `reference` | `(f32, f32)` | required | `(width, height)` the UI was authored at. Both must be greater than 0; whole numbers (`(1280, 720)`) work too. It must be the window size you actually tested your layout at: if it is not, the layout is off at every size, including the reference size. |
| `fit` | `Fit` \| `FitWidth` \| `FitHeight` | `Fit` | `Fit`: the whole reference rectangle always fits (the smaller of width and height decides). `FitWidth` / `FitHeight`: match one axis. |
| `min_scale` | `f32` | `0.5` | The lowest scale ever applied (at least `0.05`). Below this the UI overflows the window; the engine logs one warning (window size, the scale it needed, and the floor) when this starts to happen. Keep it a multiple of `snap` so the scale can land exactly on it. |
| `max_scale` | `f32` | `2.0` | The highest scale ever applied. Must be at least `min_scale`. |
| `snap` | `f32` | `0.25` | The scale is rounded **down** to a multiple of this (0.88 becomes 0.75, never 1.0, so it never grows past the window). Whole steps keep small text sharp. `0.0` disables snapping; it cannot be larger than `max_scale`. On phones `snap: 0.1` keeps text as large as the window allows. |

**How the three pieces fit together:** `ui_scale` decides *how big* things are; a [`Group`](#group) decides *where* things go (a full-screen root `Group` with `SpaceBetween` rows keeps your rows glued to the screen edges at any size); a layout that must change for a different shape of screen is a later feature. A project with `ui_scale: (reference: (1280.0, 720.0))` and edge-anchored rows looks the same shape at 1920x1080 (scale 1.5) and at 844x390 (scale 0.5, rows still on the edges).

**Behaviour to know:**
- **Very large browser windows (web only):** `play.html` renders at most about 3.7 million pixels (a 2560x1440 screen's worth); above that it draws at a lower resolution and the browser scales the picture up, so the picture is slightly softer and the engine's window becomes smaller than the browser window (a 4K display at 150% scaling reports about 1707x960). A project **without** `ui_scale` therefore shows fixed-pixel UI (including world labels, nameplates and floating text) proportionally larger on such monitors; with `ui_scale` it is compensated automatically. The cap never shrinks the engine's window below 1280x720, and the native build is unaffected. Add `?px_budget=off` to the play URL to compare against the uncapped picture. Details: [browser tests](dev/browser_tests.md#canvas-host-ironhold-canvas).
- **An invalid block is ignored**: if a value breaks a rule above the engine logs an error and leaves the UI at 1.0 instead of crashing; `ironhold validate` names the field and the fix, so run it after editing.
- **Only pixel values scale** (sizes, `padding`, `gap`, `font_size`, absolute `position:`); `Percent(...)` sizes already follow the window. UI placed with an absolute `position:` and no root `Group` scales from the top-left corner: on a window shaped differently from your reference it stays in a reference-shaped area and does not follow the right or bottom edge. Put HUD rows in a full-screen root `Group`.
- Text shrinks with the scale: text authored at 22 px is 11 px at 0.5 (a phone in landscape lands there with the defaults).
- At exactly the reference size the scale is 1.0, so a scene looks identical there. Keep `ui_demo`'s reference at 1280x720 for the same reason.
- A window that reports 0x0 (a minimized desktop window, a hidden browser tab) is ignored: the scale stays what it was and nothing is re-laid out.
- Split-screen: the scale comes from the **whole window**, not from each player's viewport.
- **World labels do not scale yet.** Nameplates, world stat bars, floating text and damage popups are world-space text, not UI nodes, so on a 1080p window the HUD grows 1.5x while they stay put.
- The scale is presentation only: it never affects gameplay, physics or replays.
- To preview phone and tablet sizes without a device, open the web build and use the browser's device-mode toolbar (F12, then the device icon): the canvas follows the window.
- On phones in portrait, one global scale cannot reflow a wide HUD into a narrow screen (a 390px-wide phone needs about 0.30, below the default floor); a portrait layout is a separate feature.

---
## Timing resolution

Delayed events (`EmitEventAfterDelay`), action-bar cooldowns, stat regeneration and stat modifier durations are counted in **steps of
1/64 s** (about 0.016 s), the same step the physics runs at, whatever the frame rate: the same duration takes the same number of
steps on a 30 fps laptop and a 144 Hz monitor.

- A duration is **rounded up to a whole step** (a `delay_secs` of `0.01` fires after one step). A timer fires on the first step at or
  after its deadline, so it can be up to one step (15.6 ms) late.
- A timer started by an action begins counting at the next step.
- A timer that re-arms itself from its own event keeps its period: the event is read in the step that fires it and the re-arm counts from the next step, so a repeating 0.25 s timer fires every 16 steps exactly (tested at 30, 64 and 144 Hz).
- Regeneration and the dark cooldown overlay on a slot update 64 times a second, so a stat bar or cooldown overlay moves in 64 Hz steps on a faster screen.
- Despawn timers (`SetDespawnTimer`) and dialogue auto-advance count steps too. Camera shake and camera blend `duration_secs`, floating text and damage popups, decal
  `duration_secs`, fades and particles count per rendered frame.

---
## `max_frame_delta_secs`

Optional field in `{name}.project.ron` that caps `Time<Virtual>::max_delta` — the largest delta the *whole* game clock reports for a single frame. Omit to use Bevy's default (`0.25`, ≈16 ticks at this engine's 64Hz tick rate).

```ron
// {name}.project.ron
(
    schema_version: 3,
    ...
    max_frame_delta_secs: 0.25,  // default; lower it (0.1) if a large wave or returning to the browser tab causes a long freeze
)
```

This is not `FixedUpdate`-only: it also clamps `Time::delta_secs()` for ordinary `Update`-schedule systems (camera smoothing, animation blending), so a value picked purely for physics catch-up will also visibly slow those down. `capabilities::motion` itself now runs in `FixedUpdate`, so it's bounded by this cap via the tick budget instead.

Delayed events, cooldowns, stat regeneration and stat modifier durations count fixed steps too (see [Timing resolution](#timing-resolution)),
so a stall that makes the game fall behind real time (the slow-motion described below) slows them as well: a cooldown or a delayed event
takes longer in real time while the game is catching up, exactly like movement.

Everything your rules do (the rule interpreters, the action executor, `Spawn`, timers) runs once per fixed step, so a catch-up frame runs up to cap x 64 steps of it back to back (16 at the default 0.25, 7 at 0.1, rounded up when the previous frame left time over): **lower the cap (0.1) if a large wave of spawns or returning to the browser tab causes a long freeze.** The cost: stalls longer than the cap become brief slow motion, and rule chains and despawn timers slow down too. `Spawn` is paced at 2 per step (up to 128 per second on every machine); at the default cap a catch-up burst can create 32 spawns in one frame, at 0.1 at most 14. No shipped project sets the field.

A stall longer than this cap (a slow asset load, a GC pause, a shader-pipeline-compile hitch) does **not** make the recovery frame run more ticks than this allows — the game falls further behind real time instead (graceful slow-motion), rather than paying one very expensive catch-up frame.

| Value | Effect |
|-------|--------|
| Lower (e.g. `0.1`) | Tighter worst-case per-frame cost; slow-motion becomes visible sooner on smaller stalls |
| Bevy default (`0.25`) | ~16 ticks of catch-up tolerated before the game falls behind |
| Higher (e.g. `0.5`) | Tolerates bigger stalls before slow-motion is visible, at the cost of a larger worst-case single-frame catch-up |

`ironhold_cli validate` rejects a value outside roughly `0.03`–`60` seconds: below two fixed-tick periods (~0.03s at 64Hz) the game runs in **permanent**, silent slow-motion on every healthy frame — not just after a stall — for no visible reason in the RON file, so that range is treated as an authoring mistake rather than a valid tuning choice. Does not affect the physics tick rate itself or any tick-derived gameplay constant (jump/coyote timing) — only how many ticks (or how much `Update`-schedule time) a single frame may cover. See `planning/investigations/fixed_timestep_max_delta.md` for the empirical measurement behind this knob.

---

## `items.ron` — ItemCatalog ✅

Named item definitions for a project. Referenced via `items_path` in `{name}.project.ron`. Optional — omitting it means no inventory system for this project.

Items persist across scene transitions (the `PlayerInventory` resource is not cleared on scene load). Container `Inventory` components on entities reset on `LoadScene` because they are owned by `LevelEntity`.

**`ItemCatalog` fields:**

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `schema_version` | `u32` | ✅ | Must be `1` |
| `items` | `Map<String, ItemDef>` | ✅ | Named items keyed by item ID |

**`ItemDef` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `display_name` | `String` | ✅ | Human-readable name shown in tooltip / shop panel |
| `icon_sheet` | `Option<String>` | `null` | Catalog texture key for the icon atlas this item's icon is on. Overrides the panel's `icon_sheet` default. Omit if the item is on the panel's default sheet. All sheets must share the panel's `icon_cols/rows/cell_size`. `ironhold_cli validate` checks the key exists in `assets.ron`'s `textures`. |
| `icon_index` | `u32` | `0` | Zero-based index into the icon atlas (row-major: `col + row * icon_cols`) |
| `icon_color` | `Option<(f32,f32,f32,f32)>` | `None` | sRGB RGBA multiplicative tint for the icon. See the tint note in the Action Bar section above |
| `stackable` | `bool` | `true` | Whether multiple units stack in a single slot |
| `max_stack` | `u32` | `99` | Maximum count per stack when `stackable: true` |
| `weight` | `f32` | `1.0` | Weight in game units (for future encumbrance mechanics) |
| `tags` | `Vec<String>` | `[]` | Arbitrary designer tags (e.g. `["consumable", "quest"]`) |
| `currency_stat` | `Option<String>` | `None` | When set, this item is currency: giving it to the player (`AddItem`, `TransferItem`, looting a container with Take All) adds its count to the named stat instead of occupying an inventory slot, up to the stat's `max` (coins that would pass it stay where they were, or are not added, and `inventory.full:player` fires). A coin whose stat does not exist is kept as an ordinary item with a warning. Use for currency (e.g. `"gold"`). `ironhold_cli validate` cross-checks this against `stats.ron` (when the project sets `items_path`). |
| `sell_price` | `Option<u32>` | `None` | What a shop pays per unit when the player sells this item (the bag menu's Sell rows, `SellItem`). Leave it out (or `0`) and the item cannot be sold, which is also how you keep quest and key items from being sold. A merchant's own `ShopEntry.sell_price` for the item overrides it for that merchant. See [Selling and destroying items](#selling-and-destroying-items). |
| `destroyable` | `bool` | `true` | Whether the player can destroy the item (the bag menu's Destroy row, `DestroyItem`). Set `false` for quest and key items. |
| `use` | `Option<ItemUseDef>` | `None` | What using the item does (`UseItem`, Use in the bag menu, or a right-click on it in the inventory): `use: ( do_actions: [ ... ], consume: 1 )`. `do_actions` run in order right after the item was taken from the bag, only if that worked (`{self}` is the primary player, but item verbs on the bag still address it as `"player"`: `RemoveItem(entity: "player", ...)`, never `entity: "{self}"`; `{target}` is not available; a `UseItem` inside the list is an error and is skipped). `consume` (default `1`) is how many are taken; `0` makes the item reusable: the player must hold one, none is taken. Omit `use:` for items that cannot be used. A typo anywhere in `items.ron` makes the whole file fail to load (an error in the log, and every item then behaves as if the catalog were missing: no icons, everything stacks to 99, coin items fill slots). `ironhold validate` checks the actions. **Known limitation:** nothing stops a health potion being used at full health (it is consumed for nothing); use conditions are planned |

**`InventoryContainerDef` fields (on `PrefabDef.inventory`):**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `max_slots` | `usize` | `9` | Maximum number of item slots this container entity has. Clamped to at least 4. |
| `initial_items` | `Vec<InitialItemEntry>` | `[]` | Items pre-placed at spawn time, in slot order. Stacking respects each item's `stackable`/`max_stack` from the project's item catalog (`items.ron`) — an item absent from the catalog falls back to `max_stack: 99`. Excess is silently ignored when slots are full. Refilled from this list on every scene load. |

**`InitialItemEntry` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `item_key` | `String` | ✅ | Key of the item from `items.ron`. `ironhold_cli validate` cross-checks this exists (when the project sets `items_path`). |
| `count` | `u32` | `1` | How many to place |

```ron
// Place 3 health potions and 2 mana potions in chest_01 at spawn
inventory: (
    max_slots: 9,
    initial_items: [
        (item_key: "health_potion", count: 3),
        (item_key: "mana_potion",   count: 2),
    ],
),
```

The slot count label in `InventoryPanel` and `ContainerPanel` now shows `"N/MAX"` (e.g. `"3/10"`) for stackable items and nothing for non-stackable items.

**`MerchantDef` fields (on `PrefabDef.merchant`):**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `stock` | `Vec<ShopEntry>` | ✅ | Items the merchant sells/buys |
| `currency_stat` | `String` | `"gold"` | Stat key used as currency (it is also the word in the "Not enough ..." message) for `Action::BuyItem`. The player's own stat of that name is spent if the primary player's prefab has one (`stat_templates`), otherwise the shared pool from `stats.ron`; the inventory's gold footer and the action bar's costs use the same rule. Defaults to `"gold"` when omitted, so `ironhold_cli validate`'s cross-check against `stats.ron` uses `"gold"` too if this field isn't authored |

`ironhold_cli validate` cross-checks `currency_stat` against `stats.ron` and every `ShopEntry.item_key`
against `items.ron` (whenever an item catalog is loaded — the project's configured `items_path`, or
the `items/items.ron` convention path when `items_path` itself is unset) — a typo in either previously
only surfaced as a runtime no-op the first time a player opened the shop.

**`ShopEntry` fields:**

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `item_key` | `String` | ✅ | Key of the item from `items.ron` |
| `buy_price` | `u32` | ✅ | Price for the player to buy the item |
| `sell_price` | `Option<u32>` | `null` | What this merchant pays per unit when the player sells the item to it, overriding the item's own `sell_price` (an old `sell_price: 5` still works). **`0` means this merchant does not buy it.** Leave it out to use the item's `sell_price`; an item with neither cannot be sold. The merchant buys any item that has a price, whether or not it is in its `stock` list |
| `stock_count` | `Option<u32>` | `null` | If set, the merchant only has this many: each buy uses one, the shop row shows `[N]` and then `(Sold out)` (the row stays, its button dimmed, and a click on it emits `shop.sold_out`). The remaining count is runtime state per merchant, so it refills on scene load, like chests. Leave it out for unlimited stock |

**Example:**

```ron
// items/items.ron
(
    schema_version: 1,
    items: {
        // Uses panel's default icon_sheet (no override needed)
        "health_potion": (
            display_name: "Health Potion",
            icon_index: 2,          // row 0, col 2 — heart bottle
            stackable: true,
            max_stack: 10,
            weight: 0.5,
            tags: ["consumable"],
            use: ( do_actions: [ ModifyStat(key: "player_health", delta: 40.0) ], consume: 1 ),  // Use in the bag menu, or right-click it
        ),
        // Uses a different sheet for this item only
        "iron_sword": (
            display_name: "Iron Sword",
            icon_sheet: "icons_weapons",   // overrides panel default for this item only
            icon_index: 5,                 // row 0, col 5 on icons_weapons sheet
            stackable: false,
            weight: 3.5,
            tags: ["weapon"],
        ),
        "key_iron": (
            display_name: "Iron Key",
            icon_index: 63,         // row 7, col 7
            stackable: false,
            weight: 0.3,
            tags: ["quest"],
        ),
    },
)
```

> **Multi-sheet note:** All sheets referenced by items in a project's item catalog (via `icon_sheet`) are pre-loaded at panel spawn time. All sheets must share the same grid dimensions (`icon_cols`, `icon_rows`, `icon_cell_size`) as defined on the `InventoryPanel`. The engine resolves per-item sheet key → panel default → skip icon, so items on the default sheet never need an explicit `icon_sheet` field.

```ron
// prefabs/prefabs.ron — container chest
"chest_small": (
    kind: Prop,
    model: "chest",
    interactable: (radius: 1.5, hint_text: "Open"),
    inventory: (max_slots: 9),
),

// prefabs/prefabs.ron — merchant NPC
"merchant_vendor": (
    kind: Actor,
    model: "npc_merchant",
    interactable: (radius: 2.0, hint_text: "Talk"),
    merchant: (
        stock: [
            (item_key: "health_potion", buy_price: 10, sell_price: 5),
            (item_key: "key_iron",      buy_price: 50, sell_price: 0, stock_count: 1),
        ],
    ),
),
```

**Pipeline events emitted by inventory actions:**

| Event | Trigger |
|-------|---------|
| `inventory.added:{entity}:{item_key}:{count}` | `AddItem` adds items (count = what actually fit); also a coin item credited to its stat, and Take All |
| `inventory.full:{entity}` | Part or all of an add, transfer or Take All did not fit (the rest stays where it was); it also fires next to `inventory.transfer_failed` when nothing fit |
| `inventory.removed:{entity}:{item_key}:{count}` | `RemoveItem` removes items (count = actual removed) |
| `inventory.remove_failed:{entity}` and `inventory.remove_failed:{entity}:{item_key}` | `RemoveItem` removed nothing: none held, or `all_or_nothing: true` with fewer than `count` held (then nothing at all is removed). The generic form lets one rule cover every item |
| `inventory.transferred:{from}:{to}:{item_key}` | `TransferItem` moved something (it moves what fits and leaves the rest in the source). A coin item sent to `"player"` also emits `inventory.added:player:{coin}:{n}` |
| `inventory.transfer_failed:{from}:{to}:{item_key}` | `TransferItem` moved nothing (source holds none, or the destination is full) |
| `item.bought:{item_key}` | `BuyItem` succeeded |
| `item.used:{item_key}` | `UseItem` succeeded (the item was taken and its `use:` actions were queued). There is only this specific form, like `item.bought`: a bare `item.used` rule never fires |
| `item.use_failed` and `item.use_failed:{item_key}` | `UseItem` failed and changed nothing: none held, the item has no `use:` block, it is unknown, or its actions need `{self}` and there is no player. A later version may add a reason form; these two will keep firing |
| `item.sold:{item_key}` | `SellItem` succeeded. Only this specific form |
| `item.sell_refused` and `item.sell_refused:{item_key}` | `SellItem` changed nothing: no shop open, the item is unknown or this merchant does not buy it, not enough held (or `count: 0` without `all`), or the payment would pass the currency stat's maximum. A short message says which |
| `item.destroyed:{item_key}` | `DestroyItem` succeeded. Only this specific form |
| `item.destroy_refused` and `item.destroy_refused:{item_key}` | `DestroyItem` changed nothing: the item is unknown or `destroyable: false`, or not enough is held (or `count: 0` without `all`) |
| `shop.sold_out` and `shop.sold_out:{item_key}` | `BuyItem` on an item with no stock left |
| `shop.insufficient_funds` and `shop.insufficient_funds:{item_key}` | `BuyItem` without enough of the currency |
| `shop.no_room` and `shop.no_room:{item_key}` | `BuyItem` with no room in the bag (`inventory.full:player` also fires) |
| `container.looted:{entity_id}` | Take All left the container empty |

A failed action never emits its success event, and changes nothing: no gold is spent and no stock used if the item does not fit.

```ron
// Quest turn-in: the reward only runs if all three pelts were taken (guard on the success event of the exact count).
( event: "entity.interacted:hunter", do_actions: [ RemoveItem(entity: "player", item_key: "wolf_pelt", count: 3, all_or_nothing: true) ] ),
( event: "inventory.removed:player:wolf_pelt:3", do_actions: [ AddItem(entity: "player", item_key: "gold_coin", count: 50) ] ),
( event: "inventory.remove_failed:player:wolf_pelt", do_actions: [ ShowFloatingText(entity: "hunter", text: "Bring me 3 pelts") ] ),
// One rule for every sold-out item (the generic form has no item suffix):
( event: "shop.sold_out", do_actions: [ PlaySound(key: "click") ] ),
```


#### The player's bag

The player has one bag, shared by every local player. It has 20 slots unless the project says otherwise:

```ron
// in your .project.ron
player_inventory: ( max_slots: 12 ),   // optional, 1 to 256, default 20
```

- A stackable item fills one slot per stack (`max_stack`); a non-stackable item takes a slot each. With every slot taken, an `AddItem` or a pick-up gives `inventory.full:player` (what fits is still added), and a buy is refused with "Bag is full!" and `shop.no_room:{item}`.
- Match the size to your `InventoryPanel` (`columns * rows`). `ironhold validate` reports a panel that shows fewer slots than the bag as an error, because the extra items could not be seen or used, and with `--strict` it warns about a panel that shows more (those cells are drawn faded, which is fine for "locked" slots). Without the CLI, the browser console warns when a panel is smaller than the bag.
- The bag keeps its items across `LoadScene` and cannot change size while the game runs (a future action will).
- A prefab's `inventory: ( max_slots: 9 )` is something else: the inventory of a chest, crate or corpse. It does not size the player's bag. (The two also differ on a bad value: a container's `max_slots` is quietly raised to at least 4, while a player bag outside 1-256 is a `validate` error.)

#### Buying, selling and what survives a scene load

`Action::BuyItem` is all or nothing. It checks stock, then the currency (`currency_stat`), then room in the bag, and only if all three work does it use one stock, take the price and add the item. Selling (`SellItem`) is all or nothing in the same way: see [Selling and destroying items](#selling-and-destroying-items).

The engine shows a short floating message over the player for each buy outcome: "Bought X!", "Not enough gold!", "Sold out!", "Bag is full!" (over player 1 in co-op; the word after "Not enough" is the merchant's `currency_stat` key exactly as written, so give the stat a name a player can read). They cannot be turned off yet (a rule that calls `BuyItem` shows them too); making them replaceable by a rule is planned. A rule of your own that adds text shows next to them.

**Everything you write runs, in order. `LoadScene` is a request.** When the old scene is replaced, everything it set in motion (timers, delayed events, queued spawns, effects) is thrown away; what is global (variables, shared stats, the bag, music) stays. The actions after a `LoadScene` in the same list still run, in the old scene, which keeps running until the new one is ready.

| | Survives `LoadScene`? |
|---|---|
| Player bag | yes (`ClearInventory` empties it) |
| Shared stats (`stats.ron`, e.g. the global `gold`) | yes |
| A player's own stats (`stat_templates` on the player prefab) | no, they live on the player entity and restart with it |
| Chest and corpse contents | no, refilled from `initial_items` |
| Merchant `stock_count` (what is left to buy) | no, refills when the scene loads |
| Variables (`SetVariable`, ...) and music | yes |
| Active stat modifiers (timed buffs such as a poison or speed boost) | yes, until they expire or `RemoveModifier` |
| Action bar assignments (what the player put on `assignable` slots) | yes |
| Delayed events (`EmitEventAfterDelay`), queued spawns and particle effects | no, thrown away when the old scene is replaced (also ones started after the `LoadScene` in the same list) |
| An open dialogue, shop or chest panel; the current target | no, closed by the `LoadScene` (one opened after the `LoadScene` in the same list is not: avoid it) |

To start a new run from the start menu, reset the "yes" rows in the run-start rule: see [Starting a fresh run](30_runtime_events_and_logic.md#starting-a-fresh-run).

So a one-of-a-kind item can be bought again after a scene load. Coin items (`currency_stat`) never occupy a bag slot: they become the stat, so `RemoveItem` and `requires_item` on a coin item can never succeed; pay with `ModifyStat` instead. Not supported yet: buy-back (what you sell is gone, and the merchant's stock does not change), restock timers, per-player prices, buying more than one at a time, saving the bag across page reloads. In local co-op there is one shared bag; the shop and the gold footer use player 1's own gold if its prefab has the stat, otherwise the shared pool (the action bar uses each slot owner's own stat).

#### Using items

Give an item a `use:` block in `items.ron` (see the `ItemDef` table) and the player can use it: open the bag menu with a click or tap and choose Use, or right-click it with the mouse (the shortcut). Using one takes `consume` of it from the bag and, only if that worked, runs your `do_actions` right after (before anything else that was already queued), with `{self}` as the player. If the item is not held, has no `use:` block, is unknown, or its actions need `{self}` and there is no player in the scene, nothing happens except `item.use_failed` (and `item.use_failed:{item_key}`). Using an item shows no message of its own: the effect is the feedback (a stat bar moving, a floating text you add), and `( event: "item.use_failed", do_actions: [ ... ] )` is where to add a failure message. Write "right-click to use" in tutorial text: a left click or tap opens the bag menu (Use, Sell, Destroy), and right-click is the one-step shortcut. There is no cooldown on using an item, so a fast double-click drinks two.

```ron
// items.ron
"health_potion": (
    display_name: "Health Potion", icon_index: 2, stackable: true, max_stack: 10,
    use: ( do_actions: [ ModifyStat(key: "player_health", delta: 40.0), ShowFloatingText(entity: "{self}", text: "+40 HP") ], consume: 1 ),
),
```

**Your rule wins.** A right click on a bag item, or Use in the bag menu, emits `ui.button_pressed:use_item:{item_key}` and a shop Buy button emits `ui.button_pressed:buy_item:{item_key}`. The engine runs the built-in `UseItem` / `BuyItem` for them, unless `state_machine.ron` has a binding for that exact event in `global_on` or in any state's `on:` list. If it does, you own that event, in every state (a rule in `playing` also switches the built-in off while the game is paused or in a menu, so a click in those states does nothing, as before). Only those bindings count: a transition's `on:` and a `.behavior.ron` binding do not replace the built-in. To react to a use without replacing it, listen to `item.used:{item_key}`. With no rule at all the built-in runs in every state, including a pause or dialogue state if the shop is still on screen (close the shop on entering those states, or bind the Buy rules in `playing` as the demo does). Bag-slot clicks do nothing while the game is paused, whatever rules you have, so do not pause the game just by opening the bag.

**There is no per-state switch.** A binding anywhere owns the event everywhere. To make Buy or Use work only in some states, bind the event in each of those states and call the action yourself: `( event: "ui.button_pressed:buy_item:health_potion", do_actions: [ BuyItem("health_potion") ] )` in `playing` only (the demo does exactly this), and a click in any other state then does nothing. To switch it off everywhere, bind the event once with `do_actions: []`, in `global_on`. The match is exact, so it takes one binding per item key; there is no wildcard.

The same built-in handles an authored `Button`, key or gamepad binding whose trigger is `buy_item:{item_key}` or `use_item:{item_key}` (for example a HUD "Drink" button with `action: "ui.use_item:health_potion"`), with no rule needed. A key bound that way is not pause-gated. A transition on such an event, or a `.behavior.ron` binding, does not own it: the click then runs the built-in AND that binding (`--strict` warns).

```ron
( event: "ui.button_pressed:use_item:health_potion", do_actions: [ UseItem("health_potion"), ShowFloatingText(entity: "player_01", text: "Ahh") ] ),
( event: "item.use_failed",                          do_actions: [ ShowFloatingText(entity: "player_01", text: "None left") ] ),
( event: "item.used:mana_potion",                    do_actions: [ EmitEvent("quest.mana_potion_used") ] ),
```

Buy, Use, Sell and Destroy have a built-in action (Sell and Destroy are in [Selling and destroying items](#selling-and-destroying-items)): `close_*` and `take_all_from_container` still need rules. A right click on an item with no `use:` block (a sword, a key) runs no built-in action, but the `use_item:{item_key}` event still fires, so a rule can catch it.

**Gamepad and keyboard players** cannot click the bag. Give them an [item slot](#item-slots-on-the-action-bar) on the action bar: `( key: "6", item: "health_potion", gamepad_key: "DPadUp", cooldown_secs: 2.0 )`. (The older `do_actions: [ UseItem("health_potion") ]` form still works, but it has no count, no dimming, and burns the cooldown and the cost even when none is left, with `item.use_failed` telling you so; `item:` refuses without cooldown or cost.) In local co-op the bag is shared and `{self}` in `use:` is always player 1, also when player 2 clicks the bag or presses their own action bar slot, so a potion drunk from player 2's slot heals player 1. (`gamepad_key` fires from the controller the bar's seat reads: controller 1 for p1 by default, and not for a seat that writes `gamepad: None`.)

Not supported yet: equipping, item cooldowns, cast or drink times, using an item on a target (`{target}`), effects over time (`ApplyModifier` is the nearest tool), combining or crafting, use conditions (for example "not at full health"), hover tooltips, gamepad or keyboard bag navigation, dragging an item to the action bar (use the bag menu's **Put on bar** instead).

#### Selling and destroying items

Give an item a `sell_price` in `items.ron` and the player can sell it to any shop that is open; mark it `destroyable: false` to stop the player throwing it away. A **left click or tap** on an item in the bag opens a small menu next to it:

| Row | When it shows | What it does |
|---|---|---|
| **Use** | the item has a `use:` block | the same as a right click: `UseItem` |
| **Put on bar** | the item has a `use:` block and the scene has an [assignable action bar slot](#assignable-slots) | closes the menu and starts assign mode: click a highlighted bar slot to put the item there |
| **Remove from bar** / **Remove from bar (2 slots)** | the item is on one or more assignable slots | empties every assignable slot holding it |
| **Sell (5 gold)** / **Sell 1 (5 gold)** | a shop is open and pays for the item | sells one unit |
| **Sell 10 (50 gold)** | the clicked stack holds more than one | asks "Sell 10 for 50 gold?" (Yes / No), then sells that stack |
| **Sell all 20 (100 gold)** | the bag holds more of the item than the clicked stack (another stack, or a non-stackable item such as a sword spread over several slots) | asks "Sell all 20 for 100 gold?" (Yes / No), then sells every unit over every stack |
| **Destroy** / **Destroy 10** | the item is `destroyable` | asks "Destroy 10?" (Yes / No), then destroys that stack |
| **Destroy all 20** | as for Sell all | asks "Destroy all 20?" (Yes / No), then destroys every unit over every stack |
| *Cannot be sold or destroyed* | none of the above applies (a key item) | a dimmed line, so the click does not look broken |

"That stack" is the stack the player clicked, not every unit of the item in the bag (two stacks of 10 potions: Sell 10 sells 10); "Sell all" and "Destroy all" are the whole item. A non-stackable item (a sword) is one per slot, so its menu offers Sell (one) and, with several in the bag, Sell all. The menu closes by itself when anything it shows goes stale: the bag is closed or hidden, the game is paused, the shop opens or closes (walking away from the merchant), or the item or its quantity changes. A click anywhere else closes it. It is mouse and touch only, like the bag: for gamepad or keyboard players use `SellItem` / `DestroyItem` in a rule or an action bar slot. Escape is not used by the menu (the demo's Escape pauses the game, and pausing closes the menu).

Which stack the units come from is not the clicked one: the engine takes them from the item's stacks, last stack first, so with two stacks the other one may be the one that empties (the total is always right).

**What a shop pays.** The price per unit is the merchant's own `ShopEntry.sell_price` for the item if it sets one (`0` = this merchant does not buy it), otherwise the item's `sell_price`; with neither the item cannot be sold. A merchant buys anything that has a price, whether or not it is in its `stock` list (a herbalist buys swords; a way to refuse whole categories is not built yet). The menu is built to stay inside the panel and opens towards the middle of the bag grid; a panel pushed against the right or bottom screen edge can still push it partly off screen. It pays in its `currency_stat`, the same stat `BuyItem` uses (player 1's own, otherwise the shared pool). If paying would pass that stat's maximum the sale is refused and nothing changes. What you sell is gone: the merchant's `stock_count` does not go up and there is no buy-back. Make the sell price at most the buy price for the same item, or players can make gold by buying and selling it back (`ironhold validate --strict` warns).

**The actions.** `SellItem(item_key: "gem", count: 3)` and `DestroyItem(item_key: "gem", all: true)` work from rules, dialogue and action bar slots. `count` defaults to `1`; `all: true` means every unit in the bag across all stacks; `count: 0` without `all` is always refused (and a `validate` error). `SellItem` needs an open shop. Both are all or nothing and tell you what happened:

```ron
// items.ron
"health_potion": ( display_name: "Health Potion", max_stack: 10, sell_price: 5 ),
"old_key":       ( display_name: "Old Key", stackable: false, destroyable: false ),   // no sell_price: cannot be sold either

// prefabs.ron: this merchant pays 45 for a sword whatever the item says, and does not buy ore at all
(item_key: "iron_sword", buy_price: 80, sell_price: 45),
(item_key: "ore",        buy_price: 20, sell_price: 0),

// state_machine.ron: react (add a message or a sound), or replace the built-in
( event: "item.sold:iron_sword",         do_actions: [ ShowFloatingText(entity: "player_01", text: "Pleasure doing business") ] ),
( event: "item.destroy_refused:old_key", do_actions: [ ShowFloatingText(entity: "player_01", text: "I should keep this") ] ),
( event: "ui.button_pressed:destroy_item:iron_sword", do_actions: [ DestroyItem(item_key: "iron_sword", all: true), PlaySound(key: "break") ] ),
// from an action bar slot (or any rule's do_actions): sell three gems to the open shop
( key: "7", do_actions: [ SellItem(item_key: "gem", count: 3) ], label: "Sell gems" ),
```

A successful sale shows "Sold Iron Sword for 45 gold" (or "Sold 10 Health Potion for 50 gold" for more than one) over the player, in your `currency_stat`'s own word: the stat key is printed as it is, so name the stat `gold`, not `player_gold` (stats have no display name yet). A refusal shows a short reason: "Nobody to sell to here" (no shop open), "Can't sell that here" (this merchant does not buy it), "You have none to sell" / "You don't have that many to sell", "Can't hold any more gold" (the payout would pass the stat's maximum), "You can't destroy that", "Can't destroy that" (unknown item), "You have none to destroy" / "You don't have that many to destroy". A destroy shows no message of its own. These texts cannot be turned off yet, so a message you add in a rule appears next to them, as for "Bought X!" (give yours a different `offset` to stack it above). **Your rule wins**, as for Buy and Use: the menu rows emit `ui.button_pressed:sell_item:{item_key}` (one unit), `ui.button_pressed:sell_stack:{item_key}` (the clicked stack, after its Yes) `ui.button_pressed:destroy_item:{item_key}` (the clicked stack, after its Yes), `ui.button_pressed:sell_all:{item_key}` and `ui.button_pressed:destroy_all:{item_key}` (every unit over every stack, after their Yes), and the engine runs `SellItem` / `DestroyItem` for them unless `state_machine.ron` binds that exact event in `global_on` or any state's `on:` list (then you own it in every state; the Yes/No has already happened, so an override still asks first). **A rule you write chooses its own count** (a rule cannot read the size of the clicked stack; `sell_all:` and `destroy_all:` are plain `all: true`): the built-in sells or destroys the clicked stack, so an override that should do the same needs `count:` or `all: true` spelled out. An authored `Button` with `action: "ui.sell_stack:iron_sword"` or `"ui.destroy_item:iron_sword"` also gets the built-in, and with no menu behind it acts on every unit of the item, with no confirmation. `DestroyItem` fired from a rule or a bar slot never asks for confirmation.

Not supported yet: buy-back, a quantity picker (the menu offers one, or the clicked stack), a merchant that refuses whole categories, the sell price in a hover tooltip, a one-tap potion setting (`left click = use`).

#### Item slots on the action bar

Put an item on an action bar slot with `item:` and the slot does the rest:

```ron
ActionBar((
    id: "main_bar",
    slots: [
        ( key: "6", item: "health_potion", cooldown_secs: 2.0, gamepad_key: "DPadUp" ),   // icon, count and dimming come from the item
        ( key: "7", item: "mana_potion", icon_color: (0.5, 0.5, 1.0, 1.0) ),               // an own icon_color overrides the tint
        ( key: "8", item: "war_horn", icon: "icons_status_effects", icon_index: 5 ),         // an own icon: switches the whole picture to that sheet
    ],
))
// state_machine.ron: an optional reaction when the bag has none
( event: "action_bar.no_item:6", do_actions: [ ShowFloatingText(entity: "player_01", text: "No potions left") ] ),
```

- **What it does.** Pressing the key, the `gamepad_key` or clicking the slot fires `UseItem(item)` through the usual path: `cooldown_secs`, `cost` and `{self}` work as for any slot, a rule on `intent.slot.6:{player}` replaces it, and the item's `use:` block does the work (`item.used:{item}`). The item needs a `use:` block (`validate` errors without one; its message names `UseItem(...)`, which is the slot's `item:`), and `item:` together with `do_actions` is an error (the item wins at load). If one use takes more than you hold (`consume: 2` with one in the bag), the slot counts as empty: it is dimmed, the number is grey, and a press is refused with `no_item`.
- **The count and the dim.** The slot shows how many of the item the bag holds in total, over every stack (`99+` above 99). With none, the number turns grey (`0`) and the slot is dimmed like a slot you cannot afford; a running cooldown still shows on top. It follows the bag the same frame, and a reusable item (`consume: 0`) shows its count too.
- **Nothing in the bag.** The press is refused: `action_bar.no_item:{key}` fires, nothing is used, **no cooldown starts and no cost is spent**, and `action_bar.pressed`, `intent.slot.*` and `action_bar.activated` do not fire (so a rule on the intent never sees it). Add the `no_item` rule above if you want a message (keep `key_hint` to one or two characters on an item slot: the count sits at the bottom-left and a long hint next to a `99+` would touch it); the dimmed slot and the grey `0` are the only feedback otherwise. An empty slot that is cooling down says `action_bar.on_cooldown` first.
- **The icon** is resolved exactly as the bag does it: the item's own `icon_sheet`, else the sheet of the scene's `InventoryPanel`, read against that panel's grid. The bar's own `icon_sheet` is not used (it is usually a different sheet). A scene with no `InventoryPanel` has nothing to read the item's sheet from: give the slot its own `icon:` (and `icon_index`), or the slot shows no picture (`--strict` warns when no scene in the project has a panel, and the console says so once per item per run). `icon_index` alone is not enough to switch to your own picture (0 is a real icon), so set `icon:`. `icon_color` overrides the tint on its own.
- **Limits.** In local co-op `{self}` in the item's `use:` is always player 1, so an item slot on player 2's bar heals player 1. Two slots of the same item (two bars) with one unit left both pass the check in the same step: both start a cooldown and one use fails with `item.use_failed`. An inventory click bypasses a slot's `cooldown_secs`. The slot's `label` is still not shown (no tooltip yet). Letting the player choose the item is [assignable slots](#assignable-slots).

#### Assignable slots

Mark a slot `assignable: true` and the player fills it from the bag, the way an RPG hotbar works. While it holds an item it is an [item slot](#item-slots-on-the-action-bar): the item's icon, the bag count, the dim at 0, key / gamepad / click uses it.

```ron
ActionBar((
    id: "main_bar",
    slots: [
        ( key: "6", item: "health_potion", cooldown_secs: 2.0 ),                 // fixed (item slot)
        ( key: "7", item: "mana_potion", assignable: true ),                      // a default the player can replace
        ( key: "8", assignable: true, cooldown_secs: 2.0 ),                       // starts empty: a faint +
    ],
))
// a ONE-TIME tutorial puts the first potion on slot 8: fire it from a one-off event of yours (a first pickup, a quest step), NOT from scene.ready:
// that runs on every load and would put the potion back over the player's own choice each time. AssignBarSlot with the authored default puts a default back.
( event: "quest.potion_tutorial", do_actions: [ AssignBarSlot(bar: "main_bar", slot: "8", item_key: "health_potion") ] ),
( event: "action_bar.slot_assigned:8", do_actions: [ ShowFloatingText(entity: "player_01", text: "Slot set") ] ),
( event: "action_bar.empty_slot:8", do_actions: [ ShowFloatingText(entity: "player_01", text: "Open the bag (I) and use Put on bar") ] ),
```

- **How the player does it** (mouse and touch). Open the bag, click an item and choose **Put on bar**: every assignable slot is highlighted and a strip in the bag says "Choose a highlighted slot for Health Potion" with a **Cancel** button. Click a highlighted slot to put the item there. **With the bag open**, a click on a filled assignable slot picks its item up instead of using it: click another assignable slot to move it, the same slot or **Cancel** to put it back, or **Remove from bar** to empty it (this also clears a slot whose item has left the bag and shows a grey `0`). **Remove from bar** is also a row in the bag menu. With the bag closed, a click uses the slot, and the hotkey or gamepad button always does.
- **When the mode ends.** Choosing a slot, **Cancel**, a right click, closing the bag, pausing, a scene change, the item leaving the bag (for an item put on the bar from the bag), or a click on any *other* action bar slot (a skill slot, a bag-toggle slot: that click only cancels and does nothing else, so the slot is not used). A click on the world does not end it, and a hotkey still uses its slot while it is on. Putting an item on a filled slot *replaces* what was there; the two items are not swapped. A right click while the mode is on only cancels: it does not also use the bag item under the cursor. A right-drag to orbit the camera cancels it too (a right click means "use" in the bag, so it never clears a slot).
- **Keyboard and gamepad players cannot assign.** Assigning is mouse and touch only, like the bag. They get the authored item slots, and `AssignBarSlot` from a rule (for example when a potion is first picked up).
- **The actions.** `AssignBarSlot(bar: "main_bar", slot: "8", item_key: "health_potion")` and `ClearBarSlot(bar: "main_bar", slot: "8")` use the bar's `id` and the slot's `key`. They only work on a slot of a scene that is loaded now (a slot of a later scene cannot be pre-assigned); the item does not have to be in the bag. A refusal emits `action_bar.assign_failed:{key}` and `validate` rejects the obvious cases. Both emit the events in the table above. A rule bound on `ui.button_pressed:assign_slot:{key}` or `clear_slot:{key}` (the bag's gestures; they carry only the slot key, the bar and the item travel inside the engine) replaces the built-in, like Buy and Sell: bound in any state it takes the event over in every state, and it cannot see which item was picked or, for a move, which slot it came from (a move emits only `assign_slot:{target}`, so one rule on it replaces the clear of the origin too).
- **Kept across scenes, lost on a page reload.** What the player assigned is kept when the scene changes, but only when the bar's `id` and the slot's `key` are the same in every scene that has it, and a cleared default stays cleared in every scene using that id and key. There is no save system yet: a page reload resets every bar to the authored layout, so do not tell players "your bar is saved". Going back to a start menu does not reset it either: fire `ClearBarSlot` / `AssignBarSlot` in your new-game rule to restore the authored layout. Two bars in one scene must not share an `id` when either has an assignable slot (`validate` errors).
- **A bag that is always on screen** (`initially_hidden: false`) is always edit mode: with it open a click on an assignable slot picks its item up instead of using it, so the mouse can never use that slot (keys and the gamepad still do). Keep the bag hidden until the player opens it (`--strict` warns).
- **Cooldowns belong to the slot's key,** not the item: moving a potion to a fresh slot, or putting the same potion on several slots, gives each slot its own cooldown. A cooldown shared by every slot of an item is not built yet.
- **Empty slots.** An empty assignable slot shows a faint `+`; pressing it emits `action_bar.empty_slot:{key}` and nothing else (no cooldown). Nothing in the game tells a first-time player the bar can be filled: add a rule on `action_bar.empty_slot:{key}` or a HUD hint, as the demo does.
- **Co-op.** One bar per player (`seat:`, each with its own `id`): assignments are kept per bar, and the mouse is shared, so a click assigns to whichever bar it lands on. The bag is shared and `{self}` in an item's `use:` is still player 1, so an assignable slot on player 2's bar heals player 1 (`--strict` warns).

---

## `backend.ron` — BackendConfig ✅

Online features for a project: sign-in, leaderboards and lobbies. Referenced via `backend_path` in `{name}.project.ron`. Optional — a project without one runs fully offline, and the online actions (`SignIn`, `SignOut`, `SubmitScore`, `FetchLeaderboard`, `ListLobbies`, `CreateLobby`, `JoinLobby`, `LeaveLobby`, `StartLobby`) answer `backend.offline` instead of doing anything. There is no convention-path fallback: the file is only read when `backend_path` is set. Worked examples are `assets/projects/backend_demo` (sign-in and a leaderboard) and `assets/projects/backend_demo_lobby` (lobbies).

**Fields:**

| Field | Type | Default | Description |
|---|---|---|---|
| `schema_version` | `u32` | required | Must be `1`. |
| `game_id` | `Option<String>` | `None` | Your game's name on a shared server (1-32 characters of `a-z`, `0-9`, `_` only). Omit to use the project's `project_id`, which must then match the same rule. Changing it later (or changing `project_id` while this is omitted) gives every player a new account; set it once before you publish. |
| `endpoint` | `Option<String>` | `None` | Where the server lives. Omit for an offline project. `"fake://"` is an in-memory test backend (needs no server; sign-in always works, four fixed rivals fill each leaderboard, nothing is saved between runs). To rehearse failure screens, add options: `"fake://?fail=sign_in"` (rejected), `unreachable`, `submit`, `list` (comma list), `silent` (never answers, so the request times out) and `latency=N` (frames before an answer, about 60 per second). Otherwise `"https://..."`; plain `"http://..."` is only meant for a server on your own machine or LAN. A real server needs a build that includes that server's adapter (the Nakama adapter is built into the native and web runners; see [Running against a Nakama server](#running-against-a-nakama-server)); without one, or without its server key (`server_key` here or one supplied from outside), the project runs offline and `backend.last_error` says so. Lobby switches, used like the others (`fake://?fail=join_full,heartbeat`): `join_full` (every join answers `full`), `gone` (every join answers `gone`), `start` (a start fails) and `heartbeat` (the waiting room loses contact: `lobby.connection_trouble`, then `lobby.closed:server` after a minute); `list` also fails `ListLobbies`. The fake lists three seeded lobbies and scripts the other members: see [Lobbies](#lobbies). |
| `server_key` | `Option<String>` | `None` | Nakama's `socket.server_key` for the server named by `endpoint` (1-64 printable characters, no spaces, no `:`); ignored by `fake://`. **It is public**: it ships with the build and anyone can read it, so never put `runtime.http_key` or console credentials here. It is used only with this file's own `endpoint`; a key supplied from outside (`?nakama_key=`, `NAKAMA_SERVER_KEY`) only fills in when this is omitted. See [Running against a Nakama server](#running-against-a-nakama-server). |
| `features` | `Vec<BackendFeature>` | `[]` | Extra capabilities you plan to use, so a server can be set up for them: `CloudSave`, `Lobbies`, `Matchmaker`. `Lobbies` is read: the lobby actions need it (without it they answer `lobby.<op>_failed:not_enabled`, and `ironhold validate` reports the action). `CloudSave` and `Matchmaker` are declared only for now — **nothing reads them yet, and they do nothing**. |
| `lobby_names` | `Vec<String>` | `[]` | The names `CreateLobby(name: ...)` may use (needs `Lobbies`): a closed list, not free text, because a server refuses any other name. Each is 1-32 printable ASCII characters (no accents, no dashes like the em-dash) and may be listed once. See [Lobbies](#lobbies). |
| `leaderboards` | `Vec<Leaderboard>` | `[]` | The leaderboards this game uses. Every `SubmitScore`/`FetchLeaderboard` must name one of these. On a real server, adding or renaming one needs the server-admin step in [Running against a Nakama server](#running-against-a-nakama-server). |
| `request_timeout_secs` | `Option<f32>` | `15` | How long a request may stay unanswered before the engine fails it (1-120). |

**`Leaderboard(...)` fields:**

| Field | Type | Default | Description |
|---|---|---|---|
| `name` | `String` | required | Leaderboard id (1-32 characters of `a-z`, `0-9`, `_` only). Used in actions, event names and variable names. Must be unique. |
| `ranking` | `Ranking` | `HigherIsBetter` | Which end of the score range is rank 1. `HigherIsBetter` (points) or `LowerIsBetter` (race times). |
| `keep` | `Keep` | `Best` | What a player's next submission does to their earlier one. `Best` keeps only the best score (judged by `ranking`), `Latest` replaces it with the newest, `Total` adds submissions together. |

**Example:**
```ron
BackendConfig(
    schema_version: 1,
    game_id: "my_game",
    endpoint: "fake://",            // swap for "https://..." when a real server exists
    features: [CloudSave, Lobbies],
    lobby_names: ["Demo lobby"],     // the names CreateLobby may use
    leaderboards: [
        Leaderboard(name: "best_time", ranking: LowerIsBetter, keep: Best),
        Leaderboard(name: "total_coins", ranking: HigherIsBetter, keep: Total),
    ],
)
```

Wire it up in the project config with `backend_path: "backend.ron"`.

**Validation rules** (`ironhold validate` reports each; at runtime an invalid file is logged and the project runs offline):
- `schema_version` must be `1`.
- `game_id` and every leaderboard `name` must be 1-32 characters of `a-z`, `0-9`, `_` (no capitals, dots, colons or spaces).
- A leaderboard name may not be declared twice.
- `endpoint` must start with `fake://`, `https://` or `http://`.
- Every `lobby_names` entry must be 1-32 printable ASCII characters and appear once.
- `server_key`, if set, must be 1-64 printable ASCII characters with no spaces and no `:` (it is Nakama's `socket.server_key`; a key that does not fit makes the whole file invalid, even next to a `fake://` endpoint).
- Unknown field names are errors, like everywhere else in RON.

### Running against a Nakama server

The runners include an adapter for [Nakama](https://heroiclabs.com/nakama/) (the tested version is pinned in `backend/.env`). Your `backend.ron` names the server (`endpoint`) and its public key (`server_key`); the rest is supplied around it or made for you:

| What | Native | Web |
|---|---|---|
| **Server key**: the `socket.server_key` value from your Nakama configuration (Nakama's built-in default is `defaultkey`; ask whoever runs the server). It identifies the server and ships in every build, so it is not a secret. Normally it is `server_key` in `backend.ron`; the values in the columns to the right only fill in when the file has none (handy for a local server you do not want to commit a key for). | `server_key` in `backend.ron`, else the `NAKAMA_SERVER_KEY` environment variable, or a file named by `NAKAMA_SERVER_KEY_FILE` (default `.nakama_server_key` in your home folder, `%USERPROFILE%` on Windows) | `server_key` in `backend.ron`, else `?nakama_key=...` in the page address |
| **Endpoint**, only when you want to try another backend than the file's | `--backend fake://` or `--backend http://host:7350` | `?backend=fake://` (a page address can only pick the `fake://` test backend; a real server always comes from `backend.ron`, so on the web `?nakama_key=` can only supply a missing key, never point the game at another server). Encode `&` inside options as `%26`: `?backend=fake://?fail=submit%26latency=60` |
| **Device secret** (made the first time a project with a real server and a key loads) | made once, kept in `.ironhold/device_secret` in your home folder | made once, kept in the browser's `localStorage` (key `ironhold.device_secret`) |

With `server_key` in `backend.ron` a web page for a real server is just `play.html?project=my_game`. Without it: `play.html?project=my_game&nakama_key=defaultkey`. For a quick native try without a key in the file: `NAKAMA_SERVER_KEY=defaultkey ironhold_native --project my_game --backend http://localhost:7350`.

Without a key anywhere, or if the device secret cannot be stored, a project with a real endpoint runs offline: `backend.offline` fires and `backend.last_error` says which of the two it is. A server that is merely down is different: the project is online and the problem shows when the player signs in (in a browser `backend.unreachable`, because a gateway error page carries no CORS headers and looks like no answer; a native run gets `backend.sign_in_failed` with `server answered HTTP <n>`).

**The key goes with the file's endpoint.** When you point a native run at another server with `--backend`, the file's `server_key` is not sent there: only a key supplied from outside (`NAKAMA_SERVER_KEY`) applies. A shared link or old shell that still carries a key for the old server is ignored while `backend.ron` names one.

**Rotating the key.** `server_key` is public: it ships with every build and anyone can read it; it identifies the server, it does not protect it. To rotate: change the key on the server, update `server_key` in every hosted project's `backend.ron`, and republish. Players with an open page or an old copy fail with `the server rejected the sign-in` until they reload or update.

**What is kept, what is sent.** The engine keeps one random secret per browser and web address (in `localStorage`) or per user account on the computer (in `.ironhold/device_secret`). It never sends that secret. For each game it sends a code made from the secret and the game's `game_id`, so the server sees a different, unrelated account for each of your games, a code captured from one game is useless in another, and the server cannot tell that two games' accounts belong to the same player. Clearing the browser's site data, using another browser or profile, publishing the game at a new web address (another domain, another `github.io` name), or switching between the native and web builds starts a new account: earlier scores and rank stay behind under the old one. Each server keeps its own accounts: if the game moves to another server, every player starts there with a new account, a new random name and no scores. For the same reason a staging server and the public server show the same player under two different names. The player's name (`backend.display_name`, and the names on a leaderboard) is made up by the server (a random string such as `rodEaheABo`); players cannot choose a name. **Lobbies** keep, on the server, the player's name and the time of their last check-in; anyone who lists the open lobbies, and the other members of a lobby, see the player's name. A lobby record, with the names in it, is removed the next time anyone lists or creates lobbies in that game once the lobby has been over for a minute (in a game nobody plays any more, the last records stay until the server admin clears them); a player's check-in row is deleted when they leave, are dropped or their lobby is removed, and their index row (which lobby they are in) is deleted when they leave and otherwise kept until their next lobby action.

**What this does not protect.** All games you publish under the same web address (for example everything under `yourname.github.io`, including other repositories' pages) share one stored secret. Any page or script on that address (another of your games, an analytics script you add) can read it and sign in as that player in any of your games. To keep games apart, give each game its own address (a custom domain or a subdomain per game), and decide that before players arrive: changing the address later starts everyone over. A leak of the whole server (a database dump, a backup or the Nakama console) also exposes every game's account codes at once, so a server admin should never share a database dump or console access with a game's developer.

**Upgrading from an older build.** Older builds sent `{game_id}:{random id}`. Publish the new web build first, then install the new `ironhold.lua` on the server (re-run `ironhold backend config`): once the new module is in, it refuses the old format with `out of date: reload the page or update the game`. The first time a new build connects a project to a real server, it deletes the old `ironhold.device_id` / `.ironhold/device_id` and makes a new secret. Players of a game that already ran on a server start with a new account there; their old scores stay on the leaderboards under the old name until the server admin removes them. (A page on the same address that still runs an older engine build recreates the old id on every visit and is refused by the new server.)

**Server admin step.** A Nakama server must run the Ironhold module, which creates the leaderboards (a client cannot), keeps one game from touching another's data, and closes every API the engine does not use:

```bash
ironhold backend config assets/projects/game_a assets/projects/game_b --out deploy/nakama-modules
```

writes `ironhold_games.lua` (generated from the `backend.ron` files you name) and `ironhold.lua` (the generic module). Copy both into Nakama's modules folder (`data/modules`, `/nakama/data/modules` in the Docker image) and restart Nakama.

- **These two files must be the only Lua modules in that folder.** An RPC that any other module registers answers every signed-in player of every game on the server, so it would bypass the per-game guard.

- **Always name every project the server hosts.** `ironhold_games.lua` is the complete list of games: a game left out can no longer sign in (`unknown game`, `backend.sign_in_failed`).
- Adding, renaming or removing a leaderboard needs this again. Renaming leaves the old scores behind under the old name. **Changing `ranking` or `keep` of an existing leaderboard has no effect**: Nakama keeps the settings it created the board with, so give the board a new name instead.
- **Lobbies need this too.** A game declares `Lobbies` and `lobby_names` in its `backend.ron`, and the generated config carries both. Adding `Lobbies`, or adding, renaming or removing a `lobby_names` entry, needs this step again, and the admin must regenerate and restart *before* the client that uses it is published: a server that was not regenerated answers every lobby call `not_enabled`, and a lobby name it does not know `server`. The `ironhold backend config` command must still name every project the server hosts.
- A `SubmitScore` that times out may still have reached the server. For a `keep: Total` leaderboard a retry can therefore count twice.
- Web pages served over `https` cannot reach a plain `http://` server (browsers block it), so a hosted build needs an `https://` endpoint.

**Trying it on your own machine.** Engine developers can run a throwaway local Nakama with `backend/up.sh` (needs a repo clone, Rust, Docker Desktop and Git Bash); see [Run a game against it](dev/backend_dev_stack.md#run-a-game-against-it). **The hosted web build cannot use a local server:** a web page gets its server only from the project's `backend.ron`, so use `fake://` there, or ask a developer to run it natively for you.

**Publishing an online game.** The server decides which games it accepts, so a copied project does not just work against someone else's server:

1. An `https://` server running the Ironhold module (see the server admin step above).
2. Its admin regenerates `ironhold_games.lua` with your project among all the others the server hosts, and restarts Nakama. The generated config carries your `Lobbies` feature and `lobby_names` from `backend.ron`, so this must happen before you publish a client that uses lobbies.
3. Set `endpoint` and `server_key` in your `backend.ron` (and your own `game_id`).
4. Decide the web address before players arrive: every game published under one address (for example one `yourname.github.io`) shares one stored player secret, so any page or script on that address (another of your games, an analytics script you add) can sign in as the player in your other games. Give each game its own address if that matters, and do not change it later: a new address starts every player over (see "What this does not protect" above).
5. Host the web build together with your `assets/` folder.
6. Run `ironhold validate --strict`: it must show no `backend_endpoint_http`, `backend_plain_http` or `backend_default_server_key`.

A public demo server is not a shared hosting service: it accepts only the games its admin listed.

When something goes wrong, the reason is in `backend.last_error`:

| `backend.last_error` | Cause | Fix |
|---|---|---|
| `no Nakama server key: ...` | no server key anywhere (also: a native `--backend` run, where the file's `server_key` is deliberately not sent to the other server) | set `server_key` in `backend.ron`, or add `?nakama_key=` (web) / set `NAKAMA_SERVER_KEY` (native) |
| `the browser would not store a device id ...` / `the device id could not be saved ...` (the device secret above) | no usable `localStorage`, or a home folder that cannot be written | allow site data (not a private window) or make the folder writable |
| `the server rejected the sign-in` | wrong server key (also an old page or copy after the key was rotated) | check the key and reload |
| `out of date: reload the page or update the game` | the page or build still sends the older `{game_id}:{random id}` account format | reload the page; if that does not help, the hosted web build is older than the server, so publish the current build (native: update the build) |
| `unknown game` | the game is not in the deployed `ironhold_games.lua` | re-run `ironhold backend config` for every hosted project and restart Nakama (on a local server: `backend/up.sh <project>...`) |
| `Leaderboard not found.` / `that leaderboard is not declared` | a leaderboard was added to `backend.ron` but the server was not updated | re-run `ironhold backend config` and redeploy |
| `server unreachable` | nothing usable answered at the endpoint: the server or its tunnel is stopped, or the browser is offline. In a browser this is also what a gateway error page (502/530) or a rate-limit block looks like, because neither carries CORS headers (also happens on a mixed `https` page and `http` server) | check the address, the server and `https`; if it only happens in bursts, slow the calls down |
| `server answered HTTP 502` (or another number) | a gateway or proxy in front of the server answered with an error page (seen in native runs; in a browser it shows as `server unreachable`) | check the server and its tunnel |
| `backend.ron is invalid (see the log)` | the file, or the `--backend`/`?backend=` value, failed the same checks as `ironhold validate` | fix the value; the log names the problem |
| `signed out` | the player signed out while the request was running | nothing to fix |

Two browser-console messages that are expected:

- **`401 (Unauthorized)` on a `/v2/leaderboard/...` or score call, followed by a `/v2/account/session/refresh` call and the same call again.** Nakama session tokens expire after 60 seconds by default. The adapter renews the session and retries once, so the player sees nothing. If the renewal itself fails, `backend.last_error` gives that reason (for example `the server rejected the sign-in` or `server unreachable`) and the call fails; `the session expired, sign in again` means the renewed session was refused as well.
- **A CORS error plus `net::ERR_FAILED` when the server is down.** A gateway error page has no CORS headers, so the browser hides the real status. The game sees `backend.unreachable`, `backend.last_error` is `server unreachable`, and the friendly-message recipe in [docs/30](30_runtime_events_and_logic.md) shows your own text (observed on the live demo with the server stopped).

### Lobbies

Lobbies let players find each other: browse open lobbies, create or join one, wait in a waiting room, and start. Declare `features: [Lobbies]` and a `lobby_names: [...]` list in `backend.ron`, then use `ListLobbies`, `CreateLobby`, `JoinLobby`, `LeaveLobby` and `StartLobby`. The demo `assets/projects/backend_demo_lobby` is the worked example; its `ui/lobby.ui.ron` is a copy-and-edit snippet.

> **Two backends.** The in-memory `fake://` test backend serves lobbies with three seeded lobbies and *pretend* members who join, leave and start on a fixed script (below). A real Nakama server serves real players once its admin has switched lobbies on for the game (see the server admin step above); try it by running the demo natively with `--backend <server>`. Even then, starting a lobby only tells its members it started: nothing carries players into a shared game yet (that needs the networking work). The demo says so on screen.

**The list.** `ListLobbies` fills at most 10 rows. `JoinLobby(row: n)` joins what row `n` showed *when the list was last written* (rows shift when the list refreshes, so a lobby can be gone by the time a player clicks: that answers `lobby.join_failed:gone`). An empty or out-of-range row answers `lobby.join_failed:no_lobby` and logs a warning. Full lobbies are listed (joining one answers `full`); started lobbies are not. Hide every row on `scene.ready` and on `backend.signed_out` (before the first list nothing tells a row it is empty).

**Showing and hiding rows.** A rule cannot test a variable, so the engine tells you which rows have content: after every list it fires `lobby.row_filled:<n>` or `lobby.row_empty:<n>` for each of the 10 rows, plus `lobby.list_empty` when there are none. Bind each to a `SetUiVisible` on that row's `Group` (the demo does this). The waiting room works the same way with `lobby.member_row_filled:<n>` / `lobby.member_row_empty:<n>` (n = 1-8).

**Failures.** Every refusal fires the generic event first and then a reason form, so a specific message wins: `lobby.join_failed` then `lobby.join_failed:full`. The reason is also in `lobby.last_error` (lobby failures do not touch `backend.last_error`). The reasons are a fixed set, and each operation can only produce some of them, so a rule bound to the wrong pair never fires:

| Reason | Which operations | Meaning |
|---|---|---|
| `full` | join | the lobby has no room left |
| `gone` | join | the lobby no longer exists |
| `no_lobby` | join | the row is empty or outside 1-10 (call `ListLobbies` first) |
| `already_in_lobby` | create, join | you are in one in this session (leave first). After a page reload or a restart the game has forgotten its lobby and a real server replaces the old membership instead of refusing |
| `not_signed_in` | list, create, join, start | no session yet, or a sign-out is in progress (bind `backend.signed_in` before the first call) |
| `not_in_lobby` | start | `StartLobby` while in no lobby |
| `not_host` | start | only the host can start |
| `too_few_players` | start | a lobby needs at least 2 players to start |
| `started` | join, start | the lobby already started |
| `not_enabled` | list, create, join, start | `Lobbies` is not in `features` (validate reports it), or the server admin has not regenerated and redeployed the server config (validate cannot see this) |
| `limit_reached` | create | the game already has 50 open lobbies on the server |
| `rate_limited` | list, create, join, start | too many requests from one address (players behind one shared address share the limit; a check-in that hits it counts as trouble reaching the server, `lobby.connection_trouble`). Native runs only: in a browser the block carries no CORS headers and looks like `server` |
| `busy` | list, create, join, start | another lobby request of the same kind is still waiting for its answer |
| `server` | all | anything else: the server refused or could not be reached, or a `CreateLobby` name that is not in `lobby_names` (validate reports it) |

`lobby.closed` has its own three reasons: `host_left` (the host left, lost contact for a minute, or created or joined another lobby after a reload), `removed` (you were dropped: no contact for a minute, for example a browser tab that stayed hidden, or the same account moved to another lobby from a second window; a host who comes back after more than a minute is told this too) and `server` (contact was lost, or the server ended your session).

**The waiting room.** `lobby.member.<n>.name` lists the members in the order they joined, host first, and includes the player. `lobby.member_joined` and `lobby.member_left` fire for *other* players only (your own join and leave are `lobby.created`/`lobby.joined` and `lobby.left`); the rows compact when someone leaves. The engine asks the server for the current members every 10 seconds on its own. Show the Start button on `lobby.created` and hide it on `lobby.joined` (`lobby.current.is_host` is for display only, a rule cannot test it). `lobby.<n>.players` and `lobby.current.players` read like `2/4`: members over capacity.

**Leaving and closing.** `LeaveLobby` or `SignOut` leave; `LoadScene` does not (a lobby survives scene changes, so bind its events in `global_on`). `SignOut` fires `lobby.left` first and `backend.signed_out` after, and forgets the list, so a `ListLobbies` bound to `lobby.left` is answered `lobby.list_failed:not_signed_in` during a sign-out. If the server ends the session by itself the engine fires `lobby.closed:server` and then `backend.signed_out`. When the host leaves, or the server drops the player, the engine fires `lobby.closed` then `lobby.closed:host_left` / `:removed`. After a start the members stop checking in and the lobby is gone from the list; a started lobby stays open for the player until they leave. After a page reload or a restart the game has forgotten a lobby the server may still hold: a `CreateLobby` or `JoinLobby` then replaces the old membership (the other members of the old lobby see `lobby.closed:host_left` or `lobby.member_left`). `already_in_lobby` is the engine's own refusal while it knows it is in a lobby. Joining the same lobby again just takes the player back in, with nothing changed for the others.

**A dropped connection.** On the first failed check-in the engine fires `lobby.connection_trouble` (show "Reconnecting..."). If nothing gets through for a minute it gives up: `lobby.closed` then `lobby.closed:server`. When contact comes back **no event fires**, so clear your message from the next lobby event (a member joining, a list). It never rejoins by itself, and v3a does not fire `backend.connection_lost` for this. A check-in gets at most 10 seconds to answer, whatever `request_timeout_secs` says. Rehearse it with `fake://?fail=heartbeat`. A server whose config no longer has `Lobbies` for the game ends the same way (its check-ins answer `not_enabled`, which looks like lost contact).

**The test backend's script.** `fake://` has no real players, so the other members follow a fixed script (check-ins are every 10 seconds):

| Lobby | Host and members | What happens while you are in it |
|---|---|---|
| row 1, first name of `lobby_names` | Ada (1/4) | Grace joins on check-in 2; **Ada starts it on check-in 4** (`lobby.started` for you) |
| row 2, second name | Grace, Linus, Margaret (3/4) | the newest other member leaves on check-in 5; **Grace leaves on check-in 6** (`lobby.closed:host_left`) |
| row 3, names cycle | Linus, Margaret (full, 2/2) | joining answers `full` |
| a lobby you create | you | Ada joins on check-in 2, Grace on check-in 4, the newest of them leaves on check-in 5 |

**Timing on a real server.** The other members see a join, a leave or a start within about 10 seconds (the engine checks in every 10 seconds), and a Refresh within 5 seconds of the last list shows the old rows. On the web a hidden tab stops checking in: a host who is away for more than a minute closes the lobby, and a member away that long is told `lobby.closed:removed` when they return. Keep the window in front while players wait. The hosted web build cannot reach a local or `http://` LAN server (see above), so run the demo natively with `--backend <server>` to try lobbies with real players. **Each player needs their own computer or user account** (two windows on one computer are the same player: one device secret), the server must host `backend_demo_lobby`, and a native run needs the server key in `NAKAMA_SERVER_KEY` (the demo's `backend.ron` has none, and `--backend` never sends the file's key); ask a developer for the native runner.

**When a lobby call fails on a real server.** Lobby failures do not write `backend.last_error`; look at the event and `lobby.last_error`:

| Event | Likely cause | Fix |
|---|---|---|
| `lobby.list_failed:not_enabled`, `lobby.create_failed:not_enabled` | the server admin has not switched lobbies on for this game | the admin regenerates `ironhold_games.lua` from your `backend.ron` (`Lobbies` in `features`) and restarts Nakama |
| `lobby.create_failed:server` | a `lobby_names` entry the server's config does not have (added or renamed since the last regenerate), or a request the server could not handle | the admin regenerates and restarts; the Nakama log names the refused lobby name |
| `lobby.join_failed:gone` right after a list | the host left or lost contact meanwhile | Refresh |
| `lobby.closed:removed` right after a second window acts, or both windows show the same name | two windows on one computer are one account | use two computers or two user accounts |

**Limits.** One lobby per player at a time (after a reload a new one replaces the old); at most 50 open lobbies per game on a server; `max_players` 2-8; names come only from `lobby_names` (1-32 printable ASCII characters each, no accents or dashes like the em-dash). The `lobby.` prefix belongs to the engine: do not invent your own events or variables under it (`ironhold validate --strict` reports them as typos). Refresh from a Refresh button or a delayed event no faster than about every 5 seconds: while the first `ListLobbies` is still waiting a second one answers `lobby.list_failed:busy`, and once it has answered, a call within 5 seconds shows the last list again (the row events fire again, the rows do not change).

### Online events

Replies arrive a moment after the action, while the game is paused, and survive `LoadScene` — bind them in the top-level `global_on:`, not inside a state's `on:` list. Every refused request still answers with an event (read by the rules one step after the action), so a state machine never waits on silence. Retry-on-start-up: a sign-in fired before `backend.ron` finished loading answers `backend.busy`; bind `backend.ready` (or `backend.offline`) to know when it is safe.

| Event | When |
|-------|------|
| `backend.signed_in` | Sign-in succeeded (also fired at once if you were already signed in) |
| `backend.sign_in_failed` | The server rejected the sign-in |
| `backend.unreachable` | The server could not be reached, or a `SignIn`/`SignOut` got no answer within `request_timeout_secs` (15 by default) (a `SubmitScore`/`FetchLeaderboard` that times out fires its own `score.submit_failed:{lb}` / `leaderboard.list_failed:{lb}` instead) |
| `backend.signed_out` | `SignOut` finished (also fired at once if you were not signed in) |
| `backend.ready` | `backend.ron` finished loading and the backend can be used (bind your automatic `SignIn` here) |
| `backend.offline` | The project has no working backend: fired once when loading finishes without one (the reason is in `backend.last_error`), and again whenever an online action is used |
| `backend.busy` | `backend.ron` is still loading, or the same request (or a sign-in against a sign-out) is already waiting for an answer |
| `backend.connection_lost` | The live connection dropped (`backend.status` goes back to `connecting`) |
| `backend.reconnected` | The connection came back (`backend.status` is `online` again) |
| `score.submitted:{leaderboard}` | `SubmitScore` was accepted |
| `score.submit_failed:{leaderboard}` | `SubmitScore` failed (not signed in or still signing in, undeclared leaderboard, variable not a whole number, server refused); the reason is in `backend.last_error` |
| `leaderboard.listed:{leaderboard}` | `FetchLeaderboard` finished; the variables below are up to date |
| `leaderboard.list_failed:{leaderboard}` | `FetchLeaderboard` failed (not signed in or still signing in, undeclared leaderboard, server refused) |
| `lobby.listed` | `ListLobbies` finished; `lobby.count` and `lobby.<n>.*` are up to date (then one `lobby.row_filled:<n>` / `lobby.row_empty:<n>` per row n = 1-10, and `lobby.list_empty` if there are none) |
| `lobby.created` / `lobby.joined` | `CreateLobby` / `JoinLobby` succeeded; `lobby.current.*` and `lobby.member.<n>.*` are written (then one `lobby.member_row_filled:<n>` / `lobby.member_row_empty:<n>` per member row n = 1-8) |
| `lobby.left` | `LeaveLobby` (or a sign-out) finished; `lobby.current.*` and `lobby.member.*` are gone |
| `lobby.started` | the lobby was started (the host's `StartLobby` answered, or another member's check-in saw it) |
| `lobby.member_joined` / `lobby.member_left` | another player joined or left the waiting room |
| `lobby.closed` then `lobby.closed:host_left` / `:removed` / `:server` | the lobby ended for this player without a `LeaveLobby` |
| `lobby.list_failed`, `lobby.create_failed`, `lobby.join_failed`, `lobby.start_failed` | the operation failed; each is followed by the same name plus `:<reason>` (see the reason table in [Lobbies](#lobbies)) |
| `lobby.connection_trouble` | a check-in with the server failed; the lobby is closed with `lobby.closed:server` if it stays that way for a minute |

### Engine-written variables

These are written by the engine; bind a `Label` to them (`bind: "backend.status"`). Do not write them yourself: the engine overwrites them at the next backend reply (`ironhold validate --strict` reports a rule that does, as `reserved_variable_write`). They are not touched by `LoadScene`.

| Variable | Value |
|---|---|
| `backend.status` | `offline` (no usable backend: nothing configured, a bad `backend.ron`, or no adapter in this build), `signed_out` (a working backend, nobody signed in), `connecting` or `online` |
| `backend.display_name` | The signed-in player's name; empty when signed out |
| `backend.last_error` | Short reason for the most recent failure or for why the project is offline; cleared on a new sign-in and after any success |
| `leaderboard.<name>.count` | Rows in the last fetched list (0-10) |
| `leaderboard.<name>.<n>.name` | Player name at rank `n` (`n` = 1 to 10); absent beyond `count` |
| `leaderboard.<name>.<n>.score` | Score at rank `n`; absent beyond `count` |
| `leaderboard.<name>.my_rank` | The signed-in player's rank; empty when they have no score |
| `leaderboard.<name>.my_best` | The signed-in player's score on that board; empty when they have none |
| `lobby.count` | Rows in the last list (0-10) |
| `lobby.<n>.name`, `.players` ("2/4"), `.host` | Lobby name, member count over capacity, and the host's name in row `n` (1-10); absent beyond `lobby.count`. `lobby.<n>.id` also exists but is for the engine, not for the screen |
| `lobby.current.name`, `.players` ("2/4"), `.is_host` ("yes"/"no") | The lobby you are in; absent when in none. `lobby.current.id` is the engine's |
| `lobby.member.<n>.name` | Member `n` of the lobby you are in (n = 1-8, host first); absent beyond the member count |
| `lobby.last_error` | One of the fixed reasons above for the most recent lobby failure; empty after a success |

Signing out removes every `leaderboard.*` and `lobby.*` variable, so the next player never sees the previous player's board, rank or lobby. An unset variable renders as empty text (with a `format:`, the text around `{}` still shows).

`assets/projects/backend_demo/ui/signin.ui.ron` and `ui/leaderboard.ui.ron` are copy-and-edit UI snippets (not loaded by the engine) showing sign-in status/buttons and a top-5 board; paste them into a scene's `ui:` list. `assets/projects/backend_demo_lobby/ui/lobby.ui.ron` is the same for lobbies: a browser with 5 rows, a waiting room with 4 member rows and a "started" panel (see [Lobbies](#lobbies)).

---

## Global environment lighting ✅

Can be set on `ProjectConfig.global_environment` and overrides per-scene lighting if a scene has no environment block.

```ron
global_environment: (
    intensity: 400.0,
    fallback: (
        top_color: (0.1, 0.2, 0.4),
        bottom_color: (0.01, 0.01, 0.01),
    ),
),
```

- `intensity` — IBL strength
- `fallback` — procedural gradient sky used when no `.ktx2` cubemap is specified
- `asset_path` (optional) — path to a `.ktx2` cubemap for full IBL

---

## Schema evolution

When adding fields to any data type:
1. Add the field as `#[serde(default)]` in the Rust struct to keep old files valid.
2. Add an example to the relevant project under `assets/projects/`.
3. Add or update a test in `ironhold_core/tests/ron_validation.rs`.
4. Update this document and `docs/STATUS.md`.

Breaking changes (removing or renaming fields) require a `schema_version` bump.

---

## Migrating `prefabs.ron` from schema_version 1 to 2

`PrefabCatalog` was bumped from version 1 to 2. Two sets of changes are required in every `prefabs.ron`:

### 1. `kind` field — quoted string → bare enum variant

```ron
// Before (v1)           // After (v2)
kind: "actor"      →     kind: Actor
kind: "prop"       →     kind: Prop
kind: "primitive"  →     kind: Primitive
```

### 2. Collider `shape` field — quoted string → bare enum variant

```ron
// Before (v1)           // After (v2)
shape: "Cuboid"    →     shape: Cuboid
shape: "Sphere"    →     shape: Sphere
shape: "Cylinder"  →     shape: Cylinder
```

### 3. Primitive shape — `model:` → `shape:` + `model: ""`

For top-level `kind: Primitive` prefabs that have a shape name in `model:`:

```ron
// Before (v1)
"my_cube": (
    kind: "primitive",
    model: "Cuboid",
    primitive: ( size: (2.0, 1.0, 2.0) ),
)

// After (v2)
"my_cube": (
    kind: Primitive,
    model: "",
    shape: Cuboid,
    primitive: ( size: (2.0, 1.0, 2.0) ),
)
```

### 4. Child `shape` — quoted string → bare enum variant

For `ChildPrimitiveDef` entries in `children:` lists:

```ron
// Before (v1)
( shape: "Sphere", primitive: (radius: 0.5), ... )

// After (v2)
( shape: Sphere, primitive: (radius: 0.5), ... )
```

Composite primitives (those that only have `children:`, no top-level `shape:`) do not need a `shape:` field — only single-mesh primitives do.

### 5. Bump `schema_version`

```ron
schema_version: 1  →  schema_version: 2
```
