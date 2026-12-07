# WASM best practices (web and mobile)

Developer checklist for keeping the web build small, fast and mobile-friendly.
Every item is labelled **Done**, **Not done**, **Unknown** or **N/A**, with evidence. Re-measure and
update the date when you change a number. Last reviewed: 2026-12-07.

**"Mobile" here means mobile browsers** (e.g. Safari on iOS, Chrome on Android) running the web
build, not native apps. That makes the per-tab memory limits, GPU backend support and touch input of
those browsers directly relevant.

Size budget (set by Frank): **~50 MB optimum for performance**, **95 MB warning**, **100 MB hard limit**
(GitHub Pages / push limit). See the release step in the root `CLAUDE.md`.

## 1. Measured facts

| Fact | Value | Evidence |
|---|---|---|
| Release `.wasm` size | 32.8 MB (32,817,022 bytes), `pkg/` build of 2026-11-16 | `ls -l pkg/ironhold_web_bg.wasm` |
| gzip -9 size (local measurement) | ~10.4 MB | measured 2026-12-07 |
| Brotli size | not measured (no brotli tool available at review time) | — |
| Release profile | `opt-level="s"`, `lto="thin"`, `codegen-units=1`, `debug=false` | root `Cargo.toml` |
| wasm-opt | `-Oz`; cut the build from 93.2 MiB to 30.6 MiB. Do not disable without re-measuring | `crates/ironhold_web/Cargo.toml` |
| Dev build | ~190 MB with debug info; never commit | `.githooks/pre-commit`, `.claude/hooks/prevent_dev_wasm_commit.py` |

## 2. Practices

| Practice | Status | Notes |
|---|---|---|
| Stream-compile the module (`instantiateStreaming`) | **Done** (by the generated glue) | `pkg/ironhold_web.js` uses it and falls back to `arrayBuffer()` only if the MIME type is not `application/wasm`. `serve.py` sets the MIME type. Never hand-roll a loader that fetches into an ArrayBuffer. Whether GitHub Pages serves `application/wasm`: **Unknown** (not tested). |
| Strip debug info in release | **Done** | see profile above. Possible extra levers, **not measured**: `panic = "abort"`, `strip = true`, trimming Bevy features. Measure size and frame time before adopting. |
| Brotli/gzip on the wire | **Unknown**, low priority | Saves bandwidth and download time only. It does **not** reduce RAM: the browser decompresses and compiles the full module, so the uncompressed size is what counts for memory and startup. GitHub Pages controls compression; we cannot configure it. `serve.py` sends no `Content-Encoding`. Check the live URL with `curl -I -H "Accept-Encoding: br,gzip"` and record the result here; only a lever if we move to a host we control. |
| Keep the in-memory footprint small | **Not measured** | This is what drives mobile performance and tab crashes. Memory is more than the `.wasm` file: compiled module code + wasm linear memory (heap, grows and never shrinks) + decoded assets (PNG expands to RGBA8) + GPU resources (textures, buffers, render targets). Track each separately; see section 5. |
| Split the module / lazy-load code | **N/A** | one monolithic Bevy `cdylib`; no dynamic linking on wasm. The size lever is dependency and feature hygiene (Bevy features in the root `Cargo.toml`, keeping `inspector` out of release). Content is already lazy: `Action::PreloadPrefab`, the `SPAWNS_PER_FRAME` spawn cap and pipeline warmup. |
| Keep memory low for mobile browsers | **Not done / Unknown** | applies to the target: mobile browsers enforce per-tab memory caps well below desktop (exact limits per device: Unknown, measure). No heap or memory measurements exist yet. Real-device check is the open backlog item "Verify mobile/tablet web behaviour on real devices". |
| Cap the render resolution | **Done** | `play.html` caps the backing store by a pixel budget (3.69 MP, DPR-aware, `?px_budget=` override). **Not done:** a lower budget for phones. |
| Test mobile at DPR 1 | **Done** (documented) | `docs/dev/browser_tests.md`. |

## 3. Repo-specific traps

- **Dev/prod parity:** `serve.py` sends COOP/COEP headers, GitHub Pages cannot. Never rely on
  threads or `SharedArrayBuffer`; local runs are not representative here. A comment in `serve.py`
  ties these headers to wgpu choosing WebGPU: re-check that claim.
- **Assets, not code, are the real size risk:** `assets/` is ~202 MB. Bevy has only png/jpeg/wav/
  vorbis/mp3 enabled (no KTX2/Basis), so every PNG expands to RGBA8 in GPU memory. Define a size
  budget per scene and consider KTX2/Basis and downscaling for mobile.
- **Loading on flaky networks:** a failed scene asset fetch has no timeout or retry and hangs
  (open backlog item).
- **Logging:** `?log=debug` records a perf mark per line and grows memory (`docs/dev/browser_tests.md`).
- **Never** commit a `--dev` build or ship `inspector`.

## 4. Backend matrix

| Build | Command | Browsers | Notes |
|---|---|---|---|
| WebGPU (default) | `--features webgpu` | Chrome/Edge 113+ | `play.html` states this requirement. |
| WebGL2 fallback | no `webgpu` feature | wider support | tested only via an ANGLE flow; no documented per-feature limits (e.g. no compute shaders). |

WebGPU availability per mobile browser (Chrome on Android, Safari on iOS, Firefox) and device: **Unknown**,
not verified here; check current browser support tables and test on real devices before deciding.
This is the largest lever for mobile browser support and should be decided deliberately.
Also **Not done / Unknown:** touch input (core reads none yet), canvas size on phones, and how
`play.html` degrades when WebGPU is missing (it currently just states a Chrome/Edge requirement).

## 5. Memory budget (to measure, not yet known)

The 50 MB / 95 MB / 100 MB limits are on the uncompressed `.wasm` file. For mobile browsers the
runtime footprint matters more. Record these per release, on a real phone and on desktop, for the
heaviest demo projects:

| Component | How to measure | Status |
|---|---|---|
| Compiled module | Browser memory tools (remote debugging) | Unknown |
| Wasm linear memory (peak, after a long session) | `WebAssembly.Memory` buffer size via `?log`-free build, devtools | Unknown |
| Decoded assets (textures, audio, GLB) | per-scene asset list x decoded size | Unknown |
| GPU memory (textures, render targets, pixel budget) | devtools / adapter limits | Unknown |
| Growth over a long session (leaks, per-frame allocation) | soak test | Unknown |

Fill in the table, then set a per-device total budget. Do not guess iOS or Android limits: measure.

## 6. Open decisions for Frank

1. **Mobile browser support target.** Options: (a) WebGPU only (mobile browsers that support it),
   (b) also ship a WebGL2 build for browsers without WebGPU. (b) widens reach but needs per-feature
   limit docs, a second tested build and real-device testing. Recommendation: first record which
   target mobile browsers/devices matter and check their WebGPU support, then decide.
2. **Asset budget and compression.** Options: keep PNG; add KTX2/Basis and a per-scene budget.
   Recommendation: set the budget first, measure on a real phone, then decide on KTX2.
3. **Extra size levers** (`panic = "abort"`, `strip`, Bevy feature trimming): only if the size gets
   close to the 50 MB optimum again.
