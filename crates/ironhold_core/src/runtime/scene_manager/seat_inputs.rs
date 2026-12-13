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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatFill {
    /// Placed by the scene (`entities:`) or created by `Action::Spawn`: the seat's configured controller is the seed.
    Placed,
    /// `Action::JoinPlayer` (and 1c's `starts_empty` seats): the configured controller is dropped (a keyboard-triggered join binds no pad; a pad-triggered
    /// join sets `bound_gamepad` afterwards).
    Join,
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
    out
}
