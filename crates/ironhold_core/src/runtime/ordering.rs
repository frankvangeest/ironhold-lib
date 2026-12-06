//! The engine's tie-break order for simulation loops (D4).
//!
//! A query walks entities in archetype and table-row order, which changes with spawn history, so a simulation loop that decides an outcome, or orders its
//! writes (events, actions), by that walk is not deterministic. The rule: **a tie goes to the id that sorts first, by the byte order of the string** (so
//! `player_10` sorts before `player_2`; a missing id sorts last). Two equal or missing ids compare `Equal`: a *stable* sort then keeps query order, which is the
//! only residual (a duplicate `SpawnId` is usually a warned collision; an entity built inside a composite prefab has none, and so do hand-built test entities).
//!
//! Pattern for a loop that *writes*: mutate in query order, push `(id, payload)` into a `Vec`, `sort_by` (stable, never `sort_unstable`) with [`cmp_id`] only
//! when the `Vec` is not empty, then write. Sorting the loops that issue `Commands` also normalises downstream row order; that is a side effect and must not
//! become load-bearing. Pure: no ECS types, because not every key is a `SpawnId` (`NpcAgent.npc_id`, `TriggerZoneId`, `TargetClick`).

use std::cmp::Ordering;

/// Byte order of the ids; `None` (no id) sorts after every `Some`.
pub fn cmp_id(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// "Nearest wins, a tie goes to the first id": the distance by `f32::total_cmp` (a total order, so a NaN cannot make `sort_by` panic), then [`cmp_id`].
/// Callers **must** filter non-finite distances out first (as `nearest_player_pos` and `find_nearest_visible_player` do): a negative NaN sorts before every number.
pub fn cmp_dist_then_id(dist_a: f32, id_a: Option<&str>, dist_b: f32, id_b: Option<&str>) -> Ordering {
    dist_a.total_cmp(&dist_b).then_with(|| cmp_id(id_a, id_b))
}

/// Players tie by their number, then by id (R2): `slot` is the player's session slot, today `player_index` read through `capabilities::player::player_slot`
/// (a missing index is already 0 there). A lower slot sorts first (P1 before P2); two players sharing a slot (an authoring mistake the engine warns about) fall
/// back to [`cmp_id`], so the order stays total and never depends on the spawn counter inside a hot-joined player's id.
pub fn cmp_player(slot_a: u32, id_a: Option<&str>, slot_b: u32, id_b: Option<&str>) -> Ordering {
    slot_a.cmp(&slot_b).then_with(|| cmp_id(id_a, id_b))
}

/// "Nearest wins, a tie goes to the lower player number": the distance by `f32::total_cmp`, then [`cmp_player`]. Callers **must** filter non-finite
/// distances out first, exactly as for [`cmp_dist_then_id`].
pub fn cmp_dist_then_player(dist_a: f32, slot_a: u32, id_a: Option<&str>, dist_b: f32, slot_b: u32, id_b: Option<&str>) -> Ordering {
    dist_a.total_cmp(&dist_b).then_with(|| cmp_player(slot_a, id_a, slot_b, id_b))
}

/// The first player in [`cmp_player`] order (the lowest slot, a tie by id) among `(slot, id, value)`; `None` when there is none. The one rule for
/// "which player" wherever a loop used to take the first match in query order.
pub fn pick_player<'a, T>(players: impl IntoIterator<Item = (u32, Option<&'a str>, T)>) -> Option<T> {
    players.into_iter().min_by(|a, b| cmp_player(a.0, a.1, b.0, b.1)).map(|(_, _, value)| value)
}

/// The player with exactly this slot; two players sharing it go to the lower id ([`cmp_id`]), never to query order. `None` when no player has the slot.
pub fn pick_player_with_slot<'a, T>(slot: u32, players: impl IntoIterator<Item = (u32, Option<&'a str>, T)>) -> Option<T> {
    pick_player(players.into_iter().filter(|(s, _, _)| *s == slot))
}

