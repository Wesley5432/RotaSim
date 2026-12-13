//! The head tracker's and the three monitors' rows (smoothing, dead zone, inverted axes,
//! bezels, side angles, eye height), apart from `options.rs`, which is at its size budget.

use super::*;

pub(super) fn set_head_tracking_option(
    app: &mut App,
    verb: &str,
    v: f32,
) -> Option<(&'static str, String)> {
    let s = &mut app.settings;
    let (key, to) = if verb == "head_tracking_smoothing" {
        ("head_tracking_smoothing", &mut s.head_tracking_smoothing)
    } else {
        ("head_tracking_dead_zone", &mut s.head_tracking_dead_zone)
    };
    *to = omsi_launcher_lib::head_tracking_value(key, Some(v as f64)) as f32;
    Some((key, to.to_string()))
}

pub(super) fn set_triple_option(
    app: &mut App,
    key: &str,
    v: f32,
) -> Option<(&'static str, String)> {
    let (key, field) = match key {
        "triple_bezel_mm" => ("triple_bezel_mm", &mut app.settings.triple.bezel_mm),
        "triple_left_angle_deg" => (
            "triple_left_angle_deg",
            &mut app.settings.triple.left_angle_deg,
        ),
        "triple_right_angle_deg" => (
            "triple_right_angle_deg",
            &mut app.settings.triple.right_angle_deg,
        ),
        "triple_eye_height_mm" => (
            "triple_eye_height_mm",
            &mut app.settings.triple.eye_height_mm,
        ),
        _ => return None,
    };
    let min = if key == "triple_eye_height_mm" {
        -500.0
    } else {
        0.0
    };
    let max = match key {
        "triple_bezel_mm" => 100.0,
        "triple_eye_height_mm" => 500.0,
        _ => 90.0,
    };
    *field = v.clamp(min, max);
    Some((key, field.to_string()))
}

pub(super) fn toggle_head_tracking_invert(
    app: &mut App,
    id: &str,
    on: bool,
    bit: String,
) -> Option<(&'static str, String)> {
    let (key, field) = match id {
        "head_tracking_invert_yaw" => (
            "head_tracking_invert_yaw",
            &mut app.settings.head_tracking_invert_yaw,
        ),
        "head_tracking_invert_pitch" => (
            "head_tracking_invert_pitch",
            &mut app.settings.head_tracking_invert_pitch,
        ),
        "head_tracking_invert_roll" => (
            "head_tracking_invert_roll",
            &mut app.settings.head_tracking_invert_roll,
        ),
        "head_tracking_invert_x" => (
            "head_tracking_invert_x",
            &mut app.settings.head_tracking_invert_x,
        ),
        "head_tracking_invert_y" => (
            "head_tracking_invert_y",
            &mut app.settings.head_tracking_invert_y,
        ),
        "head_tracking_invert_z" => (
            "head_tracking_invert_z",
            &mut app.settings.head_tracking_invert_z,
        ),
        _ => return None,
    };
    *field = on;
    Some((key, bit))
}
