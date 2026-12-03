---
name: headless-behavior-path-loads-fail
description: In setup_test_app a prefab `behavior:` loaded by path (spawn_scene_v2, Action::Spawn) never activates; tests that need behaviors add the asset to Assets and insert BehaviorHandle/PendingBehavior by hand
metadata:
  type: project
---

`attach_prefab_features` (`entity_spawner.rs`) does `asset_server.load(resolve_project_path(..))`. The test app uses
`AssetPlugin::default()` (root `<CARGO_MANIFEST_DIR>/assets`, and `crates/ironhold_core` has no `assets/`), so in my reading the
load fails and `resolve_pending_behaviors_system` drops the behavior with an `error!`. Every existing test that needs one
(`corpse_loot_interact_tests`, `fixed_tick_*`, `scene_replace_tests`) uses `Assets::<StateMachineAsset>::add` and inserts
`BehaviorHandle`/`PendingBehavior` itself. Same for dialogue assets. Observed 2026-12-03 reading code, not by a run.

**Why it matters:** a harness that drives a real scene through `spawn_scene_v2` silently runs with no entity FSMs (a false green
for every entity-FSM ordering check). Pointing `AssetPlugin.file_path` at the repo `assets/` instead makes the loads async: the
activation tick then depends on IO thread timing, so two Apps diverge (a false red), unless the run waits for every load with the
clock held before the script starts.

**How to apply:** for any headless test or harness claiming to run a project's behaviors, check how the handles are created.
Related: [[query-order-vs-entity-id-perturbation]].
