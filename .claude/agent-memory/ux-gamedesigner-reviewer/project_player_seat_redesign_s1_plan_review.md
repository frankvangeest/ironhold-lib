---
name: player-seat-redesign-s1-plan-review
description: Plan-review r1+r2 (2026-12-07) of player_seat_redesign_s1 - hybrid adopted (project seat keys, scene seats/split, entity seat:); r2 open: whole InputMap leaves prefab vs migration text, .project.ron parse hang, seats_share_key vs shared F/Tab defaults
metadata:
  type: project
---

Plan-review of `planning/features/player_seat_redesign_s1.md`. r1 verdict Needs more design work; Frank accepted all r1 recs, plan rev 2 adopts the architect HYBRID (project `seats:` = keys+pad per seat; scene `seats:` = starts-empty join seats + scene `split:`/`party:`; players stay in `entities:` with `seat:` or `Spawn(.., seat:)`). r2 verdict: Needs more design work (text gaps, not the concept).

r1 findings now resolved in text: collapse claim (layout moves to scene, honest ~10 count), player ids kept, char select via Spawn seat:, layouts location (project), starts_empty naming, explicit seat: entries, implicit_some, 1-based pads. Partial: docs/15 re-point list (misses camera_mode_nested_split_party, unsupported_join_prefab, unreachable_join_slot, join spawn-point missing_reference, movement_key_slot_collision, mouse_button_shared_binding, same_player_gamepad_duplicate_key, action_slot_item_other_player, assignable_slot_other_player).

r2 findings to re-check at implementation:
- Decision 2 ("prefab keeps only controls:") means ALL InputMap fields leave the prefab (run_mode, target_range, deadzone, gamepad_* buttons, strafe_mouse_button); migration line "single-player: delete gamepad_index/player_index, nothing else" contradicts it (3rd_person x3, camera_modes x4, entity_logic_demo, first_person_starter carry inputs:). Spelling of prefab `controls:` after the move undefined.
- Implicit p1 must read the project's p1 seat config (3rd_person needs target_next KeyT); plan says "default keys".
- Keys in .project.ron: a .project.ron parse failure still hangs loading forever (backlog Bugs ~l.50); SeatRef typo there = black screen. Recommend fix as S1b prerequisite.
- seats_share_key on RESOLVED keys flags local_coop_demo's shared KeyF interact / Tab target defaults for all 4 seats; migration must assign per-seat keys. Collision checks must only count seats filled in that scene (room3 KeyL slot vs p3 right KeyL).
- Seat keys override per-prefab scheme: FPS prefab + seat p2 arrows -> p2 strafes on scheme-default KeyA.
- party_binds_look_keys would fire unfixably on any project with party+split rooms; look keys appear inert under Party camera (OrbitState only) - needs verification; drop the check, no per-scene override in S1b.
- Two different `seats:` fields (project vs scene) -> rename project one (e.g. `seat_inputs:`); scene entries can only be starts_empty:true (redundant flag).
- S1a duplicate-index warning text referenced but absent; no validate message texts written.

**How to apply:** in r3/impl review check each bullet has a decision; migrated RON samples for room3/room8/3rd_person in my r2 report. Related: [[split-switch-prefab-duplication]], [[hot-join-input-prefab-coupling]], [[player-count-change-assumptions]], [[player-index-owner-player]], [[ron-parse-failure-diagnostics]].
