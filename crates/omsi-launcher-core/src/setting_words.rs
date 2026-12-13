//! The words of the settings file's graphics lines (`ssao`, `puddles`, `post_aa`, the
//! mirrors' refresh and quality...), as the game reads them: apart from `lib.rs`, which is
//! over its size budget.

use super::*;

/// Normalize vehicle smoke visibility for the game, launcher and saved profiles.
pub fn vehicle_smoke(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "player" | "player_only" => "player",
        "off" | "none" => "off",
        _ => "all",
    }
}

/// The wet roads' reflections: `off` or `low`, else `high` (as the game reads its `puddles`).
pub fn puddles(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "off" | "0" | "none" => "off",
        "low" => "low",
        _ => "high",
    }
}

/// The post anti-aliasing: `off`, `smaa`, else `fxaa` (as the game's `settings::post_aa`;
/// a file without the line keeps the default, SMAA, in `graphics_and_interface_defaults`).
pub(crate) fn post_aa(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "off" | "0" | "none" | "false" => "off",
        "smaa" => "smaa",
        _ => "fxaa",
    }
}

/// How far smaller things cast shadows (#3053): `far` or `farthest`, else `normal`.
pub fn shadow_distance(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "far" => "far",
        "farthest" => "farthest",
        _ => "normal",
    }
}

/// The enhanced clouds' quality: `low`, else `high` (as the game's `settings::cloud_quality`).
pub(crate) fn cloud_quality(x: &str) -> &'static str {
    if x.trim().eq_ignore_ascii_case("low") {
        "low"
    } else {
        "high"
    }
}

/// Which lights cast shadows: `off` or `all`, else `street` (as the game's `settings::light_shadows`).
pub(crate) fn light_shadows(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "off" | "0" | "none" | "false" => "off",
        "all" | "2" | "every" | "max" => "all",
        _ => "street",
    }
}

/// The ambient occlusion: `on` or `off`, else `auto` (as the game's
/// `settings::ssao_mode`; the old boolean's 1 migrates to `auto`, its 0 to `off`).
pub(crate) fn ssao_mode(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" => "on",
        "off" | "0" | "false" | "no" => "off",
        _ => "auto",
    }
}

/// The `ssao` line's word for a settings value, the old boolean included.
pub(crate) fn ssao_word(v: &Value) -> &'static str {
    match v.get("ssao") {
        Some(Value::Bool(true)) => "auto",
        Some(Value::Bool(false)) => "off",
        Some(Value::String(x)) => ssao_mode(x),
        _ => "auto",
    }
}

/// The street-scale light: `on` or `off`, else `auto` (as the game's `settings::street_light`).
pub(crate) fn street_light(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "on" | "1" | "true" => "on",
        "off" | "0" | "false" => "off",
        _ => "auto",
    }
}

/// The rain's quality: `medium` or `low`, else `high` (as the game's `settings::rain_quality`).
pub(crate) fn rain_quality(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "medium" => "medium",
        "low" => "low",
        _ => "high",
    }
}

/// How often the mirrors are drawn: `off`, `eco` or `full`, also from OMSI's
/// `performance_realreflexions` (none, economy, full).
pub(crate) fn mirror_refresh(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "off" | "none" => "off",
        "eco" | "economy" => "eco",
        "every" | "every_frame" => "every",
        _ => "full",
    }
}

/// How the mirrors are shaded in the Enhanced pictures: `standard` (the plain light) or
/// `enhanced` (as the window's picture).
pub(crate) fn mirror_quality(x: &str) -> &'static str {
    if x.trim().eq_ignore_ascii_case("enhanced") {
        "enhanced"
    } else {
        "standard"
    }
}

/// A triple-screen rig's number (`triple_*`) as the settings file gives it, brought into its
/// range; unreadable, the default.
pub(crate) fn triple_value(key: &str, val: &str) -> f64 {
    let x = val.parse::<f64>().ok().filter(|x| x.is_finite());
    match key {
        "triple_fov_deg" => x.map(triple_fov).unwrap_or(0.0),
        "triple_width_mm" => x.map(|x| x.clamp(200.0, 2000.0)).unwrap_or(600.0),
        "triple_distance_mm" => x.map(|x| x.clamp(200.0, 3000.0)).unwrap_or(650.0),
        "triple_bezel_mm" => x.map(|x| x.clamp(0.0, 100.0)).unwrap_or(0.0),
        "triple_left_angle_deg" => x.map(|x| x.clamp(0.0, 90.0)).unwrap_or(45.0),
        "triple_right_angle_deg" => x.map(|x| x.clamp(0.0, 90.0)).unwrap_or(45.0),
        "triple_eye_height_mm" => x.map(|x| x.clamp(-500.0, 500.0)).unwrap_or(0.0),
        _ => x.unwrap_or(0.0),
    }
}

/// The triple-screen rig's field of view: under 20 degrees is none (0, the default), at most
/// 120.
pub(crate) fn triple_fov(x: f64) -> f64 {
    if x < 20.0 { 0.0 } else { x.min(120.0) }
}

/// The triple-screen rig's side angles and eye height as `settings_to_text` writes them.
pub(crate) fn triple_angles_text(f: impl Fn(&str, f64) -> f64) -> String {
    format!(
        "triple_left_angle_deg={}\ntriple_right_angle_deg={}\ntriple_eye_height_mm={}\n",
        f("triple_left_angle_deg", 45.0).clamp(0.0, 90.0),
        f("triple_right_angle_deg", 45.0).clamp(0.0, 90.0),
        f("triple_eye_height_mm", 0.0).clamp(-500.0, 500.0)
    )
}
