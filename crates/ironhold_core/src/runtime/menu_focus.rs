//! Menu focus core: gamepad and keyboard navigation of UI buttons (phase 1, `planning/features/menu_focus_core.md`).
//!
//! A game gets pad and keyboard menus with no RON: the d-pad / arrow keys move a visible focus ring between the `Button` and `IconButton`
//! widgets of the current menu layer, South / Enter / Space presses the focused one (the same `UiEvent::ButtonPressed` a click writes).
//!
//! Presentation and capture layer only: nothing here is simulation state (not in `SimInput`, not in the sim digest). Our own `MenuFocus`
//! resource is used, not Bevy's `InputFocus` (phase 3 needs per-owner focus); only Bevy's pure `find_best_candidate` is reused.
//!
//! Pieces:
//! - [`MenuFocusable`] (marker with its [`MenuLayer`] and spawn order, inserted by the scene loader for `Button` / `IconButton` only),
//!   [`MenuDefaultFocus`] (on a scene's UI root, from the scene's `default_focus`).
//! - [`MenuFocus`] (focus per [`FocusOwner`]; one `Shared` owner in phase 1), [`NavInput`], [`MenuInputConsumed`].
//! - Pure functions (unit-tested below): [`active_layer`], [`navigable_candidates`], [`choose_focus`].
//! - Systems: `menu_focus_sync_system` and `menu_nav_system` (`CaptureSet::Ui`), `menu_focus_visual_system` (`Update`).

use std::collections::BTreeMap;

use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::input::mouse::MouseMotion;
use bevy::input_focus::directional_navigation::{AutoNavigationConfig, FocusableArea};
use bevy::input_focus::navigator::find_best_candidate;
use bevy::math::CompassOctant;
use bevy::prelude::*;
use bevy::ui::{ComputedNode, ComputedUiTargetCamera, UiGlobalTransform};

use crate::capabilities::player::CharacterController;
use crate::runtime::messages::UiEvent;
use crate::runtime::sim_clock::{PauseHold, SimClock};
use crate::runtime::scene_manager::{OverlayEntity, UiNodeId};
use crate::schema::scene_v2::MenuNavigation;
use crate::schema::UiAction;

/// Which menu layer a button belongs to: `Overlay` for a button spawned by `LoadSceneOverlay` / `ToggleOverlay`, `Base` otherwise. Stored on the
/// button at spawn (no ancestor walk per press). Phase 4 adds a `Window` layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuLayer {
    Base,
    Overlay,
}

/// Marks a `Button` / `IconButton` widget as a navigable menu button. Inserted ONLY by the scene-loader arms for those two widgets: inventory slots
/// and slot-menu rows are `Button`s without a `UiAction` and never get it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuFocusable {
    pub layer: MenuLayer,
    /// Spawn order within its scene (a counter in the loader): the tie-break after the screen position, because `Entity` order is not spawn order.
    pub order: u32,
}

/// On a scene's UI root: the scene's `menu_navigation` mode (`Auto` / `On` / `Off`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuNavigationMode(pub MenuNavigation);

/// On a scene's UI root: the scene's `default_focus` button id (only inserted when the id names a real button of the scene).
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct MenuDefaultFocus(pub String);

/// Who owns a focus. Phase 1 has the one `Shared` owner (any pad or the keyboard drives it); phase 3 adds per-seat and per-camera owners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FocusOwner {
    Shared,
}

/// The state of one owner's focus.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnerFocus {
    /// The focused button, if any.
    pub focused: Option<Entity>,
    /// Whether the focus ring is shown. Set by pad / keyboard navigation, cleared by a mouse move or click.
    pub visible: bool,
    /// The base-layer button that was focused when an overlay opened (restored when it closes).
    pub remembered_base: Option<Entity>,
    /// Whether an overlay layer was open at the last sync (to see open and close edges).
    pub overlay_was_open: bool,
    /// Seconds of the activation pulse left (counted down on `Time<Real>` by the visual system).
    pub pulse_remaining: f32,
}

/// Menu focus per owner.
#[derive(Resource, Default, Debug)]
pub struct MenuFocus {
    owners: BTreeMap<FocusOwner, OwnerFocus>,
}

