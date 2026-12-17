//! The keys and controller of each seat (S1b-1b): the `SeatInputs` resource (the project's `seat_inputs:` list) and `seat_player`, the one helper that
//! writes a player's slot **and** its inputs together at every spawn site.

use bevy::prelude::*;

use crate::schema::player::{InputMap, PlayerConfig, SeatInputsDef};
use crate::schema::ProjectConfig;

/// `ProjectConfig.seat_inputs`, set at project load and never modified. An empty list when the project writes none.
#[derive(Resource, Default, Clone, Debug)]
pub struct SeatInputs(pub Vec<SeatInputsDef>);

impl SeatInputs {
    /// The entry of the seat with this 0-based slot, if the project wrote one (first match; a second entry is a parse error).
    pub fn entry(&self, slot: u32) -> Option<&SeatInputsDef> {
        self.0.iter().find(|e| e.seat.index() == slot)
    }
}

/// How a player comes to its seat. A join binds a controller only when the pad that pressed the join button is captured, never the seat's configured one.
/// This is also the fill kind a queued spawn carries (`QueuedSpawn.fill`): the one concept for "how this player got its seat".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeatFill {
    /// Placed by the scene (`entities:`) or created by `Action::Spawn` (any queued spawn that is not a seat fill, an NPC included): the seat's configured
    /// controller is the seed.
    #[default]
    Placed,
    /// Created by an `Action::Spawn` into an **open seat** of a `Grid`-split scene: keys and controller as `Placed`, but the player gets a split camera
    /// (one more viewport, `ActiveSplitSlotCount` grows) like a joiner, and raises no `coop.player_joined`.
    PlacedIntoSplit,
    /// `Action::JoinPlayer` (and 1c's `starts_empty` seats): the configured controller is dropped (a keyboard-triggered join binds no pad; a pad-triggered
    /// join sets `bound_gamepad` afterwards).
    Join,
}

impl SeatFill {
    /// The player gets one more split-screen viewport (a camera-less body plus a split camera) instead of its own full-window camera.
    pub fn takes_split_viewport(self) -> bool {
        matches!(self, SeatFill::PlacedIntoSplit | SeatFill::Join)
    }

    /// A hot join: the pad that pressed the join button is the player's, and `coop.player_joined` is raised once it exists.
    pub fn is_join(self) -> bool {
        self == SeatFill::Join
    }
}

/// Writes the slot and the inputs of a player in one place, so a fourth spawn site cannot decide a slot and forget the keys. Keys the **resolved slot**
/// (never `requested_seat`): the seat entry of that slot, the prefab's `controls` scheme (`pc.controls`), then the engine default. Returns `true` when
/// the seat has no entry and is not p1 (the caller warns once for it): p1 without an entry takes the defaults silently, a single-player project writes nothing.
pub fn seat_player(pc: &mut PlayerConfig, slot: u32, fill: SeatFill, seats: &SeatInputs) -> bool {
    pc.slot = slot;
    let entry = seats.entry(slot);
    pc.inputs = InputMap::resolve(entry, pc.controls, slot);
    if fill == SeatFill::Join {
        pc.inputs.gamepad_index = None;
    }
    entry.is_none() && slot != 0
}

/// The designer-visible warning for a seat p2 to p4 that is used with no `seat_inputs:` entry (it took the engine defaults).
pub fn unconfigured_seat_message(who: &str, slot: u32) -> String {
    format!(
        "{who}: seat {} has no entry in seat_inputs: of the project file, so it uses the default keys, the same as seat p1. Add (seat: \"{}\", forward: .., run: .., target_next: ..) to seat_inputs.",
        crate::schema::seat_name(slot),
        crate::schema::seat_name(slot)
    )
}

