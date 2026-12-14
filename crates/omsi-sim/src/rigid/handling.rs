//! Synthetic handling measurements for the rigid, articulated, bi-articulated and
//! directional-axle buses Wesley asked to compare with real buses in video.
//!
//! This is a measurement harness, not another vehicle model: the leader is the real
//! [`RigidBody`] on a flat road and coupled sections use the same pivot-following
//! geometry as `TrailerPart`.  It deliberately reports geometry and steady-state
//! quantities that can be checked without a map or a proprietary bus file.

use super::*;
use omsi_vehicle::vehicle::{Axle, DirectionalAxle, Suspension, SuspensionKind};

#[derive(Debug, Clone, PartialEq)]
pub struct HandlingMeasurement {
    pub name: &'static str,
    /// Radius travelled by the leader's origin in the low-speed turn (m).
    pub turn_radius_m: f32,
    /// Front-axle radius less the rearmost axle radius in that turn (m).
    pub off_tracking_m: f32,
    /// Largest outward excursion of the rearmost body point while entering it (m).
    pub tail_swing_m: f32,
    /// Largest joint angle in the transient and the settled joint angle (degrees).
    pub alpha_peak_deg: f32,
    pub alpha_steady_deg: f32,
    /// Leader body roll in the 50 km/h bend (degrees).
    pub roll_deg: f32,
    /// Extra steering beyond Ackermann per lateral g in that bend.
    pub understeer_deg_per_g: f32,
    /// Directional/fixed rear-axle angle in the low-speed turn (degrees).
    pub rear_axle_deg: f32,
}

fn axle(long: f32, driven: bool) -> Axle {
    Axle {
        long,
        max_width: 2.4,
        min_width: 1.76,
        wheel_diameter: 0.94,
        spring: if long > 0.0 { 240.0 } else { 280.0 },
        max_force: if long > 0.0 { 90.0 } else { 116.0 },
        damper: 20.0,
        driven,
        inertia_inv: 0.0,
    }
}

fn definition(axles: Vec<Axle>, mass_t: f32, length: f32) -> Vehicle {
    let front = axles.iter().map(|a| a.long).fold(f32::MIN, f32::max);
    let rear = axles.iter().map(|a| a.long).fold(f32::MAX, f32::min);
    Vehicle {
        mass: mass_t,
        moment_of_inertia: [700.0, 110.0, 450.0],
        cog_height: 1.25,
        rolling_resistance: 900.0,
        rot_pnt_long: rear,
        inv_min_turn_radius: 0.105,
        bounding_box: Some([2.55, length, 3.1, 0.0, (front + rear) * 0.25, 1.55]),
        axles,
        ..Default::default()
    }
}

fn rigid_definition() -> Vehicle {
    definition(vec![axle(3.25, false), axle(-2.65, true)], 11.5, 12.0)
}

fn three_axle_definition() -> Vehicle {
    definition(
        vec![axle(3.6, false), axle(-2.2, true), axle(-3.55, false)],
        16.0,
        15.0,
    )
}

fn leader_definition() -> Vehicle {
    definition(vec![axle(3.1, false), axle(-2.4, true)], 10.5, 10.2)
}

#[derive(Clone, Copy)]
struct Section {
    coupling_y: f32,
    pivot: DVec3,
    heading: f64,
    prev_lead_heading: Option<f64>,
    length: f32,
    rear_y: f32,
}

impl Section {
    fn new(coupling: DVec3, length: f32, rear_y: f32) -> Self {
        Self {
            coupling_y: 0.0,
            pivot: coupling - DVec3::Y * length as f64,
            heading: 0.0,
            prev_lead_heading: None,
            length,
            rear_y,
        }
    }

    fn follow_damped(
        &mut self,
        coupling: DVec3,
        lead_heading: f64,
        damping: f32,
        speed_kmh: f32,
        dt: f32,
    ) {
        let mut dir = (coupling - self.pivot).truncate();
        if dir.length() < 1e-6 {
            dir = glam::DVec2::Y;
        }
        dir = dir.normalize();
        let target = dir.x.atan2(dir.y).to_degrees();
        self.heading = if damping > 0.0 && dt > 0.0 {
            let wrap = |a: f64| (a + 540.0).rem_euclid(360.0) - 180.0;
            lead_heading
                - articulation::damped_alpha(
                    wrap(self.prev_lead_heading.unwrap_or(lead_heading) - self.heading),
                    wrap(lead_heading - target),
                    52.0,
                    damping,
                    speed_kmh,
                    0.0,
                    dt,
                )
        } else {
            target
        };
        self.prev_lead_heading = Some(lead_heading);
        let h = self.heading.to_radians();
        let dir = glam::DVec2::new(h.sin(), h.cos());
        self.pivot = coupling - DVec3::new(dir.x, dir.y, 0.0) * self.length as f64;
    }

