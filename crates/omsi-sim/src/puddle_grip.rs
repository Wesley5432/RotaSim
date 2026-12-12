//! Standing water under the player's tyres, as grip: a tyre running through a puddle
//! rides up on the water it cannot clear, and the faster it goes the less of it touches
//! the road (aquaplaning). The puddles themselves - where they lie, how deep - are the
//! scene's (`omsi_scene::puddles::water_at`, the renderer's mask on the CPU); this crate
//! does not depend on the scene, so the game hands the depth over through a hook every
//! frame, as it does the tyre spray's water (`particles::set_road_water`).
//!
//! The hook is installed on a computer only, and only while the puddles are drawn
//! ([`enabled`]): on a phone it stays `None`, the sampling below writes a depth of 0 and
//! the tyres keep exactly the grip they had. The AI is kinematic and never samples it;
//! only the player's own body does, once a frame per wheel.

use std::sync::RwLock;

/// How deep in standing water a tyre at world (x, y, z) stands: 0 on dry or merely wet
/// road, or under a bridge or a canopy, 1 well inside a puddle.
pub type PuddleDepth = std::sync::Arc<dyn Fn(f64, f64, f64) -> f32 + Send + Sync>;

/// The standing water on the roads, as `set_puddle_depth` has it.
static PUDDLE_DEPTH: RwLock<Option<PuddleDepth>> = RwLock::new(None);

/// The standing water the player's tyres lose grip to (the game's, every frame; `None`:
/// no loss - a phone, puddles switched off, snow, no weather).
pub fn set_puddle_depth(f: Option<PuddleDepth>) {
    *PUDDLE_DEPTH.write().unwrap_or_else(|e| e.into_inner()) = f;
}

/// Whether the game installs the hook at all: a computer (`mobile` false) with the
/// puddles drawn (`puddles` setting not `"off"` - no grip lost to water nobody sees).
pub fn enabled(mobile: bool, puddles: &str) -> bool {
    !mobile && puddles != "off"
}

/// The factor standing water puts on a tyre's grip: `depth` 0..1 as the hook gives it
/// (smoothed over the road travelled, see `RigidWheel::puddle_depth`), `speed` the
/// tyre's speed over the ground (m/s). The water's lift grows with the square of the
/// speed, so at walking pace a puddle costs next to nothing, while deep water at
/// 50 km/h takes a good quarter off the grip the wet road already left, and no speed
/// takes more than 35 % of it.
pub fn grip_factor(depth: f32, speed: f32) -> f32 {
    /// The most of the grip deep water can take, at any speed.
    const MAX_LOSS: f32 = 0.35;
    /// The speed (m/s) at which the water's lift is half its most: 25 km/h.
    const HALF_LIFT: f32 = 7.0;
    if !(depth > 0.0) || !(speed > 0.0) {
        return 1.0;
    }
    let v2 = speed * speed;
    let lift = v2 / (v2 + HALF_LIFT * HALF_LIFT);
    1.0 - MAX_LOSS * depth.min(1.0) * lift
}

/// Ask the hook where each of the body's tyres stands, once a frame (the player's
/// `step_rigid`, beside the surface each tyre rolls on). No hook - a phone, puddles
/// off - writes 0 everywhere and costs nothing.
pub(crate) fn sample_wheels(rb: &mut crate::rigid::RigidBody) {
    let hook = PUDDLE_DEPTH
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let Some(hook) = hook else {
        for w in rb.wheels.iter_mut() {
            w.puddle_target = 0.0;
        }
        return;
    };
    let (position, orientation, cog) = (rb.position, rb.orientation, rb.cog);
    for w in rb.wheels.iter_mut() {
        let hub = position + orientation.mul_vec3(w.attach - cog).as_dvec3();
        // the road's height there, for the roofs over it: the ground the tyre last
        // stood on, or its own underside before the first step
        let z = if w.ground_seen {
            w.ground_z
        } else {
            hub.z - w.radius as f64
        };
        let depth = hook(hub.x, hub.y, z);
        w.puddle_target = if depth.is_finite() {
            depth.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{enabled, grip_factor};

    #[test]
    fn deep_water_takes_grip_with_the_square_of_the_speed() {
        let kmh = |v: f32| v / 3.6;
        // no water, or no speed: no loss, whatever the other is
        assert_eq!(grip_factor(0.0, kmh(80.0)), 1.0);
        assert_eq!(grip_factor(1.0, 0.0), 1.0);
        // deep water at walking pace and in town: next to nothing, then a little
        assert!(
            grip_factor(1.0, kmh(5.0)) > 0.98,
            "{}",
            grip_factor(1.0, kmh(5.0))
        );
        assert!(
            grip_factor(1.0, kmh(10.0)) > 0.95,
            "{}",
            grip_factor(1.0, kmh(10.0))
        );
        // deep water at 50 km/h: a quarter to two fifths off the wet grip
        let city = grip_factor(1.0, kmh(50.0));
        assert!((0.60..=0.75).contains(&city), "{city}");
        // faster loses more, but never past the cap
        assert!(grip_factor(1.0, kmh(80.0)) < city);
        assert!(grip_factor(1.0, kmh(200.0)) >= 0.65);
        // shallower water loses less at the same speed, in proportion
        let half = grip_factor(0.5, kmh(50.0));
        assert!(half > city && half < 1.0, "{half} {city}");
        assert!((1.0 - half - (1.0 - city) / 2.0).abs() < 1e-6);
        // nonsense in, no loss out
        assert_eq!(grip_factor(f32::NAN, kmh(50.0)), 1.0);
        assert_eq!(grip_factor(1.0, f32::NAN), 1.0);
    }

    #[test]
    fn the_hook_is_a_computers_with_the_puddles_drawn() {
        assert!(enabled(false, "high"));
        assert!(enabled(false, "low"));
        assert!(!enabled(false, "off"), "no grip lost to invisible water");
        assert!(!enabled(true, "high"), "a phone keeps the grip it had");
        assert!(!enabled(true, "off"));
    }
}