impl MenuFocus {
    /// The shared owner's state (default when never touched).
    pub fn shared(&self) -> OwnerFocus {
        self.owners.get(&FocusOwner::Shared).cloned().unwrap_or_default()
    }
    pub fn shared_mut(&mut self) -> &mut OwnerFocus {
        self.owners.entry(FocusOwner::Shared).or_default()
    }
    /// Whether the shared owner is in its idle state (nothing focused, hidden, nothing remembered, no overlay seen, no pulse). A read, so asking never
    /// marks the resource changed.
    pub fn is_idle(&self) -> bool {
        self.owners.get(&FocusOwner::Shared).is_none_or(|o| *o == OwnerFocus::default())
    }
}

/// A navigation input, whatever produced it. Phase 1: `Move` from the d-pad and arrow keys, `Activate` from South and Enter / Space. `Cancel` is
/// declared for phase 2 (East / Escape) and not produced yet; the stick (phase 2) is another producer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NavInput {
    Move(CompassOctant),
    Activate,
    Cancel,
}

/// Pad presses the menu consumed this frame (pad entity + button), cleared at the start of the driver every frame.
/// `unclaimed_gamepad_trigger_system` skips a consumed (pad, button), so the press that activates a menu button does not also trigger a join.
#[derive(Resource, Default, Debug)]
pub struct MenuInputConsumed(pub Vec<(Entity, GamepadButton)>);

impl MenuInputConsumed {
    pub fn contains(&self, pad: Entity, button: GamepadButton) -> bool {
        self.0.iter().any(|(p, b)| *p == pad && *b == button)
    }
}

/// Length of the activation pulse (seconds on `Time<Real>`).
pub const PULSE_SECS: f32 = 0.1;
/// Width of the focus ring in UI pixels (`Val::Px`, so it follows `UiScale`), and while pulsing.
pub const RING_PX: f32 = 3.0;
pub const RING_PULSE_PX: f32 = 6.0;

// ── Pure functions ───────────────────────────────────────────────────────────────────────────────

/// One menu button as the pure functions see it (the system fills it from the ECS).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cand {
    pub entity: Entity,
    pub layer: MenuLayer,
    /// Centre in logical UI pixels.
    pub position: Vec2,
    pub size: Vec2,
    pub order: u32,
    /// The UI camera the node renders to (`None`: unknown, matches only another unknown).
    pub camera: Option<Entity>,
    /// `InheritedVisibility` and not `Display::None`.
    pub visible: bool,
    /// An empty `ComputedNode` (a `Display::None` ancestor, or not laid out yet).
    pub empty: bool,
}

/// The layer rule: while an overlay is open (an `OverlayEntity` root exists) only the overlay's buttons are navigable, otherwise only the `Base` ones. An open
/// overlay without buttons therefore leaves nothing navigable (and nothing consumed).
pub fn active_layer(overlay_open: bool) -> MenuLayer {
    if overlay_open { MenuLayer::Overlay } else { MenuLayer::Base }
}

/// The navigable buttons of `layer`: visible, laid out, and (when `camera` is given) on that UI camera, sorted by position (top to bottom, then
/// left to right) then spawn order. Never sorted by `Entity` (not spawn order, and not stable).
pub fn navigable_candidates(cands: &[Cand], layer: MenuLayer, camera: Option<Option<Entity>>) -> Vec<Cand> {
    let mut out: Vec<Cand> = cands
        .iter()
        .filter(|c| c.layer == layer && c.visible && !c.empty && camera.is_none_or(|cam| c.camera == cam))
        .copied()
        .collect();
    out.sort_by(|a, b| {
        a.position.y.total_cmp(&b.position.y)
            .then(a.position.x.total_cmp(&b.position.x))
            .then(a.order.cmp(&b.order))
    });
    out
}

/// Which button to focus when focus must be (re)chosen: the remembered base button if it is still navigable, then the scene's `default_focus`
/// button, then the top-left-most one. `sorted` comes from [`navigable_candidates`]. `None` when there are no buttons.
pub fn choose_focus(sorted: &[Cand], remembered: Option<Entity>, default_focus: Option<Entity>) -> Option<Entity> {
    [remembered, default_focus]
        .into_iter()
        .flatten()
        .find(|e| sorted.iter().any(|c| c.entity == *e))
        .or_else(|| sorted.first().map(|c| c.entity))
}

