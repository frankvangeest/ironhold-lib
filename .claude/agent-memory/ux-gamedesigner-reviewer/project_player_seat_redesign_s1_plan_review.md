---
name: player-seat-redesign-s1-plan-review
description: Plan-review r1-r3 (2026-12-07) of player_seat_redesign_s1 - hybrid adopted (project seat_inputs:, scene seats: open-only, entity seat:); r3 Ready with text fixes: controls: placement, seats_share_key exemptions, migration lines inaccurate vs real RON, keyboard join now auto-binds pad N
metadata:
  type: project
---

Plan-review of `planning/features/player_seat_redesign_s1.md`. r1/r2 Needs more design work; Frank accepted all recs (Decisions 1-19). r3 (rev 3, commit db94814): **Ready**, with text fixes to land before S1b-1 coding (no further round needed).

r3 open items to check at S1b-1 impl review:
- Prefab `controls:` spelling after the move still undefined. Today it is INSIDE `inputs:` (first_person_starter `inputs: (controls: FirstPerson, ..)`), and "all InputMapDef fields move to seat_inputs" literally includes it.
- `seats_share_key` text says "two seats bind one key" but Decision 15 keeps `interact` (default KeyF) shared; needs explicit exemptions (interact, gamepad buttons, mouse buttons) or it fires on every local_coop room.
- Plan line ~91 still says implicit p1 gets "default keys" (contradicts ~79 "project p1 entry").
- Migration lines vs real RON: single-player projects carry NO player_index/inputs (no-op); camera_modes 4 prefabs have only default WASD/Space inputs (delete); entity_logic_demo only defaults + gamepad_index 0 (delete or keep as teaching sample); 3rd_person has THREE player Spawns (fallback scene.ready:main in start_menu state + 2 spawning_*), and 3 prefabs incl player_warrior.
- local_coop per-seat keys are consistent across all ~20 prefabs (good); party prefabs lack look keys and target_next; P3/P4 need new target_next keys (P3 uses IJKL U O H Y; P4 numpad).
- `gamepad:` defaults to seat number => keyboard join (room8 KeyG) of p3 now auto-binds connected pad 3; room8 comment says "G joins keyboard-only, no pad". Behaviour change must be documented or starts_empty seats should default to captured-pad-only.
- Only 2 of ~18 validate message texts written; S1a duplicate-slot warning text promised "in tasks" but absent. docs/15 needs old->new check-name mapping (duplicate_gamepad_index, duplicate_player_index, unsupported_join_prefab [also primitive refusal], unreachable_join_slot, gamepad_key_without_gamepad_index meaning changes when gamepad defaults on).
- seat_inputs sample writes left/right KeyA/KeyD: copied into a FirstPerson project it overrides strafe scheme; blank_project example should list only non-default keys.

r4 final (rev 5, 6f8053c, 2026-12-08): **Ready**, text fixes only. Most r3 items closed (Decisions 20-22, exemptions, migration lines now match RON). Still open at impl review:
- `components.controls` does NOT exist yet: `PrefabComponents` (catalog.rs, deny_unknown_fields) has no `controls`; it lives only in `InputMapDef.controls` (player.rs). S1b-1 must add it as a new field and exclude `controls` from `seat_inputs.inputs`.
- Contradiction: "every InputMapDef field leaves the prefab" vs first_person_starter "`gamepad_run` stays on the prefab". Recommended: move gamepad_run to p1 seat_inputs.
- gamepad_index 0 (0-based) -> `gamepad: 1`/omit; a literal move writes the wrong pad.
- RON comments naming gamepad_index: local_coop room3/room9/room10 action-bar comments, first_person_starter prefab comments.

S1a impl docs review (2026-12-08, feature/player_seat_s1a 0ecc5c3): JoinPlayer now picks lowest free slot WITH a join entry (gap w/o entry is SKIPPED, not a stop); lobby_full also fires when no free entry slot remains; duplicate player_index reassigned to lowest free slot + warn. Stale on review: docs/20 ~3247 ("every join stops at that gap"), ~3251/3252 step 1-2, ~4067 action row, ~178, ~2973-2976 (duplicate "shares a viewport"), docs/30 ~497-498 ("share a number -> id sorts first"). Warning text uses "slot" (3rd term next to player_index/seat), names no holder, no fix. Index >=4 still honoured if free (ring % 4 collision), not covered by the warning.

S1b-1 phased plan review (2026-12-12, player_seat_s1b1.md @dba4098): Needs more design work (text-level). Open:
- Decision 3 "no seat: = fallback WITH warning" would warn on every single-player project's lone player; must scope (warn only when 2+ players / p1 taken).
- Seated entities must reserve before unseated fallback (else list order decides); say so in docs.
- Left-out seat: means 4 different things (entity lowest-free, Spawn p1-or-refuse, ActionBar P1, camera all) -> one docs table.
- seat_out_of_range unreachable (SeatRef parse rejects p5); bad_seat_name is a parse error, not a code; missing_seat undefined; no seat_on_non_player check.
- 1a must re-word runtime warnings naming player_index (player.rs ~183, scene_loader.rs ~1731/1762) and validate ~2679-2730 (join on prefab.player_index).
- 1a docs list misses docs/30 ~498-514 tie rule ("no player_index = P1"), docs/20 join_prefab_keys passages (~179, ~3235-3268 "indexed by player_index") and RON comments (prefabs ~337-341 "placed first on purpose", ~1004, ~1402; room11 ~29/31/68; room3 ~226; room8 ~60).
- Facts: local_coop has 17 prefab player_index fields, 24 player entities in 11 scenes, all list P1 first (Decision 5 reorder changes no shipped room). 3rd_person has NO player_index (plan says "drop any").

