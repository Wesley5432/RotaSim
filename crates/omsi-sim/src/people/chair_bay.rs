//! RotaSim: the wheelchair space of a bus with a lift (the "box do cadeirante" of a
//! Brazilian city bus): the open floor by the lift's door where a rider in a wheelchair
//! parks facing the rear, the back of the chair against a padded backrest, belted in.
//!
//! OMSI's passenger cabins do not mark it, so it is worked out from the cabin. Only a bus
//! with a lift has one (`PeopleSim::lift_door_of`). The space is a standing place in the
//! lift door's section, near that door, with nothing seated over the floor a parked chair
//! takes. A bus with no such place has no space: its riders in a wheelchair stand at a
//! standing place as before (`wheelchair::reserve_chair_place`).

use glam::Vec3;

use super::cabin::{Door, Seat};

/// How far from the lift's door (m) its wheelchair space may lie.
pub const BAY_REACH: f32 = 4.5;
/// The floor a parked chair takes around its rider's place (m): half of it across the bus,
/// half of it along. A seated place whose hip point lies in it is in the way.
const BAY_HALF_WIDTH: f32 = 0.5;
const BAY_HALF_LENGTH: f32 = 0.7;
/// A rider parked in the space faces the rear of the bus (radians, 0 facing forwards).
pub const BAY_YAW: f64 = std::f64::consts::PI;

/// Whether standing place `k` of `places` has the floor a parked chair takes free of seats.
fn open_floor(places: &[Seat], k: usize) -> bool {
    let at = places[k].pos;
    !places.iter().any(|s| {
        s.seated
            && (s.pos.x - at.x).abs() < BAY_HALF_WIDTH
            && (s.pos.y - at.y).abs() < BAY_HALF_LENGTH
    })
}

/// How much further (m) a place on the lift door's own side counts: the space lies across
/// the bus from that door (as Brazilian buses have it, the TS mods' `TS_Balaustres_2` with
/// its grab bar and sign on the far wall), out of the way of those getting on and off.
const DOOR_SIDE: f32 = 1.5;

/// The wheelchair space of a cabin with places `places` whose lift is at door `door`: the
/// standing place in the door's section with open floor nearest the door, within
/// `BAY_REACH` of it, rather one across the bus from it. None: the bus has no wheelchair
/// space.
pub fn find_bay(places: &[Seat], door: &Door) -> Option<usize> {
    let at = door.inside.truncate();
    let gap = |k: usize| places[k].pos.truncate().distance(at);
    let score = |k: usize| {
        let by_door = places[k].pos.x * door.side > 0.2;
        gap(k) + if by_door { DOOR_SIDE } else { 0.0 }
    };
    (0..places.len())
        .filter(|&k| !places[k].seated && places[k].group == door.group)
        .filter(|&k| gap(k) <= BAY_REACH && open_floor(places, k))
        .min_by(|&a, &b| score(a).total_cmp(&score(b)))
}

/// The wheelchair spaces of a cabin with places `places` whose lift is at door `door`, the
/// best first: the standing places its file marks as such (`Seat::wheelchair`, a heading
/// "Passageiros em Pe Cadeirante") within `BAY_REACH` of the door, nearest first, rather in
/// the door's section; with none marked, the one `find_bay` works out, if any.
pub fn find_bays(places: &[Seat], door: &Door) -> Vec<usize> {
    let at = door.inside.truncate();
    let gap = |k: usize| places[k].pos.truncate().distance(at);
    let mut marked: Vec<usize> = (0..places.len())
        .filter(|&k| places[k].wheelchair && !places[k].seated && gap(k) <= BAY_REACH)
        .collect();
    if marked.is_empty() {
        return find_bay(places, door).into_iter().collect();
    }
    let other = |k: usize| {
        if places[k].group == door.group {
            0.0
        } else {
            BAY_REACH
        }
    };
    marked.sort_by(|&a, &b| (gap(a) + other(a)).total_cmp(&(gap(b) + other(b))));
    marked
}

/// Where the rider of a wheelchair space at standing place `place` parks (bus frame), in a
/// bus `half_width` from its middle to its side there: its place, moved across towards the
/// nearer side (by 0.5 m at most) so the chair stands by the wall and not in the aisle.
pub fn bay_spot(place: Vec3, half_width: f32) -> Vec3 {
    // (a chair half 0.35 m wide, a hand's breadth from the wall)
    let edge = (half_width - 0.45).max(0.0);
    let x = if place.x.abs() >= edge {
        place.x
    } else {
        // (towards the nearer wall, but no more than 0.5 m: the place's own floor)
        let side = if place.x >= 0.0 { 1.0 } else { -1.0 };
        place.x + side * (edge - place.x.abs()).min(0.5)
    };
    Vec3::new(x, place.y, place.z)
}
