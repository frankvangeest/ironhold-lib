use bevy::prelude::*;
use bevy::math::Isometry3d;
use bevy::window::PrimaryWindow;
use bevy::input::gamepad::Gamepad;
use crate::runtime::messages::GameEvent;
use crate::runtime::scene_manager::{GameplayHidden, SpawnId, PrefabKey, SpawnRegistry};
use crate::runtime::sim_clock::SimClock;
use crate::runtime::sim_input::{AimSample, SimInput, SimInputRead, TargetClick};
use crate::runtime::sim_tick::sim_active;
use crate::capabilities::action_bar::CurrentTarget;
use crate::capabilities::player::{BoundGamepad, CharacterController, PlayerSlot, PlayerTarget};
use crate::schema::player::InputMap;
use crate::GameVariables;
use crate::capabilities::inventory::LoadedInventoryUi;
use crate::capabilities::camera::{
    camera_priority_key, ActiveCameraMode, CameraTargets, FirstPersonCameraMode,
    SplitViewportSlot,
};
use bevy_rapier3d::prelude::{QueryFilter, ReadRapierContext};

/// Pixel radius around the cursor within which a left-click selects an entity.
const SELECT_PIXEL_RADIUS: f32 = 70.0;
/// Vertical offset (metres) added to an entity's origin when projecting it to the
/// screen, so the click "aims" at body centre rather than the feet (entity origin).
const SELECT_AIM_HEIGHT: f32 = 1.0;

// ─── Components ───────────────────────────────────────────────────────────────

/// Marker: entity can be selected by left-clicking near it on screen.
/// Insert via `click_selectable: true` on `PrefabDef`.
#[derive(Component, Default)]
pub struct ClickSelectable;

/// Per-entity vertical offset (metres) for click-selection screen projection.
/// Inserted alongside `ClickSelectable`. Defaults to `SELECT_AIM_HEIGHT` (1.0).
/// Set via `select_aim_height` on `PrefabDef`.
#[derive(Component)]
pub struct SelectAimHeight(pub f32);

/// Marker: entity participates in Tab-cycle targeting (nearest-first).
/// Insert via `targetable: true` on `PrefabDef`.
#[derive(Component, Default)]
pub struct Targetable;

// ─── Plugin ───────────────────────────────────────────────────────────────────

pub struct TargetingPlugin;

impl Plugin for TargetingPlugin {
    fn build(&self, app: &mut App) {
        // Selection is done with screen-space projection (camera.world_to_viewport), NOT
        // mesh raycasting. Bevy's mesh picking raycasts bind-pose geometry, which does not
        // match the visible pose of skinned/animated GLB characters — clicks on an animated
        // orc would pass through to the ground. Projecting the entity origin to the screen
        // and measuring cursor distance is pose-independent and works for every prefab kind.
        //
        // Fixed-tick plan, Phase 4b: what needs the camera, the cursor or the UI is a **capture** system (`CaptureSet::Ui`, once per
        // frame, before the tick): the click and the crosshair are resolved there into `SimInput` (`TargetClick`, `AimSample`, both by
        // `SpawnId`). The tick applies them in the documented order: the click, Tab, the auto-clear, the crosshair (so the crosshair still
        // wins over Tab, and the auto-clear still runs between them). Click, Tab and the crosshair carry `run_if(sim_active)`; the
        // auto-clear has none (the pause contract forbids gating it: it must also run in a control tick), so `Targeting` carries NO set condition.
        // They stay explicitly chained and in `GameStreamSet::Targeting`, which comes before `ActionBar` (the explicit replacement of the old
        // `.before(action_bar_input_system)` edge; tested in `tests/schedule_order_tests.rs`). History: the unordered four let a just-cleared or
        // stale target reach the action bar by scheduling luck (`planning/backlog.md`, "Same-frame targeting/action-bar race").
        app.add_systems(
            FixedUpdate,
            (
                target_click_apply_system.run_if(sim_active),
                tab_targeting_system.run_if(sim_active),
                target_auto_clear_system,
                aim_target_apply_system.run_if(sim_active),
            )
                .chain()
                .in_set(crate::runtime::schedule::GameStreamSet::Targeting),
        );
        app.add_systems(
            RunFixedMainLoop,
            (click_select_capture_system, aim_target_capture_system)
                .chain()
                // Both write `SimInput`, like the slot click capture before them (no unordered writer pair in the layer).
                .after(crate::capabilities::action_bar::action_bar_click_capture_system)
                .in_set(crate::runtime::schedule::CaptureSet::Ui),
        );
        app.add_systems(Update, debug_selectables_system.run_if(resource_exists::<GizmoConfigStore>));
    }
}

// ─── Target display variables ───────────────────────────────────────────────

/// Writes the `GameVariables` that drive the target UI label, directly (no rule pipeline
/// dependency). Sets three keys so designers can bind whichever they need:
///   - `target_display` — `"<prefab> <id>"` (or just `<id>` if the prefab key is unknown)
///   - `target_name`    — the prefab catalog key (e.g. `"enemy_orc_melee"`)
///   - `target_id`      — the per-instance spawn id (e.g. `"orc_01"`)
pub(crate) fn write_target_vars(vars: &mut GameVariables, prefab: Option<&str>, id: &str) {
    let display = match prefab {
        Some(p) => format!("{} {}", p, id),
        None => id.to_string(),
    };
    vars.0.insert("target_display".to_string(), display);
    vars.0.insert("target_name".to_string(), prefab.unwrap_or(id).to_string());
    vars.0.insert("target_id".to_string(), id.to_string());
}

