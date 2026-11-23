# ironhold_core — Rust Source Rules

Crate-wide rules for `crates/ironhold_core/src/`, loaded whenever you touch a file here. Rules that only matter inside
one folder live in that folder's `CLAUDE.md` (`capabilities/`, `runtime/`, `runtime/scene_manager/`, `schema/`, and
`assets/` for shaders); long-form history and reference is in `docs/dev/` (the moved-sections index
`docs/dev/moved-sections-index.md` maps every old section of this file to its new home).

<!-- b:1 -->
## The Message → Interpreter → Action → Executor pipeline

This is the single most important architectural rule. All game behaviour flows through it:

```
Capability emits Message  →  Interpreter matches rules  →  ActionQueue  →  Executor runs Action
```

1. **Message** — a capability detects something and emits a typed message (`UiEvent::ButtonPressed`, `SceneEvent::Ready`, ...).
2. **Interpreter** — `fsm_interpreter_system` matches messages against the project's `state_machine.ron` (global_on, in-state
   bindings, transitions) and `entity_fsm_interpreter_system` does the same per entity against its `.behavior.ron`; matches push
   `Action`s onto `ActionQueue`.
3. **ActionQueue** — a FIFO `VecDeque<Action>`: push order is execution order, and exit actions are pushed before entry actions (`push_front_all`: executor-only exception).
4. **Executor** — `action_executor_system` drains the queue and dispatches each `Action`.

**Physics sensors emit messages, not actions.** A sensor that detects overlap emits `GameEvent::Trigger("entity.collected:{id}")`;
it must NOT push `Action::Despawn` or `Action::PlaySound`. **Never push to `ActionQueue` from a capability system:** only the
interpreters and the sanctioned pushers named in `runtime/schedule.rs` (behaviour activation, despawn timers, dialogue, the
action-bar flush, Buy/Use default, the executor) do. If you are adding `ResMut<ActionQueue>` to a physics or gameplay system, stop, emit a `GameEvent`/`UiEvent`
and handle the response in `state_machine.ron`. Hardwired actions lock behaviour in code; going through the pipeline lets
designers add rewards, score and conditions in RON without recompiling.

| Source | Message type | Event name |
|---|---|---|
| UI widget | `UiEvent::ButtonPressed(trigger)` | `"ui.button_pressed:{trigger}"` |
| Physics sensor / gameplay logic | `GameEvent::Trigger(name)` | `"{name}"` as-is (the caller namespaces it) |
| Scene lifecycle | `SceneEvent::Ready/Loaded/…` | `"scene.ready:{scene}"` etc. |

<!-- b:81 -->
## No hardcoded assets

No asset is hardcoded in the runtime: every asset is defined in `assets/projects/{name}/assets.ron`, and audio catalog
keys (not file paths) are what `Action::PlaySound` takes. Never fabricate a path in code as a catalog fallback (for
example `format!("shared/textures/{}.png", key)`): if a key is missing, warn once and use a 1x1 white fallback or skip the
entity.

### Color field convention

Every color tuple read from RON goes through `Color::srgba(r, g, b, a)` / `Color::srgb(r, g, b)`, **never**
`Color::linear_rgba` / `Color::linear_rgb`: RON colors are authored as sRGB and Bevy linearises internally, so `linear_*`
makes designer colors look washed out. This applies to every color field (UI, icons, stat bars, particles, lights,
primitives).

<!-- b:108.rule -->
**`scene.ui` must be walked with `schema::scene_v2::walk_ui_nodes` (or `walk_ui_nodes_pathed`), never iterated flat:** a flat
loop silently misses every nested `ui:` node. Detail in `schema/CLAUDE.md`.

## `lib.rs` ordering edges are load-bearing

Many system-ordering edges in `lib.rs` exist only to prevent scheduling races, and `lib.rs` loads only this file.
Each group of them is marked with a `// load-bearing:` comment in `lib.rs`: **never remove, reorder or "simplify" an edge
that sits under one**, and give any new system that touches the same state an explicit edge against them (a passing test run does not prove
an ordering). **The message → interpreter → executor order is declared in `runtime/schedule.rs`** (`GameplaySet`: Emit → Interpret →
Execute → PostExecute, with the `EmitSet`/`GameStreamSet` streams inside Emit): a system that writes `UiEvent`/`GameEvent`/`SceneEvent`,
pushes `ActionQueue` or writes `SimClock` (or reads those messages) joins the right set with `.in_set(...)`, never a bare
`.before(fsm_interpreter_system)`; `tests/schedule_order_tests.rs` fails if it is in no set or leaves an unordered conflict on those
resources. **Never write `.before/.after(stat_effective_value_system)`:** it is registered twice (the fixed-tick stat chain in `lib.rs`, and Execute in `Update`), so order against
`GameplaySet::Execute` or the neighbours in the fixed chain (`GameStreamSet::Stats` is empty in `Update` now). The other edges that cross folders: `gamepad_bind_system` before `input_translator_system`;
`camera_blend_system` last of the camera systems and `world_label_screen_pos_system` after it; `nameplate_visibility_system`
after `world_label_screen_pos_system`; `target_hud_update_system` after `split_screen_viewport_system`; the audio-volume
mirror after `action_executor_system` and before `update_dynamic_labels_system`.

