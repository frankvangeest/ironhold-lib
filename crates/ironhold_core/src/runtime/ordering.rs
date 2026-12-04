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

#[cfg(test)]
mod tests {
    use super::*;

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
