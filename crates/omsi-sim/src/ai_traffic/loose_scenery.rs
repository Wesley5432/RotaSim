//! A loose car against the scenery: knocked off its route by the player
//! (`ai_motion::loose`), it slides on its locked wheels until friction holds it -
//! and nothing in that slide knew of the buildings beside the road, so a hard blow
//! could leave it standing inside one. After the bodies have moved (`tick`, beside
//! the AI↔AI `separation`), each loose road car's box is asked of the player's
//! collision world (`TrafficSim::occluders`) and held out of whatever static
//! scenery it has got into: pushed back to the face and the part of its slide
//! velocity running into the obstacle cancelled
//! (`AiBody::clamp_loose_out_of_scenery`), so it rests against the wall or slides
//! along it. A breakable pole (`[crashmode_pole]`) is no wall - it breaks off at
//! its foot for the player's bus and does not stop a sliding car either - and a
//! moving obstacle (another vehicle, mass over zero) is the accident's and the
//! separation's business, not this clamp's. Without a collision world, or with
//! nothing in the way, the slide is exactly what it was.

use super::*;

/// Contacts resolved in a step: the deepest first, then whatever that push left
/// the car in (a corner of two walls), a few times over. Each pass asks the world
/// afresh at the pose the last push left.
const PASSES: usize = 4;

impl TrafficSim {
    /// Hold every loose road car out of the static scenery it has slid into, after
    /// the bodies have moved this step (`tick`): the pose the game draws is already
    /// the clamped one. Only the main body is held - a trailer or rear section is
    /// dragged along by the articulation on the next step, as in `separation`.
    pub(super) fn clamp_loose_scenery(&mut self) {
        let Some(world) = self.occluders.clone() else {
            return;
        };
        if world.boxes.is_empty() && world.meshes.is_empty() {
            return;
        }
        for car in self.cars.iter_mut() {
            if car.body.kind != MotionKind::Road || !car.body.is_loose() {
                continue;
            }
            // the car's box as the scenery checks see it (`scenery::Shape`): the
            // footprint's extents, from just over the road (kerbs are no walls) to
            // the roof
            let height = car
                .vehicle
                .ty
                .def
                .bounding_box
                .map(|bb| (bb[5] + 0.5 * bb[2]) as f64)
                .unwrap_or(1.5)
                .max(1.0);
            for _ in 0..PASSES {
                let mut me = Obb::vehicle(
                    car.vehicle.position.truncate(),
                    car.vehicle.heading,
                    car.state.front as f64,
                    car.state.rear as f64,
                    car.half_width as f64,
                );
                me.z0 = car.body.position.z + super::scenery::ROAD_CLEAR;
                me.z1 = car.body.position.z + height;
                let deepest = world
                    .obstacles_near(&me)
                    .into_iter()
                    .filter(|o| o.mass == 0.0 && o.pole.is_none())
                    .filter_map(|o| me.contact(&o))
                    .max_by(|a, b| a.depth.total_cmp(&b.depth));
                let Some(contact) = deepest else { break };
                let applied = car
                    .body
                    .clamp_loose_out_of_scenery(contact.normal, contact.depth);
                if applied == DVec2::ZERO {
                    break;
                }
                car.vehicle.position.x += applied.x;
                car.vehicle.position.y += applied.y;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::scenario_tests::{Fixture, add_car, street, traffic};
    use super::*;
    use crate::traffic::Network;

    /// A car standing on a street heading north at (0, 50), knocked loose eastwards
    /// hard enough to slide some 12 m - through where a wall's face stands at
    /// x = 4 (the box spans x 4..8, y 30..70) - run for 3 s: where it ends up.
    /// `pole`: the wall is a breakable pole instead, which must not stop it.
    fn knocked_east(pole: bool) -> DVec3 {
        let f = Fixture::new();
        let mut net = Network {
            lanes: vec![street(DVec3::ZERO, 0.0, 300.0)],
            ..Default::default()
        };
        net.link(1.5);
        let mut t = traffic(&f, net);
        let mut world = crate::collision::CollisionWorld::default();
        world.add(crate::collision::Obb {
            center: DVec2::new(6.0, 50.0),
            half: DVec2::new(2.0, 20.0),
            heading: 0.0,
            z0: -0.5,
            z1: 3.0,
            pole: pole.then_some((0.1, 5.0)),
            ..crate::collision::Obb::point(DVec3::ZERO, 0.0)
        });
        t.occluders = Some(Arc::new(world));
        add_car(&mut t, &f, 0, 50.0, 0x33, Some(0.0));
        let car = &mut t.cars[0];
        car.body.set_loose(true);
        // a bus's blow from the west: about 13 m/s of slide, some 12 m of it
        let dv = car
            .body
            .collision_impulse(DVec2::X, 12.0, 12_000.0, 1_000.0);
        assert!(dv > 12.0, "the blow the test means: {dv}");
        for _ in 0..150 {
            t.tick(0.02, None);
        }
        assert!(t.cars[0].body.is_loose(), "still the accident's car");
        t.cars[0].vehicle.position
    }

    #[test]
    fn a_loose_car_launched_at_a_wall_stops_at_its_face() {
        let pos = knocked_east(false);
        // the car's half width is 0.9 m: its side rests on the face at x = 4,
        // the centre at 3.1 - without the clamp it would stand inside the wall
        assert!(
            pos.x <= 3.11,
            "inside the wall: centre x {:.2}, side at {:.2}",
            pos.x,
            pos.x + 0.9
        );
        assert!(
            pos.x > 2.5,
            "it never reached the wall, so the test proves nothing: x {:.2}",
            pos.x
        );
    }

    #[test]
    fn a_breakable_pole_does_not_stop_a_loose_car() {
        let pos = knocked_east(true);
        assert!(
            pos.x > 4.9,
            "the pole held the car like a wall: x {:.2}",
            pos.x
        );
    }
}
