---
name: web-host-page-contract
description: Reviewing web canvas/host-page changes (Window.canvas selector, fit_canvas_to_parent, play.html, data-ready) — what counts as designer surface vs host contract
metadata:
  type: project
---

responsive_ui Phase 1 (reviewed 2026-10-11) hardcodes `Window.canvas = "#ironhold-canvas"` + `fit_canvas_to_parent: true` in `start_app` (ironhold_core/src/lib.rs). Judged ALIGNED: the HTML host page is a deployment contract, not game design, so no RON knob is needed; the fields are no-ops on native so no platform-code violation.

**Why:** designers shape games via RON; the canvas element lives in play.html, which a designer doesn't author per project.

**How to apply:** don't demand RON surfaces for host-page plumbing or test-only DebugState fields (`window_size`, `ui_scale`). DO flag (a) any custom host page (itch.io embed) must contain that canvas id, since bevy_winit errors on a missing selector — document it; (b) designer-visible consequences such as "play area is no longer fixed 1280x720, absolute-px UI can clip" need a line in designer docs, not only docs/dev/browser_tests.md. Phase 2 (`ui_scale` block with reference/fit/snap) IS designer surface — review it with the full schema/CLI checklist. Related: [[ui-flex-group-walker]], [[diagnostic-only-feature]].

**Web audio unlock (reviewed 2026-11-29, feature/web_audio_unlock):** play.html inline classic script Proxies `AudioContext` and resume()s on gestures; ALIGNED, no RON needed. Now a second host-page requirement (alongside the canvas id): any other embed page must copy the script ABOVE the module import or audio stays silent on direct visits. Redesign candidates already logged by the plan: R1 move it into an `ironhold_web` wasm-bindgen JS snippet (host-agnostic), R2 engine `audio.unlocked` event so designers can show/hide a "click for sound" prompt from RON (the only real designer-facing gap; matters most for gamepad-only projects like local_coop_demo, since a pad button is not a browser gesture). Contract to enforce in later audio reviews: pause/mute must go through `GlobalVolume`, never `AudioContext.suspend()` (the listener would undo it). [[audio-state-pattern]]