/// Blanks all target UI variables (target cleared, or 2+ players present — see
/// `apply_player_target`'s doc comment).
pub(crate) fn clear_target_vars(vars: &mut GameVariables) {
    vars.0.insert("target_display".to_string(), String::new());
    vars.0.insert("target_name".to_string(), String::new());
    vars.0.insert("target_id".to_string(), String::new());
}

/// A player entity carries either no `PlayerSlot` at all or `PlayerSlot(0)` — both mean "the
/// primary player". Since `player_model_source_unification.md` v1, a primitive-shaped player
/// spawned via the immediate scene-load path always gets a `PlayerSlot` (same as GLB players);
/// the "no `PlayerSlot` at all" case is now only reachable in practice via the v3-deferred
/// terrain/character-select paths, which don't spawn primitive players at all yet (see
/// `docs/dev/player-spawn-sites.md`). See
/// `planning/features/per_player_split_screen_targeting.md`. `pub(crate)` so
/// `action_executor.rs`'s `Action::SetTarget`/`ClearTarget` handlers can resolve the same primary
/// player these systems do, instead of writing `CurrentTarget` directly and leaving every
/// player's `PlayerTarget` untouched.
pub(crate) fn is_primary_player(player_index: Option<&PlayerSlot>) -> bool {
    crate::capabilities::player::slot_of(player_index) == 0
}

/// Commits `id` as `player_target`'s new selection, mirrors it into the global `CurrentTarget`
/// resource when `is_primary` (so `{target}` substitution in `state_machine.ron`/
/// behaviors and the action bar's `{target}`-gated cost check keep resolving against the primary
/// player exactly as before per-player targets existed — this is Phase 1's documented scope
/// boundary, not a bug: a non-primary player's selection never reaches the shared action
/// pipeline), and syncs the legacy global `target_display`/`target_name`/`target_id`
/// `GameVariables`. Those vars go blank whenever 2+ players are present — there is no single
/// meaningful "the" target across independent players, so silently showing only the primary
/// player's value would be more confusing than a blank readout (use the per-viewport
/// `target_hud:` HUD instead for 2+ player scenes). Global pipeline events (`target.changed`/
/// `target.changed:{id}`) only fire for the primary player, for the same reason `CurrentTarget`
/// only mirrors the primary player.
pub(crate) fn apply_player_target(
    id: &str,
    prefab: Option<&str>,
    is_primary: bool,
    is_multiplayer: bool,
    player_target: &mut PlayerTarget,
    current_target: &mut CurrentTarget,
    game_vars: &mut GameVariables,
    game_events: &mut MessageWriter<GameEvent>,
) {
    player_target.0 = Some(id.to_string());
    if is_primary {
        current_target.0 = Some(id.to_string());
        game_events.write(GameEvent::Trigger(format!("target.changed:{}", id)));
        game_events.write(GameEvent::Trigger("target.changed".to_string()));
    }
    if is_multiplayer {
        clear_target_vars(game_vars);
    } else {
        write_target_vars(game_vars, prefab, id);
    }
    info!("Targeting: selected {:?} (prefab {:?}, primary: {})", id, prefab, is_primary);
}

/// Clears `player_target`'s selection, mirrors the clear into `CurrentTarget` when `is_primary`,
/// and blanks the legacy global vars — safe unconditionally: in a single-player scene this
/// correctly reflects "no target"; in a multiplayer scene the vars are already supposed to be
/// blank regardless (see `apply_player_target`).
pub(crate) fn clear_player_target(
    is_primary: bool,
    player_target: &mut PlayerTarget,
    current_target: &mut CurrentTarget,
    game_vars: &mut GameVariables,
    game_events: &mut MessageWriter<GameEvent>,
) {
    player_target.0 = None;
    if is_primary {
        current_target.0 = None;
        game_events.write(GameEvent::Trigger("target.cleared".to_string()));
    }
    clear_target_vars(game_vars);
}

// ─── Systems ──────────────────────────────────────────────────────────────────

