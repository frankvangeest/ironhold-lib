---
name: capture-layer-load-frame-payload-wipe
description: Since fixed-tick Phase 3 the UI capture runs before spawn_scene_v2, so on a Replace-load frame old-scene clicks fire and their LoadedInventoryUi payloads are wiped before default_panel_actions reads them
metadata:
  type: project
---

Since fixed-tick Phase 3 (feature/capture_layer, reviewed 2026-11-23) the six UI systems run in `RunFixedMainLoop` before all of `Update`, so on the
Replace-load frame (spawn_scene_v2 runs, AppState still LoadingScene) they see the OLD scene's buttons, bag slots and open slot menu.
`Action::LoadScene` only clears `open_panels`; it never hides the bag's `Visibility` nor closes `slot_menu`, so the bag and its menu stay
clickable through every loading frame. On the spawn frame the click's event survives but its payload (`menu_action`, `assign_handoff`) is
wiped by the `LoadedInventoryUi::default()` reset in spawn_scene_v2 before `default_panel_actions_system` reads it: a Yes on a "Destroy N"
confirm becomes `DestroyItem { all: true }` (PlayerInventory persists across loads). Before Phase 3 the Scene->Ui sync had already
despawned the old nodes, so frame M could not emit.

**Why:** the plan's "harmless because the bag is already hidden" argument conflated `open_panels` with panel `Visibility`.

**How to apply:** any capture-layer writer of a payload that an `Update` consumer reads must survive (or be gated off on) the load frame;
check `AppState::InGame` gating or clearing UI-mode state in the LoadScene executor arm. Related: [[loadscene-teardown-atomicity]],
[[executor-followup-push-runs-after-queued]].
