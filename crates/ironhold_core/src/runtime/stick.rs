//! Gamepad stick filtering: the one place a raw stick vector becomes an input.
//!
//! Every stick read in the engine goes through these functions (never a per-axis `abs() > zone` cut): a stick that rests slightly off
//! centre must read exactly zero, and a stick leaving the dead zone must ramp from zero, not jump to the zone edge.
//!
//! Pure functions of the stick vector, no state, no Bevy types beyond `Vec2`; exact arithmetic only (`sqrt` is IEEE-exact, `powf` is not
//! bit-identical between native and wasm32), so the translator can call them inside the fixed tick without touching determinism.

use bevy::math::Vec2;

// The default zones live in `schema/` (next to the seat fields they default; the schema must not depend on `runtime/`) and are re-exported here so
// a reader with no seat (gamepad UI navigation later) finds them at the same path as the filter.
pub use crate::schema::player::{DEFAULT_LEFT_STICK_DEADZONE, DEFAULT_RIGHT_STICK_DEADZONE};
/// Axial zone applied on top of the radial one to the component a split-role reader uses (third-person right stick: X is the character turn, Y is the
/// camera pitch). An engine constant, not a RON field. Slightly above the slop left after the radial zone of a stick held fully to one side
/// (about 0.12 raw on the other axis), so tilting the camera does not turn the character and the other way round; a deliberate diagonal clears it.
pub const SPLIT_AXIAL_ZONE: f32 = 0.15;
/// A magnitude at or above this reads as full tilt (1.0), so a worn stick that cannot quite reach the rim still gets the full output.
pub const STICK_OUTER: f32 = 0.95;
/// Largest accepted zone: the zone is clamped to this so the output range never collapses.
const MAX_DEADZONE: f32 = 0.99;
/// Smallest span between the zone edge and `STICK_OUTER`, so the rescale never divides by zero or flips sign for a huge zone.
const MIN_SPAN: f32 = 0.01;

/// Scaled radial dead zone. A raw vector whose length is at most `deadzone` reads `(0, 0)`; above it the length is rescaled so the output rises
/// from 0 at the zone edge to 1 at `STICK_OUTER` (and stays 1 beyond), keeping the direction. Non-finite input reads zero. `deadzone` is clamped
/// to `[0, 0.99]` (a non-finite one counts as 0). The zone is radial: measured from the stick centre, not per axis.
pub fn stick_filter(raw: Vec2, deadzone: f32) -> Vec2 {
    if !raw.x.is_finite() || !raw.y.is_finite() {
        return Vec2::ZERO;
    }
    let zone = if deadzone.is_finite() { deadzone.clamp(0.0, MAX_DEADZONE) } else { 0.0 };
    let len = raw.length();
    if len <= zone || len == 0.0 {
        return Vec2::ZERO;
    }
    let span = (STICK_OUTER - zone).max(MIN_SPAN);
    let magnitude = ((len - zone) / span).min(1.0);
    raw / len * magnitude
}

/// The left stick (movement): the scaled radial zone, nothing else.
pub fn move_stick(raw: Vec2, deadzone: f32) -> Vec2 {
    stick_filter(raw, deadzone)
}

/// The right stick for look (orbit pitch, first-person look): the scaled radial zone, then the look response curve, magnitude `m` -> `m^1.5`
/// written as `m * m.sqrt()` (an exact formula: no `powf`). Fine aim near the centre, full speed at the rim. The curve is an engine constant.
pub fn look_stick(raw: Vec2, deadzone: f32) -> Vec2 {
    let v = stick_filter(raw, deadzone);
    let m = v.length();
    if m == 0.0 {
        return Vec2::ZERO;
    }
    v * m.sqrt()
}

/// A scaled axial dead zone on ONE component: `|c| <= SPLIT_AXIAL_ZONE` -> 0; above it the output ramps from 0 to 1 (full deflection stays exactly 1.0).
/// Only subtraction, division and clamp (bit-exact on native and wasm32).
fn axial(c: f32) -> f32 {
    let a = c.abs();
    if a <= SPLIT_AXIAL_ZONE {
        return 0.0;
    }
    let span = 1.0 - SPLIT_AXIAL_ZONE;
    let m = ((a - SPLIT_AXIAL_ZONE) / span).min(1.0);
    if c < 0.0 { -m } else { m }
}