/// Left-click selects the `ClickSelectable` entity whose screen projection is nearest the
/// cursor (within `SELECT_PIXEL_RADIUS`). Clicking with nothing nearby clears the target.
///
/// **Capture system** (`CaptureSet::Ui`, once per frame before the tick; fixed-tick plan, Phase 4b): it only *decides* and records a
/// [`TargetClick`] (players and targets by `SpawnId`); `target_click_apply_system` applies it in the tick. It reads the previous frame's
/// `GlobalTransform` (the image the player actually clicked), never `fresh_global_transform`. While the clock is held it does nothing (the
/// `SimInput` capture dropped the latch), so no click selects while paused.
///
/// Split-screen scenes have 2+ active `Camera3d` entities at once, each owning its own
/// on-screen viewport rect (`SplitViewportSlot`). The cursor is only ever meaningfully "in" the
/// viewport it's actually positioned over, so this picks the active camera whose own
/// `logical_viewport_rect()` contains the cursor, instead of an arbitrary first-active match —
/// otherwise a click in player 2's viewport could be evaluated against player 1's camera,
/// silently selecting the wrong entity. Ties (cursor inside 2+ viewport rects at once, not
/// expected for non-overlapping split layouts) break deterministically via `camera_priority_key`,
/// the same ordering `world_label_screen_pos_system` and `rebuild_pool_meshes_system` use.
///
/// The click is then attributed to *the player who owns that camera* — a split-screen camera's
/// `CameraTargets` points directly at its player entity. Cameras with no single "owning" player
/// (an empty `CameraTargets` — the default fallback camera in a scene with no player — **or** a
/// multi-target one, i.e. a shared party camera) fall back to the primary player instead — one
/// physical mouse can only ever act for one player per click regardless (an accepted, unavoidable
/// limitation, not something this system can fix — see
/// `planning/features/per_player_split_screen_targeting.md`). **Only a single-target
/// `CameraTargets` is used directly** — bug fix: a party camera's `CameraTargets` holds every
/// player, not zero, so naively taking `.first()` would attribute every click to whichever player
/// happened to spawn first, silently diverging from the primary-player convention whenever scene
/// entity order and seat order disagree (found by post-implementation review).
///
/// **A click selects on release.** The left button also orbits the camera, so the selection is decided when the button
/// goes up, and only if the cursor ended within `SELECT_DRAG_PIXELS` (logical pixels) of where it was pressed. A drag
/// selects and clears nothing. A press while the sim clock is held, on UI, or with no cursor position (outside the window
/// or locked) never becomes a click, and neither does a release over UI. See `ClickGesture`.
pub fn click_select_capture_system(
    mouse: Res<ButtonInput<MouseButton>>,
    mut gesture: Local<ClickGesture>,
    clock: Res<SimClock>,
    virtual_time: Res<Time<Virtual>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(Entity, &Camera, &GlobalTransform, Option<&SplitViewportSlot>, Option<&CameraTargets>), With<Camera3d>>,
    selectables: Query<(Entity, &SpawnId, &GlobalTransform, Option<&SelectAimHeight>), With<ClickSelectable>>,
    visibility_q: Query<&Visibility>,
    hidden_q: Query<(), With<GameplayHidden>>,
    players: Query<(Entity, &SpawnId, Option<&PlayerSlot>), With<PlayerTarget>>,
    ui_interactions: Query<&Interaction>,
    aim_cameras: Query<(&ActiveCameraMode, &CameraTargets), With<FirstPersonCameraMode>>,
    mut sim_input: ResMut<SimInput>,
) {
    // Click vs drag: the left button also orbits the camera, so a selection is decided on RELEASE, and only when the
    // cursor stayed within `SELECT_DRAG_PIXELS` of the press. The gesture lives here in the capture layer (the pick is
    // still recorded in `SimInput`); the fixed tick never sees the pointer.
    let pressed = mouse.just_pressed(MouseButton::Left);
    let released = mouse.just_released(MouseButton::Left);
    if !pressed && !released {
        return;
    }
    // Skip world targeting when a UI node took the press or the release. Each panel root carries FocusPolicy::Block +
    // Interaction: Pressed on the press frame, Hovered (or Pressed) while the cursor is over it on release. Scanned
    // only on those two frames.
    let (mut ui_pressed, mut ui_over) = (false, false);
    for i in &ui_interactions {
        ui_pressed |= *i == Interaction::Pressed;
        ui_over |= *i != Interaction::None;
    }
    let held = crate::runtime::sim_clock::clock_held(&clock, &virtual_time);
    let cursor_now = windows.single().ok().and_then(|w| w.cursor_position());
    if !gesture.step(pressed, ui_pressed || held, cursor_now, released, ui_over) {
        return;
    }
    // Real pause: a click released while the clock is held selects nothing.
    if held {
        return;
    }
    let Some(cursor) = cursor_now else { return };
    let Some((_, camera, cam_tf, _, targets)) = cameras
        .iter()
        .filter(|(_, camera, ..)| camera.is_active)
        .filter(|(_, camera, ..)| camera.logical_viewport_rect().is_some_and(|r| r.contains(cursor)))
        .min_by_key(|(entity, _, _, slot, _)| camera_priority_key(*entity, *slot))
    else { return };

    // Resolve which player this click acts for.
    let single_owner = targets.filter(|t| t.0.len() == 1).and_then(|t| t.0.first().copied());
    // R2: with no single owner the primary player acts; two players sharing index 0 go to the lower `SpawnId`, never to query order (the pick is recorded in `SimInput`).
    let acting_player = single_owner.or_else(|| {
        crate::runtime::ordering::pick_player_with_slot(
            0,
            players.iter().map(|(e, id, idx)| (crate::capabilities::player::slot_of(idx), Some(id.0.as_str()), e)),
        )
    });
    let Some(acting_player) = acting_player else { return };
    // A player whose first-person camera has `aim_target` is targeted by the crosshair: a click is a shot,
    // not a selection (and a stray click-to-clear would fight the crosshair).
    if is_aim_driven(acting_player, &aim_cameras) {
        return;
    }
    let Ok((_, player_id, _)) = players.get(acting_player) else { return };

    // Find the nearest visible selectable to the cursor in screen space.
    // A screen-distance tie goes to the id that sorts first, not to query order (D4): the click is recorded input, so this keeps local replay stable.
    let mut best: Option<(f32, String)> = None;
    for (entity, spawn_id, gt, aim_height) in &selectables {
        // Capture side: pick what you can see (presentation-hidden) and what is not designer-hidden. The pick is recorded by id, so this stays replay-safe.
        if hidden_q.contains(entity) || visibility_q.get(entity).is_ok_and(|v| *v == Visibility::Hidden) {
            continue;
        }
        let height = aim_height.map_or(SELECT_AIM_HEIGHT, |h| h.0);
        let world = gt.translation() + Vec3::Y * height;
        let Ok(screen) = camera.world_to_viewport(cam_tf, world) else { continue };
        let dist = screen.distance(cursor);
        if click_candidate_beats(dist, &spawn_id.0, best.as_ref().map(|(bd, bid)| (*bd, bid.as_str()))) {
            best = Some((dist, spawn_id.0.clone()));
        }
    }

    sim_input.push_target_click(match best {
        Some((_, target)) => TargetClick::Select { player: player_id.0.clone(), target },
        // Clicked empty space: clear this player's target (the tick skips a player with none).
        None => TargetClick::Clear { player: player_id.0.clone() },
    });
}

