---
name: hot-join-seat-vs-camera-slot
description: After R2 (2026-12-06) a joiner's PlayerIndex (lowest free) and its SplitViewportSlot (contiguous count) diverge; edge cases that follow
metadata:
  type: project
---

R2 (`feature/co_op_ties_by_player_index`, reviewed 2026-12-06) split the hot-join seat from the camera slot: `Action::JoinPlayer` takes
`ordering::lowest_free_index` over live players + every queued `player_config`, and the drain uses `ActiveSplitSlotCount` for
`SplitViewportSlot`/`Camera.order`. `join_prefab_keys[i]` and `player_{i+1}_start` are keyed by the index, not the slot.

Consequences found in review (not bugs in shipped projects, all contiguous 0..n-1):
- A freed low index whose `join_prefab_keys` entry is `None` (room8 shape `[None, None, p3, p4]`) blocks every later join: the rule is
  "lowest free, refused if no entry", never "next index with an entry". Only reachable by despawning a player (no leave action yet).
- A 1-based authored scene (`[1, 2]`) makes the joiner index 0 = the primary player (CurrentTarget mirror, SetTarget, owner-less bars, gold).
- `coop.lobby_full` keys on the viewport count only; the index guard can refuse first without it firing.
- The `scene_v2.rs` `join_prefab_keys` doc comment still claims PlayerIndex == SplitViewportSlot.

**Why:** any consumer that maps a player to a viewport by number is now wrong; map through `CameraTargets` instead.
**How to apply:** when reviewing split-screen/hot-join code, grep `SplitViewportSlot` and `player_index` for slot==index assumptions.
Related: [[renderlayers-reserved-scheme]], [[join-prefab-keys-slot-arithmetic]].
