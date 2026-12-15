//! The heavy tow put together, in the game's terms: hook a bus up from where the two vehicles
//! stand, then, frame by frame, where the bus is behind the truck.
//!
//! The game hands in each vehicle's origin, heading (degrees clockwise from north), speed and
//! axle line, and gets back the bus's origin, heading and tilt to set. Nothing of the bus's
//! own driving runs while it is on the lift: the truck pulls it.

use crate::follow::{Towed, jackknifed};
use crate::game::{AxleLine, body_point, game_heading, math_heading, origin_for};
use crate::hookup::{NotYet, Pose, check, hitch_point};
use crate::{V2, wrap};

/// A vehicle as the game sees it, for the tow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vehicle {
    /// Its origin in the ground plane (m).
    pub origin: V2,
    /// Degrees clockwise from north.
    pub heading_deg: f64,
    /// Speed along its heading (m/s, signed).
    pub speed: f64,
    pub axles: AxleLine,
}

/// Where the game is to put the towed bus.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusPose {
    pub origin: V2,
    pub heading_deg: f64,
    /// Its front tilted up by the lift (radians, positive: front up).
    pub pitch: f64,
    /// Truck to bus (radians, positive: the bus turned counter-clockwise of the truck).
    pub bend: f64,
    /// Folded past what the lift takes: the game stops the truck and tells the driver.
    pub jackknifed: bool,
}

/// A bus on a heavy truck's lift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeavyTow {
    towed: Towed,
    bus_axles: AxleLine,
    /// From the truck's rear axle back to the lift's hitch (m).
    reach: f64,
    /// How high the lift holds the bus's front axle (m above where it stood).
    lift: f64,
    truck_heading: f64,
}

/// The truck's rear axle as the hookup sees it.
fn truck_pose(truck: &Vehicle) -> Pose {
    Pose {
        axle: body_point(truck.origin, truck.heading_deg, truck.axles.rear),
        heading: math_heading(truck.heading_deg),
        speed: truck.speed,
    }
}

impl HeavyTow {
    /// Hook `bus` up to `truck`, whose lift reaches `reach` metres behind its rear axle and
    /// raises the bus's front axle `lift` metres. `Err`: what is still wrong (the driver's
    /// hint). The bus is pulled onto the lift: its front axle moves the last few decimetres
    /// to the hitch.
    pub fn hook(truck: &Vehicle, reach: f64, bus: &Vehicle, lift: f64) -> Result<HeavyTow, NotYet> {
        let t = truck_pose(truck);
        let b = Pose {
            axle: body_point(bus.origin, bus.heading_deg, bus.axles.front),
            heading: math_heading(bus.heading_deg),
            speed: bus.speed,
        };
        check(&t, reach, &b)?;
        Ok(HeavyTow {
            towed: Towed {
                heading: b.heading,
                hitch: hitch_point(&t, reach),
                wheelbase: bus.axles.wheelbase(),
            },
            bus_axles: bus.axles,
            reach,
            lift: lift.max(0.0),
            truck_heading: t.heading,
        })
    }

    /// The truck has moved to `truck`: where the bus is now.
    pub fn step(&mut self, truck: &Vehicle) -> BusPose {
        let t = truck_pose(truck);
        self.truck_heading = t.heading;
        self.towed.follow(hitch_point(&t, self.reach));
        self.pose()
    }

    /// Where the bus is (as last stepped).
    pub fn pose(&self) -> BusPose {
        let heading_deg = game_heading(self.towed.heading);
        BusPose {
            origin: origin_for(self.towed.hitch, heading_deg, self.bus_axles.front),
            heading_deg,
            pitch: self.towed.pitch(self.lift),
            bend: wrap(self.towed.heading - self.truck_heading),
            jackknifed: jackknifed(&self.towed, self.truck_heading),
        }
    }

