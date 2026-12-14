//! The articulation damper, pusher anti-jackknife logic and the lateral force
//! a coupled section passes to its leader.
//!
//! Coupled sections still follow kinematically (turning each into a full rigid
//! body would rewrite the trailer and AI models).  What is added is the part a
//! real joint does have: resistance to the joint angle changing quickly, a
//! conservative traction reduction when a pusher's joint folds away from where
//! the steering says it should be, and a bounded share of the section tyres'
//! lateral force at the coupling.

/// Share of the kinematic joint-angle change applied this step.
///
/// The kinematic target is incremental (it is where the joint geometry puts
/// alpha after one step), so the damper must scale alpha's *rate*: easing
/// alpha's position towards that target would lag the section further every
/// frame and fold it to the hard stop in a steady bend.  Scaling the rate
/// leaves the settled angle unchanged and only slows how fast it is reached
/// and how fast it oscillates.  Near walking pace the share is close to 1
/// (manoeuvring as before); it falls with speed and on a wet road, where a
/// real hydraulic articulation damper works hardest.  `strength` is the
/// mod's `[articulacao] damping` (1 = reference, 0 = old behaviour).
pub fn damper_factor(strength: f32, speed_kmh: f32, wetness: f32) -> f64 {
    if !(strength > 0.0) || !speed_kmh.is_finite() {
        return 1.0;
    }
    let speed = speed_kmh.abs();
    let wet = 1.0 + 0.6 * wetness.clamp(0.0, 1.0);
    1.0 / (1.0 + 0.45 * strength.clamp(0.05, 3.0) * (speed / (speed + 25.0)) * wet) as f64
}

/// One damped step of a joint angle (degrees) towards `target`, never passing
/// the hard stop `limit_deg` (0 = no declared stop) and never overshooting.
pub fn damped_alpha(
    current_deg: f64,
    target_deg: f64,
    limit_deg: f64,
    strength: f32,
    speed_kmh: f32,
    wetness: f32,
    dt: f32,
) -> f64 {
    if !current_deg.is_finite() || !target_deg.is_finite() || dt <= 0.0 {
        return target_deg;
    }
    let next =
        current_deg + (target_deg - current_deg) * damper_factor(strength, speed_kmh, wetness);
    if limit_deg > 0.0 {
        next.clamp(-limit_deg, limit_deg)
    } else {
        next
    }
}

/// Expected joint angle (degrees) for a leader curvature: the section settles
/// where its axle follows the same circle, approximately `atan(arm * kappa)`
/// for the coupling-to-axle arm.  Sign follows alpha (leader heading less
/// section heading, clockwise degrees).
pub fn expected_alpha_deg(kappa: f32, arm_m: f32) -> f32 {
    if !kappa.is_finite() || !arm_m.is_finite() {
        return 0.0;
    }
    (arm_m.max(0.0) * kappa).atan().to_degrees()
}

/// Pusher anti-jackknife traction scale, 0.35..1.
///
/// Only a driven section can fold the joint by pushing.  Protection starts
/// when alpha is more than about 5.5 degrees away from the steering-expected
/// angle *against* the turn (the classic articulation-control criterion) and
/// deepens smoothly; it never cuts drive completely and is absent at
/// manoeuvring speed, in reverse, or when the mod disables it.
pub fn anti_jackknife_scale(
    enabled: bool,
    driven: bool,
    alpha_deg: f32,
    expected_deg: f32,
    speed_kmh: f32,
) -> f32 {
    if !enabled || !driven || !alpha_deg.is_finite() || !expected_deg.is_finite() {
        return 1.0;
    }
    if !(5.0..=90.0).contains(&speed_kmh) {
        return 1.0;
    }
    let error = alpha_deg - expected_deg;
    // Folding against the expected bend is the dangerous direction; extra
    // angle in the expected direction is the damper's business.
    let against = if expected_deg >= 0.0 { -error } else { error };
    if against <= 5.5 {
        return 1.0;
    }
    (1.0 - 0.65 * ((against - 5.5) / 14.5).clamp(0.0, 1.0)).clamp(0.35, 1.0)
}