/// The right stick for a reader that uses ONE of its two axes (third person: X turns the character, Y tilts the camera): the radial zone, then
/// the small scaled axial zone on each component, so slop on the axis you are not using stays zero while you hold the stick fully along the other.
/// No curve (the pitch reader adds it through `split_role_pitch`). A non-finite input reads zero.
pub fn split_role_stick(raw: Vec2, radial_zone: f32) -> Vec2 {
    let v = stick_filter(raw, radial_zone);
    Vec2::new(axial(v.x), axial(v.y))
}

/// The camera pitch input from the right stick in third person: `split_role_stick(..).y` with the look curve (`y * sqrt(|y|)`, exact, no `powf`).
/// Zero when the axial step leaves nothing, so the caller can use "non-zero" as "this is a look input".
pub fn split_role_pitch(raw: Vec2, radial_zone: f32) -> f32 {
    let y = split_role_stick(raw, radial_zone).y;
    y * y.abs().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-5;

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < EPS
    }

    #[test]
    fn zero_and_inside_the_zone_read_zero() {
        assert_eq!(stick_filter(Vec2::ZERO, 0.15), Vec2::ZERO);
        assert_eq!(stick_filter(Vec2::new(0.10, 0.05), 0.15), Vec2::ZERO);
        assert_eq!(stick_filter(Vec2::new(-0.1, -0.1), 0.15), Vec2::ZERO);
    }

    #[test]
    fn exactly_at_the_zone_reads_zero() {
        assert_eq!(stick_filter(Vec2::new(0.15, 0.0), 0.15), Vec2::ZERO);
        assert_eq!(stick_filter(Vec2::new(0.0, -0.15), 0.15), Vec2::ZERO);
    }

    #[test]
    fn along_an_axis_the_output_ramps_from_zero_at_the_zone_edge() {
        let dz = 0.15;
        let just_out = stick_filter(Vec2::new(dz + 0.01, 0.0), dz);
        assert!(just_out.x > 0.0 && just_out.x < 0.02, "no jump at the zone edge, got {just_out:?}");
        let mid = stick_filter(Vec2::new((dz + STICK_OUTER) / 2.0, 0.0), dz);
        assert!((mid.x - 0.5).abs() < EPS, "halfway between the zone edge and the outer saturation reads 0.5, got {mid:?}");
    }

    #[test]
    fn a_diagonal_keeps_its_angle() {
        let out = stick_filter(Vec2::new(0.5, 0.5), 0.15);
        assert!((out.x - out.y).abs() < EPS, "45 degrees stays 45 degrees, got {out:?}");
        let raw = Vec2::new(0.6, 0.2);
        let out = stick_filter(raw, 0.15);
        assert!((raw.normalize() - out.normalize()).length() < EPS);
    }

    #[test]
    fn full_deflection_reads_exactly_one() {
        assert_eq!(stick_filter(Vec2::new(1.0, 0.0), 0.15), Vec2::new(1.0, 0.0));
        assert_eq!(stick_filter(Vec2::new(0.0, -1.0), 0.22), Vec2::new(0.0, -1.0));
        assert_eq!(stick_filter(Vec2::new(1.0, 0.0), 0.22).length(), 1.0);
        assert_eq!(look_stick(Vec2::new(1.0, 0.0), 0.22), Vec2::new(1.0, 0.0), "the curve keeps full tilt at exactly 1.0");
        assert_eq!(look_stick(Vec2::new(0.0, 1.0), 0.22).length(), 1.0);
    }

    #[test]
    fn a_corner_clamps_to_unit_length() {
        let out = stick_filter(Vec2::new(1.0, 1.0), 0.15);
        assert!((out.length() - 1.0).abs() < EPS, "the square corner of a gate-less stick clamps to a unit vector, got {out:?}");
        assert!((out.x - out.y).abs() < EPS);
    }

    #[test]
    fn at_and_beyond_the_outer_saturation_reads_one() {
        assert_eq!(stick_filter(Vec2::new(STICK_OUTER, 0.0), 0.15).length(), 1.0);
        assert_eq!(stick_filter(Vec2::new(0.97, 0.0), 0.15).length(), 1.0);
        assert!(stick_filter(Vec2::new(0.9, 0.0), 0.15).length() < 1.0);
    }

    #[test]
    fn negatives_are_symmetric() {
        let p = stick_filter(Vec2::new(0.4, 0.3), 0.15);
        let n = stick_filter(Vec2::new(-0.4, -0.3), 0.15);
        assert!(close(p, -n));
        let l = look_stick(Vec2::new(0.4, 0.3), 0.22);
        let r = look_stick(Vec2::new(-0.4, -0.3), 0.22);
        assert!(close(l, -r));
    }

    #[test]
    fn non_finite_input_reads_zero() {
        assert_eq!(stick_filter(Vec2::new(f32::NAN, 0.5), 0.15), Vec2::ZERO);
        assert_eq!(stick_filter(Vec2::new(0.5, f32::INFINITY), 0.15), Vec2::ZERO);
        assert_eq!(stick_filter(Vec2::new(f32::NEG_INFINITY, f32::NAN), 0.15), Vec2::ZERO);
        assert_eq!(look_stick(Vec2::new(f32::NAN, 0.0), 0.22), Vec2::ZERO);
    }

    #[test]
    fn a_zero_zone_passes_everything_above_zero_rescaled_to_the_outer_saturation() {
        assert_eq!(stick_filter(Vec2::ZERO, 0.0), Vec2::ZERO);
        let out = stick_filter(Vec2::new(0.475, 0.0), 0.0);
        assert!((out.x - 0.5).abs() < EPS, "0.475 of a 0.95 span reads 0.5, got {out:?}");
        assert_eq!(stick_filter(Vec2::new(1.0, 0.0), 0.0), Vec2::new(1.0, 0.0));
    }

    #[test]
    fn a_zone_near_one_is_clamped_and_still_behaves() {
        for dz in [0.99, 1.0, 5.0] {
            assert_eq!(stick_filter(Vec2::new(0.5, 0.0), dz), Vec2::ZERO, "inside the clamped zone, dz {dz}");
            let full = stick_filter(Vec2::new(1.0, 0.0), dz);
            assert!(full.x.is_finite() && full.x > 0.0 && full.length() <= 1.0, "dz {dz}: {full:?}");
        }
        assert_eq!(stick_filter(Vec2::new(0.5, 0.5), f32::NAN), stick_filter(Vec2::new(0.5, 0.5), 0.0), "a NaN zone counts as 0");
        assert_eq!(stick_filter(Vec2::new(0.5, 0.0), -1.0), stick_filter(Vec2::new(0.5, 0.0), 0.0), "a negative zone counts as 0");
    }

    #[test]
    fn the_output_is_monotonic_and_never_exceeds_one() {
        let mut last = 0.0_f32;
        let mut x = 0.0_f32;
        while x <= 1.2 {
            let m = stick_filter(Vec2::new(x, 0.0), 0.22).length();
            assert!(m >= last - 1e-6 && m <= 1.0, "x {x}: {m} after {last}");
            last = m;
            x += 0.005;
        }
        let mut last = 0.0_f32;
        x = 0.0;
        while x <= 1.2 {
            let m = look_stick(Vec2::new(x, 0.0), 0.22).length();
            assert!(m >= last - 1e-6 && m <= 1.0, "look x {x}: {m} after {last}");
            last = m;
            x += 0.005;
        }
    }

    #[test]
    fn the_look_curve_is_one_and_a_half_power_of_the_filtered_magnitude() {
        // Filtered magnitude 0.25 -> 0.25 * 0.5 = 0.125.
        let dz = 0.22;
        let raw = Vec2::new(dz + 0.25 * (STICK_OUTER - dz), 0.0);
        let out = look_stick(raw, dz);
        assert!((out.x - 0.125).abs() < EPS, "{out:?}");
        // Half-way stays below the straight ramp, never above it, and the direction is kept.
        let diag = look_stick(Vec2::new(0.4, 0.4), dz);
        let lin = stick_filter(Vec2::new(0.4, 0.4), dz);
        assert!(diag.length() < lin.length());
        assert!((diag.x - diag.y).abs() < EPS);
        assert_eq!(look_stick(Vec2::new(0.1, 0.1), dz), Vec2::ZERO);
    }

    /// The failures the old per-axis cut had: a stick resting off centre leaked, and the zone is radial.
    #[test]
    fn a_resting_offset_below_the_right_stick_zone_reads_exactly_zero() {
        let dz = DEFAULT_RIGHT_STICK_DEADZONE;
        // (0.16, 0.03): magnitude 0.163. The old per-axis 0.15 cut let X (0.16) through.
        assert_eq!(stick_filter(Vec2::new(0.16, 0.03), dz), Vec2::ZERO);
        assert_eq!(look_stick(Vec2::new(0.16, 0.03), dz), Vec2::ZERO);
        // (0.14, 0.14): magnitude 0.198. Each axis is inside a 0.15 cut but the diagonal was a steady drift for a radial reader.
        assert_eq!(stick_filter(Vec2::new(0.14, 0.14), dz), Vec2::ZERO);
        assert_eq!(look_stick(Vec2::new(0.14, 0.14), dz), Vec2::ZERO);
        // (0.14, 0.05): Frank's measured Xbox 360 offset.
        assert_eq!(stick_filter(Vec2::new(0.14, 0.05), dz), Vec2::ZERO);
        // The old code, for the record: per-axis 0.15 cut on (0.16, 0.03) leaked 0.16 on X.
        let old = |v: f32| if v.abs() > 0.15 { v } else { 0.0 };
        assert_eq!(old(0.16), 0.16);
    }

    // ── split-role reads (third-person right stick: X turn, Y pitch) ──

    #[test]
    fn split_role_axial_step_table() {
        let z = DEFAULT_RIGHT_STICK_DEADZONE;
        // At the axial edge and below: zero. Just above: a tiny positive value (a ramp, no step).
        assert_eq!(split_role_stick(Vec2::new(0.0, 0.10), 0.0).y, 0.0, "inside the axial zone");
        let just = split_role_stick(Vec2::new(0.0, 0.16), 0.0).y;
        assert!(just > 0.0 && just < 0.03, "just above the axial edge ramps from zero, got {just}");
        let above = split_role_stick(Vec2::new(0.0, 0.40), z);
        assert!(above.y > 0.0 && above.x == 0.0, "{above:?}");
        // Slop on one axis while the other is held fully: exactly zero on the slop axis, exactly 1.0 on the held one.
        let held_up = split_role_stick(Vec2::new(0.10, 1.0), z);
        assert_eq!(held_up.x, 0.0);
        assert!(held_up.y > 0.99);
        let held_right = split_role_stick(Vec2::new(1.0, 0.12), z);
        assert_eq!(held_right.y, 0.0);
        assert!(held_right.x > 0.99);
        // Full deflection along an axis is exactly 1.0 (goldens stay put).
        assert_eq!(split_role_stick(Vec2::new(1.0, 0.0), z), Vec2::new(1.0, 0.0));
        assert_eq!(split_role_stick(Vec2::new(0.0, -1.0), z), Vec2::new(0.0, -1.0));
        assert_eq!(split_role_pitch(Vec2::new(0.0, 1.0), z), 1.0);
        // Negatives are symmetric, each axis independent in direction.
        let p = split_role_stick(Vec2::new(0.5, -0.6), z);
        let n = split_role_stick(Vec2::new(-0.5, 0.6), z);
        assert!(p.x > 0.0 && p.y < 0.0 && close(p, -n), "{p:?} {n:?}");
        // NaN / inf read zero.
        assert_eq!(split_role_stick(Vec2::new(f32::NAN, 1.0), z), Vec2::ZERO);
        assert_eq!(split_role_stick(Vec2::new(0.5, f32::INFINITY), z), Vec2::ZERO);
        assert_eq!(split_role_pitch(Vec2::new(f32::NAN, 0.5), z), 0.0);
    }

    #[test]
    fn a_slow_deliberate_diagonal_clears_both_axial_zones() {
        let d = split_role_stick(Vec2::new(0.5, 0.5), DEFAULT_RIGHT_STICK_DEADZONE);
        assert!(d.x > 0.1 && d.y > 0.1 && (d.x - d.y).abs() < EPS, "{d:?}");
        assert!(split_role_pitch(Vec2::new(0.5, 0.5), DEFAULT_RIGHT_STICK_DEADZONE) > 0.0);
    }

    #[test]
    fn the_axial_step_ramps_without_a_jump_and_is_monotonic() {
        let mut last = 0.0_f32;
        let mut y = 0.0_f32;
        while y <= 1.2 {
            let v = split_role_stick(Vec2::new(0.0, y), 0.0).y;
            assert!((0.0..=1.0).contains(&v) && v >= last - 1e-6, "y {y}: {v} after {last}");
            last = v;
            y += 0.004;
        }
        let just_above = split_role_stick(Vec2::new(0.0, 0.0 + 0.2), 0.0).y;
        assert!(just_above < 0.15, "no step at the axial edge: {just_above}");
    }

    #[test]
    fn the_defaults_are_the_documented_values() {
        assert_eq!(DEFAULT_LEFT_STICK_DEADZONE, 0.15);
        assert_eq!(DEFAULT_RIGHT_STICK_DEADZONE, 0.22);
        assert_eq!(STICK_OUTER, 0.95);
        assert_eq!(move_stick(Vec2::new(0.3, 0.0), 0.15), stick_filter(Vec2::new(0.3, 0.0), 0.15));
    }
}