/// Cursor travel (logical pixels, press position to release position) above which a left button press is a
/// camera drag, not a click: it selects nothing and changes no target.
pub const SELECT_DRAG_PIXELS: f32 = 5.0;

/// Press-to-release state of the current left-button gesture for `click_select_capture_system`.
#[derive(Default)]
pub struct ClickGesture {
    active: bool,
    /// Cursor position at the press; `None` (outside the window, locked) can never become a click.
    press_pos: Option<Vec2>,
    blocked: bool,
}

impl ClickGesture {
    /// Advances one frame; returns true on the frame a click completes: released, the press was not blocked (UI, held
    /// clock) and the release is not over UI, both cursor positions are known and at most `SELECT_DRAG_PIXELS` apart.
    /// A missing position never counts as zero distance. Pure, so it is unit-tested without a window.
    pub fn step(&mut self, just_pressed: bool, press_blocked: bool, cursor: Option<Vec2>, just_released: bool, release_blocked: bool) -> bool {
        if just_pressed {
            *self = ClickGesture { active: true, press_pos: cursor, blocked: press_blocked };
        }
        if !just_released {
            return false;
        }
        let done = std::mem::take(self);
        match (done.active && !done.blocked && !release_blocked, done.press_pos, cursor) {
            (true, Some(start), Some(end)) => start.distance(end) <= SELECT_DRAG_PIXELS,
            _ => false,
        }
    }
}

#[cfg(test)]
mod click_gesture_tests {
    use super::*;

    fn at(x: f32, y: f32) -> Option<Vec2> { Some(Vec2::new(x, y)) }

    #[test]
    fn a_press_alone_selects_nothing_the_release_does() {
        let mut g = ClickGesture::default();
        assert!(!g.step(true, false, at(10.0, 10.0), false, false), "no selection on press");
        assert!(!g.step(false, false, at(10.0, 10.0), false, false), "none while held");
        assert!(g.step(false, false, at(10.0, 10.0), true, false), "a still click selects on release");
    }

    #[test]
    fn a_drag_past_the_threshold_selects_nothing() {
        let mut g = ClickGesture::default();
        g.step(true, false, at(10.0, 10.0), false, false);
        assert!(!g.step(false, false, at(10.0 + SELECT_DRAG_PIXELS + 1.0, 10.0), true, false), "a drag must not select or clear the target");
    }

    #[test]
    fn a_small_jitter_is_still_a_click() {
        let mut g = ClickGesture::default();
        g.step(true, false, at(10.0, 10.0), false, false);
        assert!(g.step(false, false, at(12.0, 13.0), true, false), "3.6 px apart is still a click");
        // A drag out and back to the press point is a click by this measure (position, not path length).
        g.step(true, false, at(10.0, 10.0), false, false);
        g.step(false, false, at(300.0, 10.0), false, false);
        assert!(g.step(false, false, at(10.0, 10.0), true, false));
    }

    #[test]
    fn a_missing_cursor_position_never_counts_as_zero_distance() {
        let mut g = ClickGesture::default();
        g.step(true, false, None, false, false);
        assert!(!g.step(false, false, None, true, false), "None at press and release");
        g.step(true, false, None, false, false);
        assert!(!g.step(false, false, at(1.0, 1.0), true, false), "None at press");
        g.step(true, false, at(1.0, 1.0), false, false);
        assert!(!g.step(false, false, None, true, false), "None at release");
    }

    #[test]
    fn a_blocked_press_or_a_release_over_ui_never_selects_and_a_release_without_press_never_selects() {
        let mut g = ClickGesture::default();
        g.step(true, true, at(1.0, 1.0), false, false);
        assert!(!g.step(false, false, at(1.0, 1.0), true, false), "press on UI or with a held clock");
        g.step(true, false, at(1.0, 1.0), false, false);
        assert!(!g.step(false, false, at(1.0, 1.0), true, true), "release over a UI panel");
        assert!(!g.step(false, false, at(1.0, 1.0), true, false), "release without a recorded press");
    }

    #[test]
    fn a_press_and_release_in_one_frame_is_a_click() {
        let mut g = ClickGesture::default();
        assert!(g.step(true, false, at(1.0, 1.0), true, false));
    }
}

/// Whether a click candidate at screen distance `dist` (pixels from the cursor) replaces the best one so far: it must be inside the catch radius and nearer,
/// and an exact tie goes to the id that sorts first (D4), never to query order. Pure, so the tie is unit-tested without a window or a camera.
fn click_candidate_beats(dist: f32, id: &str, best: Option<(f32, &str)>) -> bool {
    dist <= SELECT_PIXEL_RADIUS
        && best.map_or(true, |(best_dist, best_id)| crate::runtime::ordering::cmp_dist_then_id(dist, Some(id), best_dist, Some(best_id)).is_lt())
}

#[cfg(test)]
mod click_tie_tests {
    use super::*;

