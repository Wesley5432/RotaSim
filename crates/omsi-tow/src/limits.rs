//! Braking and speed of a truck with a bus lifted.
//!
//! The pair brakes with the tyres that are braked: the truck's always, the bus's rear axle
//! only when its air is connected to the truck (a broken-down bus's own brakes are released
//! for the tow, or it would be dragged). Each braked tyre gives at most `μ` times the load on
//! it, so the pair's best deceleration is `μ g` times the braked share of the whole weight.
//! A lifted bus behind the truck, unbraked, can make the truck's stopping distance half as
//! long again or more: the game has to tell the driver.

use crate::G;
use crate::load::Lifted;

/// Grip of a tyre on dry asphalt (braking, peak).
pub const MU_DRY: f64 = 0.8;
/// On wet asphalt.
pub const MU_WET: f64 = 0.5;

/// The fastest the game lets a heavy tow go (m/s): 60 km/h, a usual limit for towing on an
/// underlift. A gameplay value, kept here so that every part uses the same one.
pub const HEAVY_TOW_MAX_SPEED: f64 = 60.0 / 3.6;

/// The pair's best deceleration (m/s²) with grip `mu`, its loads `l`, the bus's brakes
/// connected or not.
pub fn best_deceleration(l: &Lifted, mu: f64, bus_brakes: bool) -> f64 {
    let truck = l.truck_front + l.truck_rear;
    let all = truck + l.bus_rear;
    if all <= 0.0 {
        return 0.0;
    }
    let braked = if bus_brakes { all } else { truck };
    mu * G * braked / all
}

/// Distance (m) to stop from `speed` (m/s) at `deceleration` (m/s²), after `reaction`
/// seconds before the brakes bite.
pub fn stopping_distance(speed: f64, deceleration: f64, reaction: f64) -> f64 {
    let v = speed.max(0.0);
    if deceleration <= 0.0 {
        return f64::INFINITY;
    }
    v * reaction.max(0.0) + v * v / (2.0 * deceleration)
}

/// The speed the tow may keep (m/s) where the driver asks for `wanted`.
pub fn capped_speed(wanted: f64) -> f64 {
    wanted.clamp(-HEAVY_TOW_MAX_SPEED, HEAVY_TOW_MAX_SPEED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load::{Axles, lifted};

    fn pair() -> Lifted {
        let truck = Axles {
            mass: 26_000.0,
            wheelbase: 5.5,
            com_ahead_of_rear: 2.6,
        };
        let bus = Axles {
            mass: 12_000.0,
            wheelbase: 6.0,
            com_ahead_of_rear: 2.2,
        };
        lifted(&truck, 2.0, &bus)
    }

    /// With the bus's air connected the pair brakes as well as one vehicle; without it the
    /// bus's rear axle (two thirds of its weight here) only pushes.
    #[test]
    fn an_unbraked_bus_lengthens_the_stop() {
        let l = pair();
        let with = best_deceleration(&l, MU_DRY, true);
        let without = best_deceleration(&l, MU_DRY, false);
        assert!((with - MU_DRY * G).abs() < 1e-9);
        assert!(without < with);
        let v = 50.0 / 3.6;
        let (a, b) = (
            stopping_distance(v, with, 1.0),
            stopping_distance(v, without, 1.0),
        );
        assert!(b > a * 1.1, "{a} {b}");
    }

    #[test]
    fn wet_roads_stop_later() {
        let l = pair();
        assert!(best_deceleration(&l, MU_WET, false) < best_deceleration(&l, MU_DRY, false));
    }

    #[test]
    fn the_tow_is_held_to_its_top_speed() {
        assert_eq!(capped_speed(30.0), HEAVY_TOW_MAX_SPEED);
        assert_eq!(capped_speed(5.0), 5.0);
        assert_eq!(capped_speed(-30.0), -HEAVY_TOW_MAX_SPEED);
    }

    #[test]
    fn standing_still_takes_no_distance() {
        assert_eq!(stopping_distance(0.0, 5.0, 1.0), 0.0);
        assert!(stopping_distance(10.0, 0.0, 1.0).is_infinite());
    }
}
