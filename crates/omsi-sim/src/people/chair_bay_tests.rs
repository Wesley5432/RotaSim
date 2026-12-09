//! RotaSim: the wheelchair space of a bus with a lift (`chair_bay`).

use super::chair_bay::*;
use super::*;
use glam::Vec3;

fn place(x: f32, y: f32, seated: bool, group: usize) -> Seat {
    Seat {
        pos: Vec3::new(x, y, 0.5),
        floor: Vec3::new(x, y, 0.0),
        rot: 0.0,
        seated,
        height: if seated { 0.45 } else { 0.0 },
        omsi_seat: 0,
        switch_var: None,
        taken_var: None,
        group,
        wheelchair: false,
    }
}

fn door(y: f32, group: usize) -> Door {
    Door {
        inside: Vec3::new(1.1, y, 0.4),
        point: Some(0),
        outside: Vec3::new(1.8, y, 0.0),
        side: 1.0,
        queue_dir: 1.0,
        sells: false,
        button: false,
        wait: Vec3::new(0.8, y, 0.4),
        group,
        part: (0, 0),
    }
}

#[test]
fn the_space_is_the_open_floor_by_the_lift_door() {
    let places = [
        // a standing place right by the door, but a seat's front just over its floor
        place(0.8, 0.2, false, 0),
        place(0.8, 0.6, true, 0),
        // the open floor a step further back on the door's side
        place(0.7, -1.6, false, 0),
        // further, but across the bus by the wall: the space
        place(-0.9, -3.5, false, 0),
    ];
    assert_eq!(find_bay(&places, &door(0.0, 0)), Some(3));
    // nothing across: the door's side
    assert_eq!(find_bay(&places[..3], &door(0.0, 0)), Some(2));
}

#[test]
fn a_bus_without_open_floor_near_the_lift_has_no_space() {
    // standing places only between seats, or too far, or in another section
    let places = [
        place(0.0, 0.0, false, 0),
        place(0.3, 0.3, true, 0),
        place(0.0, -9.0, false, 0),
        place(0.8, -1.0, false, 1),
    ];
    assert_eq!(find_bay(&places, &door(0.0, 0)), None);
}

#[test]
fn the_chair_parks_by_the_wall_not_in_the_aisle() {
    // a place in the aisle moves towards its nearer side, by 0.5 m at most
    let at = bay_spot(Vec3::new(0.2, -1.0, 0.4), 1.25);
    assert!((at.x - 0.7).abs() < 1e-5, "{at:?}");
    let at = bay_spot(Vec3::new(-0.1, -1.0, 0.4), 1.25);
    assert!((at.x + 0.6).abs() < 1e-5, "{at:?}");
    assert_eq!((at.y, at.z), (-1.0, 0.4));
    // one already by the wall stays
    assert_eq!(bay_spot(Vec3::new(-0.9, 0.0, 0.4), 1.25).x, -0.9);
    // facing the rear
    assert!((BAY_YAW - std::f64::consts::PI).abs() < 1e-9);
}

#[test]
fn the_space_lies_across_the_bus_from_the_lift_door() {
    // as the TS mods have it: the lift on the right, the space (grab bar, sign) on the left
    // wall across from it; a place by the door just as near is in the way of those boarding
    let places = [place(0.75, -0.9, false, 0), place(-0.75, -0.9, false, 0)];
    assert_eq!(find_bay(&places, &door(-0.5, 0)), Some(1));
    // with nothing across, the door's side does
    assert_eq!(find_bay(&places[..1], &door(-0.5, 0)), Some(0));
}

#[test]
fn the_space_is_the_corner_across_from_the_lift_door_for_one_chair() {
    // the TS mods' "Passageiros em Pe Cadeirante": on the left wall across from the lift
    // door; an aisle place nearer the door with open floor is not taken for one
    let mut places = vec![
        place(-0.12, -0.32, false, 0),
        place(-0.59, -0.92, false, 0),
        place(-0.94, -0.92, false, 0),
        place(-0.59, -0.47, false, 0),
    ];
    for p in &mut places[1..] {
        p.wheelchair = true;
    }
    let door = door(-0.45, 0);
    // one wheelchair in the box: the marked place in the corner by the wall
    assert_eq!(find_bays(&places, &door, false), vec![2]);
    // each named a space of its own (the accessibility file): every one, nearest first
    assert_eq!(find_bays(&places, &door, true), vec![3, 1, 2]);
    // none marked: worked out alone, the corner too, not the aisle nearer the door
    for p in &mut places {
        p.wheelchair = false;
    }
    assert_eq!(find_bay(&places, &door), Some(2));
    assert_eq!(find_bays(&places, &door, false), vec![2]);
}
