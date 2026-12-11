# Browser Test Suite (`test_web.py`)

Runs headless Chromium tests against the built WASM package. Requires `playwright install chromium` (one-time).

## Test categories

| Category | Tests | What it checks |
|----------|-------|----------------|
| `smoke` | one per project | Page loads, `<canvas>` appears, `app_state` reaches `InGame`, no JS/Rust errors |
| `action` | `dance_button` | Clicking the Dance button (canvas coords) fires `PlayAnimation` via the rules pipeline |
| `transition` | `start_game` | Clicking Start Game transitions `start_menu.scene.ron` → `main.scene.ron` |
| `baseline` | one per project | Screenshot diff vs stored baseline stays under 2% changed pixels |
| `navigation` | `pause_menu_flow` | Full menu flow: start menu → main → Esc (pause) → Esc (close) → Esc (pause) → Resume; screenshot at each step |

## Screenshot layout

```
screenshot_baselines/scenes/      ← committed to git; scene baselines used in gallery
screenshot_baselines/pause_nav/   ← committed to git; navigation step baselines
screenshots/                      ← gitignored; current/comparison files written here
```

Run `python test_web.py --update-baselines` after any intentional rendering change.
Run `python test_web.py --update-baseline <name>` to update a single project or `pause_nav`.
`play.html` shows a static navigation bar above the game canvas; the suite loads pages with `?testing=1`, which removes it (and the loading overlay) so canvas coordinates are exact. Add `?bar=hidden` to hide only the bar when playing by hand.
Run `python test_web.py --project <name>` to restrict all test categories to one project (repeatable). Useful when iterating on a single project: `python test_web.py --project entity_logic_demo --update-baselines --skip-build`.

## Rendering backend flags

By default the test suite runs headless Chromium with GL/ANGLE (WebGL2). Two flags select alternative backends:

| Flag | Backend | Headless | When to use |
|------|---------|----------|-------------|
| _(none)_ | GL/ANGLE (WebGL2) | yes | Everyday CI loop; fast, stable baselines |
| `--webgpu` | SwiftShader via Vulkan/Dawn | yes | Verify the WebGPU code path (e.g. after enabling deferred rendering); no GPU required |
| `--real-gpu` | Real D3D12/Vulkan GPU | **no** | Final hardware validation; requires a display |

`--webgpu` and `--real-gpu` are mutually exclusive.

> **Build note:** `--webgpu` in `test_web.py` selects the Chromium rendering backend only. The default WASM build already uses `--features webgpu`, so the Bevy and Chromium backends match out of the box:
> ```bash
> python test_web.py --webgpu --skip-build   # uses the existing pkg/ (built with --features webgpu)
> ```
> To test the WebGL2 fallback path, build without the feature flag first:
> ```bash
> wasm-pack build crates/ironhold_web --target web --out-dir ../../pkg --dev  # no --features webgpu
> python test_web.py --skip-build   # GL/ANGLE backend matches the WebGL2 WASM build
> ```
> WebGPU builds require Chrome 113+ or Edge 113+ — Firefox and Safari are not fully supported.

> **Baseline note:** `--real-gpu` (WebGPU in a visible Chromium window, using the standard `--features webgpu` dev build) is now the preferred way to capture new baselines and to run the suite interactively; headless GL/ANGLE with a WebGL2 build is the fallback / CI path. Baselines captured before 2026-10-06 (all except `ui_demo_main` and `3rd_person_game_demo_options`) came from headless GL/ANGLE, so a `--real-gpu` run may show pixel-level differences on scenes you did not change (observed: `pause_nav/02_main_scene` at 5.15% vs the 4% threshold, a stale baseline — it predates the loaded action-bar icons — on top of backend differences). Update only the baselines for what your change affected (`--project <name>` / `--update-baseline <name>`); regenerating *all* baselines under `--real-gpu` is a separate cleanup.
>
> **Machine note (2026-10-06):** headless `--webgpu` (SwiftShader) fails here with `No available adapters. Unable to find a GPU!` and the default GL mode needs a WebGL2 build, so on this machine use `--real-gpu`.
>
> **Ports:** the suite starts its own `serve.py` on port **8001** (`--port N` to change), separate from the default 8000 you use for `python serve.py` playtests. `test_web.py` does not detect a failed bind, so a leftover server on its port makes it silently use that server.