    /// Walks candidates in the given order the way `click_select_capture_system` does and returns the winner.
    fn pick(candidates: &[(f32, &'static str)]) -> Option<&'static str> {
        let mut best: Option<(f32, &'static str)> = None;
        for &(dist, id) in candidates {
            if click_candidate_beats(dist, id, best) {
                best = Some((dist, id));
            }
        }
        best.map(|(_, id)| id)
    }

    #[test]
    fn an_exact_tie_goes_to_the_first_id_whatever_the_walk_order() {
        assert_eq!(pick(&[(10.0, "zombie_02"), (10.0, "zombie_01")]), Some("zombie_01"));
        assert_eq!(pick(&[(10.0, "zombie_01"), (10.0, "zombie_02")]), Some("zombie_01"));
    }

    #[test]
    fn nearer_wins_over_a_lower_id_and_a_far_candidate_is_ignored() {
        assert_eq!(pick(&[(12.0, "a"), (11.0, "b")]), Some("b"));
        assert_eq!(pick(&[(SELECT_PIXEL_RADIUS + 1.0, "a")]), None);
    }
}

/// The one tick-side rule for "this entity may not be a target": it carries the simulation-owned [`GameplayHidden`] marker (hidden by
/// `SetEntityVisible`: dead and hidden, a corpse swap in progress). `Visibility` is presentation and never read here (R1b); the capture systems
/// (click, crosshair) additionally skip a `Visibility::Hidden` entity.
fn is_hidden_target(entity: Entity, hidden_q: &Query<(), With<GameplayHidden>>) -> bool {
    hidden_q.contains(entity)
}

/// The single validity predicate of a selected target id: the entity exists in the `SpawnRegistry` and is not hidden. Returns the entity when the
/// target is valid. Shared by the auto-clear and **every applier** (click, crosshair), so a recorded click or a crosshair sample (a level kept across a
/// frame's ticks, applied again in each of them) can never re-select a target the auto-clear removed a tick earlier (a 30 fps frame runs two ticks).
fn valid_target(id: &str, registry: &SpawnRegistry, hidden_q: &Query<(), With<GameplayHidden>>) -> Option<Entity> {
    let entity = *registry.entities.get(id)?;
    (!is_hidden_target(entity, hidden_q)).then_some(entity)
}

/// Applies the frame's recorded clicks (`SimInput`'s `TargetClick`s) in click order. First in `GameStreamSet::Targeting`, ahead of Tab, the
/// auto-clear and the crosshair: today's "click -> tab -> auto-clear -> aim" writer order. A selection whose target is gone by now (the tick
/// can be a few frames after the click) is dropped.
pub fn target_click_apply_system(
    input: SimInputRead,
    mut players: Query<(&SpawnId, &mut PlayerTarget, Option<&PlayerSlot>)>,
    registry: Res<SpawnRegistry>,
    prefab_keys: Query<&PrefabKey>,
    mut current_target: ResMut<CurrentTarget>,
    mut game_events: MessageWriter<GameEvent>,
    mut game_vars: ResMut<GameVariables>,
    hidden_q: Query<(), With<GameplayHidden>>,
) {
    let clicks = input.target_clicks();
    if clicks.is_empty() {
        return;
    }
    let is_multiplayer = players.iter().count() >= 2;
    for click in clicks {
        match click {
            TargetClick::Select { player, target } => {
                let Some(target_entity) = valid_target(target, &registry, &hidden_q) else { continue };
                let prefab = prefab_keys.get(target_entity).ok().map(|p| p.0.clone());
                let Some((_, mut player_target, player_index)) = players.iter_mut().find(|(id, _, _)| &id.0 == player) else { continue };
                let is_primary = is_primary_player(player_index);
                game_events.write(GameEvent::Trigger(format!("target.clicked:{}", target)));
                apply_player_target(
                    target, prefab.as_deref(), is_primary, is_multiplayer,
                    &mut player_target, &mut current_target, &mut game_vars, &mut game_events,
                );
            }
            TargetClick::Clear { player } => {
                let Some((_, mut player_target, player_index)) = players.iter_mut().find(|(id, _, _)| &id.0 == player) else { continue };
                if player_target.0.is_some() {
                    let is_primary = is_primary_player(player_index);
                    clear_player_target(is_primary, &mut player_target, &mut current_target, &mut game_vars, &mut game_events);
                    info!("Targeting: cleared (clicked empty space)");
                }
            }
        }
    }
}

/// Cycles each player's own `PlayerTarget` through nearby `Targetable` entities on that player's
/// own `target_next` key (from their `InputMap`). Hold Shift to cycle in reverse (nearest-last).
/// Processes every player independently in the same frame — player 1 and player 2 pressing their
/// own keys the same tick cycle their own, unrelated targets, with no shared state between them.
///
/// If two players' `InputMap.target_next` happen to bind to the same physical key (e.g. both left
/// at the "Tab" default on one shared keyboard), pressing it once cycles both players' targets
/// the same frame — expected, not a bug, exactly like every other per-player keybinding in this
/// engine (movement, jump, etc.) already behaves when two players share a keyboard.
pub fn tab_targeting_system(
    input: SimInputRead,
    keys: Res<ButtonInput<KeyCode>>,
    mut controllers: Query<(Entity, &CharacterController, &Transform, &mut PlayerTarget, Option<&PlayerSlot>, Option<&BoundGamepad>, Option<&crate::capabilities::player::TargetRange>)>,
    gamepad_query: Query<&Gamepad>,
    targetable: Query<(Entity, &SpawnId, &Transform), With<Targetable>>,
    aim_cameras: Query<(&ActiveCameraMode, &CameraTargets), With<FirstPersonCameraMode>>,
    prefab_keys: Query<&PrefabKey>,
    hidden_q: Query<(), With<GameplayHidden>>,
    mut current_target: ResMut<CurrentTarget>,
    mut game_events: MessageWriter<GameEvent>,
    mut game_vars: ResMut<GameVariables>,
    inventory_ui: Res<LoadedInventoryUi>,
    mut blocked_logged: Local<bool>,
) {
    // Log once per block, not once per frame: this system runs every frame.
    if let Some(panel) = inventory_ui.blocking_panel() {
        if !*blocked_logged {
            debug!("tab targeting suppressed: the {:?} panel is open", panel);
            *blocked_logged = true;
        }
        return;
    }
    *blocked_logged = false;
    let is_multiplayer = controllers.iter().count() >= 2;

    for (player_entity, controller, player_tf, mut player_target, player_index, bound, target_range) in &mut controllers {
        // Crosshair-targeted players do not cycle (see `aim_target_system`).
        if is_aim_driven(player_entity, &aim_cameras) {
            continue;
        }
        // `None` = unbound (keyboard cycling off, gamepad unaffected); an authored but
        // unrecognised name keeps the historical fallback to Tab.
        let tab_key = controller.inputs.target_next.as_deref()
            .map(|name| InputMap::parse_key(name).unwrap_or(KeyCode::Tab));
        // The edge comes from the `SimInput` latch (a tick may see a press made on an earlier frame); Shift is level state, read live.
        let pad = bound.and_then(|b| b.0).filter(|e| gamepad_query.get(*e).is_ok());
        let gamepad_target_next = controller.inputs.pad_button(crate::schema::player::PadRole::TargetNext);
        let gamepad_pressed = pad.zip(gamepad_target_next)
            .map(|(pad, btn)| input.gamepad_just_pressed(pad, btn))
            .unwrap_or(false);
        if !tab_key.is_some_and(|k| input.key_just_pressed(k)) && !gamepad_pressed {
            continue;
        }

        let reverse = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        // `Transform`, not `GlobalTransform`: the tick reads the simulation's own state (the movement chain and `motion` write `Transform`; the
        // propagated `GlobalTransform` is the previous frame's image and lags a tick or more on a frame with several ticks).
        let player_pos = player_tf.translation;
        let range = target_range.map_or(crate::capabilities::player::DEFAULT_TARGET_RANGE, |r| r.0);

        let mut candidates: Vec<(Entity, String, f32)> = targetable
            .iter()
            .filter_map(|(entity, spawn_id, tf)| {
                if is_hidden_target(entity, &hidden_q) {
                    return None;
                }
                let dist = tf.translation.distance(player_pos);
                if dist <= range { Some((entity, spawn_id.0.clone(), dist)) } else { None }
            })
            .collect();

        if candidates.is_empty() {
            debug!("Tab targeting: no targetable entities within {:.1} units of the player", range);
            continue;
        }

        // Nearest first; a distance tie goes to the id that sorts first, not to query order (D4).
        candidates.sort_by(|a, b| crate::runtime::ordering::cmp_dist_then_id(a.2, Some(a.1.as_str()), b.2, Some(b.1.as_str())));
        if reverse { candidates.reverse(); }

        let next_idx = match &player_target.0 {
            Some(cur) => {
                let idx = candidates.iter().position(|(_, id, _)| id == cur);
                idx.map_or(0, |i| (i + 1) % candidates.len())
            }
            None => 0,
        };
        let (next_entity, next_id, _) = &candidates[next_idx];
        let next_id = next_id.clone();
        let prefab = prefab_keys.get(*next_entity).ok().map(|p| p.0.clone());

        let is_primary = is_primary_player(player_index);
        apply_player_target(
            &next_id, prefab.as_deref(), is_primary, is_multiplayer,
            &mut player_target, &mut current_target, &mut game_vars, &mut game_events,
        );
    }
}

/// Whether `player` is the first target of a first-person camera that has `aim_target`: the crosshair, not the
/// mouse cursor or the Tab key, then decides its `PlayerTarget`.
fn is_aim_driven(
    player: Entity,
    cameras: &Query<(&ActiveCameraMode, &CameraTargets), With<FirstPersonCameraMode>>,
) -> bool {
    cameras.iter().any(|(mode, targets)| {
        matches!(mode, ActiveCameraMode::FirstPerson(fp) if fp.aim_target.is_some())
            && targets.0.first() == Some(&player)
    })
}

/// `FirstPersonCameraDef.aim_target`: picks, for each aiming player, the target under the **centre of the screen**.
///
/// **Capture system** (`CaptureSet::Ui`; fixed-tick plan, Phase 4b): it reads the camera and a Rapier ray, so it runs once per frame before the
/// tick and records an [`AimSample`] per aiming player (a level: replaced every frame, kept across the frame's ticks); `aim_target_apply_system`
/// applies it in the tick. While the clock is held the sample is dropped (the `SimInput` capture clears it).
///
/// Per aiming camera: among the `Targetable` entities within `range` metres of the camera and `radius_deg` of the
/// view axis, take the one nearest the screen centre (the same screen-space projection and `SelectAimHeight` aim
/// point `click_select_capture_system` uses, pose-independent so it works on animated GLBs); then, with
/// `require_line_of_sight`, only accept it if a single Rapier ray from the camera reaches it (sensors and the
/// player's own body are ignored), falling back to the next nearest. Ties are broken by `SpawnId`, never by
/// `Entity` order. The result goes through the same `apply_player_target`/`clear_player_target` as click and Tab
/// selection, so `{target}`, `target.changed`, the `target_*` variables and the action bar's `{target}` gating
/// need no change, and a frame that changes nothing writes nothing.
///
/// The camera pose is the previous frame's final `GlobalTransform` (the capture layer runs before `Update`'s camera chain), which is
/// exactly the picture the player is looking at.
pub fn aim_target_capture_system(
    clock: Res<SimClock>,
    virtual_time: Res<Time<Virtual>>,
    cameras: Query<
        (&Camera, &GlobalTransform, &ActiveCameraMode, &CameraTargets, Option<&Projection>),
        (With<FirstPersonCameraMode>, With<Camera3d>),
    >,
    targetables: Query<(Entity, &SpawnId, &GlobalTransform, Option<&SelectAimHeight>), With<Targetable>>,
    visibility_q: Query<&Visibility>,
    hidden_q: Query<(), With<GameplayHidden>>,
    parents: Query<&ChildOf>,
    windows: Query<&Window, With<PrimaryWindow>>,
    players: Query<&SpawnId, With<PlayerTarget>>,
    rapier_context: Option<ReadRapierContext>,
    mut sim_input: ResMut<SimInput>,
) {
    // Most scenes have no aiming camera: do no setup (physics context) for them, and keep the sample empty.
    if !crate::runtime::sim_clock::clock_held(&clock, &virtual_time)
        && cameras.iter().any(|(_, _, mode, ..)| matches!(mode, ActiveCameraMode::FirstPerson(fp) if fp.aim_target.is_some()))
    {
        let rapier = rapier_context.as_ref().and_then(|rc| rc.single().ok());
        let mut samples: Vec<AimSample> = Vec::new();

        for (camera, cam_tf, mode, targets, projection) in &cameras {
            let ActiveCameraMode::FirstPerson(fp) = mode else { continue };
            let Some(aim) = fp.aim_target.as_ref() else { continue };
            let Some(&owner) = targets.0.first() else { continue };
            // The camera's own logical viewport; before the camera has one (the first frame, a headless test app)
            // a full-window first-person camera falls back to the window size.
            let Some(size) = camera
                .logical_viewport_size()
                .or_else(|| windows.single().ok().map(|w| Vec2::new(w.width(), w.height())))
            else { continue };
            let fov = match projection {
                Some(Projection::Perspective(p)) => p.fov,
                _ => 90.0_f32.to_radians(),
            };
            // Angular catch radius -> pixels on this viewport: tan(r) / tan(fov / 2) of the half height.
            let radius_px = aim.radius_deg.to_radians().tan() / (fov * 0.5).tan().max(f32::EPSILON) * (size.y * 0.5);
            let center = size * 0.5;
            let cam_pos = cam_tf.translation();
            let projector = ViewProjector::new(cam_tf, fov, size); // one matrix inverse per camera, not per target

            // Candidates inside the catch circle and range, nearest the centre first (ties by SpawnId).
            let mut candidates: Vec<(f32, &str, Entity, Vec3)> = Vec::new();
            for (entity, spawn_id, gt, aim_height) in &targetables {
                if entity == owner || hidden_q.contains(entity) || visibility_q.get(entity).is_ok_and(|v| *v == Visibility::Hidden) {
                    continue;
                }
                let height = aim_height.map_or(SELECT_AIM_HEIGHT, |h| h.0);
                let world = gt.translation() + Vec3::Y * height;
                if world.distance(cam_pos) > aim.range {
                    continue;
                }
                let Some(screen) = projector.project(world) else { continue };
                let d = screen.distance(center);
                if d <= radius_px {
                    candidates.push((d, spawn_id.0.as_str(), entity, world));
                }
            }
            candidates.sort_by(|a, b| crate::runtime::ordering::cmp_dist_then_id(a.0, Some(a.1), b.0, Some(b.1)));

            let chosen = candidates.iter().find(|(_, _, entity, world)| {
                if !aim.require_line_of_sight {
                    return true;
                }
                let Some(ctx) = rapier.as_ref() else { return true }; // no physics (headless): nothing to block
                let to = *world - cam_pos;
                let dist = to.length();
                if dist < 0.01 {
                    return true;
                }
                let hit = ctx.cast_ray(
                    cam_pos,
                    (to / dist).into(),
                    dist,
                    true,
                    QueryFilter::new().exclude_rigid_body(owner).exclude_sensors(),
                );
                match hit {
                    None => true, // the target has no collider on the way: nothing in front of it
                    Some((hit_entity, _)) => is_self_or_descendant(hit_entity, *entity, &parents),
                }
            });

            let Ok(owner_id) = players.get(owner) else { continue };
            samples.push(AimSample { player: owner_id.0.clone(), target: chosen.map(|(_, id, _, _)| (*id).to_string()) });
        }
        sim_input.set_aim(samples);
    } else if sim_input.has_aim() {
        sim_input.set_aim(Vec::new());
    }
}

/// Applies the frame's crosshair sample in the tick, last in `GameStreamSet::Targeting` (after the click, Tab and the auto-clear): the
/// crosshair still wins over Tab. A tick that finds the player already on the sampled target writes nothing.
pub fn aim_target_apply_system(
    input: SimInputRead,
    mut players: Query<(&SpawnId, &mut PlayerTarget, Option<&PlayerSlot>)>,
    registry: Res<SpawnRegistry>,
    prefab_keys: Query<&PrefabKey>,
    mut current_target: ResMut<CurrentTarget>,
    mut game_events: MessageWriter<GameEvent>,
    mut game_vars: ResMut<GameVariables>,
    hidden_q: Query<(), With<GameplayHidden>>,
) {
    let samples = input.aim();
    if samples.is_empty() {
        return;
    }
    let is_multiplayer = players.iter().count() >= 2;
    for sample in samples {
        let Some((_, mut player_target, player_index)) = players.iter_mut().find(|(id, _, _)| id.0 == sample.player) else { continue };
        let is_primary = is_primary_player(player_index);
        match &sample.target {
            Some(id) => {
                if player_target.0.as_deref() != Some(id.as_str()) {
                    // A target that left the registry or became hidden between capture and this tick (the sample outlives the auto-clear of an
                    // earlier tick of the same frame) is not selected.
                    let Some(entity) = valid_target(id, &registry, &hidden_q) else { continue };
                    let prefab = prefab_keys.get(entity).ok().map(|p| p.0.clone());
                    apply_player_target(
                        id, prefab.as_deref(), is_primary, is_multiplayer,
                        &mut player_target, &mut current_target, &mut game_vars, &mut game_events,
                    );
                }
            }
            None => {
                if player_target.0.is_some() {
                    clear_player_target(is_primary, &mut player_target, &mut current_target, &mut game_vars, &mut game_events);
                }
            }
        }
    }
}

/// Pinhole projection of a world point onto a `size`-pixel viewport seen through a perspective camera with the
/// given vertical field of view: pixels from the top-left, `None` when the point is behind the camera. Same result
/// as `Camera::world_to_viewport` for a camera whose aspect ratio follows its viewport, but needs no render target,
/// so the aim system also works in a headless test app.
pub fn project_to_viewport(view: &GlobalTransform, vertical_fov: f32, size: Vec2, world: Vec3) -> Option<Vec2> {
    ViewProjector::new(view, vertical_fov, size).project(world)
}

/// [`project_to_viewport`] with the camera's inverse transform computed once, for projecting many points through
/// the same camera in one frame (the aim system projects every targetable).
pub struct ViewProjector {
    inverse: bevy::math::Affine3A,
    tan_half: f32,
    aspect: f32,
    size: Vec2,
}

impl ViewProjector {
    pub fn new(view: &GlobalTransform, vertical_fov: f32, size: Vec2) -> Self {
        Self {
            inverse: view.affine().inverse(),
            tan_half: (vertical_fov * 0.5).tan(),
            aspect: size.x / size.y.max(f32::EPSILON),
            size,
        }
    }

    /// Pixels from the top-left of the viewport, `None` when the point is behind the camera.
    pub fn project(&self, world: Vec3) -> Option<Vec2> {
        let local = self.inverse.transform_point3(world);
        if local.z >= -f32::EPSILON {
            return None;
        }
        let ndc_x = local.x / (-local.z * self.tan_half * self.aspect);
        let ndc_y = local.y / (-local.z * self.tan_half);
        Some(Vec2::new((ndc_x + 1.0) * 0.5 * self.size.x, (1.0 - ndc_y) * 0.5 * self.size.y))
    }
}

/// `entity` is `target` itself or one of its descendants (a collider may sit on a child of the targetable entity).
fn is_self_or_descendant(entity: Entity, target: Entity, parents: &Query<&ChildOf>) -> bool {
    let mut current = entity;
    for _ in 0..16 {
        if current == target {
            return true;
        }
        match parents.get(current) {
            Ok(child_of) => current = child_of.parent(),
            Err(_) => return false,
        }
    }
    false
}

/// Draws a yellow wireframe sphere at each `ClickSelectable` entity's aim point
/// (world origin + `SELECT_AIM_HEIGHT`) when the `"debug_target_hitboxes"` GameVariable is `"true"`.
/// Toggle via `SetVariable("debug_target_hitboxes", "true"/"false")` in RON rules — no recompile needed.
fn debug_selectables_system(
    game_vars: Res<GameVariables>,
    selectables: Query<(&GlobalTransform, Option<&SelectAimHeight>), With<ClickSelectable>>,
    mut gizmos: Gizmos,
) {
    if game_vars.0.get("debug_target_hitboxes").map(String::as_str) != Some("true") {
        return;
    }
    for (gt, aim_height) in &selectables {
        let height = aim_height.map_or(SELECT_AIM_HEIGHT, |h| h.0);
        let aim = gt.translation() + Vec3::Y * height;
        gizmos.sphere(Isometry3d::from_translation(aim), 0.5, Color::srgba(1.0, 1.0, 0.0, 0.85));
    }
}

/// Clears each player's `PlayerTarget` independently when their targeted entity becomes hidden
/// (e.g. dead) or is genuinely despawned (e.g. a corpse swap or decay removing the entity
/// entirely) — one player's target being cleared does not touch any other player's target.
/// Prevents the action bar from firing at invisible/nonexistent enemies and keeps the target UI
/// clean.
///
/// The despawned case matters specifically for monster_corpse_loot.md v2: a targeted monster's
/// `Despawn("{self}")` on death removes it from `SpawnRegistry` outright rather than merely
/// hiding it, so `registry.entities.get(&target_id)` returning `None` must be treated the same
/// as "hidden," not skipped — otherwise the stale target silently survives until the same id is
/// reused by that slot's next respawn (up to 60s later), at which point the player appears to
/// have re-targeted an entity they never clicked.
pub fn target_auto_clear_system(
    mut controllers: Query<(&mut PlayerTarget, Option<&PlayerSlot>), With<CharacterController>>,
    mut current_target: ResMut<CurrentTarget>,
    mut game_vars: ResMut<GameVariables>,
    mut game_events: MessageWriter<GameEvent>,
    registry: Res<SpawnRegistry>,
    hidden_q: Query<(), With<GameplayHidden>>,
) {
    for (mut player_target, player_index) in &mut controllers {
        let Some(target_id) = player_target.0.clone() else { continue };
        let should_clear = valid_target(&target_id, &registry, &hidden_q).is_none();
        if should_clear {
            let is_primary = is_primary_player(player_index);
            clear_player_target(is_primary, &mut player_target, &mut current_target, &mut game_vars, &mut game_events);
            info!("Targeting: auto-cleared '{}' (entity hidden or despawned)", target_id);
        }
    }
}