<!-- b:1406 -->
`world_label_screen_pos_system` (`lib.rs`) picks, per `WorldLabel`, the `WorldLabelRank`-th active camera whose viewport contains
the projected point, and stashes that camera's distance in `NameplateCameraDistance`; **`nameplate_visibility_system` must read
that stash and never re-select a camera**. Rank-duplication rules for new widgets: `capabilities/CLAUDE.md`.

<!-- b:575.rule -->
`tick_delayed_events_system` (`lib.rs`, in the `FixedUpdate` chain with the stat pipeline and `cooldown_tick_system`; fixed-tick plan Phase 1) counts `Time<Fixed>` ticks, so a real pause (zero ticks) freezes it, but a delayed event (a
monster respawn timer) can still fire while the FSM is in any non-`"playing"` state; RON rules that must catch such an event
belong in the top-level `global_on:`, never in a state-scoped `on:` list.

**Pause goes through `SimClock` (`runtime/sim_clock.rs`) and nowhere else.** Its holds (`Menu`/`Static`/`FocusLoss`/`Session`) are
an idempotent `BTreeSet`, never a counter; `apply_sim_clock_system` is the **only** caller of `Time<Virtual>::pause()`/`unpause()`
and the only emitter of `game.paused`/`game.resumed`, which follow the *announcing* holds only (`PauseHold::announces`: `Menu`; the harness `Static` hold, taken from boot by `start_app_with` for `RunMode::Static`, never announces, so a project that opens its pause menu from `game.paused` never opens it in a static screenshot). Gameplay reads `sim_running`/`SimClock::is_running`, never
`Time<Virtual>::is_paused()`. A paused clock runs zero `FixedUpdate` ticks and freezes every `Res<Time>` system, but an
*edge-triggered input* system (interact, targeting, the action bar, first-person/flycam mouse look, dialogue choices) does not
follow the clock and needs its own gate. Keep the open-panel check (`LoadedInventoryUi::world_input_blocked`, true only for a modal panel: shop or container) a **separate** condition (the action bar is not gated by panel state and must keep working under any panel, and a real pause must not
change which panel blocks the world). `PauseGame`/`ResumeGame`/`TogglePause` touch only the `Menu` hold; a Replace-mode load releases
only `Menu` (in `spawn_scene_v2`, never in the executor's `LoadScene` arm and never for an overlay).

<!-- b:706 -->
## WebGPU 16-byte alignment

Custom GPU-bound structs (for example `TerrainMaterial`) **must** use 16-byte aligned uniform layouts: violating it panics
in web builds with `BUFFER_BINDINGS_NOT_16_BYTE_ALIGNED`. Use `Vec4` for every uniform field and never bind a bare `f32`,
`Vec2` or `Vec3`; `CustomMaterialUniforms` (4 × Vec4) and `TerrainMaterial.uv_scale` (padded Vec4) already comply, so keep
them that way. Check that `AsBindGroup` mappings distinguish Uniform from Storage buffers (Bevy 0.18).

<!-- b:722 -->
**Engine-internal shaders must be embedded at build time, not runtime-loaded.** Capabilities that own a `Material`/
`UiMaterial` (`FoliageMaterial`, `FlameParticleMaterial`, `PoolFlameMaterial`, `RadarMaterial`, `TerrainMaterial`) embed their
shader with `include_str!()` in a `Startup` system, register it at a stable `Handle<Shader>` via `uuid_handle!()`, and return
`ShaderRef::Handle(HANDLE)`, **never** a `"shared/shaders/..."` path string (that is a runtime file dependency that breaks
projects without `assets/shared/`); see `terrain.rs` + `terrain_material.rs`. Path-based `ShaderRef` is acceptable only in
`CustomMaterial`, where the designer authors the path in `assets.ron`.

<!-- b:729 -->
See `docs/25_custom_shaders.md` for the full shader authoring guide (the WGSL rules are in `assets/CLAUDE.md`).

## Input capture layer (`RunFixedMainLoop`)

**The capture layer: input that becomes a `UiEvent` is read once per frame in `RunFixedMainLoop` (`runtime/schedule.rs`, `CaptureSet`), never in `Update` and never in `FixedUpdate`. Capture reads the sim state as of the last tick and writes only messages and payloads; it queues no `Commands`.**

<!-- b:731 -->
## Physics & movement must use `FixedUpdate`

**A `FixedUpdate` system never reads `just_pressed` of a key, mouse button or gamepad button: read the edge through `runtime::sim_input::SimInputRead`.** `FixedUpdate` runs 0 to 16 times per frame, so a polled edge is lost on a frame with no tick and seen twice on a frame with two. Held state (`pressed`, sticks) is still read live. Rule and reasons: `runtime/CLAUDE.md`.

All player movement and physics processing must run in `FixedUpdate`; using `Update` for physics-driven movement causes
stuttering. Camera follow/blend and the animation pipeline deliberately stay in `Update` (rendering cadence, not physics);
see the comment on that `.chain()` in `lib.rs`.

<!-- b:734 -->
Rapier steps in `FixedUpdate` too (`capabilities/physics.rs`, `TimestepMode::Fixed` at `FIXED_TICK_RATE` = 64Hz,
`planning/features/deterministic_fixed_timestep.md`); render smoothing is deliberately **aliasing, no transform
interpolation** (`TimestepMode::Interpolated` would bring back the wall-clock coupling). Native framepace is capped to 64
but that does **not** remove multi-tick frames: vsync means the real present rate is the display's, and no common refresh
rate divides 64Hz (a 60Hz display still gets ~4 double-tick frames a second). A two-tick frame is routine, so the
`FixedUpdate` chain runs `bevy::transform::systems::mark_dirty_trees` right before Rapier's `SyncBackend`; without it a
second tick reads one-tick-stale `GlobalTransform` inside `FixedUpdate` itself (e.g. `player_movement_system`'s `ground_cast`).

<!-- b:750 -->
**An `Update`-scheduled system must never read `&GlobalTransform` of a physics-driven or camera-driven entity: use
`crate::utils::fresh_global_transform`.** `GlobalTransform` is one tick stale relative to the `Transform` an `Update` system
just wrote, and a fixed-tick body and a per-frame camera no longer lag at the same rate, so a multi-tick frame visibly pops
(world labels, nameplates, target rings, `fixed_camera_system`'s `look_at_entity`, tracked decals).

<!-- b:1023 -->
## Deterministic iteration order on gameplay paths

std `HashMap`/`HashSet` use a seeded hasher (random on native; on wasm32 derived from addresses), so iterating one gives a
different order across runs and platforms; any gameplay path whose outcome depends on that order is a replay-divergence
source and a single-player nondeterminism bug (`planning/investigations/hashmap_iteration_order_audit.md`). **Rules for new
code:** a map that is *iterated* on a gameplay path is a `BTreeMap`, an `IndexMap` (insertion order is part of the contract;
never `swap_remove` from it) or a sorted `Vec`; a `HashMap` is only for keyed lookup; never use `Entity` index/order as a
tie-break in simulation logic. `action_bar_input_system` buffers its `GameEvent`s and writes them stable-sorted by slot key
because `slots.iter()` follows archetype order. Prefer switching the container over annotating it whenever the order is
visible (validation errors, CLI output, events, log order); a fixed-hasher map is no way out, since its order still depends on
insertion history.

**The guard is `tests/determinism_lint.rs`** (D2). It scans every `.rs` file under `ironhold_core/src` (skipping only the
brace-matched body of a `#[cfg(test)] mod`) and fails on any line that types or constructs a hash container (`HashMap<`,
`HashMap::`, `HashSet<`, `HashSet::`, or an identifier ending in them such as `FxHashMap`) unless the line carries
`// det: lookup-only` (keyed lookup/insert/remove/contains only) or `// det: order-independent` (iterated, but the result
provably cannot depend on order: a pure `retain`, a merge into an unordered collection, work sorted before use; say why in a
few words). **A marker is a claim about every use of the container:** if you add iteration to a `lookup-only` map, re-check
the claim and relabel it or switch the type (iteration that only orders `warn!` lines is `order-independent (log order
only)`). Aliases are never allowed (`use ... HashMap as X`, `type X = HashMap<..>` are flagged even with a marker). Not
covered: hash containers owned by external types (e.g. bevy's `Gltf::named_animations`), the CLI crate and query/entity order.
`clippy.toml` mirrors the rule as editor feedback only; the test is the gate. The four D1 sites are pinned by
`tests/same_frame_order_tests.rs`.

<!-- b:1030 -->
## Inspector isolation

The `bevy_egui` inspector and the game UI are strictly separate: the inspector renders on its own camera/layer, never mixed
with the main game UI camera. A data struct that should show in the inspector is exposed with
`#[cfg_attr(feature = "inspector", ...)]`; follow the existing components.

<!-- b:1033 -->
## Frame pacing and performance

Native only (`#[cfg(not(target_arch = "wasm32"))]`): `bevy_framepace` caps the render loop at `FIXED_TICK_RATE` to stop vsync
busy-wait inflating GPU numbers, and `WinitSettings` drops an unfocused window to `Reactive { wait: 100ms }`. Web is paced
by `requestAnimationFrame`. **`pipeline_warmup_system` adds `NoFrustumCulling` to every `Mesh3d` that lacks one for 4 frames after each scene
load** (`PipelineWarmup(4)`, inserted by `spawn_scene_v2`): on WASM, WebGPU pipeline compilation is synchronous and lazy, and
without it revealing a previously-culled entity stalls the frame 300-2000 ms. **It removes only what it added** (marked
`WarmupNoCull`): a mesh that needs a *permanent* `NoFrustumCulling` (particle pools, the ocean grid) must carry it in the same
spawn bundle as its `Mesh3d`; adding it later to an already-marked mesh would be stripped at the end of the window.

<!-- b:1041 -->
**Change-detection discipline:** a system that updates a render-affecting component every frame (font size, colour,
visibility, transform) must guard the write so change detection fires only when the value actually changes; an unconditional
write to a `Mut<T>` field re-triggers downstream render work (text layout, glyph atlas upload, material rebind).
```rust
// BAD: triggers change detection even when the value is identical
text_font.font_size = new_size;
// GOOD: only fires when the value meaningfully differs
if (text_font.font_size - new_size).abs() >= 0.5 { text_font.font_size = new_size; }
```

## `UiScale` is presentation-only, and `Val::Px` is in UI units

`ProjectConfig.ui_scale` drives Bevy's global `UiScale` (`capabilities/ui_scale.rs`, `ui_scale_system`). It is never read by
simulation, never runs in `FixedUpdate`, and is not a replay input. Two rules follow:
- **Any code that turns window or viewport pixels into a `Val::Px` must divide by `window.scale_factor() * UiScale`**, not
  `scale_factor` alone (`UiScale` is multiplied into every UI root's scale factor, so `Val::Px` is logical px / `UiScale`).
  Today that is `split_viewport_player_label_update_system` and `target_hud_update_system` (`capabilities/camera.rs`); read
  the resource as `Option<Res<UiScale>>` (headless test apps have no `UiPlugin`). `Text2d` world labels are not UI nodes
  and are unaffected. Grep `/ .*scale_factor` next to a `Val::Px` when adding one.
- **A window size of 0 (a minimized window, a hidden web host) carries no information:** go through
  `capabilities::ui_scale::valid_window_size` and write nothing. Never divide by a raw `window.width()`.

## `Node.display` has one writer: `Action::SetUiVisible`

`SetUiVisible` hides a UI node with `Display::None` (not `Visibility::Hidden`, which still takes flex space) through the `UiNodeId`
component every `UiNodeDef` spawner arm inserts. It is the only core writer of `Node.display`; a second one needs a shared owner, or the
two will fight. Keep the guarded write (`if node.display != target`) and a silent no-op on unknown ids. Panels and the `ActionBar` are
excluded on purpose (they open/close via `Visibility` and their own actions); `ironhold validate` enforces it. Restore is
hard-coded to `Display::Flex` (nothing else sets a `Display`); if a `UiNodeDef` ever gains an authored `display:`, store the
original value on or beside `UiNodeId` first, or `visible: true` will clobber it.

<!-- b:1084 -->
## Despawning: prefer `try_despawn()` when an entity may already be gone

If a system can plausibly queue two `commands.entity(e).despawn()` calls for the same entity in one run (two paths in the same
system deciding from one query snapshot, since `Commands` are deferred), use **`try_despawn()`** for at least the later call:
`despawn()` on an already-despawned entity logs a warning (harmless, but noisy), `try_despawn()` silently no-ops. Keep an
explicit dedup guard instead only when the call site needs to know whether a despawn happened (`try_despawn()` returns
`EntityCommands`, not a bool). It is also what makes the teardown sweeps safe: recursive `despawn()` of a widget anchor (a
`Pixel` `world_stat_bar`, a nameplate) already kills its separately-tagged children, so a later sweep iteration hits the same
warning (seen in `action_executor.rs` `StopMusic`/`PlayMusicLoop`/`UnloadOverlay`/`ToggleOverlay` and `scene_loader.rs`).

<!-- b:1111 -->
**Tagging a widget's own children with `LevelEntity`/`OverlayEntity` is deliberate even though recursive despawn makes it
redundant: do not "clean it up".** The teardown sweeps are the only thing that removes these entities on a scene or overlay
transition; if they ever stop being a flat query-and-despawn-everything sweep (a `Without<ChildOf>` filter, say), an untagged
child would leak. Self-tagging every level keeps the sweep correct whichever entity in a tree is despawned first, and
`try_despawn()` is what makes that safe.
