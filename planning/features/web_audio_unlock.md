# Feature: Resume the Web Audio context on the first user gesture (`play.html`)

_Status: Ready (plan reviewed 2026-11-28 by system-architect and ux-gamedesigner-reviewer; decisions answered by Frank 2026-11-29)_
_Planned at: `030cb82` (2026-11-28)_

Backlog items: Queued > UI > **"`play.html`: resume the Web Audio `AudioContext` on the first user gesture"**; also addresses the symptom in **"WASM AudioContext autoplay-unlock is unreliable"** (Bugs).

## What
No engine or RON schema change. `play.html` makes sure the engine's Web Audio context produces sound after the first click, key press or touch, on a direct visit or a Ctrl+F5 reload as well as when arriving from the gallery. Two demo RON comments that teach a wrong workaround are corrected, and designers get one short doc note.

## Why
Browsers create an `AudioContext` suspended until the page has had a user gesture. Bevy's audio backend creates the context and calls `resume()` exactly once at startup (`cpal` 0.15.3 webaudio `src/host/webaudio/mod.rs:221-223` creates it, `play()` at :406 resumes it), before any gesture. cpal's playback is a chain of `AudioBufferSourceNode`s, each `onended` scheduling the next; while the context is suspended its clock is frozen, so `onended` never fires and the chain stops. Nothing calls `start()` again after the gesture, so even Chrome's "start after a gesture" auto-resume never happens, and a later `resume()` is what restarts the chain. Arriving from the gallery works only because the gallery click carries user activation into the new page. Verified by Frank 2026-11-27 (direct load and Ctrl+F5 stay silent after clicking the canvas); the earlier `entity_logic_demo` finding is in the Bugs item.

## Approach
A classic script in `play.html`, placed **before** the module script that imports `./pkg/ironhold_web.js`, in the same slot as the existing console bridge. **The ordering is load-bearing**: the wasm-bindgen glue captures the constructor once when it is evaluated (`pkg/ironhold_web.js`: `const lAudioContext = (typeof AudioContext !== 'undefined' ? AudioContext : webkitAudioContext ...)`), so a wrapper installed later, or from Rust/wasm at runtime, is never seen. The script must stay a plain inline classic script (not `async`, `defer` or moved after the module); the comment block says so. The GitHub Pages fallback import loads the same glue, so it behaves the same.

1. **Wrap with a `Proxy`** (a `construct` trap) on `window.AudioContext` and `window.webkitAudioContext`, not a subclass: `prototype`, `instanceof`, `.name` and statics stay identical. Wrap each distinct constructor once (if `webkitAudioContext === AudioContext`, do not double-wrap). Record each context in a `Set`. `OfflineAudioContext` is deliberately not wrapped (it never needs a gesture).
2. **Gesture listeners** on `window` (capture, passive): `pointerdown`, `pointerup`, `keydown`, `touchend`. Each calls `resume()` on every recorded context that is `suspended` or `interrupted` (iOS), drops contexts that are `closed`, and ignores a rejected promise (the next gesture retries). Touch activation comes from `pointerup`/`touchend`, mouse from `pointerdown`; `Escape` and other browser-reserved keys do not grant activation, which is harmless because the listeners are permanent. Permanent also covers a context created after the first click, tab-switch and iOS interruptions; the per-event cost is a loop over one or two contexts.
3. Belt and braces: on creation, if `navigator.userActivation?.hasBeenActive`, call `resume()` at once (cpal already resumes in `play()`; this is not the fix).
4. **Test hook:** `window.__ironholdAudioContexts`, defined with `Object.defineProperty` (non-writable getter returning a copy of the list).
5. **Contract for future engine work** (comment block and `docs/dev/browser_tests.md`): this page-level listener resumes anything not running, so game semantics (pause, mute) must use `GlobalVolume`, never `AudioContext.suspend()`, or the next key press would undo it. Relevant to the audio-stutter redesign.

## Not in scope
- A "Click to start" overlay (decision 1; belongs with the Beta 0.7a loading screen).
- Moving the unlock into `ironhold_web` (decision 2, redesign R1) and an engine-visible `audio.unlocked` event (R2, pairs with Beta 0.7a).
- iOS silent switch (needs `navigator.audioSession.type = 'playback'`, Safari 16.4+): separate backlog item.
- Gamepad input: a gamepad button is not a browser user gesture, so a pad-only player (for example `local_coop_demo`) stays silent until one click or key press. Nothing in the engine can change that; documented for designers.
- The audio lag while moving (architect investigation, backlog "Frame/audio stutter").