/// Inserts `SeatInputs` from the project config and checks each entry once (key names, gamepad button names), at project load, so a typo warns once per seat
/// instead of once per spawned player.
pub fn insert_seat_inputs(commands: &mut Commands, config: &ProjectConfig) {
    for entry in &config.seat_inputs {
        for message in seat_entry_warnings(entry) {
            warn!("{message}");
        }
    }
    commands.insert_resource(SeatInputs(config.seat_inputs.clone()));
}

/// Bad key or button names in one seat entry. Pure, so a test can read the texts.
pub fn seat_entry_warnings(entry: &SeatInputsDef) -> Vec<String> {
    let mut out = Vec::new();
    let seat = crate::schema::seat_name(entry.seat.index());
    for (field, name) in [
        ("gamepad_jump", &entry.gamepad_jump),
        ("gamepad_run", &entry.gamepad_run),
        ("gamepad_interact", &entry.gamepad_interact),
        ("gamepad_target_next", &entry.gamepad_target_next),
    ] {
        if InputMap::parse_gamepad_button(name).is_none() {
            out.push(format!(
                "seat_inputs: seat {seat}: {field} {name:?} is not a gamepad button name, so that action will never fire from a controller"
            ));
        }
    }
    let keys = [
        ("forward", &entry.forward), ("backward", &entry.backward), ("left", &entry.left), ("right", &entry.right),
        ("strafe_left", &entry.strafe_left), ("strafe_right", &entry.strafe_right), ("jump", &entry.jump), ("run", &entry.run),
        ("interact", &entry.interact), ("target_next", &entry.target_next),
    ];
    for (field, value) in keys {
        if let Some(Some(name)) = value {
            if InputMap::parse_key(name).is_none() {
                out.push(format!("seat_inputs: seat {seat}: {field} {name:?} is not a key name, so that action will never fire"));
            }
        }
    }
    for (field, value) in [("look_left", &entry.look_left), ("look_right", &entry.look_right), ("look_up", &entry.look_up), ("look_down", &entry.look_down)] {
        if let Some(name) = value {
            if !name.is_empty() && InputMap::parse_key(name).is_none() {
                out.push(format!("seat_inputs: seat {seat}: {field} {name:?} is not a key name, so that look key will never fire"));
            }
        }
    }
    if let Some(Some(name)) = &entry.strafe_mouse_button {
        if InputMap::parse_mouse_button(name).is_none() {
            out.push(format!("seat_inputs: seat {seat}: strafe_mouse_button {name:?} is not a mouse button (write \"Left\", \"Right\", \"Middle\" or None), so mouse strafing is off"));
        }
    }
    if !(0.0..1.0).contains(&entry.gamepad_deadzone) {
        out.push(format!("seat_inputs: seat {seat}: gamepad_deadzone {} should be at least 0 and below 1 (stick values only reach 1)", entry.gamepad_deadzone));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(text: &str) -> SeatInputsDef {
        let config: ProjectConfig = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(&format!("(schema_version: 1, initial_scene: \"s\", seat_inputs: [{text}])"))
            .expect("parses");
        config.seat_inputs.into_iter().next().unwrap()
    }

    #[test]
    fn a_clean_entry_has_no_warnings() {
        assert!(seat_entry_warnings(&entry(r#"(seat: "p2", forward: "ArrowUp", look_left: "Comma", strafe_mouse_button: None, gamepad_deadzone: 0.2)"#)).is_empty());
    }

    #[test]
    fn bad_names_and_deadzones_are_reported_once_each() {
        let w = seat_entry_warnings(&entry(r#"(seat: "p3", forward: "KeyWW", look_up: "KeyCC", strafe_mouse_button: "Primary", gamepad_deadzone: 1.5, gamepad_jump: "Cross")"#));
        assert_eq!(w.len(), 5, "{w:?}");
        assert!(w.iter().all(|m| m.contains("seat p3") && m.is_ascii()), "{w:?}");
        assert!(w.iter().any(|m| m.contains("look_up")) && w.iter().any(|m| m.contains("strafe_mouse_button")) && w.iter().any(|m| m.contains("gamepad_deadzone")));
    }
}