    fn point(&self, coupling: DVec3, y: f32) -> DVec3 {
        let h = self.heading.to_radians();
        let dir = DVec3::new(h.sin(), h.cos(), 0.0);
        coupling + dir * (y - self.coupling_y) as f64
    }
}

struct Run {
    radius: f32,
    off_tracking: f32,
    tail_swing: f32,
    alpha_peak: f32,
    alpha_steady: f32,
    roll: f32,
    understeer: f32,
    rear_axle_deg: f32,
}

fn point_radius(rb: &RigidBody, y: f32) -> f32 {
    let rot = rb.orientation;
    let r = rot.mul_vec3(Vec3::new(0.0, y - rb.cog.y, 0.0));
    let v = rb.velocity + rot.mul_vec3(rb.omega).cross(r);
    let yaw = rb.omega.z.abs().max(1e-5);
    Vec3::new(v.x, v.y, 0.0).length() / yaw
}

fn run(def: &Vehicle, sections: usize, damping: f32, setup: &dyn Fn(&mut RigidBody)) -> Run {
    let flat = |_: f64, _: f64, _: f64| GroundProbe {
        below: Some(0.0),
        above: None,
    };
    let measure = |kmh: f32, steer: f32, secs: f32| {
        let mut rb = RigidBody::from_definition(def, &[]);
        rb.realistic = true;
        setup(&mut rb);
        rb.place(DVec3::ZERO, 0.0);
        let dt = 1.0 / 60.0;
        let brakes = vec![0.0; rb.wheels.len()];
        for _ in 0..120 {
            rb.step(dt, 0.0, &brakes, 0.0, &flat);
        }
        let target = kmh / 3.6;
        rb.velocity = Vec3::Y * target;
        for w in &mut rb.wheels {
            w.spin = target / w.radius;
        }
        let radius = rb
            .wheels
            .iter()
            .find(|w| w.driven)
            .map(|w| w.radius)
            .unwrap_or(0.47);
        let hold = |rb: &RigidBody| {
            ((target - rb.forward_speed()) * rb.mass * 2.0
                + rb.rolling_resistance
                + 0.36 * rb.forward_speed().powi(2) * (rb.mass / 2200.0).clamp(2.0, 8.5))
                * radius
        };
        for _ in 0..180 {
            let torque = hold(&rb);
            rb.step(dt, torque, &brakes, 0.0, &flat);
        }

        let coupling = |rb: &RigidBody| {
            rb.origin()
                + rb.orientation
                    .mul_vec3(Vec3::new(0.0, -4.45, 0.5))
                    .as_dvec3()
        };
        let mut parts: Vec<Section> = Vec::new();
        let mut c = coupling(&rb);
        for i in 0..sections {
            let part = Section::new(c, if i == 0 { 4.6 } else { 4.35 }, -7.65);
            c = part.point(c, -6.2);
            parts.push(part);
        }
        let start_tail_x = 0.0;
        let mut tail_swing = 0.0f32;
        let mut alpha_peak = 0.0f32;
        let steps = (secs / dt) as usize;
        let (mut radius_sum, mut off_sum, mut roll_sum, mut alpha_sum, mut samples) =
            (0.0, 0.0, 0.0, 0.0, 0.0f32);
        for step in 0..steps {
            let torque = hold(&rb);
            rb.step(dt, torque, &brakes, steer, &flat);
            let mut lead_coupling = coupling(&rb);
            let mut lead_heading = rb.heading_pitch_bank().0;
            let mut tail_point = None;
            for part in &mut parts {
                part.follow_damped(
                    lead_coupling,
                    lead_heading,
                    damping,
                    rb.forward_speed() * 3.6,
                    dt,
                );
                let alpha =
                    ((lead_heading - part.heading + 540.0).rem_euclid(360.0) - 180.0).abs() as f32;
                alpha_peak = alpha_peak.max(alpha);
                tail_point = Some(part.point(lead_coupling, part.rear_y));
                lead_coupling = part.point(lead_coupling, -6.2);
                lead_heading = part.heading;
            }
            let tail_x = tail_point.map(|p| p.x).unwrap_or_else(|| {
                let rear = def.bounding_box.map(|b| b[4] - b[1] * 0.5).unwrap_or(-6.0);
                (rb.origin()
                    + rb.orientation
                        .mul_vec3(Vec3::new(0.0, rear, 0.0))
                        .as_dvec3())
                .x
            });
            // Steering right first throws the tail left, opposite the turn.
            tail_swing = tail_swing.max((start_tail_x - tail_x) as f32);
            if step + 120 >= steps {
                samples += 1.0;
                radius_sum += rb.forward_speed().abs() / rb.omega.z.abs().max(1e-5);
                let front_y = def.axles.iter().map(|a| a.long).fold(f32::MIN, f32::max);
                let rear_radius = if let Some(part) = parts.last() {
                    // In a settled turn every point travels on a circle about the same
                    // centre; the section pivot's radius follows from its distance to
                    // the leader origin and the leader's radius/heading geometry.
                    let origin = rb.origin();
                    let leader_radius = rb.forward_speed().abs() / rb.omega.z.abs().max(1e-5);
                    let heading = rb.heading_pitch_bank().0.to_radians();
                    let centre = origin
                        + DVec3::new(heading.cos(), -heading.sin(), 0.0) * leader_radius as f64;
                    (part.pivot - centre).truncate().length() as f32
                } else {
                    let rear_y = def.axles.iter().map(|a| a.long).fold(f32::MAX, f32::min);
                    point_radius(&rb, rear_y)
                };
                off_sum += point_radius(&rb, front_y) - rear_radius;
                roll_sum += rb.heading_pitch_bank().2.abs();
                if let Some(part) = parts.last() {
                    alpha_sum += ((rb.heading_pitch_bank().0 - part.heading + 540.0)
                        .rem_euclid(360.0)
                        - 180.0)
                        .abs() as f32;
                }
            }
        }
        let radius = radius_sum / samples;
        let wheelbase =
            def.axles.iter().map(|a| a.long).fold(f32::MIN, f32::max) - def.rot_pnt_long;
        let ackermann = (wheelbase / radius.max(1.0)).atan().to_degrees();
        let lateral_g = (target * target / radius.max(1.0) / 9.81).max(0.01);
        (
            radius,
            off_sum / samples,
            tail_swing,
            alpha_peak,
            alpha_sum / samples,
            roll_sum / samples,
            (rb.steer_deg.abs() - ackermann) / lateral_g,
            rb.axle_steer(rb.wheels.len().saturating_sub(1))
                .to_degrees(),
        )
    };

    let low = measure(10.0, 0.72, 24.0);
    let fast = measure(50.0, 0.25, 8.0);
    Run {
        radius: low.0,
        off_tracking: low.1,
        tail_swing: low.2,
        alpha_peak: low.3,
        alpha_steady: low.4,
        roll: fast.5,
        understeer: fast.6,
        rear_axle_deg: low.7,
    }
}

