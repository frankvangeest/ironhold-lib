---
name: project-open-seats-s1b1c
description: S1b-1c open seats - split_viewport_seat_order_system per fixed tick (empty-query free, 1 tiny Vec alloc/tick when split), drain lobby_full gated by fill, OpenSeats resolved per Replace load
metadata:
  type: project
---

S1b-1c (reviewed 2026-12-17, feature/player_seat_s1b1c) replaced `join_prefab_keys` with `seats:` -> `OpenSeats` resource resolved once per Replace load (`open_seats.rs::resolve_open_seats`, <=4 entries; per-load only).

- `camera.rs::split_viewport_seat_order_system` runs every FixedUpdate tick in GameplaySet::Execute after reconcile_player_slots_system. Non-split scenes: query empty, `Vec::new()` never allocates = free. Split scenes (incl. Vertical/Horizontal, not only Grid): 1 heap alloc (cap 4) + sort + <=8 lookups per tick. Elements are `(u32, Entity)` Copy, so a `Local<Vec>` reuse or fixed array IS viable here (unlike [[project-world-label-screen-pos]]). All writes guarded; but `split_screen_viewport_system` already marks Camera Changed every frame (unguarded viewport write), so the `cam.order` guard saves nothing for Camera change ticks.
- Early `return` when any split camera's owner lacks `PlayerSlot` (unflushed or despawned) -> whole reorder skipped that tick.
- `drain_spawn_queue_system`: coop.player_joined (+ format! seat variant) per hot join only; lobby_full `can_join` evaluated only when `filled_open_seat` -> idle ticks zero cost. Catch-up multiplier per [[project-fixed-tick-4bc]].

**Why:** future reviews of seat/join code should not re-derive these costs.
**How to apply:** treat join paths as per-press; only the seat-order system is per-tick.