## Tasks
- [ ] Add the script to `play.html` with the comment block above (why, load-order warning, `GlobalVolume`-only contract, gamepad note).
- [ ] Correct the two demo comments (decision 3): `assets/projects/entity_logic_demo/scenes/start_menu.scene.ron:1-6` and `logic/state_machine.ron:6-7` say the Start click makes the AudioContext start correctly; per the Bugs item it never did, and after this fix any click or key press unlocks audio, so the menu is not an audio gate. Re-run `ron_lint`, `ron_validation` and `cargo test -p ironhold_cli --test validate_projects` after the edit.
- [ ] Browser test in `test_web.py` (fresh `BrowserContext`, not the shared one): wait until `window.__ironholdAudioContexts.length > 0`; **assert `state === 'suspended'` first** and treat anything else as a loud precondition failure or skip, never a pass; then `page.click` the canvas (trusted input, counts as a gesture) and poll for `running`. Playwright 1.62 passes no `--autoplay-policy` switch (headless adds `--mute-audio`, which does not change `ctx.state`); also run it once under `--real-gpu` since headless behaviour may differ.
- [ ] Docs: designer note "Sound in the browser" in `docs/20_data_formats.md` (after the audio events paragraph, ~4851), linked from the `docs/15_authoring_tools.md` ~281 autoplay bullet, plus a one-line "sound not playing? run `window.__ironholdAudioContexts.map(c => c.state)` in the console" tip there; developer paragraph in `docs/dev/browser_tests.md` (why the unlock exists, load order, the `GlobalVolume` contract). Wording must match what the playtest shows for sounds queued before the first input.
- [ ] Backlog: close both audio items (record that `primitive_world` does exercise `PlaySound` and `PlayMusicLoop`); add follow-ups: R1, R2, iOS silent switch, optional removal of the `entity_logic_demo` menu.
- [ ] `ux`, `architect` and `debug-detective` reviews of the diff (workflow step 4); `wasm-perf-reviewer` skipped (no per-frame work beyond a short loop on input events).

## Playtest (mapped to real project content, verified by grep 2026-11-28)
Both projects open on a start menu, so "click Start" is the first gesture. Run each after a direct open and after Ctrl+F5:
- `primitive_world`: click Start; the `bg_music` loop starts (`PlayMusicLoop` on `scene.ready:main`). Jump (`player.jumped`) and collect a coin (`coin_01`..`05`, `collect_coin`): both play.
- `entity_logic_demo`: click Start; walk into the score zone (`entity.entered:score_zone_01`, sound `zone_enter`) and press F at the respawning gem (`score`). This is the failing case from the Bugs item.
- Key press instead of a click: reload `primitive_world`, press W on the menu, then in the devtools console run `window.__ironholdAudioContexts.map(c => c.state)`: expect `["running"]` before any click.
- Arrive from the gallery card: still works.
- Expected, not a bug: sounds triggered before the first input (for example at scene start) start together on the first click, because the context's clock was frozen. Record the observed behaviour in the designer doc note.
- The console warning "The AudioContext was not allowed to start" may still appear once on load.

## Open questions (decisions for Frank, 2026-11-28; recommendations first)

**Answered 2026-11-29 (Frank: "agreed with recommendations"): 1A (unlock only; overlay logged with Beta 0.7a), 2A (`play.html` now; snippet logged as R1), 3A (rewrite the two comments; menu removal logged).**
1. **Click-to-start overlay as well, or the page-level unlock only?**
   - **A. Unlock only (recommended; both reviewers agree).** Pros: no extra click on every reload (designers reload constantly), no new UI, no test-harness bypass, small and reversible. Cons: the console warning stays (cosmetic); sounds before the first input are heard late, as in most web games; a designer wanting "music exactly at game start" uses the start-menu scene pattern `primitive_world` already has.
   - **B. Overlay that delays engine start until the first gesture.** Pros: no warning, a guaranteed gesture on every browser. Cons: one more click per load, new UI to design, harness bypass, duplicates a start menu designers can already build in RON, overlaps the Beta 0.7a loading screen (design it once there).
   - Recommendation: A now; log B with Beta 0.7a.
2. **Where does the unlock live: `play.html` now, or an `ironhold_web` wasm-bindgen JS snippet?**
   - **A. `play.html` script now, log the snippet as redesign R1 (recommended; architect).** Pros: small, no Rust or build change, easy to test; works because `play.html` is the only host page that loads the engine. Cons: any other host page must copy the script; a second place that must stay ahead of the module import.
   - **B. Snippet in `ironhold_web` (`#[wasm_bindgen(module = "/js/audio_unlock.js")]`) now.** Pros: every host page gets the unlock for free, matches the existing host contract (`#ironhold-canvas`), the glue imports it before capturing the constructor. Cons: small to medium effort, new `pkg/snippets/` output that the GitHub Pages fallback must serve, and a release build to verify.
   - Impact: A is S, B is S to M; B is the better long-term home but only matters once a second host page exists. Recommendation: A now.
3. **The `entity_logic_demo` start menu: rewrite its comments, or remove the menu?**
   - **A. Rewrite the two comments (recommended).** Pros: fixes the wrong teaching with no behaviour or baseline change; the menu stays a harmless cosmetic start screen. Cons: the menu keeps existing for a reason that is gone.
   - **B. Remove the menu.** Pros: the demo gets simpler and no longer suggests a menu is needed for sound. Cons: changes the scene flow, `test_web.py` navigation steps and the baseline screenshot (separate baseline commit, headed run); more than this feature needs.
   - Recommendation: A now, log B as a backlog item.
