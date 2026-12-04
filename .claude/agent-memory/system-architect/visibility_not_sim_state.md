---
name: visibility-not-sim-state
description: Visibility on gameplay entities has 3 writers of different authority (designer SetEntityVisible, animation reveal guard, hide_own_body); reading it in a fixed-tick system couples sim to asset-load timing
metadata:
  type: project
---

`Visibility` on a spawned gameplay entity is NOT pure sim state (verified 2026-12-04, R1 interact-nearest plan review, HEAD 8599d41):

- Designer: `Action::SetEntityVisible` (executor, fixed tick, `commands.insert`, also removes `OwnBodyHidden`).
- Engine reveal guard: `entity_spawner.rs` inserts `Visibility::Hidden` at spawn on EVERY `animation_policy` entity (merchant, dialogue NPC, every corpse, monsters); `animation_playback_system` (Update) reveals with `Visibility::Inherited` once the policy/pose loads, or after a 5 s `Time` failsafe; the WASM-mostly GLTF-hierarchy re-spawn path re-hides mid-life. Timing depends on asset IO, so it differs per run and WASM vs native.
- Camera `hide_own_body` on the player root.

Latent bug: the reveal's `insert(Visibility::Inherited)` overwrites a designer `SetEntityVisible(false)` (only `OwnBodyHidden` is protected), so a hidden-in-place entity can re-appear on the re-spawn path.

Existing fixed-tick readers already accept this coupling: `targeting.rs::is_hidden_target` (click/Tab/aim/auto-clear), `npc.rs` ~275.
Test fixtures (`corpse_loot_interact_tests::spawn_real_corpse`) spawn `Visibility::Visible`, so they never see the production spawn-hidden window.

**Shipped (R1 code review 2026-12-04, feature/interact_nearest_only):** `GameplayHidden` marker (lives in `capabilities/interactable.rs`), written ONLY by the `SetEntityVisible` executor arm (all dialogue/`{self}`/`{target}` substitution paths funnel into that one arm); only `interactable_system` reads it so far. Every shipped hide pattern (stats_demo/primitive_world/first_person dummies, click_target) re-shows via `SetEntityVisible(true)` in an entry action, so the marker's REMOVE branch is load-bearing; not in the D5 digest. When R1b moves targeting/npc onto it, move it to a neutral module.

**R1b plan review (2026-12-04, bf8b647):** reveal sites are THREE, not two: `animation.rs` failsafe (~107) + pose-confirmed (~394) AND `entity_spawner.rs::animation_policy_loader_system` no-`initial_override` branch (~540, the common path). Re-hide sites (animation.rs ~258/275, entity_spawner ~527) are harmless for a marked entity. 3rd_person monsters' `alive` entry runs `SetEntityVisible(true)` at behaviour activation, which already defeats the spawn guard (possible bind-pose flash) and is what makes them NPC-active today; death is a despawn+corpse swap, never a hide. `click_select_capture_system`/`aim_target_capture_system` are CAPTURE layer (may legitimately read presentation; output recorded in SimInput), only Tab/valid_target/auto-clear/npc are tick readers. No engine loading screen covers the asset window (LoadingScene ends when the scene RON arrives). NPC edge events (`npc.player_reached`) emitted before `PendingBehavior` resolves are lost -> zombie FSM never enters `attacking`. Better guard than a file-name source scan: FixedUpdate component-access check via `tests/support::inspect_schedule` (panel-Visibility readers need an allowlist).

**How to apply:** when a sim system wants "hidden = inactive", prefer a sim-owned marker written only by `SetEntityVisible` (redesign candidate: one `GameplayHidden`-style predicate for interact, targeting, aim, npc) over a new `Visibility` read; at minimum reuse the single `is_hidden_target` predicate and document the residual. Related: [[spawn-frame-visibility-accounting]], [[animation-seek-freeze-constraints]].
