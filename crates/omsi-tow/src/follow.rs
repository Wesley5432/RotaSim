//! The towed bus behind the lift.
//!
//! The lift holds the bus's front axle at the hitch point `H`; the bus rolls on its rear axle
//! `R`, a wheelbase `L` behind `H`, which does not slide sideways. So, with the bus's heading
//! `θ` and its sideways direction `n = (-sin θ, cos θ)`, the rear axle's sideways speed is
//! nought: `θ' = (H' · n) / L` - the semi-trailer's equation.
//!
//! Over one frame the hitch moves along a straight piece (from where it was to where it is).
//! Along a straight line the equation solves exactly: with `α` the angle between the bus and
//! the line and `s` the distance the hitch travelled along it, `tan(α/2)` shrinks (forwards)
//! or grows (backwards) by `exp(-s / L)`. So the bus's heading comes out the same at 20 or 200
//! frames a second, and an angle never overshoots however long the frame.

use crate::{V2, wrap};

/// The towed bus's pose: its heading and where its front axle (the hitch) and rear axle are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Towed {
    /// Heading of the bus (radians), its front towards the truck.
    pub heading: f64,
    /// The lifted front axle's middle: the truck's hitch point.
    pub hitch: V2,
    /// From the hitch to the middle of the rear axle (m): the bus's wheelbase, or to the
    /// middle of its rear axles for a three-axle bus.
    pub wheelbase: f64,
}

impl Towed {
    /// The middle of the rear axle(s).
    pub fn rear(&self) -> V2 {
        self.hitch.sub(V2::dir(self.heading).scale(self.wheelbase))
    }

    /// The hitch moves to `to` (in a straight line from where it is): the bus's new heading.
    pub fn follow(&mut self, to: V2) {
        let step = to.sub(self.hitch);
        let s = step.len();
        if s > 1e-9 && self.wheelbase > 1e-6 {
            let line = step.y.atan2(step.x);
            // (forwards: the hitch goes the way the bus points; backwards: the other way)
            let forwards = step.dot(V2::dir(self.heading)) >= 0.0;
            let (base, dist) = if forwards {
                (line, s)
            } else {
                (wrap(line + std::f64::consts::PI), -s)
            };
            let a0 = wrap(self.heading - base);
            // tan(a/2) = tan(a0/2) * exp(-dist / L); near a half turn the tangent is huge
            // and the bus stays folded as it was (a jackknife is told apart by `bend`)
            let t = (a0 * 0.5).tan() * (-dist / self.wheelbase).exp();
            let a = 2.0 * t.atan();
            self.heading = wrap(base + a);
        }
        self.hitch = to;
    }

    /// The angle between the truck (heading `truck_heading`) and the bus (radians, -pi..pi).
    pub fn bend(&self, truck_heading: f64) -> f64 {
        wrap(self.heading - truck_heading)
    }

    /// How far up the bus's front is tilted (radians) with its front axle `lift` metres up.
    pub fn pitch(&self, lift: f64) -> f64 {
        (lift / self.wheelbase.max(1e-6)).atan()
    }
}

/// The greatest bend between truck and bus (radians) the lift and the bus's front take
/// before they touch: past it the pair has jackknifed.
pub const MAX_BEND: f64 = 0.9; // about 52 degrees

/// Has the pair folded past what the lift takes?
pub fn jackknifed(towed: &Towed, truck_heading: f64) -> bool {
    towed.bend(truck_heading).abs() > MAX_BEND
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn bus() -> Towed {
        Towed {
            heading: 0.0,
            hitch: V2::new(0.0, 0.0),
            wheelbase: 6.0,
        }
    }

    /// Straight ahead the bus stays straight and its rear axle trails a wheelbase behind.
    #[test]
    fn straight_ahead_the_bus_stays_in_line() {
        let mut b = bus();
        for i in 1..=100 {
            b.follow(V2::new(i as f64 * 0.5, 0.0));
        }
        assert!(b.heading.abs() < 1e-12);
        let r = b.rear();
        assert!((r.x - 44.0).abs() < 1e-9 && r.y.abs() < 1e-12, "{r:?}");
    }

    /// A bus at an angle to the line it is pulled along comes into line, and the rate
    /// matches the closed form: after one wheelbase tan(a/2) is e times smaller.
    #[test]
    fn a_bus_at_an_angle_comes_into_line() {
        let mut b = bus();
        b.heading = 0.6;
        b.follow(V2::new(6.0, 0.0));
        let want = 2.0 * ((0.3f64).tan() / std::f64::consts::E).atan();
        assert!((b.heading - want).abs() < 1e-12, "{} {want}", b.heading);
        for i in 2..=20 {
            b.follow(V2::new(6.0 * i as f64, 0.0));
        }
        assert!(b.heading.abs() < 1e-6, "{}", b.heading);
    }

    /// The heading does not depend on how the way is cut into frames.
    #[test]
    fn the_result_does_not_depend_on_the_frame_time() {
        let path = |t: f64| V2::new(20.0 * t.sin(), 20.0 * (1.0 - t.cos()));
        let run = |steps: usize| {
            let mut b = bus();
            for i in 1..=steps {
                b.follow(path(i as f64 / steps as f64 * PI));
            }
            b.heading
        };
        let (fine, coarse) = (run(20_000), run(400));
        // a half circle of radius 20 m: the bus ends near a half turn, a little inside it
        assert!((fine - coarse).abs() < 2e-3, "{fine} {coarse}");
        assert!(wrap(fine - PI).abs() < 0.35, "{fine}");
    }

    /// Round a steady circle of radius R the hitch drags the bus to its steady bend: the rear
    /// axle runs on the inner circle, and sin(bend) = L / R, the bus pointing outwards of the
    /// hitch's track.
    #[test]
    fn on_a_circle_the_bus_settles_at_the_steady_bend() {
        let r = 15.0;
        let mut b = Towed {
            heading: PI / 2.0,
            hitch: V2::new(r, 0.0),
            wheelbase: 6.0,
        };
        let n = 50_000;
        for i in 1..=n {
            let t = i as f64 / n as f64 * 6.0 * PI;
            b.follow(V2::new(r * t.cos(), r * t.sin()));
        }
        let tangent = 6.0 * PI + PI / 2.0;
        let bend = wrap(b.heading - tangent);
        let want = -(6.0f64 / r).asin();
        assert!((bend - want).abs() < 1e-3, "{bend} {want}");
    }

    /// Backing up, a small angle grows: the bus folds and the pair jackknifes.
    #[test]
    fn backing_up_folds_the_pair() {
        let mut b = bus();
        b.heading = 0.05;
        let mut i = 0;
        while !jackknifed(&b, 0.0) && i < 1000 {
            i += 1;
            b.follow(V2::new(-0.1 * i as f64, 0.0));
        }
        assert!(jackknifed(&b, 0.0), "{}", b.heading);
        assert!(i < 400, "folded after {i} steps of 0.1 m");
    }

    /// With the front axle up the bus tilts back by atan(lift / wheelbase).
    #[test]
    fn the_lifted_bus_tilts_back() {
        let b = bus();
        assert!((b.pitch(0.6) - (0.1f64).atan()).abs() < 1e-12);
    }
}