/// The best neighbour of `origin` in `direction` among `sorted` (Bevy's pure search; on a tie the first of the sorted slice wins).
pub fn navigate(sorted: &[Cand], origin: Entity, direction: CompassOctant) -> Option<Entity> {
    let areas: Vec<FocusableArea> = sorted.iter().map(|c| FocusableArea { entity: c.entity, position: c.position, size: c.size }).collect();
    let origin_area = areas.iter().find(|a| a.entity == origin)?;
    find_best_candidate(origin_area, direction, &areas, &AutoNavigationConfig::default())
}

// â”€â”€ Systems â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

type CandQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static MenuFocusable,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        &'static Node,
        Option<&'static ComputedUiTargetCamera>,
    ),
>;

fn collect_cands(query: &CandQuery, out: &mut Vec<Cand>) {
    out.clear();
    out.extend(query.iter().map(|(entity, focusable, computed, transform, inherited, node, camera)| {
        let (scale, _rotation, translation) = transform.to_scale_angle_translation();
        let inv = computed.inverse_scale_factor();
        Cand {
            entity,
            layer: focusable.layer,
            position: translation * inv,
            size: computed.size() * inv * scale,
            order: focusable.order,
            camera: camera.and_then(|c| c.get()),
            visible: inherited.get() && node.display != Display::None,
            empty: computed.is_empty(),
        }
    }));
}

/// Whether menu navigation is active, from the scene's `menu_navigation` mode: `Off` never, `On` always, `Auto` when the `Menu` pause hold is set or when no
/// live player and no live flycam camera exists (start menu, character select, game over, lobbies). While a player is in play, or a flycam is flying (its
/// keys are WASD / Space / Q / E), gameplay keeps the d-pad, South and the arrow keys.
pub fn in_menu_context(clock: &SimClock, live_players: bool, live_flycam: bool, mode: MenuNavigation) -> bool {
    match mode {
        MenuNavigation::Off => false,
        MenuNavigation::On => true,
        MenuNavigation::Auto => clock.is_held(PauseHold::Menu) || (!live_players && !live_flycam),
    }
}

/// The `menu_navigation` mode in force: the overlay scene's while an overlay is open, otherwise the base scene's (`Auto` when the scene has no UI root).
fn active_mode(modes: &Query<(&MenuNavigationMode, Has<OverlayEntity>)>, overlay_open: bool) -> MenuNavigation {
    modes.iter().find(|(_, is_overlay)| *is_overlay == overlay_open).map_or(MenuNavigation::Auto, |(m, _)| m.0)
}

/// How far the mouse must move in one frame (raw `MouseMotion` device counts, summed; not scaled by DPI) before it hides the ring: below it a bumped desk does not.
const MOUSE_HIDE_PX: f32 = 2.0;

