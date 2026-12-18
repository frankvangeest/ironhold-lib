---
name: local-coop-prefab-collapse-facts
description: S1b-1d plan-review facts (2026-12-18, a6d35c5) - orbit radius clamp only on wheel, max_radius 9 vs 15 is behavioural (party camera + wheel snap), camera vs camera_mode precedence, Shared layout ignores non-first players' camera blocks, the >=15 test intent
metadata:
  type: project
---

Verified at `a6d35c5` (2026-12-18) reviewing `planning/features/player_seat_s1b1d.md`:

- `resolve_orbit_config_for_multiplayer` (`entity_spawner.rs:1369`): `camera_mode: Orbit(cfg)` wins, any other mode warns and falls back to
  `camera:`, `None` uses `camera:`. Split and party cameras both go through it (`:874`, `:983`, `:1355`); `PlayerConfig.camera` is not read
  directly elsewhere except the `Some(Party)` fallback (`:1728`).
- `camera_orbit_system` clamps `orbit.radius` to `[min,max]` ONLY on a wheel event (`camera.rs:222-225`), even with `zoom_speed: 0`. The fixed
  split prefabs use offset (0,4.5,9) = length 10.06 > max_radius 9, so one wheel scroll snaps them to 9; with max 15 they stay. Latent bug:
  offset length outside [min,max]. The party camera clamps its pairwise radius to its own max (`camera.rs:451`), taken from the FIRST player.
- `transition` is read only by `SetCameraMode` (`action_executor.rs:1212` via `CameraModeDef::transition()`).
- In a `Shared` layout only the first (lowest-seat) player's camera tuning is read; other players' `camera:`/`camera_mode` blocks are inert
  (no per-player cameras). main/room2 have no `label_depth_scale`, so the label-depth radius union does not see them either.
- `load_failure.rs:201` hint text example names `player_p3_grid`.
- Player prefab `display_name: "Player N"` is seat-number text inside a prefab (nameplates visible in room10).

Related: [[camera-architecture]], [[open-seats-s1b1c-facts]]
