//! What the lifted bus weighs on the truck.
//!
//! The bus stands on its two axles with its centre of mass `c` metres ahead of the rear axle
//! (so its front axle carries `m g c / L`). Lifted at the front axle, the lift takes that same
//! front axle load, `F = m g c / L`, and the rear axle keeps the rest.
//!
//! On the truck the load hangs `d` metres behind its rear axle (the lift's reach): taking
//! moments about the front axle, the rear axle gets `F (W + d) / W` more and the front axle
//! `F d / W` less (`W`: the truck's wheelbase). Too little left on the front axle and the
//! truck no longer steers: wreckers keep at least about a fifth of their weight on it.

use crate::G;

/// A vehicle's statics for the tow: its mass and where its centre of mass is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axles {
    /// Mass (kg).
    pub mass: f64,
    /// Front axle to rear axle (m) (the middle of the rear axles for a three-axle bus).
    pub wheelbase: f64,
    /// Centre of mass ahead of the rear axle (m).
    pub com_ahead_of_rear: f64,
}

impl Axles {
    /// The load on the front and on the rear axle (N), standing level.
    pub fn standing(&self) -> (f64, f64) {
        let w = self.mass * G;
        let front = w * (self.com_ahead_of_rear / self.wheelbase.max(1e-6)).clamp(0.0, 1.0);
        (front, w - front)
    }
}

/// The share of its weight a truck keeps on its front axle with a load lifted, below which
/// its steering is too light to drive safely.
pub const MIN_FRONT_SHARE: f64 = 0.2;

/// The truck's axle loads with the bus lifted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lifted {
    /// The lift's load: the bus's front axle load (N).
    pub lift: f64,
    /// The truck's front and rear axle loads (N).
    pub truck_front: f64,
    pub truck_rear: f64,
    /// What the bus's rear axle(s) carry (N).
    pub bus_rear: f64,
}

impl Lifted {
    /// The share of the truck's (and lift's) load left on its front axle.
    pub fn front_share(&self) -> f64 {
        let total = self.truck_front + self.truck_rear;
        if total <= 0.0 {
            0.0
        } else {
            self.truck_front / total
        }
    }

    /// Does the truck still steer (enough weight on its front axle)?
    pub fn steers(&self) -> bool {
        self.front_share() >= MIN_FRONT_SHARE
    }
}

/// `bus` lifted by its front axle on a lift `reach` metres behind the rear axle of `truck`.
pub fn lifted(truck: &Axles, reach: f64, bus: &Axles) -> Lifted {
    let (bus_front, bus_rear) = bus.standing();
    let (tf, tr) = truck.standing();
    let w = truck.wheelbase.max(1e-6);
    let lift = bus_front;
    Lifted {
        lift,
        truck_front: tf - lift * reach / w,
        truck_rear: tr + lift * (w + reach) / w,
        bus_rear,
    }
}

/// Does `truck` keep [`MIN_FRONT_SHARE`] of the load on its front axle with `bus` lifted at
/// `reach`? What tells a truck heavy enough for the bus from one that is not.
pub fn steers_with(truck: &Axles, reach: f64, bus: &Axles) -> bool {
    lifted(truck, reach, bus).steers()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 12 m city bus: 12 t, 6 m wheelbase, its centre of mass 2.2 m ahead of the rear axle.
    pub(crate) fn city_bus() -> Axles {
        Axles {
            mass: 12_000.0,
            wheelbase: 6.0,
            com_ahead_of_rear: 2.2,
        }
    }

    /// A heavy three-axle wrecker: 26 t, 5.5 m wheelbase, centre of mass 2.6 m ahead of the
    /// rear axles.
    pub(crate) fn wrecker() -> Axles {
        Axles {
            mass: 26_000.0,
            wheelbase: 5.5,
            com_ahead_of_rear: 2.6,
        }
    }

    #[test]
    fn the_axles_carry_the_whole_weight() {
        let (f, r) = city_bus().standing();
        assert!((f + r - 12_000.0 * G).abs() < 1e-6);
        assert!((f - 12_000.0 * G * 2.2 / 6.0).abs() < 1e-6);
    }

    /// Nothing is lost on the way: truck and bus axles carry both vehicles' weight, and the
    /// lift takes what the bus's front axle carried.
    #[test]
    fn the_lifted_pair_carries_both_weights() {
        let l = lifted(&wrecker(), 2.0, &city_bus());
        let total = l.truck_front + l.truck_rear + l.bus_rear;
        assert!((total - 38_000.0 * G).abs() < 1e-6, "{total}");
        assert!((l.lift - city_bus().standing().0).abs() < 1e-9);
        assert!(l.truck_front < wrecker().standing().0);
    }

    /// The heavy wrecker steers with a city bus lifted; a light truck at the same reach does
    /// not (its front wheels would barely touch the road).
    #[test]
    fn a_heavy_wrecker_steers_with_a_bus_and_a_light_truck_does_not() {
        assert!(steers_with(&wrecker(), 2.0, &city_bus()));
        let light = Axles {
            mass: 7_500.0,
            wheelbase: 4.2,
            com_ahead_of_rear: 2.0,
        };
        let l = lifted(&light, 2.0, &city_bus());
        assert!(!l.steers(), "front share {}", l.front_share());
    }

    /// A longer reach takes weight off the front axle.
    #[test]
    fn a_longer_reach_lightens_the_front_axle() {
        let near = lifted(&wrecker(), 1.5, &city_bus());
        let far = lifted(&wrecker(), 3.0, &city_bus());
        assert!(far.truck_front < near.truck_front);
        assert!(far.truck_rear > near.truck_rear);
    }
}