/// Keeps the focus valid and in the active layer, applies the mouse (a hover moves focus to the hovered button, a mouse move or click hides the ring) and
/// counts the activation pulse down. Runs in `CaptureSet::Ui` right before the driver. Presentation only.
///
/// Outside a menu context it does nothing but a one-time clear on the exit edge (focus, ring and the remembered base focus are dropped), so gameplay frames cost
/// a few queries and no `Vec` work, and writes are guarded: `MenuFocus` is marked changed only when a field really changes (the visual system and the pulse
/// depend on that).
#[allow(clippy::too_many_arguments)]
pub fn menu_focus_sync_system(
    mut focus: ResMut<MenuFocus>,
    clock: Res<SimClock>,
    time: Res<Time<Real>>,
    live_players: Query<(), With<CharacterController>>,
    live_flycams: Query<(), With<crate::capabilities::camera::FlycamCameraMode>>,
    overlay_roots: Query<(), With<OverlayEntity>>,
    modes: Query<(&MenuNavigationMode, Has<OverlayEntity>)>,
    cands: CandQuery,
    hovered: Query<(Entity, &Interaction, &MenuFocusable), Changed<Interaction>>,
    default_focus_roots: Query<(&MenuDefaultFocus, Has<OverlayEntity>)>,
    ids: Query<&UiNodeId, With<MenuFocusable>>,
    mut mouse_motion: MessageReader<MouseMotion>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut all: Local<Vec<Cand>>,
) {
    // The pulse counts down here (not in the visual system): this system's own write would not re-trigger a `resource_changed` run condition on the visual
    // system, so the countdown lives where the change is made and the visual system runs on every change including the end of the pulse.
    if focus.shared().pulse_remaining > 0.0 {
        let state = focus.shared_mut();
        state.pulse_remaining = (state.pulse_remaining - time.delta_secs()).max(0.0);
    }
    // The mouse messages are drained every frame so a move made outside a menu is not counted later.
    let moved = mouse_motion.read().map(|m| m.delta.length()).sum::<f32>() > MOUSE_HIDE_PX;
    let clicked = mouse_buttons.get_just_pressed().next().is_some();

    let overlay_open = !overlay_roots.is_empty();
    let mode = active_mode(&modes, overlay_open);
    if !in_menu_context(&clock, !live_players.is_empty(), !live_flycams.is_empty(), mode) {
        // Exit edge: drop the focus, the ring and the remembered base focus (the pulse stops with them).
        if !focus.is_idle() {
            *focus.shared_mut() = OwnerFocus::default();
        }
        return;
    }

    collect_cands(&cands, &mut all);
    let layer = active_layer(overlay_open);
    let sorted = navigable_candidates(&all, layer, None);

    let before = focus.shared();
    let mut state = before.clone();

    // A mouse move or click hides the ring (the mouse takes over). Signal: the frame's summed `MouseMotion` over `MOUSE_HIDE_PX`, or any mouse button
    // `just_pressed` (touch is not handled in phase 1).
    if (moved || clicked) && state.visible {
        state.visible = false;
    }

    // Overlay open / close edges: remember the base focus when an overlay opens, restore it when the overlay closes.
    if overlay_open && !state.overlay_was_open {
        let on_base = state.focused.filter(|f| all.iter().any(|c| c.entity == *f && c.layer == MenuLayer::Base));
        state.remembered_base = on_base.or(state.remembered_base);
        state.focused = None;
    } else if !overlay_open && state.overlay_was_open {
        state.focused = state.remembered_base.take().filter(|r| sorted.iter().any(|c| c.entity == *r));
    }
    state.overlay_was_open = overlay_open;

    // A hover moves focus to the hovered button of the active layer.
    for (entity, interaction, focusable) in &hovered {
        if *interaction == Interaction::Hovered && focusable.layer == layer && sorted.iter().any(|c| c.entity == entity) {
            state.focused = Some(entity);
        }
    }

    // Focus must be (re)chosen: none, despawned, hidden, or outside the active layer.
    if !state.focused.is_some_and(|f| sorted.iter().any(|c| c.entity == f)) {
        // The scene's `default_focus` id is looked up only among the active layer's candidates (an overlay's id may equal a base button's id).
        let default_id = default_focus_roots.iter().find(|(_, is_overlay)| *is_overlay == overlay_open).map(|(d, _)| d.0.as_str());
        let default_entity = default_id.and_then(|id| sorted.iter().find(|c| ids.get(c.entity).is_ok_and(|n| n.0 == id)).map(|c| c.entity));
        let remembered = if layer == MenuLayer::Base { state.remembered_base } else { None };
        state.focused = choose_focus(&sorted, remembered, default_entity);
    }

    if state != before {
        *focus.shared_mut() = state;
    }
}

