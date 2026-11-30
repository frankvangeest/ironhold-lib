use bevy::prelude::*;
use crate::runtime::messages::*;
use crate::runtime::actions::ActionQueue;
use crate::schema::Action;
use crate::capabilities::action_bar::{CurrentTarget, HandledIntentSlots};
use super::{LoadedStateMachine, LogicState};

use crate::runtime::scene_manager::action_substitution::{rewrite_target, intent_slot_key};
use super::scene_ready_order::{collect_step_events, SceneReadyWatermark};

/// Interprets events against a loaded `StateMachineAsset`, driving state transitions and
/// queuing entry/exit actions.
///
/// Runs in `FixedUpdate` (`GameplaySet::Interpret`, fixed-tick plan Phase 4c), once per tick and also in the control tick while the clock is
/// held, and reads the three message streams in the order `scene_ready_order` documents: UI -> Game -> Scene, except that a step containing
/// `scene.ready` reads the old scene's leftovers first, then the scene events, then the new scene's input. The actions of that first part go to
/// the **front** of the `ActionQueue` (`push_front_all`), so a scene's `scene.ready` rules run before the behaviours' `entry_actions`.
///
/// Returns early when `LoadedStateMachine` is `None`, *before* draining its `MessageReader`s.
/// This does NOT mean the project-load frame's `scene.requested:<initial>` event is lost: the
/// readers aren't advanced, so the message stays in Bevy's double buffer and this system does see
/// it, one frame later, once `LoadedStateMachine` becomes `Some` (`check_project_loaded` runs in
/// `EmitSet::Scene`, before `Interpret`, and its `LoadedStateMachine` insert is flushed before the interpreters, so
/// the load completes in the frame the project finishes loading). Nothing observable changes either way today, since no live content binds
/// `scene.requested:` for the initial scene — but this comment previously claimed the event was
/// "never seen," which is false; don't build a workaround for a problem that doesn't exist.
pub fn fsm_interpreter_system(
    mut ui_events: MessageReader<UiEvent>,
    mut game_events: MessageReader<GameEvent>,
    mut scene_events: MessageReader<SceneEvent>,
    mut action_queue: ResMut<ActionQueue>,
    loaded_fsm: Res<LoadedStateMachine>,
    mut logic_state: ResMut<LogicState>,
    current_target: Res<CurrentTarget>,
    mut handled_intents: ResMut<HandledIntentSlots>,
    watermark: Res<SceneReadyWatermark>,
) {
    let Some(fsm) = &loaded_fsm.0 else { return };
    let target_id = current_target.0.as_deref().unwrap_or("");

    // Collect all events for this step before mutating state, in the order `scene_ready_order` documents.
    let step = collect_step_events(&mut ui_events, &mut game_events, &mut scene_events, &watermark);
    let events = step.names;
    // The actions of a `scene.ready` step's first part (old leftovers, the scene events) are collected here and put in front of the queue.
    let mut front_actions: Vec<Action> = Vec::new();

    for (index, event_name) in events.iter().enumerate() {
        let to_front = index < step.front;
        let mut push = |action: Action| {
            if to_front {
                front_actions.push(action);
            } else {
                action_queue.push(action);
            }
        };
        let mut intent_matched = false;

        // 1. global_on — fires regardless of state, no state change.
        for binding in &fsm.global_on {
            if binding.event == *event_name {
                for action in &binding.do_actions {
                    crate::action_trace!("FSM global_on: {} -> {:?}", event_name, action);
                    push(rewrite_target(action.clone(), target_id));
                }
                intent_matched = true;
                // Mark intent slot as handled so action_bar doesn't also fire its built-in.
                if let Some(slot_key) = intent_slot_key(event_name) {
                    handled_intents.0.insert(slot_key);
                }
            }
        }

        // 2. In-state on bindings — fire while in current state, no state change.
        if let Some(state_def) = fsm.states.iter().find(|s| s.name == logic_state.0) {
            for binding in &state_def.on {
                if binding.event == *event_name {
                    for action in &binding.do_actions {
                        crate::action_trace!("FSM in-state on [{}]: {} -> {:?}", logic_state.0, event_name, action);
                        push(rewrite_target(action.clone(), target_id));
                    }
                    intent_matched = true;
                    // Mark intent slot as handled so action_bar doesn't also fire its built-in.
                    if let Some(slot_key) = intent_slot_key(event_name) {
                        handled_intents.0.insert(slot_key);
                    }
                }
            }
        }

        // 3. Transitions — fire exit/entry actions and advance state.
        //    Only the first matching transition fires per event.
        let transition = fsm.transitions.iter().find(|t| {
            let from_ok = match &t.from {
                None => true,
                Some(f) => *f == logic_state.0,
            };
            from_ok && t.on == *event_name
        });

        if let Some(transition) = transition {
            let from_name = logic_state.0.clone();
            let to_name = transition.to.clone();

            info!("FSM transition: \"{}\" -> \"{}\" on \"{}\"", from_name, to_name, event_name);

            // ActionQueue is FIFO — push in desired execution order: exit first, then entry.
            if let Some(from_def) = fsm.states.iter().find(|s| s.name == from_name) {
                for action in &from_def.exit_actions {
                    crate::action_trace!("FSM exit [{}]: {:?}", from_name, action);
                    push(rewrite_target(action.clone(), target_id));
                }
            }

            if let Some(to_def) = fsm.states.iter().find(|s| s.name == to_name) {
                for action in &to_def.entry_actions {
                    crate::action_trace!("FSM entry [{}]: {:?}", to_name, action);
                    push(rewrite_target(action.clone(), target_id));
                }
            }

            // Advance logic state immediately so subsequent events this frame see the new state.
            logic_state.0 = to_name.clone();
            intent_matched = true;

            // Mark handled intent slot for this event (so action_bar doesn't also fire its built-in).
            if let Some(slot_key) = intent_slot_key(event_name) {
                handled_intents.0.insert(slot_key);
            }
        }

        // Per-event, not per-frame: a typo'd event alongside one that DID match should still be
        // reported, not swallowed by the frame having at least one match elsewhere.
        if !intent_matched {
            debug!("No FSM binding matched event: {:?}", event_name);
        }
    }

    // `scene.ready` first: the first part of a `scene.ready` step runs before everything `Emit` pushed earlier in this tick.
    if !front_actions.is_empty() {
        action_queue.push_front_all(front_actions);
    }
}
