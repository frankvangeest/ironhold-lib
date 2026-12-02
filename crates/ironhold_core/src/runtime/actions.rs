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