/// The driver: reads the d-pad / South of every connected pad and the arrow keys / Enter, in a menu context only, and acts on the focus.
/// Right after `global_input_system` and before `unclaimed_gamepad_trigger_system` (so a consumed press never reaches the join trigger or a claimed binding).
/// While the ring is hidden the FIRST navigation input of any kind (a direction or an activate) only shows it. A direction moves focus; an activate
/// writes the `UiEvent::ButtonPressed` a click writes (never touching `Interaction`) and starts the pulse. Outside a menu context, or with no
/// navigable button (including an open overlay without buttons), nothing is consumed: gameplay keeps the d-pad, South and the arrow keys, and a join press
/// on a player-less scene without buttons still joins.
#[allow(clippy::too_many_arguments)]
pub fn menu_nav_system(
    clock: Res<SimClock>,
    live_players: Query<(), With<CharacterController>>,
    live_flycams: Query<(), With<crate::capabilities::camera::FlycamCameraMode>>,
    overlay_roots: Query<(), With<OverlayEntity>>,
    modes: Query<(&MenuNavigationMode, Has<OverlayEntity>)>,
    gamepads: Query<(Entity, &Gamepad)>,
    keyboard: Res<ButtonInput<KeyCode>>,
    cands: CandQuery,
    actions: Query<&UiAction>,
    mut focus: ResMut<MenuFocus>,
    mut consumed: ResMut<MenuInputConsumed>,
    mut ui_events: MessageWriter<UiEvent>,
    mut all: Local<Vec<Cand>>,
    #[cfg(feature = "inspector")] inspector_enabled: Option<Res<crate::inspector::InspectorEnabled>>,
) {
    if !consumed.0.is_empty() {
        consumed.0.clear();
    }
    #[cfg(feature = "inspector")]
    if let Some(enabled) = inspector_enabled {
        if enabled.0 {
            return;
        }
    }
    let overlay_open = !overlay_roots.is_empty();
    let mode = active_mode(&modes, overlay_open);
    if !in_menu_context(&clock, !live_players.is_empty(), !live_flycams.is_empty(), mode) {
        return;
    }

    // Produce the inputs of this frame: pads in entity order (deterministic), then the keyboard.
    let mut inputs: Vec<(NavInput, Option<(Entity, GamepadButton)>)> = Vec::new();
    let mut pads: Vec<(Entity, &Gamepad)> = gamepads.iter().collect();
    pads.sort_by_key(|(e, _)| e.index());
    for (pad, gp) in pads {
        for (button, dir) in [
            (GamepadButton::DPadUp, CompassOctant::North),
            (GamepadButton::DPadDown, CompassOctant::South),
            (GamepadButton::DPadLeft, CompassOctant::West),
            (GamepadButton::DPadRight, CompassOctant::East),
        ] {
            if gp.just_pressed(button) {
                inputs.push((NavInput::Move(dir), Some((pad, button))));
            }
        }
        if gp.just_pressed(GamepadButton::South) {
            inputs.push((NavInput::Activate, Some((pad, GamepadButton::South))));
        }
    }
    for (key, dir) in [
        (KeyCode::ArrowUp, CompassOctant::North),
        (KeyCode::ArrowDown, CompassOctant::South),
        (KeyCode::ArrowLeft, CompassOctant::West),
        (KeyCode::ArrowRight, CompassOctant::East),
    ] {
        if keyboard.just_pressed(key) {
            inputs.push((NavInput::Move(dir), None));
        }
    }
    // Enter and NumpadEnter activate. Space does not: it is a flycam "up" and a common jump key, and a stray Space must never press a button.
    if keyboard.just_pressed(KeyCode::Enter) || keyboard.just_pressed(KeyCode::NumpadEnter) {
        inputs.push((NavInput::Activate, None));
    }
    if inputs.is_empty() {
        return;
    }

    collect_cands(&cands, &mut all);
    let layer = active_layer(overlay_open);
    let shown = focus.shared();
    let origin_camera = shown.focused.and_then(|f| all.iter().find(|c| c.entity == f)).map(|c| c.camera);
    let sorted = navigable_candidates(&all, layer, origin_camera);
    // Nothing to drive (a scene without buttons, an open overlay without buttons): consume nothing.
    if sorted.is_empty() {
        return;
    }

    let mut state = shown.clone();
    for (input, pad_press) in inputs {
        if let Some(press) = pad_press {
            consumed.0.push(press);
        }
        if !state.visible {
            // The first input only shows the ring.
            state.visible = true;
            continue;
        }
        match input {
            NavInput::Move(direction) => {
                if let Some(origin) = state.focused {
                    if let Some(next) = navigate(&sorted, origin, direction) {
                        state.focused = Some(next);
                    }
                }
            }
            NavInput::Activate => {
                let Some(focused) = state.focused else { continue };
                if let Ok(UiAction::Trigger(trigger)) = actions.get(focused) {
                    // Exactly what `button_system` / `icon_button_click_system` write on a click.
                    info!("Menu focus: button activated, emitting UiEvent: {}", trigger);
                    ui_events.write(UiEvent::ButtonPressed(trigger.clone()));
                    state.pulse_remaining = PULSE_SECS;
                }
            }
            NavInput::Cancel => {} // produced in phase 2
        }
    }
    if state != shown {
        *focus.shared_mut() = state;
    }
}