/// The lowest `player_index` nobody in `taken` holds (R2: a hot-joined player's seat). Gaps are filled before the count grows: `{0, 2}` gives 1, `{0, 1, 3}`
/// gives 2 (a join after a leave takes the vacated seat), `{}` gives 0. Pure and deterministic: a function of the set of taken numbers only.
pub fn lowest_free_index(taken: impl IntoIterator<Item = u32>) -> u32 {
    let taken: std::collections::BTreeSet<u32> = taken.into_iter().collect();
    (0..).find(|n| !taken.contains(n)).expect("u32 indices are not exhausted")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lowest_free_index_fills_gaps_before_growing() {
        assert_eq!(lowest_free_index([]), 0);
        assert_eq!(lowest_free_index([0, 1, 2]), 3);
        assert_eq!(lowest_free_index([0, 2]), 1);
        assert_eq!(lowest_free_index([0, 1, 3]), 2);
        assert_eq!(lowest_free_index([1, 2]), 0);
        // duplicates and input order change nothing
        assert_eq!(lowest_free_index([2, 0, 0, 2]), 1);
    }

    #[test]
    fn players_tie_by_number_before_id() {
        // `player_10` sorts before `player_2` by id, but P1 (slot 0) wins whichever way the ids sort.
        assert_eq!(cmp_player(0, Some("player_2"), 1, Some("player_10")), Ordering::Less);
        assert_eq!(cmp_player(1, Some("player_10"), 0, Some("player_2")), Ordering::Greater);
        // the same slot falls back to the id; no id sorts last
        assert_eq!(cmp_player(1, Some("player_10"), 1, Some("player_2")), Ordering::Less);
        assert_eq!(cmp_player(1, Some("a"), 1, None), Ordering::Less);
        assert_eq!(cmp_player(1, None, 1, None), Ordering::Equal);
    }

    #[test]
    fn nearest_player_wins_and_a_tie_goes_to_the_lower_number() {
        assert_eq!(cmp_dist_then_player(1.0, 5, Some("a"), 2.0, 0, Some("b")), Ordering::Less);
        assert_eq!(cmp_dist_then_player(1.5, 1, Some("a"), 1.5, 0, Some("z")), Ordering::Greater);
        assert_eq!(cmp_dist_then_player(1.5, 0, Some("z"), 1.5, 0, Some("a")), Ordering::Greater);
    }

    #[test]
    fn pick_player_takes_the_lowest_slot_then_the_lowest_id_whatever_the_input_order() {
        let a = vec![(1, Some("player_10"), "p10"), (0, Some("player_2"), "p2"), (0, Some("player_1"), "p1")];
        let mut b = a.clone();
        b.reverse();
        assert_eq!(pick_player(a), Some("p1"));
        assert_eq!(pick_player(b), Some("p1"));
        assert_eq!(pick_player(Vec::<(u32, Option<&str>, i32)>::new()), None);
    }

    #[test]
    fn pick_player_with_slot_ignores_other_slots_and_breaks_a_shared_slot_by_id() {
        let players = vec![(1, Some("player_b"), "b"), (0, Some("player_a"), "a"), (1, Some("player_10"), "p10")];
        assert_eq!(pick_player_with_slot(1, players.clone()), Some("p10"));
        assert_eq!(pick_player_with_slot(0, players.clone()), Some("a"));
        assert_eq!(pick_player_with_slot(2, players), None);
    }

    #[test]
    fn ids_sort_by_bytes_not_numbers() {
        assert_eq!(cmp_id(Some("player_10"), Some("player_2")), Ordering::Less);
        assert_eq!(cmp_id(Some("chest_01"), Some("chest_02")), Ordering::Less);
        assert_eq!(cmp_id(Some("a"), Some("a")), Ordering::Equal);
        // digits sort before capitals before `_` before lowercase
        assert_eq!(cmp_id(Some("9"), Some("A")), Ordering::Less);
        assert_eq!(cmp_id(Some("Z"), Some("_")), Ordering::Less);
        assert_eq!(cmp_id(Some("_"), Some("a")), Ordering::Less);
    }

    #[test]
    fn no_id_sorts_last_and_two_missing_ids_tie() {
        assert_eq!(cmp_id(Some("zzz"), None), Ordering::Less);
        assert_eq!(cmp_id(None, Some("a")), Ordering::Greater);
        assert_eq!(cmp_id(None, None), Ordering::Equal);
    }

    #[test]
    fn nearest_wins_and_a_tie_goes_to_the_first_id() {
        assert_eq!(cmp_dist_then_id(1.0, Some("b"), 2.0, Some("a")), Ordering::Less);
        assert_eq!(cmp_dist_then_id(2.0, Some("a"), 1.0, Some("b")), Ordering::Greater);
        assert_eq!(cmp_dist_then_id(1.5, Some("b"), 1.5, Some("a")), Ordering::Greater);
        assert_eq!(cmp_dist_then_id(1.5, Some("a"), 1.5, None), Ordering::Less);
    }

    #[test]
    fn a_nan_distance_is_ordered_not_a_panic() {
        let mut v = vec![(f32::NAN, "a"), (1.0, "b"), (1.0, "a"), (0.5, "c")];
        v.sort_by(|x, y| cmp_dist_then_id(x.0, Some(x.1), y.0, Some(y.1)));
        assert_eq!(v[0].1, "c");
        assert_eq!(v[1].1, "a");
        assert_eq!(v[2].1, "b");
    }

    #[test]
    fn a_stable_sort_keeps_query_order_for_equal_ids() {
        let mut v = vec![(None, 1), (Some("a"), 2), (None, 3), (Some("a"), 4)];
        v.sort_by(|x, y| cmp_id(x.0, y.0));
        assert_eq!(v.iter().map(|x| x.1).collect::<Vec<_>>(), vec![2, 4, 1, 3]);
    }
}
