use bevy::prelude::*;
use std::collections::VecDeque;

use crate::schema::Action;

/// First-in, first-out action queue.
///
/// Actions are dequeued in the order they were pushed — push order equals
/// execution order, with two exceptions that use `push_front_all`: `Action::UseItem` (executor) and the state-machine interpreter's first
/// part of a `scene.ready` step. The executor drains this queue every fixed tick (and every control tick while the clock is held).
#[derive(Resource, Default)]
pub struct ActionQueue(pub VecDeque<Action>);

/// Opt-in record of every action `action_executor_system` dispatched, in dispatch order. It is logged when the action is popped, before the `match`: it also holds
/// actions the executor then refused (a missing target) or only deferred (`Spawn`, `LoadScene`).
///
/// Absent by default: the executor does one `Option` check per action and nothing else. A test or the determinism harness inserts it
/// (`app.insert_resource(ExecutedActionLog::default())`) to read the *executed* stream, which a snapshot of `ActionQueue` taken before
/// the executor cannot give: `Action::UseItem` front-inserts its item's actions inside the drain (`push_front_all`), so they only show
/// up here. The reader clears it (`take`); nothing in the engine does. Never read it from gameplay code.
#[derive(Resource, Default, Debug)]
pub struct ExecutedActionLog(pub Vec<Action>);

impl ExecutedActionLog {
    /// Returns what was logged since the last call and empties the log.
    pub fn take(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.0)
    }
}

impl ActionQueue {
    pub fn push(&mut self, action: Action) {
        self.0.push_back(action);
    }

    pub fn pop(&mut self) -> Option<Action> {
        self.0.pop_front()
    }

    /// Inserts `actions` at the FRONT of the queue, keeping their order, so they run next, before anything already
    /// queued. **The two exceptions to "push order = execution order":** `Action::UseItem` (executor) uses it so an
    /// item's effects run right after the use that produced them instead of after the rest of the batch (a `LoadScene`
    /// queued behind the use must not run first), and `fsm_interpreter_system` uses it for the first part of a `scene.ready` step (the old
    /// scene's leftover events and the scene events), so a scene's `scene.ready` rules run before the behaviours' `entry_actions` and the other
    /// pushes `Emit` made earlier in the tick (`scene_manager/scene_ready_order.rs`). Entity interpreters, capability systems and every other
    /// pusher call `push`.
    pub(crate) fn push_front_all(&mut self, actions: Vec<Action>) {
        for action in actions.into_iter().rev() {
            self.0.push_front(action);
        }
    }
}
