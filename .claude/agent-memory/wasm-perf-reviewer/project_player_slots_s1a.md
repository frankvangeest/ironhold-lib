---
name: player-slots-s1a
description: Seat redesign S1a: PlayerSlots BTreeMap + reconcile_player_slots_system per fixed tick; alloc-free steady state, no new sync point, ~0 size
metadata:
  type: project
---

S1a (feature/player_seat_s1a, reviewed 2026-12-08) replaced PlayerIndex with PlayerSlot (+ machine-local LocalSeat) and a `PlayerSlots`
resource (`BTreeMap<u32, SlotState>`, <=4 entries) in capabilities/player.rs.

- `reconcile_player_slots_system` runs every fixed tick in the GameplaySet::Execute chain right after drain_spawn_queue_system: Added<PlayerSlot>
  query (0 rows on quiet ticks) + walk of <=4 live entries with `live.get(e)`; `gone` Vec collect is empty => no heap alloc. Reads go through
  ResMut Deref (no change flag on quiet ticks). No Commands => no new ApplyDeferred; the existing post-drain sync point lets it see same-tick spawns.
- Slot decisions (reserve_requested / reserve_scene / lowest_free_where / can_join) are per Spawn/JoinPlayer/scene-load only; O(k) over <=4.
- Digest Section::Player collects a tiny Vec<u32> per tick only when SimDigestConfig enabled (nit: DebugIter would avoid it).
- PlayerSlot::label() allocates a String: used at HUD-label spawn and in one-shot warn! args only (lazy) -- never per-frame. Re-check if a
  per-frame caller appears.

**Why:** later stages (S1b+, hot-leave, network seats) will grow this table/system; the baseline is "free on quiet ticks".
**How to apply:** flag any later change that makes reconcile allocate per tick, marks PlayerSlots changed every tick, or calls label() per frame.
Related: [[local-coop-hot-join]], [[sim-digest]], [[coop-ties-by-player-index]].
