//! What an obstacle is made of, for the impulse that answers a hit (`RigidBody::collide`):
//! how much of the closing speed comes back (restitution) and how hard the body scrapes
//! along it (friction), by the obstacle's class and the closing speed.
//!
//! The classes are the ones an [`Obb`] already tells apart: a `[crashmode_pole]` post
//! (`pole`), a vehicle (`mass > 0`: an AI or placed vehicle that gives way) and everything
//! else - rigid scenery and the generic box, which does not give way at all.
//!
//! Rigid scenery keeps the values every obstacle had before this table (0.2 / 0.4), and a
//! touch at up to 1 m/s is still dead (no bounce) whatever it hits, so walls, kerbs and
//! gentle pushes answer exactly as they did. A vehicle body is the absorbent one: panels
//! and crumple zones take the blow, so less of it comes back - the faster the hit, the
//! less - and it scrapes a little easier than masonry. A post that does not break (the
//! breaking blow keeps its own answer in `collide`) stands like scenery.
//!
//! This is a pure decision table: no state, so the values are pinned by the tests below
//! and can be tuned here without touching the impulse code.

use super::RESTITUTION;
use crate::collision::Obb;

/// The scrape friction every obstacle had before this table; rigid scenery keeps it.
const SCRAPE_FRICTION: f32 = 0.4;
/// A vehicle body's scrape friction: painted panels and trim slide easier than a wall.
const VEHICLE_SCRAPE_FRICTION: f32 = 0.35;
/// Up to this closing speed (m/s) a touch is a push, not a bounce - as before the table.
const DEAD_SPEED: f32 = 1.0;
/// A vehicle hit harder than this (m/s) has used up its panels: still less bounce.
const VEHICLE_HARD_SPEED: f32 = 4.0;

/// What the body ran into, as far as the answer cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObstacleClass {
    /// A `[crashmode_pole]` post that did not break off.
    Pole,
    /// A vehicle: it has a mass of its own and gives way.
    Vehicle,
    /// Rigid scenery, or any box with no mass and no pole: it does not give way.
    Rigid,
}

impl ObstacleClass {
    pub(crate) fn of(o: &Obb) -> ObstacleClass {
        if o.pole.is_some() {
            ObstacleClass::Pole
        } else if o.mass > 0.0 {
            ObstacleClass::Vehicle
        } else {
            ObstacleClass::Rigid
        }
    }
}

/// (restitution, scrape friction) for a hit on `class` closing at `closing` m/s.
/// A closing speed with no number in it (or a separating one) is a dead touch.
pub(crate) fn contact(class: ObstacleClass, closing: f32) -> (f32, f32) {
    let closing = if closing.is_finite() {
        closing.max(0.0)
    } else {
        0.0
    };
    let scrape = match class {
        ObstacleClass::Vehicle => VEHICLE_SCRAPE_FRICTION,
        ObstacleClass::Pole | ObstacleClass::Rigid => SCRAPE_FRICTION,
    };
    let restitution = if closing <= DEAD_SPEED {
        0.0
    } else {
        match class {
            ObstacleClass::Pole | ObstacleClass::Rigid => RESTITUTION,
            ObstacleClass::Vehicle if closing <= VEHICLE_HARD_SPEED => 0.12,
            ObstacleClass::Vehicle => 0.08,
        }
    };
    (restitution, scrape)
}

/// [`contact`] for the obstacle itself, closing at `closing` m/s.
pub(crate) fn contact_with(o: &Obb, closing: f32) -> (f32, f32) {
    contact(ObstacleClass::of(o), closing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    fn obb(mass: f32, pole: Option<(f32, f32)>) -> Obb {
        Obb {
            center: DVec2::ZERO,
            half: DVec2::ONE,
            heading: 0.0,
            z0: 0.0,
            z1: 3.0,
            velocity: DVec2::ZERO,
            mass,
            pole,
            id: -1,
        }
    }

    #[test]
    fn class_comes_from_the_box() {
        assert_eq!(
            ObstacleClass::of(&obb(0.0, Some((0.1, 10.0)))),
            ObstacleClass::Pole
        );
        // a pole is a pole whatever mass the box also carries
        assert_eq!(
            ObstacleClass::of(&obb(1000.0, Some((0.1, 10.0)))),
            ObstacleClass::Pole
        );
        assert_eq!(
            ObstacleClass::of(&obb(1000.0, None)),
            ObstacleClass::Vehicle
        );
        assert_eq!(ObstacleClass::of(&obb(0.0, None)), ObstacleClass::Rigid);
        assert_eq!(ObstacleClass::of(&obb(-1.0, None)), ObstacleClass::Rigid);
        assert_eq!(
            ObstacleClass::of(&obb(f32::NAN, None)),
            ObstacleClass::Rigid
        );
    }

    #[test]
    fn rigid_scenery_keeps_the_old_values() {
        // the wall of `crash_bounces_and_releases` and the glancing blow: 0.2 / 0.4
        assert_eq!(contact(ObstacleClass::Rigid, 40.0 / 3.6), (0.2, 0.4));
        assert_eq!(contact(ObstacleClass::Rigid, 1.01), (0.2, 0.4));
        assert_eq!(contact(ObstacleClass::Pole, 5.0), (0.2, 0.4));
    }

    #[test]
    fn a_gentle_touch_is_dead_whatever_it_hits() {
        for class in [
            ObstacleClass::Pole,
            ObstacleClass::Vehicle,
            ObstacleClass::Rigid,
        ] {
            for closing in [0.0, 0.4, 1.0, -2.0, f32::NAN, f32::INFINITY] {
                assert_eq!(contact(class, closing).0, 0.0, "{class:?} at {closing}");
            }
        }
    }

    #[test]
    fn a_vehicle_absorbs_more_the_harder_it_is_hit() {
        let (soft, scrape) = contact(ObstacleClass::Vehicle, 2.0);
        let (hard, _) = contact(ObstacleClass::Vehicle, 50.0 / 3.6);
        assert_eq!((soft, hard), (0.12, 0.08));
        assert!(hard < soft && soft < RESTITUTION);
        assert_eq!(scrape, 0.35);
        // the car strike's energy stays within its test's tolerance of the old 0.2:
        // 0.5 v^2 (1 - e^2) moves by (0.99 - 0.96) / 0.96, about 3 %
        let ratio = (1.0 - hard * hard) / (1.0 - RESTITUTION * RESTITUTION);
        assert!((ratio - 1.0).abs() < 0.15, "{ratio}");
    }

    #[test]
    fn contact_with_reads_the_obstacle() {
        assert_eq!(contact_with(&obb(1000.0, None), 10.0), (0.08, 0.35));
        assert_eq!(contact_with(&obb(0.0, None), 10.0), (0.2, 0.4));
        assert_eq!(contact_with(&obb(0.0, Some((0.1, 10.0))), 0.5), (0.0, 0.4));
    }
}
