//! Declared anti-roll bars.  The springs already resist roll through their
//! lever arms; a bar adds stiffness and damping against the two sides of an
//! axle compressing differently, without changing ride height or pitch.

use super::*;

/// Anti-roll torque (N m, body roll axis) for one axle.  `bank_rad` is
/// positive rolling to the right and `roll_rate` its rate; both are resisted.
pub fn anti_roll_torque(
    strength: f32,
    spring_n_m: f32,
    damper_n_s_m: f32,
    track_m: f32,
    bank_rad: f32,
    roll_rate: f32,
) -> f32 {
    if !(strength > 0.0) || !bank_rad.is_finite() || !roll_rate.is_finite() {
        return 0.0;
    }
    let lever = track_m.abs().max(0.5).powi(2) / 4.0;
    // 0.2: strength 1 adds about as much roll stiffness as the axle's own
    // springs give through their lever arms, so 0.5 is a firm bus bar.
    -0.2 * strength.clamp(0.0, 3.0)
        * lever
        * (spring_n_m.max(0.0) * bank_rad + damper_n_s_m.max(0.0) * roll_rate)
}

impl RigidBody {
    pub(super) fn anti_roll_torque(&self, rot: Quat) -> f32 {
        let bank = (-rot.mul_vec3(Vec3::X).z).clamp(-1.0, 1.0).asin();
        let mut torque = 0.0;
        let axles = self.wheel_axle.iter().copied().max().map_or(0, |n| n + 1);
        for axle in 0..axles {
            let wheels: Vec<&RigidWheel> = self
                .wheels
                .iter()
                .zip(&self.wheel_axle)
                .filter(|(_, a)| **a == axle)
                .map(|(w, _)| w)
                .collect();
            if wheels.len() < 2 || !wheels.iter().any(|w| w.on_ground) {
                continue;
            }
            let strength = wheels.iter().map(|w| w.anti_roll).fold(0.0, f32::max);
            let spring = wheels
                .iter()
                .map(|w| w.spring * w.spring_factor)
                .sum::<f32>()
                / wheels.len() as f32;
            let damper = wheels.iter().map(|w| w.damper).sum::<f32>() / wheels.len() as f32;
            let track = wheels
                .iter()
                .map(|w| (w.attach.x + w.lever).abs())
                .fold(0.0, f32::max)
                * 2.0;
            torque += anti_roll_torque(strength, spring, damper, track, bank, self.omega.y);
        }
        torque
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_resists_roll_and_roll_rate_only_when_declared() {
        assert_eq!(
            anti_roll_torque(0.0, 250_000.0, 20_000.0, 2.0, 0.05, 0.1),
            0.0
        );
        assert!(anti_roll_torque(0.5, 250_000.0, 20_000.0, 2.0, 0.05, 0.0) < 0.0);
        assert!(anti_roll_torque(0.5, 250_000.0, 20_000.0, 2.0, -0.05, 0.0) > 0.0);
        assert!(anti_roll_torque(0.5, 250_000.0, 20_000.0, 2.0, 0.0, 0.1) < 0.0);
    }
}
