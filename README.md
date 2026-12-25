# Ironhold-lib

Data-driven, cross-platform game runtime built on **Bevy 0.18**. Games are authored in **RON files** — no recompiling required for most content changes.

## Play it live

**Project Gallery:** https://frankvangeest.github.io/ironhold-lib/index.html

---

## What you can build today — without recompiling

Everything below is controlled by `.ron` files and assets. You write data, the runtime does the rest.

### Project & scene setup
- Define a project entry point, initial scene, and global key bindings in `{name}.project.ron`
- Each scene is a `{name}.scene.ron` that spawns entities, configures lighting, and declares UI
- Reference all assets (models, textures, audio, materials) by key from a central `assets.ron` catalog
- Define reusable entity templates (prefabs) in `prefabs/prefabs.ron`

### Entities
- Spawn **GLB models** by asset catalog key, with full transform (position, rotation, scale)
- Spawn **primitive shapes** (Cuboid, Sphere, Cylinder, Capsule3d, Cone, Torus, ConicalFrustum) — no models required
- Build **composite objects** from multiple primitives using child prefabs: trees, houses, fences, lamps
- Add **static physics colliders** to any primitive prefab with `physics: true`
- Define named **spawn points** in the scene for scripted placement

### Players & cameras
- Add a **3rd-person player** by tagging a capsule prefab with `"player"`:
  - Physics-based character controller (WASD + orbit camera)
  - Walk speed, run speed, rotation speed configurable per prefab
  - Animation policy: map semantic clip IDs to your glTF animation names
- Add a **free-flying camera** by tagging any prefab with `"flycam"` (WASD + mouse look, no model needed)

### Terrain
- Heightmap-based terrain from a greyscale PNG
- Splatmap material blending across up to 4 texture layers
- Chunk size and world scale configurable per scene

### Lighting
- Per-scene **ambient light** (color + brightness)
- Per-scene **directional sun** (color, intensity, rotation, shadow toggle)
- **Tonemapping** per scene: `AcesFitted` (default), `Reinhard`, `ReinhardLuminance`, `None`, `SomewhatBoringDisplayTransform`
- Project-level **fallback environment**: procedural gradient sky or HDR cubemap (`.ktx2`)

### UI
- **Buttons** — position, size, label, and action trigger; all data-driven
- **Labels** — static or dynamically updated (e.g. the `flycam_position` label updates every frame)
- **Panels** — centered layouts with background color, padding, gap, and width for menus and overlays

### Game logic — no Rust required

All game logic lives in one file, `logic/state_machine.ron`. Start flat — just react to events —
and add states/transitions only when you actually need modes (menu vs. playing vs. paused):

```ron
// logic/state_machine.ron — flat form: no states needed for a single-scene game
(
    schema_version: 1,
    global_on: [
        ( event: "ui.button_pressed:play", do_actions: [ LoadScene("scenes/main.scene.ron") ] ),
        ( event: "entity.collected:coin_01", do_actions: [ IncrementVariable("score", 1) ] ),
    ],
)
```

Once a game has real modes, add `states` and `transitions` — a state's own `on:` list only fires
while that state is active, and a `transitions` entry is what actually changes state (running the
destination state's `entry_actions` and the source state's `exit_actions` along the way):

```ron
(
    schema_version: 1,
    initial_state: "menu",
    states: [
        ( name: "menu", on: [ ( event: "ui.button_pressed:play", do_actions: [] ) ] ),
        ( name: "playing", entry_actions: [ LoadScene("scenes/main.scene.ron") ] ),
    ],
    transitions: [
        ( from: "menu", on: "ui.button_pressed:play", to: "playing" ),
    ],
)
```

**Events you can react to:**

| Event | When it fires |
|-------|--------------|
| `ui.button_pressed:<id>` | A UI button is clicked |
| `scene.ready:<name>` | Scene fully spawned |
| `scene.requested:<name>` | Load initiated |
| `scene.loaded:<name>` | RON deserialized, before entity spawn |
| `scene.unloading:<name>` | Before a scene is replaced |
| Any key in `global_key_bindings` | Key pressed (e.g. `"Escape": "toggle_pause"`) |

