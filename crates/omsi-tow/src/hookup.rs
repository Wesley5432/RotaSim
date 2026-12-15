//! Whether the heavy truck stands where it can take the bus.
//!
//! The driver backs the truck up to the bus's front, both facing the same way, until the
//! lift (its hitch point, `reach` metres behind the truck's rear axle) is under the middle of
//! the bus's front axle. The lift can be steered a little sideways and run in and out, so a
//! few decimetres either way are enough; both vehicles have to stand still.

use crate::{V2, wrap};

/// How far the hitch point may miss the bus's front axle along the bus (m) and across it.
pub const ALONG: f64 = 0.6;
pub const ACROSS: f64 = 0.4;
/// How far truck and bus may point apart (radians): about 10 degrees.
pub const ALIGN: f64 = 0.175;
/// Standing still (m/s): under 0.5 km/h.
pub const STILL: f64 = 0.5 / 3.6;

/// Where a vehicle stands for the hookup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// The middle of its rear axle (truck) or of its front axle (bus), in the ground plane.
    pub axle: V2,
    /// Heading (radians), its front's way.
    pub heading: f64,
    /// Speed (m/s, signed).
    pub speed: f64,
}

/// Why the truck cannot take the bus (yet).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NotYet {
    /// One of them still moves.
    Moving,
    /// They point apart by this much (radians).
    Askew(f64),
    /// The lift misses the front axle by this much along the bus (m, + the lift is short of
    /// it, - past it) and across it (m, + to the bus's left).
    Off { along: f64, across: f64 },
}

/// Can the truck (`truck`: its rear axle, lift `reach` metres behind it) take the bus
/// (`bus`: its front axle)? `Ok` or what is still wrong, for the driver's hint.
pub fn check(truck: &Pose, reach: f64, bus: &Pose) -> Result<(), NotYet> {
    if truck.speed.abs() > STILL || bus.speed.abs() > STILL {
        return Err(NotYet::Moving);
    }
    let askew = wrap(truck.heading - bus.heading);
    if askew.abs() > ALIGN {
        return Err(NotYet::Askew(askew));
    }
    let hitch = hitch_point(truck, reach);
    let d = bus.axle.sub(hitch);
    let fwd = V2::dir(bus.heading);
    let left = V2::new(-fwd.y, fwd.x);
    // the bus's front axle seen from the lift: behind it is where it should be (the bus
    // stands behind the truck), so `along` is how far the lift still has to go back
    let along = -d.dot(fwd);
    let across = -d.dot(left);
    if along.abs() > ALONG || across.abs() > ACROSS {
        return Err(NotYet::Off { along, across });
    }
    Ok(())
}

/// The lift's hitch point: `reach` metres behind the truck's rear axle.
pub fn hitch_point(truck: &Pose, reach: f64) -> V2 {
    truck.axle.sub(V2::dir(truck.heading).scale(reach))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn truck_at(x: f64, heading: f64) -> Pose {
        Pose {
            axle: V2::new(x, 0.0),
            heading,
            speed: 0.0,
        }
    }

    fn bus() -> Pose {
        Pose {
            axle: V2::new(0.0, 0.0),
            heading: 0.0,
            speed: 0.0,
        }
    }

    /// The truck stands ahead of the bus, the lift (2 m behind its rear axle) right over the
    /// bus's front axle: it can take it.
    #[test]
    fn lined_up_and_still_the_truck_takes_the_bus() {
        assert_eq!(check(&truck_at(2.0, 0.0), 2.0, &bus()), Ok(()));
        assert_eq!(check(&truck_at(2.4, 0.05), 2.0, &bus()), Ok(()));
    }

    #[test]
    fn a_moving_vehicle_is_not_taken() {
        let mut t = truck_at(2.0, 0.0);
        t.speed = 1.0;
        assert_eq!(check(&t, 2.0, &bus()), Err(NotYet::Moving));
    }

    #[test]
    fn askew_or_far_off_the_driver_is_told_what_is_wrong() {
        assert!(matches!(
            check(&truck_at(2.0, 0.4), 2.0, &bus()),
            Err(NotYet::Askew(a)) if (a - 0.4).abs() < 1e-12
        ));
        // the truck a metre too far ahead: the lift is a metre short of the axle
        match check(&truck_at(3.0, 0.0), 2.0, &bus()) {
            Err(NotYet::Off { along, across }) => {
                assert!((along - 1.0).abs() < 1e-9 && across.abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
        // half a metre to the bus's left
        let mut t = truck_at(2.0, 0.0);
        t.axle.y = 0.6;
        match check(&t, 2.0, &bus()) {
            Err(NotYet::Off { across, .. }) => assert!((across - 0.6).abs() < 1e-9),
            other => panic!("{other:?}"),
        }
    }

    /// Headings either side of the half turn compare as a small angle.
    #[test]
    fn headings_round_the_half_turn_compare_as_close() {
        let mut t = truck_at(-2.0, std::f64::consts::PI - 0.01);
        let mut b = bus();
        b.heading = -std::f64::consts::PI + 0.01;
        t.axle = b.axle.add(V2::dir(b.heading).scale(2.0));
        assert_eq!(check(&t, 2.0, &b), Ok(()));
    }
}
