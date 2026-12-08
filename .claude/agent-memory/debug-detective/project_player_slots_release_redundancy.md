---
name: player-slots-release-redundancy
description: PlayerSlots (S1a) frees slots via 3 overlapping paths; each masks the others in tests, and drop_reserved orphans the terrain placeholder's slots
metadata:
  type: project
---

S1a `PlayerSlots` (capabilities/player.rs) frees a slot through three overlapping paths: the `Action::Despawn` arm (immediate, `was_registered`-guarded, with a Reserved fallback), `reconcile_player_slots_system`'s gone-loop (FixedUpdate, after the drain), and the Replace teardown's `clear()` in `spawn_scene_v2`. Found in the S1a review (2026-12-08).

- Each path masks the others: removing teardown `clear()` survives the S1a replace-load test (its replacement scene is empty, and reconcile frees the old Live entries a tick later). Functionally `clear()` is load-bearing: without it, `reserve_scene` runs while the old Live entries are still there and bumps every new-scene player (P1 becomes P3).
- The Despawn arm's Reserved fallback only runs when a player is despawned before any tick has reconciled it. The scene-load helpers run 3 updates, so tests always see Live.
- `drop_reserved` at the LoadScene arm also drops terrain-deferred reservations, but the `PendingPlayerConfig` placeholder survives until the teardown (or forever, if the load fails), so the deferred players can later spawn into slots that someone else has reserved.

**Why:** a mutation check on one release path is vacuous while another path covers the same end state.
**How to apply:** to test a release path, give the replacement scene its own players (check the slots and that no warning fires), or disable the other paths. See [[schedule-test-positional-vs-edge]] for the same class of problem.