/// Lateral force (N) a coupled section passes to the leader at the coupling.
///
/// Estimated from the section axle's slip: cornering stiffness per newton of
/// load (the leader tyres' 9/rad, scaled by the section's declared factor)
/// times load times slip angle, bounded by the friction ellipse left after
/// the longitudinal force, then scaled by the mod's gain.  The default gain
/// of 0.25 is intentionally mild — the section is still kinematic, so handing
/// over its whole tyre force would double-count the constraint that already
/// drags it round the bend.
pub fn lateral_force(
    gain: f32,
    slip_rad: f32,
    load_n: f32,
    mu: f32,
    longitudinal_n: f32,
    cornering_factor: f32,
) -> f32 {
    if !(gain > 0.0)
        || !slip_rad.is_finite()
        || !load_n.is_finite()
        || load_n <= 0.0
        || !mu.is_finite()
    {
        return 0.0;
    }
    let grip = (mu.max(0.0) * load_n).max(0.0);
    let lng = (longitudinal_n.abs() / grip.max(1.0)).clamp(0.0, 1.0);
    let cap = grip * (1.0 - lng * lng).max(0.0).sqrt();
    let wanted = -9.0 * cornering_factor.clamp(0.25, 2.5) * load_n * slip_rad;
    gain.clamp(0.0, 1.0) * wanted.clamp(-cap, cap)
}

/// Section body roll (degrees) from its own lateral acceleration, with the
/// same sign convention as the leader's bank.  `anti_roll` is the section
/// suspension's declared bar strength; the 0.55 deg/g scale is a bus-like
/// estimate, clamped so a kinematic section can never look tipped over.
pub fn section_roll_deg(lateral_accel: f32, anti_roll: f32) -> f32 {
    if !lateral_accel.is_finite() {
        return 0.0;
    }
    let scale = 0.55 / (1.0 + anti_roll.clamp(0.0, 3.0));
    (-lateral_accel / 9.81 * scale).clamp(-6.0, 6.0)
}

impl super::CoupledPart {
    /// The share of the drive the anti-jackknife protection leaves this part's driven axle
    /// (`drive_scale`; 0, a part built without it, drives as before).
    pub(super) fn traction_scale(&self) -> f32 {
        if self.drive_scale > 0.0 {
            self.drive_scale.clamp(0.35, 1.0)
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damper_decays_oscillation_without_overshoot_or_passing_the_stop() {
        let mut alpha = 20.0;
        let mut previous = alpha;
        for _ in 0..240 {
            alpha = damped_alpha(alpha, 0.0, 52.0, 1.0, 50.0, 0.0, 1.0 / 60.0);
            assert!(
                alpha >= 0.0 && alpha <= previous,
                "{alpha} after {previous}"
            );
            previous = alpha;
        }
        assert!(alpha < 0.5, "{alpha}");
        assert_eq!(damped_alpha(0.0, 80.0, 52.0, 0.0, 10.0, 0.0, 0.1), 52.0);
        // Wet and fast is damped harder (slower to follow) than dry and slow,
        // and strength 0 is exactly the old kinematic joint.
        assert!(damper_factor(1.0, 60.0, 1.0) < damper_factor(1.0, 10.0, 0.0));
        assert!(damper_factor(1.0, 10.0, 0.0) > 0.85, "manoeuvring near old");
        assert_eq!(damper_factor(0.0, 60.0, 1.0), 1.0);
        assert_eq!(damped_alpha(3.0, 9.0, 52.0, 0.0, 60.0, 1.0, 0.016), 9.0);
    }

    #[test]
    fn anti_jackknife_only_cuts_a_pusher_folding_against_the_turn() {
        assert_eq!(anti_jackknife_scale(true, true, 12.0, 12.0, 40.0), 1.0);
        assert_eq!(anti_jackknife_scale(true, false, -20.0, 12.0, 40.0), 1.0);
        assert_eq!(anti_jackknife_scale(false, true, -20.0, 12.0, 40.0), 1.0);
        assert_eq!(anti_jackknife_scale(true, true, -20.0, 12.0, 3.0), 1.0);
        let cut = anti_jackknife_scale(true, true, -20.0, 12.0, 40.0);
        assert!((0.35..0.6).contains(&cut), "{cut}");
        let mild = anti_jackknife_scale(true, true, 0.0, 12.0, 40.0);
        assert!(mild > cut && mild < 1.0, "{mild}");
    }

    #[test]
    fn lateral_force_is_bounded_by_the_friction_ellipse_and_gain() {
        let dry = lateral_force(0.25, 0.05, 70_000.0, 0.85, 0.0, 1.0);
        assert!(dry < 0.0 && dry.abs() <= 0.25 * 0.85 * 70_000.0, "{dry}");
        let braking = lateral_force(0.25, 0.05, 70_000.0, 0.85, 59_500.0, 1.0);
        assert!(braking.abs() < dry.abs() * 0.2, "{braking} vs {dry}");
        assert_eq!(lateral_force(0.0, 0.05, 70_000.0, 0.85, 0.0, 1.0), 0.0);
        assert!(section_roll_deg(9.81, 0.0) < section_roll_deg(9.81, 1.0));
    }
}
