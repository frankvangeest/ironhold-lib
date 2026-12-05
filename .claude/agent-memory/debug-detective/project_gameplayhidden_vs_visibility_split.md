---
name: project-gameplayhidden-vs-visibility-split
description: GameplayHidden (sim) vs Visibility (presentation) after R1b; capture skips both, tick reads marker only; SetCameraMode unhide still reveals a GameplayHidden player
metadata:
  type: project
---

R1 (2026-12-04) added the sim-owned `GameplayHidden` for interact; R1b (`feature/sim_hidden_marker`, reviewed
2026-12-05) moved it to `runtime/scene_manager/mod.rs` and made the tick side (Tab, `valid_target`, auto-clear,
`npc_behavior_system`) read the marker only, while the capture systems (click, crosshair) skip marker OR
`Visibility::Hidden`. The three animation reveal sites skip a `GameplayHidden` entity via `reveal_blocked`.

**Residual gaps seen in the R1b review:**
- `Action::SetCameraMode` un-hide branch (`action_executor.rs` ~1179) inserts `Visibility::Inherited` whenever
  `OwnBodyHidden` is present, without checking `GameplayHidden` (player hidden by designer, then FP hide_own_body
  camera on, then off -> visible but still GameplayHidden).
- The access-based guard `fixed_update_systems_do_not_read_visibility` allowlists the whole
  `action_executor_system`; `ToggleInventory` there does decide open/close from panel `Visibility`.
- Aim-driven players lose a held target whenever it is presentation-hidden (GLTF re-spawn re-hide), Tab/click
  players keep it: intended asymmetry.

**How to apply:** when reviewing "is this entity hidden/dead", check which flag it reads; any new
`insert(Visibility::Inherited|Visible)` on a world entity must check `GameplayHidden` (and `OwnBodyHidden`).
Only `SetEntityVisible(true)` clears the marker (a fresh `Spawn` gets a new entity). Related:
[[project-visibility-hide-overridden-by-reveal-and-unparented-widgets]].