/// The focus ring (`Update`): a bright yellow `Outline` on the focused node while the ring is visible, thicker and white for the activation pulse.
/// Runs only when `MenuFocus` changed (the sync system counts the pulse down, so the end of the pulse is a change too). This system is the ONLY writer of the
/// `Outline` of a menu button (it never touches `BackgroundColor`: `button_system` owns the colours), and it writes only when the value changes.
pub fn menu_focus_visual_system(
    focus: Res<MenuFocus>,
    mut commands: Commands,
    buttons: Query<(Entity, Option<&Outline>), With<MenuFocusable>>,
) {
    let state = focus.shared();
    let (focused, visible, pulsing) = (state.focused, state.visible, state.pulse_remaining > 0.0);
    for (entity, outline) in &buttons {
        let wanted = (visible && Some(entity) == focused).then(|| {
            if pulsing {
                Outline { width: Val::Px(RING_PULSE_PX), offset: Val::Px(0.0), color: Color::WHITE }
            } else {
                Outline { width: Val::Px(RING_PX), offset: Val::Px(0.0), color: Color::srgb(1.0, 0.9, 0.1) }
            }
        });
        match (wanted, outline) {
            (Some(w), Some(o)) if o.width == w.width && o.color == w.color && o.offset == w.offset => {}
            (Some(w), _) => {
                commands.entity(entity).try_insert(w);
            }
            (None, Some(_)) => {
                commands.entity(entity).try_remove::<Outline>();
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(i: u32) -> Entity {
        Entity::from_raw_u32(i).expect("valid index")
    }

    fn cand(i: u32, layer: MenuLayer, x: f32, y: f32, order: u32) -> Cand {
        Cand { entity: e(i), layer, position: Vec2::new(x, y), size: Vec2::new(100.0, 30.0), order, camera: None, visible: true, empty: false }
    }

    #[test]
    fn the_layer_rule_picks_the_overlay_only_when_one_is_open() {
        assert_eq!(active_layer(false), MenuLayer::Base);
        assert_eq!(active_layer(true), MenuLayer::Overlay);
        let all = [cand(1, MenuLayer::Base, 0.0, 0.0, 0), cand(2, MenuLayer::Overlay, 0.0, 0.0, 1)];
        assert_eq!(navigable_candidates(&all, MenuLayer::Overlay, None).iter().map(|c| c.entity).collect::<Vec<_>>(), vec![e(2)]);
        assert_eq!(navigable_candidates(&all, MenuLayer::Base, None).iter().map(|c| c.entity).collect::<Vec<_>>(), vec![e(1)]);
    }

    #[test]
    fn candidates_sort_by_position_then_spawn_order_never_by_entity() {
        // Entity indices are deliberately reversed against the visual order.
        let all = [
            cand(9, MenuLayer::Base, 200.0, 10.0, 2),
            cand(5, MenuLayer::Base, 100.0, 10.0, 1),
            cand(1, MenuLayer::Base, 100.0, 50.0, 0),
            cand(7, MenuLayer::Base, 100.0, 10.0, 3), // same position as entity 5: spawn order decides
        ];
        let order: Vec<Entity> = navigable_candidates(&all, MenuLayer::Base, None).iter().map(|c| c.entity).collect();
        assert_eq!(order, vec![e(5), e(7), e(9), e(1)], "top-to-bottom, left-to-right, then spawn order");
    }

    #[test]
    fn candidate_filters_drop_empty_hidden_and_other_camera_nodes() {
        let mut empty = cand(1, MenuLayer::Base, 0.0, 0.0, 0);
        empty.empty = true;
        let mut hidden = cand(2, MenuLayer::Base, 0.0, 10.0, 1);
        hidden.visible = false;
        let mut other = cand(3, MenuLayer::Base, 0.0, 20.0, 2);
        other.camera = Some(e(100));
        let mut same = cand(4, MenuLayer::Base, 0.0, 30.0, 3);
        same.camera = Some(e(50));
        let all = [empty, hidden, other, same];
        let got: Vec<Entity> = navigable_candidates(&all, MenuLayer::Base, Some(Some(e(50)))).iter().map(|c| c.entity).collect();
        assert_eq!(got, vec![e(4)]);
        let any_camera: Vec<Entity> = navigable_candidates(&all, MenuLayer::Base, None).iter().map(|c| c.entity).collect();
        assert_eq!(any_camera, vec![e(3), e(4)], "no origin camera: empty and hidden are still dropped");
    }

    #[test]
    fn default_focus_order_is_remembered_then_default_then_top_left() {
        let sorted = [cand(1, MenuLayer::Base, 0.0, 0.0, 0), cand(2, MenuLayer::Base, 0.0, 50.0, 1), cand(3, MenuLayer::Base, 0.0, 100.0, 2)];
        assert_eq!(choose_focus(&sorted, Some(e(3)), Some(e(2))), Some(e(3)), "the remembered base button wins");
        assert_eq!(choose_focus(&sorted, None, Some(e(2))), Some(e(2)), "then the scene's default_focus");
        assert_eq!(choose_focus(&sorted, None, None), Some(e(1)), "then the top-left-most button");
        assert_eq!(choose_focus(&sorted, Some(e(99)), Some(e(98))), Some(e(1)), "a gone remembered / default button falls through");
        assert_eq!(choose_focus(&sorted, Some(e(99)), Some(e(2))), Some(e(2)));
        assert_eq!(choose_focus(&[], None, None), None);
    }

    #[test]
    fn navigate_moves_between_buttons_of_a_column_and_a_row() {
        let col = [cand(1, MenuLayer::Base, 100.0, 10.0, 0), cand(2, MenuLayer::Base, 100.0, 60.0, 1), cand(3, MenuLayer::Base, 100.0, 110.0, 2)];
        assert_eq!(navigate(&col, e(1), CompassOctant::South), Some(e(2)));
        assert_eq!(navigate(&col, e(2), CompassOctant::South), Some(e(3)));
        assert_eq!(navigate(&col, e(3), CompassOctant::North), Some(e(2)));
        assert_eq!(navigate(&col, e(3), CompassOctant::South), None, "no wrap in phase 1");
        let row = [cand(1, MenuLayer::Base, 100.0, 10.0, 0), cand(2, MenuLayer::Base, 300.0, 10.0, 1)];
        assert_eq!(navigate(&row, e(1), CompassOctant::East), Some(e(2)));
        assert_eq!(navigate(&row, e(2), CompassOctant::West), Some(e(1)));
        assert_eq!(navigate(&row, e(2), CompassOctant::East), None);
    }

    #[test]
    fn menu_context_follows_the_scene_mode_the_menu_hold_and_live_players_and_flycams() {
        use MenuNavigation::*;
        let mut clock = SimClock::default();
        assert!(in_menu_context(&clock, false, false, Auto), "a player-less, flycam-less scene is a menu context");
        assert!(!in_menu_context(&clock, true, false, Auto), "playing with a live player and no hold: gameplay keeps the input");
        assert!(!in_menu_context(&clock, false, true, Auto), "a live flycam camera counts as play (its keys are WASD / Space / Q / E)");
        clock.hold(PauseHold::Menu);
        assert!(in_menu_context(&clock, true, false, Auto), "the Menu hold (pause overlay) is a menu context");
        assert!(in_menu_context(&clock, true, true, Auto));
        assert!(!in_menu_context(&clock, true, true, Off), "Off never navigates, even under the Menu hold");
        clock.release(PauseHold::Menu);
        clock.hold(PauseHold::FocusLoss);
        assert!(!in_menu_context(&clock, true, false, Auto), "only the Menu hold counts, not a focus-loss hold");
        assert!(in_menu_context(&clock, true, true, On), "On always navigates");
        assert!(!in_menu_context(&SimClock::default(), false, false, Off));
    }

    #[test]
    fn an_owner_focus_is_idle_only_in_its_default_state() {
        let mut f = MenuFocus::default();
        assert!(f.is_idle());
        f.shared_mut().visible = true;
        assert!(!f.is_idle());
        *f.shared_mut() = OwnerFocus::default();
        assert!(f.is_idle());
    }

    #[test]
    fn navigable_default_focus_lookup_is_by_the_active_layer_candidates_only() {
        // choose_focus only sees the layer's sorted candidates: a default entity that is not among them is ignored.
        let overlay = [cand(10, MenuLayer::Overlay, 0.0, 0.0, 0), cand(11, MenuLayer::Overlay, 0.0, 50.0, 1)];
        assert_eq!(choose_focus(&overlay, None, Some(e(1))), Some(e(10)), "a base button's entity is not a candidate of the overlay layer");
    }

    #[test]
    fn consumed_presses_are_matched_per_pad_and_button() {
        let c = MenuInputConsumed(vec![(e(1), GamepadButton::South)]);
        assert!(c.contains(e(1), GamepadButton::South));
        assert!(!c.contains(e(2), GamepadButton::South));
        assert!(!c.contains(e(1), GamepadButton::East));
    }
}
