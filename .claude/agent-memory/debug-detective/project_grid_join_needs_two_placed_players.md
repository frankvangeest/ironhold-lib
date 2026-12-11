---
name: grid-join-needs-two-placed-players
description: A Split(orientation: Grid) scene with fewer than 2 placed (non-flycam) players never sets ActiveSplitSlotCount, so every JoinPlayer is refused NotGrid; validate's join_prefab_keys_without_grid misses it
metadata:
  type: project
---

`ActiveSplitSlotCount(Some(n))` is written only by `spawn_players_and_camera`'s static-Grid branch, which is reached only
with 2+ placed players and no flycam (`entities.len() < 2` resets it to None; `CameraSpawnMode::Suppressed` returns early
and `LoadScene` already reset it to None). `join_check` refuses `NotGrid` on None. So a Grid scene with 0-1 placed players
(players only from spawn_points/Action::Spawn, a "lobby starts empty" scene) or with a flycam can never be hot-joined.

Observed at S1b-2 review (2026-12-11, feature/camera_layout_to_scene): the new `join_prefab_keys_without_grid` validate
check keys only on the layout, and the CLI fixture `valid_join_player_spawn_point` (0 placed players, Grid, join keys)
is the positive control for a scene that cannot join at runtime. The `--strict` `screen_layout_needs_two_players`
warning on the same scene says "use Single or remove the field", which then trips `join_prefab_keys_without_grid`.

**Why:** the layout and the placed-player count jointly decide joinability; checks keyed on either alone disagree.
**How to apply:** any validate/runtime check about hot join must use "Grid AND >=2 placed non-flycam players"; related
[[project-hot-join-seat-vs-camera-slot]].
