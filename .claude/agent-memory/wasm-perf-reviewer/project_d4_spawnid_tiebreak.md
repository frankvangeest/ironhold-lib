---
name: d4-spawnid-tiebreak
description: D4 sorts sim-loop writes by SpawnId (runtime/ordering.rs); quiet ticks alloc-free (Vec::new zero-cap); entity FSM collect+sort per event-step is dwarfed by pre-existing per-binding replace() Strings
metadata:
  type: project
---

D4 (reviewed 2026-12-04) adds the collect-then-stable-sort pattern (`runtime::ordering::cmp_id`) to stat_modifier/stat_threshold, npc_behavior, interactable, despawn_timer, collectible, trigger_zone, resolve_pending_behaviors, entity_fsm_interpreter.

- Quiet tick = zero heap: every new buffer is `Vec::new()` (no alloc until push); sorts gated on len>1 or non-empty.
- entity_fsm_interpreter: `entities.iter_mut().collect()` + sort runs only on steps with events; collecting `Mut<T>` does NOT mark Changed (only DerefMut writes do; `fsm_state.current = to_name` is the sole one). Cost O(N log N) short memcmps, far below the pre-existing per-entity x per-event x per-binding `binding.event.replace("{self}", id)` String allocs, which remain the real hotspot (see [[rewrite-target]]).
- stats: `spawn_id.map(|s| s.0.clone())` per emitted event is avoidable (iter_mut items borrow for the query borrow, so `Option<&str>` can be held, as entity_fsm proves) — nit, events are rare.
- Pre-existing, not D4: stat systems' `stat_map.0.iter_mut()` derefs Mut every tick -> StatMap Changed every tick for every entity; tick_modifiers' `expired_keys` Vec is zero-cap when nothing expires.
- Size: ~8 new driftsort monomorphizations, tens of KB at most vs ~30.6 MB ([[project-wasm-size]]).

**How to apply:** don't re-flag the sorts as per-frame cost; future sim loops should follow the same "Vec::new + sort only when >1" shape.
