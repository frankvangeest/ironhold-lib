---
name: seat-identity-s1b1a-pattern
description: S1b-1a SeatRef/seat: review (2026-12-12) - wiring map, project-wide validate scoping traps, removed-field hint keyed on outer
metadata:
  type: project
---

S1b-1a replaced `player_index`/`owner_player` with `seat: "p1".."p4"` (`schema/seat.rs` SeatRef, MAX_SEATS shared with MAX_SPLIT_PLAYERS).

Wiring map (all verified wired at review): SceneEntityDef.seat -> assemble_player_config (2 scene_loader sites: primitive ~l.400 and GLB ~l.786) -> PlayerSlots::reserve_scene two-pass -> ONE sort_by_key(slot); Action::Spawn.seat -> executor reserve(wanted) refuse-if-taken (no ActionQueue push); JoinPlayer passes SeatRef::from_index(next_index); ActionBarDef.seat -> runtime ActionBar.owner_slot: Option<PlayerSlot>; CameraShake/SetCameraMode seat -> resolve_player_entity_by_index. rewrite_self/rewrite_target keep `seat` (test exists).

Removed-field hints: SEAT_HINTS keyed on `outer` only (PrefabDef, ActionBarDef, CameraShake, SetCameraMode), any file kind; CLI parse_file is used for every file kind (project, catalogs, scenes, behaviors, dialogues) so the CLI covers all.

**Traps found (open at review):**
- validate seat checks pool every player `Spawn` project-wide: missing_seat fires on a single-player respawn (entity player + seatless Spawn of player prefab), seat_gap fires on zero-player scenes when any Spawn(seat: "p2"+) exists (`players.iter().all()` on empty is true).
- entity_spawner own_viewport_only collision warn lost its `\` line continuations (26-space runs in the message).
- No CLI fixture for the seat removed-field hints (core unit tests only); no passing fixtures for seat_gap/action_bar_without_seat/seat_on_non_player.

**How to apply:** when S1b-1b/1c extend seats, re-check these scoping traps and reuse the outer-keyed hint table; see [[screen-layout-scene-field-pattern]] and [[validate-cross-file-blind-spots]].
