//! Declared directional (rear/tag) axles and fixed axles.
//!
//! OMSI points every axle at the turning centre, so an axle behind the
//! `[rot_pnt_long]` line counter-steers whether the real bus has a steering
//! tag axle or a fixed third axle.  A mod can now say which it is.  Without a
//! declaration this module is not consulted and the old geometry is untouched;
//! the options screen's manual tag-axle override still wins over a declaration.

use super::*;
use omsi_vehicle::vehicle::{DirectionalAxle, DirectionalMode};

/// The angle (rad, positive right) of a declared directional axle.
///
/// `geometric` is OMSI's angle for the axle and `front` the front axle's.
/// The demand is the stronger of the geometric counter-steer and a third of
/// the front angle counter to it (as the manual override does), so a declared
/// axle steers usefully even on the turning line, where geometry gives none.
/// The result is capped at the declared maximum — real bus systems are
/// typically in the estimated 8-15 degree range — and fades with speed:
/// to straight in `Counter` mode, or through straight to a smaller
/// same-direction angle in `SameDirection` mode.
pub fn directional_angle(spec: DirectionalAxle, geometric: f32, front: f32, speed_kmh: f32) -> f32 {
    if !geometric.is_finite() || !front.is_finite() || !speed_kmh.is_finite() {
        return 0.0;
    }
    let from_front = -front / 3.0;
    let demand = if geometric * front < 0.0 && geometric.abs() > from_front.abs() {
        geometric
    } else {
        from_front
    };
    let start = spec.fade_start_kmh.max(0.0);
    let end = spec.fade_end_kmh.max(start + 1.0);
    let t = ((speed_kmh.abs() - start) / (end - start)).clamp(0.0, 1.0);
    // Smoothstep: a real actuator does not change rate in a step at either end.
    let fade = t * t * (3.0 - 2.0 * t);
    let scale = match spec.mode {
        DirectionalMode::Counter => 1.0 - fade,
        DirectionalMode::SameDirection => 1.0 - 1.35 * fade,
    };
    let cap = spec.max_angle_deg.clamp(0.0, 20.0).to_radians();
    (demand.clamp(-cap, cap) * scale).clamp(-cap, cap)
}

impl RigidBody {
    /// Centre angle of each axle from the last `steer_axles`, for scripts.
    pub(crate) fn declared_axle_angle(
        &self,
        axle: usize,
        geometric: f32,
        front: f32,
    ) -> Option<f32> {
        if self.fixed_axles.contains(&axle) {
            return Some(0.0);
        }
        self.directional_axles
            .iter()
            .find(|d| d.axle == axle)
            .map(|d| directional_angle(*d, geometric, front, self.forward_speed() * 3.6))
    }
}

impl RigidBody {
    /// Point every axle at the centre of the turn the steering asks for,
    /// unless the mod declares that axle fixed or directional, or the player
    /// selected it for the manual tag-axle override (which wins).
    pub(super) fn steer_axles(&mut self, steer: f32) {
        let kappa = steer.clamp(-1.0, 1.0) * self.inv_min_turn_radius;
        self.kappa = kappa;
        let front = self
            .wheels
            .iter()
            .map(|w| w.attach.y)
            .fold(f32::MIN, f32::max);
        let front_angle = ((front - self.rot_pnt_long) * kappa)
            .atan()
            .clamp(-1.05, 1.05);
        let tag_override = self.tag_axle_steering.map(|profile| {
            (
                profile.axle,
                profile.multiplier_at(self.forward_speed() * 3.6),
            )
        });
        let offs = self.steer_offsets();
        let axles = self.wheel_axle.iter().copied().max().map_or(0, |n| n + 1);
        self.axle_steer_angles.resize(axles, 0.0);
        for axle in 0..axles {
            let off = self
                .wheel_axle
                .iter()
                .position(|a| *a == axle)
                .and_then(|i| offs.get(i).copied())
                .unwrap_or(0.0);
            let geometric = (off * kappa).atan().clamp(-1.05, 1.05);
            self.axle_steer_angles[axle] = match tag_override {
                Some((tagged, multiplier)) if tagged == axle => {
                    (off * kappa * multiplier).atan().clamp(-1.05, 1.05)
                }
                _ => self
                    .declared_axle_angle(axle, geometric, front_angle)
                    .unwrap_or(geometric),
            };
        }
        let angles = self.axle_steer_angles.clone();
        for (i, w) in self.wheels.iter_mut().enumerate() {
            let axle = self.wheel_axle.get(i).copied().unwrap_or(0);
            let centre = angles.get(axle).copied().unwrap_or(0.0);
            // Ackermann around the axle's centre angle: each tyre square to the
            // line from the turning centre to itself.
            let wheel_kappa = if offs[i].abs() > 0.05 {
                centre.tan() / offs[i]
            } else {
                0.0
            };
            let across = (1.0 - w.attach.x * wheel_kappa).max(0.2);
            w.steer = if centre == 0.0 {
                0.0
            } else {
                (offs[i] * wheel_kappa / across).atan().clamp(-1.05, 1.05)
            };
            w.steered = w.steer != 0.0;
        }
        self.steer_deg = front_angle.to_degrees();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(mode: DirectionalMode) -> DirectionalAxle {
        DirectionalAxle {
            axle: 2,
            max_angle_deg: 12.0,
            fade_start_kmh: 15.0,
            fade_end_kmh: 40.0,
            mode,
        }
    }

    #[test]
    fn counter_steer_is_capped_and_fades_to_straight() {
        let s = spec(DirectionalMode::Counter);
        let low = directional_angle(s, -0.45, 0.65, 5.0);
        assert!((low.to_degrees() + 12.0).abs() < 1e-4, "{low}");
        assert!(directional_angle(s, -0.45, 0.65, 27.5).abs() < low.abs());
        assert_eq!(directional_angle(s, -0.45, 0.65, 60.0), 0.0);
        // Reverse uses the same speed schedule.
        assert_eq!(directional_angle(s, -0.45, 0.65, -60.0), 0.0);
    }

    #[test]
    fn same_direction_mode_crosses_zero_to_a_smaller_angle() {
        let s = spec(DirectionalMode::SameDirection);
        assert!(directional_angle(s, -0.2, 0.6, 5.0) < 0.0);
        let high = directional_angle(s, -0.2, 0.6, 60.0);
        assert!(high > 0.0 && high.to_degrees() < 12.0, "{high}");
    }

    #[test]
    fn an_axle_on_the_turning_line_counter_steers_from_the_front() {
        let angle = directional_angle(spec(DirectionalMode::Counter), 0.0, 0.6, 5.0);
        assert!((angle + 0.2).abs() < 1e-6, "{angle}");
        assert_eq!(
            directional_angle(spec(DirectionalMode::Counter), f32::NAN, 0.6, 5.0),
            0.0
        );
    }
}