fn measurement(name: &'static str, run: Run) -> HandlingMeasurement {
    HandlingMeasurement {
        name,
        turn_radius_m: run.radius,
        off_tracking_m: run.off_tracking,
        tail_swing_m: run.tail_swing,
        alpha_peak_deg: run.alpha_peak,
        alpha_steady_deg: run.alpha_steady,
        roll_deg: run.roll,
        understeer_deg_per_g: run.understeer,
        rear_axle_deg: run.rear_axle_deg,
    }
}

/// The four synthetic buses in the order Wesley named them, plus the current
/// manual tag-axle override as the directional comparison available before a
/// mod can declare one.
pub fn synthetic_measurements() -> Vec<HandlingMeasurement> {
    let rigid = rigid_definition();
    let mut anti_roll = rigid.clone();
    anti_roll.suspensions = vec![Suspension {
        axle: None,
        kind: SuspensionKind::Coil,
        friction: 0.0,
        progression: 0.0,
        level_time: 4.0,
        anti_roll: 0.6,
        cornering_factor: 1.1,
    }];
    let mut three = three_axle_definition();
    three.rot_pnt_long = -2.2; // turning line at the driven axle, as declared
    let mut fixed = three.clone();
    fixed.fixed_axles = vec![2];
    let mut directional = three.clone();
    directional.directional_axles = vec![DirectionalAxle {
        axle: 2,
        max_angle_deg: 12.0,
        fade_start_kmh: 15.0,
        fade_end_kmh: 40.0,
        ..Default::default()
    }];
    let leader = leader_definition();
    vec![
        measurement("rigid-12m", run(&rigid, 0, 0.0, &|_| {})),
        measurement("rigid-anti-roll", run(&anti_roll, 0, 0.0, &|_| {})),
        measurement("three-axle-current", run(&three, 0, 0.0, &|_| {})),
        measurement("three-axle-fixed", run(&fixed, 0, 0.0, &|_| {})),
        measurement("three-axle-directional", run(&directional, 0, 0.0, &|_| {})),
        measurement(
            "three-axle-tag-manual",
            run(&three, 0, 0.0, &|rb| {
                rb.set_tag_axle_steering(Some(TagAxleSteering {
                    axle: 2,
                    multiplier: 1.5,
                    fade_start_kmh: 15.0,
                    fade_end_kmh: 40.0,
                }));
            }),
        ),
        measurement("articulated", run(&leader, 1, 0.0, &|_| {})),
        measurement("articulated-damped", run(&leader, 1, 1.0, &|_| {})),
        measurement("bi-articulated", run(&leader, 2, 0.0, &|_| {})),
        measurement("bi-articulated-damped", run(&leader, 2, 1.0, &|_| {})),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_buses_measure_finite_and_ordered() {
        let m = synthetic_measurements();
        assert_eq!(m.len(), 10);
        for x in &m {
            assert!(
                x.turn_radius_m.is_finite()
                    && x.off_tracking_m.is_finite()
                    && x.tail_swing_m.is_finite()
                    && x.roll_deg.is_finite(),
                "{x:?}"
            );
        }
        assert!(m[6].alpha_steady_deg > 5.0, "{:?}", m[6]);
        assert!(
            m[8].alpha_steady_deg > m[6].alpha_steady_deg + 10.0,
            "{m:?}"
        );
        assert!(
            m[0].tail_swing_m > 0.05 && m[6].tail_swing_m > 0.05,
            "{m:?}"
        );
        // The damper slows the joint, it does not change where it settles.
        assert!(
            (m[7].alpha_steady_deg - m[6].alpha_steady_deg).abs() < 2.0,
            "{m:?}"
        );
        assert!(
            (m[9].alpha_steady_deg - m[8].alpha_steady_deg).abs() < 3.0,
            "{m:?}"
        );
        assert!(
            m[2].rear_axle_deg < -1.0,
            "current counter-steer: {:?}",
            m[2]
        );
        assert_eq!(m[3].rear_axle_deg, 0.0, "fixed axle: {:?}", m[3]);
        assert!(m[4].rear_axle_deg.abs() <= 12.01, "{:?}", m[4]);
    }

    /// External review criterion: a rigid mod that declares nothing keeps the
    /// 0.1.6 behaviour — no declared angle is ever consulted, the anti-roll
    /// torque is exactly zero and every tyre keeps cornering factor 1, so the
    /// geometric counter-steer of a third axle is the old one.
    #[test]
    fn an_undeclared_rigid_bus_keeps_the_old_geometry() {
        let mut three = three_axle_definition();
        three.rot_pnt_long = -2.2;
        for def in [rigid_definition(), three] {
            assert!(def.directional_axles.is_empty() && def.fixed_axles.is_empty());
            assert!(def.suspensions.is_empty());
            let mut rb = RigidBody::from_definition(&def, &[]);
            assert!(rb.directional_axles.is_empty() && rb.fixed_axles.is_empty());
            assert!(
                rb.wheels
                    .iter()
                    .all(|w| w.anti_roll == 0.0 && w.cornering_factor == 1.0)
            );
            for axle in 0..def.axles.len() {
                assert_eq!(rb.declared_axle_angle(axle, 0.3, 0.5), None);
            }
            assert_eq!(rb.anti_roll_torque(Quat::from_rotation_y(0.05)), 0.0);
            rb.steer_axles(0.72);
            // The stored centre angle is the old geometric one, bit for bit.
            let kappa = 0.72 * rb.inv_min_turn_radius;
            for (axle, a) in def.axles.iter().enumerate() {
                let geometric = ((a.long - def.rot_pnt_long) * kappa)
                    .atan()
                    .clamp(-1.05, 1.05);
                assert_eq!(rb.axle_steer_angles[axle].to_bits(), geometric.to_bits());
            }
        }
    }

    /// External review criterion: at a coarse dt of 1/15 s a bi-articulated
    /// bus in a full-lock turn stays bounded — each joint respects its 52
    /// degree stop, speed and yaw rate do not grow, and the joints settle
    /// instead of oscillating.  Damping 1 is the shipped default; 0 is the
    /// pre-existing kinematic following, checked on the same terms.
    #[test]
    fn a_bi_articulated_bus_is_stable_at_a_coarse_dt() {
        for damping in [1.0f32, 0.0] {
            let def = leader_definition();
            let flat = |_: f64, _: f64, _: f64| GroundProbe {
                below: Some(0.0),
                above: None,
            };
            let mut rb = RigidBody::from_definition(&def, &[]);
            rb.realistic = true;
            rb.place(DVec3::ZERO, 0.0);
            let dt = 1.0 / 15.0;
            let brakes = vec![0.0; rb.wheels.len()];
            for _ in 0..30 {
                rb.step(dt, 0.0, &brakes, 0.0, &flat);
            }
            let target = 15.0 / 3.6;
            rb.velocity = Vec3::Y * target;
            for w in &mut rb.wheels {
                w.spin = target / w.radius;
            }
            let radius = rb
                .wheels
                .iter()
                .find(|w| w.driven)
                .map(|w| w.radius)
                .unwrap_or(0.47);
            let coupling = |rb: &RigidBody| {
                rb.origin()
                    + rb.orientation
                        .mul_vec3(Vec3::new(0.0, -4.45, 0.5))
                        .as_dvec3()
            };
            let mut parts: Vec<Section> = Vec::new();
            let mut c = coupling(&rb);
            for i in 0..2 {
                let part = Section::new(c, if i == 0 { 4.6 } else { 4.35 }, -7.65);
                c = part.point(c, -6.2);
                parts.push(part);
            }
            let wrap = |a: f64| (a + 540.0).rem_euclid(360.0) - 180.0;
            let (mut max_alpha, mut max_speed, mut max_yaw) = (0.0f64, 0.0f32, 0.0f32);
            // (each joint settles at its own angle in a steady bend: the spread is per joint)
            let mut settle = [(f64::MAX, f64::MIN); 2];
            let steps = 40 * 15;
            for step in 0..steps {
                let torque = ((target - rb.forward_speed()) * rb.mass * 2.0
                    + rb.rolling_resistance
                    + 0.36 * rb.forward_speed().powi(2) * (rb.mass / 2200.0).clamp(2.0, 8.5))
                    * radius;
                rb.step(dt, torque, &brakes, 1.0, &flat);
                max_speed = max_speed.max(rb.forward_speed());
                max_yaw = max_yaw.max(rb.omega.z.abs());
                assert!(rb.origin().is_finite() && rb.velocity.is_finite());
                let mut lead_coupling = coupling(&rb);
                let mut lead_heading = rb.heading_pitch_bank().0;
                for (j, part) in parts.iter_mut().enumerate() {
                    part.follow_damped(
                        lead_coupling,
                        lead_heading,
                        damping,
                        rb.forward_speed() * 3.6,
                        dt,
                    );
                    let alpha = wrap(lead_heading - part.heading).abs();
                    max_alpha = max_alpha.max(alpha);
                    if step + 30 >= steps {
                        let (lo, hi) = &mut settle[j];
                        *lo = lo.min(alpha);
                        *hi = hi.max(alpha);
                    }
                    lead_coupling = part.point(lead_coupling, -6.2);
                    lead_heading = part.heading;
                }
            }
            eprintln!(
                "dt=1/15 bi-articulated damping={damping}: max joint alpha {max_alpha:.2} deg, \
                 max speed {:.2} km/h (target 15), max yaw {max_yaw:.3} rad/s, \
                 settled alpha spread {:.3} deg",
                max_speed * 3.6,
                settle.iter().map(|(lo, hi)| hi - lo).fold(0.0, f64::max)
            );
            assert!(max_alpha <= 52.0, "joint stop: {max_alpha}");
            assert!(max_speed < target * 1.6, "energy bounded: {max_speed}");
            assert!(max_yaw < 0.8, "yaw bounded: {max_yaw}");
            for (j, (lo, hi)) in settle.iter().enumerate() {
                assert!(hi - lo < 1.0, "joint {j} settles: {lo}..{hi}");
            }
        }
    }
}