## `DebugState` resource

The test harness reads a hidden `<div id="debug-state">` updated every frame by the WASM runtime:
```json
{"frame": 42, "app_state": "InGame", "last_action": "PlayAnimation(\"dance\")", "scene": "projects/quick_scene/scenes/main.scene.ron", "logic_state": "", "score": 0, "window_size": [1280, 720], "ui_scale": 1, "run_mode": "live", "sim_tick": 2688}
```
`window_size` is the engine's logical window size and `ui_scale` its `UiScale`; the responsive tests wait on them to know a resize has landed. `run_mode` is `"live"` or `"static"` (see "Static baselines"); `test_screenshot_scene_baseline` asserts it so an ignored `?static=1` cannot silently produce unfrozen baselines.
Written by `sync_debug_state_to_dom` (WASM-only, `PostUpdate`) in `ironhold_core/src/lib.rs`, which builds the JSON with the pure `debug_state_json`: every string field is JSON-escaped, so a `Log("say \"hi\"")` or a `<`/`&` in an authored string cannot break the parse (`test_debug_state_json_is_valid_for_hostile_strings` round-trips hostile strings through `serde_json`). It is written as the element's text content, not as HTML.

## Responsive matrix (`--responsive`)

`python test_web.py --responsive --real-gpu --skip-build` runs **instead of** the main suite: one new browser context per viewport/device (`RESPONSIVE_MATRIX`: 1920x1080, 1024x768, 768x1024, 844x390 and 390x844 with mobile emulation + touch) for `ui_demo` and the `3rd_person_game_demo` main scene. Each entry asserts the engine's `window_size` equals the viewport, `ui_scale` equals the expected value (1.0, except `ui_demo` which sets `ui_scale` with a 1280x720 reference and is checked against an independent Python copy of the formula: `expected_ui_scale` in `test_web.py`; keep that reference at 1280x720 so the project's main baseline stays a real regression check), there is exactly one canvas that fills the viewport with no page scroll, and diffs a screenshot against `screenshot_baselines/responsive/{project}_{scene}_{viewport}.png` (its own folder; the gallery reads `scenes/`). It also runs a resize-in-place test (one page, five viewport sizes) and a **touch** test (`touchscreen.tap` on quick_scene's Dance button). Baselines are GPU-captured, so use `--real-gpu`; `--update-baseline responsive` (all) or an entry key such as `ui_demo_main_390x844` re-captures, and `--project` limits the projects. Re-capture the `3rd_person_game_demo` entries when its HUD is retrofitted onto `Group`.

**HiDPI is tested with a real device scale factor, never with Playwright's `device_scale_factor`.** That emulation makes `ResizeObserver`'s `devicePixelContentBoxSize` report the CSS size (an 800x600 element reports `[800,600]` at 1x, 2x and 3x), which is what winit's web backend reads for the canvas's physical size, so the engine would see a window of CSS/dpr (UI 2x too large and cut off). A real display reports CSS x dpr and the engine is correct. `test_real_hidpi` therefore launches a separate Chromium with `--force-device-scale-factor=2` (and `=3`) and `no_viewport=True`, and asserts the engine `window_size` equals the canvas CSS size and the canvas backing store is CSS x dpr. Do not add a `device_scale_factor` entry to the matrix. It opens `?px_budget=off`: at DPR 3 the default window exceeds the render budget, and the render-budget cap (see "Canvas host" below) would make the canvas's transformed rect and the engine's window differ by k.

**Manual mobile checks have the same trap.** Chrome DevTools device emulation uses the same CDP override, so with a phone preset (DPR 2 or 3) the engine sees a window of CSS/dpr: `ui_scale` pins at `min_scale`, the layout is a fraction of the real size, and a tap lands on a different button than the one under the finger (found 2026-10-12 on `ui_demo`). Check mobile layout and touch in a DevTools custom device at **DPR 1**, or on a real phone. Tracked in `planning/backlog.md`.

## Load-failure cases (`--load-failure`)

`python test_web.py --load-failure --real-gpu --skip-build` runs the fatal load-failure screen (S1b-0) in the browser instead of the main suite. The broken projects are the **headless Rust tests' fixtures**, `crates/ironhold_core/tests/fixtures/load_failure/<name>/<name>.project.ron` plus its relative catalogs; nothing is copied into `assets/`. For each case the suite installs a Playwright route on `**/assets/projects/<name>/**` (class `FixtureRoute`) that answers from the fixture folder with `text/plain`, and answers **404** for a file that is not there, so a missing file is a real 404 to the engine. It then opens `play.html?project=<name>&testing=1` through `open_project`.

- **Structural asserts** (no pixels): `#debug-state` reports `app_state == "LoadFailed"` and `load_error` contains the expected pieces for the case (file path, `line N, col M`, `named by <field>`, `file not found`, the hint). The strings are copied from `load_failure.rs` and the fixtures; if that wording changes, change `LOAD_FAILURE_CASES` with it. Cases: `parse_error` (the `rules_path` hint), `removed_split_sibling` (a prefab with the removed `split:`; the `screen_layout` hint), `bad_state_machine`, `two_bad` (both files), `missing_catalog`, `all_missing` (all six catalog fields), `bad_state_machine_ui_scale` and `does_not_exist` (no fixture: all 404, the name-must-match hint). Browser console errors other than the expected failure messages (the engine logs `error!` on purpose, and each 404 is logged by the browser) fail a case; page errors and fatal logs always fail it.
- **Recovery** (`load_failure:recovery`): the route first serves `bad_state_machine`, the test asserts `LoadFailed`, then the route serves the `valid` fixture for the same URLs and the page is reloaded; `app_state` must leave `LoadFailed` and `load_error` must be empty. (`valid` names a start scene it does not contain, so it ends in `LoadingScene`, not `InGame`.)
- **Baselines** are layout only, in `screenshot_baselines/load_failure/` (its own folder, so the gallery never reads it), keyed `<fixture>_<viewport>`: `parse_error_desktop`, `bad_state_machine_desktop`, `two_bad_desktop`, `missing_catalog_desktop`, `removed_split_sibling_desktop` (1280x720), and `parse_error_360x640`, `two_bad_360x640`, `bad_state_machine_ui_scale_360x640` (360x640, DPR 1, mobile emulation). The last one checks that the panel font is not shrunk by the project's `ui_scale` (the suite also asserts `ui_scale` is 0.5 there). A missing baseline is created on the first run; compare with `BASELINE_DIFF_THRESHOLD`; `--real-gpu` only, like every baseline.
- **Re-capture:** `python test_web.py --load-failure --real-gpu --skip-build --update-baseline parse_error_360x640` (a key), `--update-baseline load_failure` (all), or a fixture name. `--project <fixture>` limits the cases (the recovery check is skipped then).
- A manual version of the same playtest: copy a fixture to `assets/projects/<name>/` (the file name must be `<name>.project.ron`) and open `play.html?project=<name>`; delete the copy afterwards and never commit it.

## Canvas host (`#ironhold-canvas`)

`play.html` is exactly one viewport tall: the 44px top bar (hidden by `?bar=hidden` and `?testing=1`) above a `.game-host` flex box that takes the rest, with the engine's `<canvas id="ironhold-canvas">` inside it. `start_app` sets `Window.canvas = "#ironhold-canvas"` and `fit_canvas_to_parent: true`, so Bevy sizes the canvas to 100% of its parent (the render-budget scaler below, which fills the host) and it follows browser resizes. Under `?testing=1` the host is the whole viewport, so the suite's fixed 1280x720 context still yields a 1280x720 canvas (any other size makes `compare_screenshots` return `1.0`). **`play.html` needs a `pkg/` built from the same commit:** a stale `pkg/` does not know the selector and appends its own fixed-size canvas to `<body>`, leaving the authored one empty. The reverse also holds: a **new** `pkg/` on a page without `<canvas id="ironhold-canvas">` panics before its first frame (`bevy_winit` 0.18: "Cannot find element: #ironhold-canvas"), so any other page that hosts the engine (an embed, a second runner page) must contain that canvas. Only `play.html` hosts the engine today. Rebuild before running the suite after pulling a change to either file.

**Render budget (pixel cap).** The canvas sits inside `<div class="canvas-scaler" id="ironhold-scaler">` (Bevy's `fit_canvas_to_parent` fills the scaler, not `.game-host`). The backing store is CSS size x devicePixelRatio (wgpu writes `canvas.width/height` from the size winit's ResizeObserver reports, measured before any CSS transform), so a 4K monitor at DPR 1.5 would render ~8 MP. `play.html` caps it at `BUDGET_PX` (3,686,400 = 2560x1440): when `cssW*cssH*dpr^2` exceeds it, it sets `--k = sqrt(that / budget)` (rounded **up** to 0.05, limited so the engine's logical window stays at least 1280x720), and the scaler becomes 1/k of the host's size and is `transform: scale(k)`d back up, so the picture still fills the host. `--k` is 1 (an identity) at or under the budget, so every baseline and matrix entry (max 1920x1080 at DPR 1) is unaffected. `window.ironholdRenderScale` exposes k; `?px_budget=<megapixels>` overrides the budget and `?px_budget=off` disables the cap (used by `test_real_hidpi`, which checks the uncapped backing store). Pointer positions are element-local in winit (`offsetX/offsetY`), so they stay correct under the transform. A page that embeds the engine without this wrapper renders uncapped. `test_render_budget` (`--responsive`) loads a 3840x2160 viewport and asserts the backing store is within the budget and the picture still fills the viewport; real-DPR and pointer-mapping behaviour is part of the manual playtest (click a UI button and a world target at k > 1).

## Readiness signal (`body[data-ready]`)

"The engine is ready" means its first frame has run, **not** that a `<canvas>` exists (the canvas can be in the DOM before the wasm has loaded). `play.html` sets a `data-ready` attribute on `<body>` the first time `#debug-state` has content (the first `sync_debug_state_to_dom` write), and hides its loading overlay at the same moment. `test_web.py`'s `open_project` waits on `body[data-ready]` (state `attached`) instead of `canvas`. If a run times out waiting for it, the engine never completed a frame (wasm load failure, no WebGPU adapter, a panic before the first frame); check the console errors the harness collected. A project whose `.project.ron` or catalog fails to load does complete frames: it shows the engine's error screen, `#debug-state` reports `app_state == "LoadFailed"` and `load_error` holds the text, so a failed load is an assertion on those two fields, not a timeout.

## URL project selection

The WASM build reads `?project=<name>` from the URL (e.g. `?project=terrain_demo`) and passes it to `start_app_with` (an `AppOptions`). Implemented in `ironhold_web/src/lib.rs`.

## Seeing the action trace (`?log=debug`)

The browser console shows `info!` and above. The per-action trace (each action the logic binds and each action the executor runs: `SpawnEffect`, `SetVariable`, `ModifyStat`, `PlaySound`, `EmitEvent`, ...) logs at `debug!` on the `ironhold::action` target, so a self-requeueing behaviour such as the campfire in `primitive_world` does not flood it. Add `?log=debug` to the page URL (`play.html?project=primitive_world&log=debug`) to see the trace without rebuilding. Any other value is a list of log filter directives added to the default, e.g. `&log=ironhold::action=debug,wgpu=warn`. State transitions, lifecycle actions (`LoadScene`, `Quit`, `Log`, music and volume) and every warning always show. Native: `cargo run -p ironhold_native -- --project <name> --log debug` (`RUST_LOG` replaces the engine's filter instead of adding to it, so with it use `RUST_LOG=info,wgpu=error,naga=warn,ironhold::action=debug`).

Notes: the web logger prints every level with `console.log` (DevTools' level filter cannot isolate warnings), and it records each printed line as a browser performance mark, so leaving `?log=debug` on for a long session grows memory. Use it for a short debugging session, not a soak test. Implemented through `AppOptions.log_filter` and `ironhold_core::resolve_log_filter`.

## Web Audio unlock (`window.__ironholdAudioContexts`)

Browsers create an `AudioContext` suspended until a user gesture, and the engine's audio backend (cpal webaudio) resumes it only once at startup, so on a direct visit or reload it stayed silent after a click. `play.html` wraps the `AudioContext` constructor (a `Proxy`) in an inline classic script placed **above** the module script, records each context, and calls `resume()` on `pointerdown`, `pointerup`, `keydown` and `touchend`. The order is load-bearing: the wasm-bindgen glue captures the constructor when `ironhold_web.js` is evaluated, so the wrapper must run first (never `async`/`defer`, never moved below the module, never installed from wasm). `window.__ironholdAudioContexts` (read-only getter, copy of the list) exposes the contexts: `.map(c => c.state)` should read `["running"]` after the first click. `test_web.py` step `audio:unlock_on_first_click` uses a fresh `BrowserContext`, asserts `suspended` before the click (a precondition failure otherwise, never a pass) and `running` after it.

**Contract for engine work:** the page-level listener resumes anything that is not running, so game semantics (pause, mute) must use `GlobalVolume`, never `AudioContext.suspend()`.

## Static baselines (`?static=1`)

Single-scene baseline shots are captured in **static mode**: `play.html?project=..&scene=..&testing=1&static=1`. The engine holds the simulation from the very first frame (`PauseHold::Static` on `SimClock`, seeded by `start_app_with` for `RunMode::Static`), so virtual time stays exactly 0 and a screenshot is pixel-identical across runs (verified: two consecutive `--real-gpu` runs diff 0.00%). Shader `globals.time` is virtual time, so animated shaders (`custom_pulse`, water) are frozen at 0 too. `?static=1` is honoured **only together with `testing=1`** (`open_project` always sends it); on its own it logs a console warning and is ignored, so a shared link can never leave a player in a frozen-looking game. Native builds always run `Live`.

What keeps running: rendering, asset and scene loading (they count frames, not time), the UI, your rules and the executor, audio, button clicks (so `LoadScene` works), and the debug frame counter. What stays frozen: every `FixedUpdate` system (physics, player, NPC AI, `motion`, trigger zones), particles (nothing emits, so a scene whose point is a particle effect shows none), delayed events and timers (a splash scene's `EmitEventAfterDelay` never fires, so its baseline is its first frame), animation transitions (frozen mid-fade, and animation stays at frame 0 of the initial clip), camera shake and blend, camera follow smoothing (a `Follow` camera with `smoothing > 0` stays at its spawn position), and the 5 s reveal failsafe (a model with a broken animation policy stays invisible). Bodies sit at their authored transforms (Rapier never steps).

A static hold never emits `game.paused` / `game.resumed` (`PauseHold::announces`), so a project that opens its pause menu from `game.paused` does not open it in a screenshot. `PauseGame` while the static hold is held still announces, and `ResumeGame` then emits `game.resumed` while the simulation stays held (only the `Menu` hold is released).

Rules for the suite:
- Only the single-scene baseline path (`test_screenshot_scene_baseline`) uses `static_mode=True`. `pause_nav` and every other multi-scene navigation flow stays **live**: a hold from boot would freeze the player at spawn and change those baselines for reasons unrelated to what they test.
- `STATIC_EXCLUDED_PROJECTS` in `test_web.py` is per project (there is no per-scene opt-out) and differs from `NON_DETERMINISTIC_SCENES`, which skips the diff for one scene; an excluded project is still captured, live. It keeps projects whose point is motion on live capture: `particles_demo`, `effect_mayhem_demo`, `dynamic_animation_control`, `primitive_world` (its campfire starts on a delayed event, which never fires) and `quick_scene` (its giant and anvil spawn about 20 m above the ground and would hang there; its baseline is also a public gallery image). Rapier never steps in a static run, so **anything authored above its resting height stays at spawn height**: static baselines cannot catch a spawn-placement regression (falling through the floor, spawning under terrain), and the gallery images (`index.html`) taken from them show authored poses. Keep a project live when that matters. When `/new-project` adds a project whose scenes only make sense while moving (particles, seek/freeze demos), add it to that set.
- `SCREENSHOT_SETTLE_FRAMES` stays: freezing the simulation does not make GLB and texture loading finish sooner.
- Re-capture after a change (`--real-gpu`): `python test_web.py --project <name> --real-gpu --skip-build --update-baseline <name>_<scene>`, in its own commit, as for every baseline.

## Canvas coordinate clicks

Bevy UI renders inside the WebGPU canvas, not as DOM elements. Button clicks in tests must use `page.mouse.click(x, y)` with coordinates derived from the scene's `position` + `size/2` fields.