S1b-1 rev 2 confirmation (2026-12-12, @1b9270a): all r1 items applied; Needs small fixes: duplicate_seat's "seatless" clauses double-report with missing_seat (and misname the case); acceptance grep "only the Removed callout" contradicts the docs/15 rename/hint rows. Error screen covers state machine (a fatal catalog) but not scenes, so ActionBar owner_player hint is CLI/console only (plan states this correctly).

S1b-1a impl review (2026-12-12, worktree player_seat_s1b1a vs df7305f): acceptance grep clean; 24 entities + 3 Spawns migrated. Verified facts: split viewports are CONTIGUOUS (`enumerate()` index, entity_spawner ~883/~934), so a seat gap leaves NO blank viewport; the real effect is a P-label/quadrant mismatch. seat_gap text ("blank place") wrong in docs/20 ~318, docs/15 ~228, validate.rs seat_warnings. Every GLB player gets PlayerSlot (spawn_player_entity_core ~1167), so docs/20 ~661 "player with no seat at all" aside is stale. Text-form drift: validate `seat "p2" is filled twice` vs runtime `seat p2`; "seat:." / "seat:;" punctuation; camera warn says "(not yet joined)" in non-join scenes. Room comments: prefabs.ron ~339 names `PlayerSlot`; room8 ~49 "player's slot"/"join-slot"; room11 ~66 "prefab is seat p1".

S1b-1b plan review (2026-12-13, player_seat_s1b1b.md @d6f02a2): Needs changes (text-level). Key facts verified:
- Engine defaults run=ShiftLeft, target_next=Tab, strafe_mouse_button=Left for EVERY seat, so the plan's own p2 sample (move keys + jump only) fails its own `seats_share_key` (run, target_next). Minimal valid p2 entry is ~8 fields.
- local_coop p3/p4 grid prefabs have NO target_next (Tab) -> p3/p4 need new keys; taken keys: KeyP pause, KeyC shake (global), KeyG room8 join, KeyF interact, room3 slots G/L. Suggested p3 "Semicolon", p4 "Numpad6"/"Numpad8".
- Designer-visible 0-based text: room3 label "+controller (pad 0/1)"; runtime warns input.rs ~301 and scene_loader ~1846 name `gamepad_index` (plan does not list them).
- Pad-1 default claims pad 1 -> `global_unclaimed_gamepad_bindings` stop firing from pad 1 in any scene with a player (no shipped project affected).
- Common "p1 keyboard, p2 pad" needs p1 `gamepad: None` + p2 `gamepad: 1` (else duplicate_gamepad / p2 waits for pad 2): docs recipe needed.
- Copy-paste migration traps: `gamepad_index`/`controls` inside a seat_inputs entry need their own removed-field hints (project file -> error screen shows them).
- `target_range` is a character/tuning field, not a "who controls" field; no shipped project writes it.
- `join_key_collides_with_seat` overlaps strict `movement_key_slot_collision`; `gamepad_key_without_gamepad_index` name cites a removed field.

S1b-1b rev 2 confirmation (2a31f67): all round-1 items applied; Frank chose parse errors for dup entry + gamepad:0, FirstPerson role remap, target_range -> prefab. Open at impl: p3/p4 entries must keep `strafe_mouse_button: None` (grid prefabs had it); acceptance grep `inputs:` also matches `seat_inputs:`; dup-entry text quotes `seat "p2"` in prose; join-collision example says KeyJ=forward (it is p3's left).

S1b-1b impl review (worktree player_seat_s1b1b): RON migration matches plan (p3/p4 strafe None, T/M/Semicolon/Numpad8). Open: docs/15 strict table is 3-col but new rows 241-245 have 4 cells (fix dropped); docs/20 stale ~2359 components.inputs, ~2380 left/right "FirstPerson: unbound" vs role remap, ~2663 Shared look "not authored", ~3405, broken anchor ~3432; STATUS:52 InputMap.controls; validate.rs ~4788 whitespace in message; Spawn seat uses repeated per scene; query bindings "used by" = all prefabs of a scheme; blank_project p2 example lacks strafe_mouse_button: None.

**How to apply:** at S1b-1 code review grep these spots. Related: [[split-switch-prefab-duplication]], [[hot-join-input-prefab-coupling]], [[player-count-change-assumptions]], [[player-index-owner-player]], [[ron-parse-failure-diagnostics]], [[gamepad-input-system]].