**Actions you can trigger:**

| Action | Effect |
|--------|--------|
| `LoadScene("scenes/main.scene.ron")` | Replace the current scene |
| `LoadSceneOverlay("scenes/pause.scene.ron")` | Open an overlay (a menu; add `PauseGame` to also freeze the game) |
| `UnloadOverlay` | Close the active overlay |
| `PauseGame` / `ResumeGame` / `TogglePause` | Freeze / unfreeze / flip the simulation (`PauseGame`+`ResumeGame` as a pair in a paused state's entry/exit actions; `TogglePause` for flat projects) |
| `PlayAnimation("dance")` | Play a named animation on the player |
| `PlaySound(key: "click")` | Fire-and-forget audio by catalog key |
| `PlayMusicLoop(key: "bg_music")` | Start a looping background track |
| `StopMusic` | Stop the background track |
| `SetVolume(75)` | Set global volume (0–100) |
| `Spawn(prefab: "barrel", id: "barrel_01")` | Spawn a prefab at runtime |
| `Despawn("barrel_01")` | Remove a spawned entity |
| `PreloadScene("scenes/next.scene.ron")` | Warm the asset cache in advance |
| `Quit` | Close the game (native); on the web it only emits `app.quit_unsupported` |
| `Log("message")` | Emit an info log line |
| `EmitEvent("name")` | Fire a custom event other bindings/transitions can react to |

### Materials & shaders
- **Standard PBR** — base color, texture maps, metallic, roughness; embedded in your GLB or overridden per-prefab
- **Custom WGSL shaders** — author a `.wgsl` fragment shader, declare uniforms in `assets.ron`, reference it from a prefab; the engine handles the rest
- **Per-model transform corrections** — `overrides/model_fixes.ron` fixes pivot offsets, axis rotations, or scale mismatches without touching the asset file

---

## Example projects

| Project | What it shows |
|---------|---------------|
| `quick_scene` | Minimal starting point: GLB model, start-menu, single scene load |
| `3rd_person_game_demo` | Animated 3D character, full FSM (menu → playing → paused), orbit camera |
| `terrain_demo` | Heightmap terrain, splatmap texture blending, fly camera |
| `custom_materials` | Custom WGSL shaders on primitive shapes via `assets.ron` |
| `primitive_world` | Entire world from geometric primitives: trees, cottages, fences, a pond, a village |
| `ui_demo` | Nestable flexbox `Group` UI layouts: rows in columns, `SpaceBetween`, spacers, and screen-edge anchoring with no pixel coordinates |
| `backend_demo` | Online features without code: sign in, submit a score and read a top-5 leaderboard through `backend.ron` (an in-memory `fake://` test backend that needs no server), with copy-and-edit UI snippets in `ui/` |
| `backend_demo_online` | The same demo against a real Nakama server over https (`endpoint` + `server_key` in `backend.ron`); only works with the public demo server it points at |
| `backend_demo_lobby` | Lobbies without code: list, create, join, leave and start through `backend.ron` (`features: [Lobbies]`, `lobby_names`), a waiting room, and the failure reasons, on the in-memory `fake://` test backend by default (pretend players), and natively with `--backend` against a lobby-enabled server it finds real players (no shared play yet); copy-and-edit UI snippets in `ui/` |
| `first_person_starter` | A first-person starting point for a shooter: the male character seen through a `FirstPerson` camera, keyboard + mouse and gamepad controls (`controls: FirstPerson`, sprint on the left trigger), mouse capture, a crosshair and a small test arena |

---

## Quick Start

### Native (Windows / Linux / macOS)

```bash
# Default project (quick_scene)
cargo run -p ironhold_native

# Specific project
cargo run -p ironhold_native -- --project primitive_world

# With Bevy inspector overlay
cargo run -p ironhold_native --all-features -- --project 3rd_person_game_demo
```

### Web / WASM

Prerequisites: `wasm-pack`, `rustup target add wasm32-unknown-unknown`

```bash
# Build (only needed if you make changes to the Rust code)
wasm-pack build crates/ironhold_web --target web --out-dir ../../pkg

# Serve (no-cache, port 8000)
python serve.py
```

Open `http://localhost:8000` for the gallery, or `http://localhost:8000/play.html?project=primitive_world` to run a specific project.

Or skip the build and **[play live on GitHub Pages](https://frankvangeest.github.io/ironhold-lib/index.html)**.

### Tests

```bash
# All unit + integration tests
cargo test -p ironhold_core

# Full browser test suite (builds WASM, starts server, runs headless Chromium)
python test_web.py

# Re-test without rebuilding WASM
python test_web.py --skip-build
```

---

## Creating a new project

Minimum file structure:

```
assets/projects/{name}/
  {name}.project.ron          ← entry point (schema v2 or v3)
  assets.ron                  ← model / texture / audio / material catalog
  prefabs/prefabs.ron         ← named entity templates
  scenes/{scene}.scene.ron    ← one file per scene
  logic/state_machine.ron     ← game logic (flat global_on, or states/transitions for modes)
  overrides/model_fixes.ron   ← optional GLB transform corrections
```

Full schema reference: [`docs/20_data_formats.md`](docs/20_data_formats.md)

---

## Documentation

Everything is indexed, with an audience tag per doc, in [`docs/README.md`](docs/README.md).

**Making a game (no Rust needed)** — start with [Getting started in 5 minutes](docs/00_overview.md#getting-started-in-5-minutes).

| File | Contents |
|------|----------|
| [`docs/20_data_formats.md`](docs/20_data_formats.md) | Full RON schema reference — the main authoring guide |
| [`docs/15_authoring_tools.md`](docs/15_authoring_tools.md) | Check, watch and inspect your project with the optional `ironhold` tool |
| [`docs/30_runtime_events_and_logic.md`](docs/30_runtime_events_and_logic.md) | Events, actions, FSM semantics |
| [`docs/25_custom_shaders.md`](docs/25_custom_shaders.md) | Custom WGSL shaders: authoring, bindings, uniform packing |
| [`docs/05_art_style.md`](docs/05_art_style.md) | Art style and asset guidance |
| [`docs/00_overview.md`](docs/00_overview.md#getting-started-in-5-minutes) | Getting started, goals and vision |
| [`docs/STATUS.md`](docs/STATUS.md) | Implementation status matrix |

**Developing the library** (`docs/dev/`)

| File | Contents |
|------|----------|
| [`docs/dev/60_contributing.md`](docs/dev/60_contributing.md) | Contributing guidelines, workflow, tests, adding validate checks |
| [`docs/dev/10_architecture.md`](docs/dev/10_architecture.md) | Crate structure, runtime pipeline, asset discovery |
| [`docs/dev/40_determinism_and_networking.md`](docs/dev/40_determinism_and_networking.md) | Future: determinism + multiplayer |
| [`docs/dev/50_roadmap_and_milestones.md`](docs/dev/50_roadmap_and_milestones.md) | Milestones and roadmap |
| [`docs/dev/70_profiling.md`](docs/dev/70_profiling.md) | Profiling and performance analysis |
| [`docs/dev/browser_tests.md`](docs/dev/browser_tests.md) | Browser test suite |
| [`docs/dev/backend_dev_stack.md`](docs/dev/backend_dev_stack.md) | Local Nakama for development (`backend/`, engine developers) |

---

## Contributing

Contributions welcome — especially around documentation, new example projects, new event/action types, and capability systems. Please keep behaviors data-driven, capabilities modular, and web/native parity in mind.

See [`docs/dev/60_contributing.md`](docs/dev/60_contributing.md).

---

## License

MIT — see `LICENSE-MIT.txt`.
Apache 2.0 — see `LICENSE-APACHE.txt`.
CC0 — see `LICENSE-ASSETS-CC0.txt`.
