use bevy::prelude::*;
use bevy_rapier3d::prelude::*;

/// `FixedUpdate`'s tick rate — the single source of truth for this plugin's
/// `TimestepMode::Fixed::dt` below, the schedule's own period (`Time<Fixed>`, also set by this
/// plugin), and `capabilities::player`'s jump-timing math (which imports this constant directly
/// — see `player.rs`), so none of the three can independently drift apart. Before this constant
/// existed, `Time<Fixed>`'s period was just Bevy's unmodified 64Hz engine default and the other
/// two were separate `64.0` literals — pulling it out doesn't change behavior on its own, it's
/// `PhysicsPlugin::build`'s explicit `Time<Fixed>` insert below that makes the schedule's rate
/// actually derive from this constant rather than merely coincide with it.
pub const FIXED_TICK_RATE: f32 = 64.0;

/// One fixed tick in seconds (`1 / FIXED_TICK_RATE`, exactly `0.015625`: a power of two, so decrementing a timer by it is exact in f32).
/// `Res<Time>` inside `FixedUpdate` is `Time<Fixed>` and its `delta_secs()` equals this, so a timer system moved there needs no body change.
pub const FIXED_DT: f32 = 1.0 / FIXED_TICK_RATE;

/// Rapier's `CollisionEvent`s, kept across ticks (fixed-tick plan, Phase 4a). Rapier writes them in `StepSimulation`, late in a tick;
/// [`drain_collision_events_system`] moves them here at the head of the next tick, always (a gated tick must not lose them to the message
/// double buffer), and `collectible_system` / `trigger_zone_system` read the queue, which [`clear_collision_events_system`] empties after
/// the readers of an active tick. A Replace-mode scene load clears it, so an old scene's collision never reaches the new scene's rules.
#[derive(Resource, Default, Debug)]
pub struct CollisionEventQueue(pub Vec<CollisionEvent>);

/// Moves the pending Rapier `CollisionEvent` messages into [`CollisionEventQueue`]. Ungated: it runs in every tick.
pub fn drain_collision_events_system(mut reader: MessageReader<CollisionEvent>, mut queue: ResMut<CollisionEventQueue>) {
    queue.0.extend(reader.read().copied());
}

/// Empties [`CollisionEventQueue`] after the world-event readers of an active tick have seen it.
pub fn clear_collision_events_system(mut queue: ResMut<CollisionEventQueue>) {
    if !queue.0.is_empty() {
        queue.0.clear();
    }
}

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        // Always register CollisionEvent so MessageReader<CollisionEvent> is safe in all
        // contexts, including headless tests where RapierPhysicsPlugin is skipped.
        app.add_message::<CollisionEvent>();
        app.init_resource::<CollisionEventQueue>();
        // Rapier steps with its own `dt` and ignores `Time` (`TimestepMode::Fixed`), so a tick that runs while the clock is held (the
        // control tick of Phase 4b) must not step it: the three sets carry the `SimActive` latch. A held clock runs zero ticks today, so
        // this changes nothing yet. (Naming the sets is harmless where `RapierPhysicsPlugin` is not added, as in headless tests.)
        app.init_resource::<crate::runtime::sim_tick::SimActive>();
        app.configure_sets(FixedUpdate, PhysicsSet::SyncBackend.run_if(crate::runtime::sim_tick::sim_active));
        app.configure_sets(FixedUpdate, PhysicsSet::StepSimulation.run_if(crate::runtime::sim_tick::sim_active));
        app.configure_sets(FixedUpdate, PhysicsSet::Writeback.run_if(crate::runtime::sim_tick::sim_active));
        // Makes `FIXED_TICK_RATE` authoritative over the schedule's own period, not just over
        // `TimestepMode::Fixed::dt` below — without this, `FixedUpdate` runs at Bevy's *default*
        // 64Hz (`bevy_time`'s `DEFAULT_TIMESTEP`), which only coincides with `FIXED_TICK_RATE`
        // today; a future Bevy upgrade changing that default, or a later slow-motion/pause
        // feature calling `Time::<Fixed>::from_hz` elsewhere, would silently desync the solver's
        // `dt` from the schedule's actual tick rate. Found during v1 review (see
        // `planning/features/deterministic_fixed_timestep.md`).
        #[cfg(not(test))]
        app.insert_resource(Time::<Fixed>::from_hz(FIXED_TICK_RATE as f64));
        // Must be inserted before `add_plugins` below: `RapierPhysicsPlugin::build()` only
        // `init_resource`s `TimestepMode` (a no-op if the resource already exists), so
        // pre-inserting `Fixed` here is what prevents both the plugin's own default
        // `TimestepMode::Variable` and a spurious startup `warn!` ("TimestepMode is set to
        // Variable, it is recommended to use Fixed if physics is in FixedUpdate") — see
        // `bevy_rapier3d-0.33.0/src/plugin/plugin.rs:328-337`. `dt` matches `FIXED_TICK_RATE`
        // above, not a separate 60Hz/`max_dt`-derived value — see
        // `planning/features/deterministic_fixed_timestep.md`'s Approach section for why reusing
        // the old `TimestepMode::Variable::max_dt` clamp value here would be wrong (it clamped a
        // wall-clock step, it was never the schedule's own tick rate).
        #[cfg(not(test))]
        app.insert_resource(TimestepMode::Fixed {
            dt: FIXED_DT,
            substeps: 1,
        });
        // `in_fixed_schedule()`: runs Rapier's PhysicsSet::{SyncBackend, StepSimulation,
        // Writeback} in `FixedUpdate` instead of the default `PostUpdate`, so every device steps
        // the solver with the same `dt` regardless of frame rate — see the feature plan's "Why".
        // The existing `FixedUpdate` gameplay chain in `lib.rs` is ordered `.before(PhysicsSet::
        // SyncBackend)` to preserve the same read-before-step relationship it already had when
        // physics lived in a separate, later-running schedule.
        #[cfg(not(test))]
        app.add_plugins(RapierPhysicsPlugin::<NoUserData>::default().in_fixed_schedule());

        // Physics collider overlay — starts disabled; toggle with F9 when the
        // inspector feature is enabled. Gated by not(test) for the same reason
        // as RapierPhysicsPlugin: the resource won't exist in headless tests.
        #[cfg(all(not(test), feature = "inspector"))]
        app.add_plugins(bevy_rapier3d::render::RapierDebugRenderPlugin {
            enabled: false,
            ..default()
        });
    }
}