    /// Let go: where the bus stands, its front axle back on the road.
    pub fn release(self) -> BusPose {
        BusPose {
            pitch: 0.0,
            ..self.pose()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wrecker heading east (90 degrees), its axles at +2.4 and -3.1 m, the lift 2 m behind
    /// the rear axle; a bus heading east too, axles at +3.0 and -3.0 m.
    fn truck_at(x: f64) -> Vehicle {
        Vehicle {
            origin: V2::new(x, 0.0),
            heading_deg: 90.0,
            speed: 0.0,
            axles: AxleLine {
                front: 2.4,
                rear: -3.1,
            },
        }
    }

    fn bus() -> Vehicle {
        Vehicle {
            origin: V2::new(0.0, 0.0),
            heading_deg: 90.0,
            speed: 0.0,
            axles: AxleLine {
                front: 3.0,
                rear: -3.0,
            },
        }
    }

    /// The bus's front axle is at x = 3; the lift is 5.1 m behind the truck's origin: the
    /// truck's origin at x = 8.1 puts the lift right over it.
    #[test]
    fn hooked_where_it_stands_the_bus_does_not_jump() {
        let tow = HeavyTow::hook(&truck_at(8.1), 2.0, &bus(), 0.5).unwrap();
        let p = tow.pose();
        assert!(p.origin.x.abs() < 1e-9 && p.origin.y.abs() < 1e-9, "{p:?}");
        assert!((p.heading_deg - 90.0).abs() < 1e-9);
        assert!(p.pitch > 0.0 && !p.jackknifed && p.bend.abs() < 1e-12);
    }

    #[test]
    fn too_far_off_it_is_not_hooked() {
        assert!(matches!(
            HeavyTow::hook(&truck_at(10.0), 2.0, &bus(), 0.5),
            Err(NotYet::Off { .. })
        ));
    }

    /// Pulled straight ahead 20 m the bus comes 20 m along, still heading east.
    #[test]
    fn pulled_ahead_the_bus_comes_along() {
        let mut tow = HeavyTow::hook(&truck_at(8.1), 2.0, &bus(), 0.5).unwrap();
        let mut p = tow.pose();
        for i in 1..=200 {
            p = tow.step(&truck_at(8.1 + 0.1 * i as f64));
        }
        assert!(
            (p.origin.x - 20.0).abs() < 1e-9 && p.origin.y.abs() < 1e-9,
            "{p:?}"
        );
        assert!((p.heading_deg - 90.0).abs() < 1e-9);
    }

    /// The truck turns left (north): the bus turns after it, lagging, then lines up.
    #[test]
    fn the_bus_follows_the_truck_round_a_corner() {
        let mut tow = HeavyTow::hook(&truck_at(8.1), 2.0, &bus(), 0.5).unwrap();
        // drive a quarter circle of radius 12 m to the left, then 30 m north
        let (cx, cy, r) = (8.1, 12.0, 12.0);
        let mut last = tow.pose();
        let mut max_bend: f64 = 0.0;
        for i in 1..=300 {
            let a = -std::f64::consts::FRAC_PI_2 + i as f64 / 300.0 * std::f64::consts::FRAC_PI_2;
            let truck = Vehicle {
                origin: V2::new(cx + r * a.cos(), cy + r * a.sin()),
                heading_deg: 90.0 - (a + std::f64::consts::FRAC_PI_2).to_degrees(),
                ..truck_at(0.0)
            };
            last = tow.step(&truck);
            max_bend = max_bend.max(last.bend.abs());
        }
        assert!(max_bend > 0.1 && !last.jackknifed, "{max_bend}");
        for i in 1..=300 {
            let truck = Vehicle {
                origin: V2::new(cx + r, cy + 0.1 * i as f64),
                heading_deg: 0.0,
                ..truck_at(0.0)
            };
            last = tow.step(&truck);
        }
        assert!(last.bend.abs() < 0.01, "{}", last.bend);
        assert!(
            last.heading_deg < 1.0 || last.heading_deg > 359.0,
            "{}",
            last.heading_deg
        );
    }

    #[test]
    fn let_go_the_bus_stands_level_where_it_was() {
        let mut tow = HeavyTow::hook(&truck_at(8.1), 2.0, &bus(), 0.5).unwrap();
        let p = tow.step(&truck_at(9.1));
        let r = tow.release();
        assert_eq!(r.pitch, 0.0);
        assert_eq!((r.origin, r.heading_deg), (p.origin, p.heading_deg));
    }
}
