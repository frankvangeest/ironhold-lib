---
name: replace-load-window-is-asset-fetch-long
description: The old-world window after LoadScene lasts as long as the scene asset fetch (not 1-2 frames); the FSM still accepts pause/resume input in it
metadata:
  type: project
---
After `Action::LoadScene` the old world, its overlay and the FSM state stay live until `spawn_scene_v2` has the asset. The arm clears `PreloadedScenes`, so on the web going back to an earlier scene is a new HTTP fetch, not "1-2 frames". Only `LoadSceneOverlay`/`ToggleOverlay` are refused while `ReplaceLoad::is_pending()`; `ResumeGame`/`TogglePause` were not (seen 2026-12-25, pause_main_menu_web_quit).

**Why:** the plan accepted this window as 1-2 frames; tests use in-memory scenes, so they cannot show its real length.
**How to apply:** for any "leave the run" flow, ask what a second click or the pause key does during a slow fetch. Any-state `scene.ready:*` transitions heal the FSM, the visible unpause is the leftover. Related: [[scenehandle-overlay-never-restored]].
