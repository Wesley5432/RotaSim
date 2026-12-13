//! RotaSim: the wheelchair lift of the player's bus (see `lift`).

use super::entry_doors_tests::bus_with_cabin_entries;
use super::lift::*;
use super::wheelchair::*;
use super::*;

/// An entry at the front (path point 0, y 4), exits in the middle (point 1, y 0) and at the
/// rear (point 2, y -4); a standing place by the middle door (0) and the fixture's seat (1).
const CABIN: &str = "[entry]\n0\n\n[exit]\n1\n\n[exit]\n2\n\n[passpos]\n-0.6\n0.5\n0.5\n0\n0\n\n";

/// The player's bus at the stop, doors open, with its lift made; person 0 in a wheelchair.
fn lift_bus(tag: &str) -> (PeopleSim, BusNow) {
    let (mut h, mut bus) = bus_with_cabin_entries(&format!("lift-{tag}"), CABIN);
    bus.exit_open = vec![true; bus.cabin.exits.len()];
    h.stops
        .get_mut(&42)
        .unwrap()
        .buses
        .push((BusId::Player, true));
    h.lift_on = true;
    h.make_wheelchair(0);
    h.lift_frame(0.0, std::slice::from_ref(&bus));
    (h, bus)
}

fn ix(bus: &BusNow) -> HashMap<BusId, usize> {
    [(bus.id, 0)].into_iter().collect()
}

/// `secs` of the lift, in steps of a tenth of a second, the passenger's task after each.
fn run(h: &mut PeopleSim, bus: &BusNow, secs: f32, task: &mut dyn FnMut(&mut PeopleSim)) {
    for _ in 0..(secs * 10.0).round() as usize {
        h.time += 0.1;
        h.lift_frame(0.1, std::slice::from_ref(bus));
        task(h);
    }
}

#[test]
fn the_lift_goes_out_down_up_and_away_as_the_driver_presses() {
    let (mut h, bus) = lift_bus("moves");
    let lift = *h.lift_now().expect("a lift");
    assert!(lift.stowed());
    let floor = lift.at.z;
    // stowed: under the floor, inside the bus side
    let top = lift.platform_top();
    assert!(top.z < floor && top.x.abs() < lift.half);
    assert_eq!(h.lift_command(), Some(LiftGoal::Ground));
    run(&mut h, &bus, OUT_SECONDS, &mut |_| {});
    let l = *h.lift_now().unwrap();
    assert!(l.level(), "out at the floor first");
    let top = l.platform_top();
    assert!((top.z - floor).abs() < 1e-4 && top.x.abs() > l.half + PLATFORM_OUT * 0.5);
    run(&mut h, &bus, DOWN_SECONDS, &mut |_| {});
    assert!(h.lift_now().unwrap().down());
    assert!(
        h.lift_now().unwrap().platform_top().z.abs() < 1e-4,
        "at the kerb"
    );
    // nobody on it: up and away in one (by the floor on the way)
    assert_eq!(h.lift_command(), Some(LiftGoal::Stowed));
    run(&mut h, &bus, DOWN_SECONDS + 0.5, &mut |_| {});
    assert!(h.lift_now().unwrap().level(), "{:?}", h.lift_now().unwrap());
    run(&mut h, &bus, OUT_SECONDS, &mut |_| {});
    assert!(h.lift_now().unwrap().stowed());
}

#[test]
fn the_lift_moves_only_with_the_bus_still_and_its_door_open() {
    let (mut h, mut bus) = lift_bus("still");
    h.lift_command();
    bus.exit_open[0] = false;
    run(&mut h, &bus, 1.0, &mut |_| {});
    assert!(h.lift_now().unwrap().stowed(), "the door shut");
    bus.exit_open[0] = true;
    bus.speed = 2.0;
    run(&mut h, &bus, 1.0, &mut |_| {});
    assert!(h.lift_now().unwrap().stowed(), "the bus rolling");
    bus.speed = 0.0;
    run(&mut h, &bus, 1.0, &mut |_| {});
    assert!(!h.lift_now().unwrap().stowed());
    // moving off with it out: the driver is told, once
    let _ = h.take_wheelchair_note();
    bus.speed = 5.0;
    run(&mut h, &bus, 1.0, &mut |_| {});
    assert_eq!(h.take_wheelchair_note(), Some(WheelchairNote::LiftOut));
    run(&mut h, &bus, 1.0, &mut |_| {});
    assert_eq!(h.take_wheelchair_note(), None);
}

#[test]
fn shutting_the_door_on_the_lift_out_warns_and_rolling_repeats_it() {
    let (mut h, mut bus) = lift_bus("warns");
    h.lift_command();
    run(&mut h, &bus, 1.0, &mut |_| {});
    assert!(!h.lift_now().unwrap().stowed());
    let _ = h.take_wheelchair_note();
    // the door shut on the platform still out: told before the bus moves at all
    bus.exit_open[0] = false;
    run(&mut h, &bus, 0.5, &mut |_| {});
    assert_eq!(h.take_wheelchair_note(), Some(WheelchairNote::LiftOut));
    run(&mut h, &bus, 0.5, &mut |_| {});
    assert_eq!(h.take_wheelchair_note(), None, "not every frame");
    // rolling with it out: said again every few seconds, never just once
    bus.speed = 5.0;
    run(&mut h, &bus, LIFT_WARN_EVERY as f32, &mut |_| {});
    assert_eq!(h.take_wheelchair_note(), Some(WheelchairNote::LiftOut));
    run(&mut h, &bus, LIFT_WARN_EVERY as f32, &mut |_| {});
    assert_eq!(h.take_wheelchair_note(), Some(WheelchairNote::LiftOut));
    // standing with the door open again: dealing with it, the warning re-arms
    bus.speed = 0.0;
    bus.exit_open[0] = true;
    run(&mut h, &bus, 0.5, &mut |_| {});
    assert_eq!(h.take_wheelchair_note(), None);
    bus.exit_open[0] = false;
    run(&mut h, &bus, 0.5, &mut |_| {});
    assert_eq!(h.take_wheelchair_note(), Some(WheelchairNote::LiftOut));
}

#[test]
fn the_lift_is_at_the_door_nearest_the_middle() {
    let (h, bus) = lift_bus("door");
    let lift = h.lift_now().unwrap();
    assert_eq!(lift.point, Some(1), "the middle door, an exit");
    assert_eq!(lift.door, 1, "the second door from the front");
    assert_eq!(lift.at, bus.cabin.graph.points[1]);
    // no lift with the option off
    let (mut h, bus) = bus_with_cabin_entries("lift-off", CABIN);
    h.lift_frame(0.0, std::slice::from_ref(&bus));
    assert!(h.lift_now().is_none() && h.lift_command().is_none());
}

#[test]
fn a_wheelchair_user_boards_up_the_lift() {
    let (mut h, bus) = lift_bus("boards");
    let world = crate::world_data::WorldData::default();
    let buses = vec![bus.clone()];
    let bix = ix(&bus);
    // the place by the lift's door is theirs
    let off = vec![false; bus.cabin.seats.len()];
    let place = h.reserve_chair_place(&bus, &off, None);
    assert_eq!(place, Some(0));
    {
        let p = h.pax_mut(0).unwrap();
        p.task = Task::WalkingToBus;
        p.seat = place;
    }
    // to the kerb in front of the lift
    h.task_to_bus(0, &buses, &bix, &world);
    let kerb = h.lift_now().unwrap().kerb_spot();
    assert_eq!(h.pax(0).unwrap().target, kerb.as_dvec3());
    assert!(h.pax(0).unwrap().target_bus);
    // there: waiting for the lift, the driver told
    h.pax_mut(0).unwrap().st = 3;
    h.task_to_bus(0, &buses, &bix, &world);
    assert_eq!(
        h.take_wheelchair_note(),
        Some(WheelchairNote::Lift { door: 1 })
    );
    assert!(!h.pax(0).unwrap().on_lift);
    // down it comes; on they roll
    h.lift_command();
    let mut task = |h: &mut PeopleSim| {
        if h.pax(0).is_some_and(|p| p.task == Task::WalkingToBus) {
            h.task_to_bus(0, &buses, &bix, &world);
        }
    };
    run(
        &mut h,
        &bus,
        OUT_SECONDS + DOWN_SECONDS + LIFT_ROLL_S as f32,
        &mut task,
    );
    assert!(h.pax(0).unwrap().on_lift);
    assert_eq!(h.pax(0).unwrap().pax_state, 2.0, "seated in the chair");
    let low = h.pax(0).unwrap().pos.z;
    // up with it, and in at the floor
    h.lift_command();
    run(&mut h, &bus, DOWN_SECONDS * 0.5 + 2.0, &mut task);
    assert!(
        h.pax(0).unwrap().pos.z > low + 0.1,
        "carried up: low={low} pax={:?} lift={:?}",
        h.pax(0).unwrap(),
        h.lift_now().unwrap()
    );
    run(
        &mut h,
        &bus,
        DOWN_SECONDS * 0.5 + LIFT_ROLL_S as f32 + 1.5,
        &mut task,
    );
    let p = h.pax(0).unwrap();
    assert_eq!(p.task, Task::InBusToPlace);
    assert!(!p.on_lift);
    assert_eq!(p.inside, Some(BusId::Player));
}

#[test]
fn a_wheelchair_user_gets_off_down_the_lift() {
    let (mut h, bus) = lift_bus("leaves");
    let world = crate::world_data::WorldData::default();
    let buses = vec![bus.clone()];
    let bix = ix(&bus);
    let at_stops: HashMap<BusId, BusAtStops> = [(
        BusId::Player,
        BusAtStops {
            next: Some(42),
            ..Default::default()
        },
    )]
    .into_iter()
    .collect();
    {
        let p = h.pax_mut(0).unwrap();
        p.inside = Some(BusId::Player);
        p.seat = Some(0);
        p.pos = DVec3::new(-0.6, 0.5, 0.5);
    }
    h.set_task(0, Task::InBusToExit, &buses, &bix, &world);
    assert_eq!(
        h.take_wheelchair_note(),
        Some(WheelchairNote::LiftOff { door: 1 })
    );
    assert!(h.wheelchair_request);
    let mut remove = Vec::new();
    // along the paths to the lift's door
    h.task_to_exit(0, &buses, &bix, &at_stops, &world, &mut remove);
    assert_eq!(h.pax(0).unwrap().pt_target, Some(1));
    // at the door: the lift still stowed, they wait inside
    h.pax_mut(0).unwrap().st = 7;
    h.task_to_exit(0, &buses, &bix, &at_stops, &world, &mut remove);
    assert!(!h.pax(0).unwrap().on_lift);
    // out at the floor: on; down: off, onto the pavement
    h.lift.as_mut().unwrap().goal = LiftGoal::Level;
    let mut task = |h: &mut PeopleSim| {
        let mut remove = Vec::new();
        if h.pax(0).is_some_and(|p| p.task == Task::InBusToExit) {
            h.task_to_exit(0, &buses, &bix, &at_stops, &world, &mut remove);
        }
    };
    run(&mut h, &bus, OUT_SECONDS + 0.1, &mut task);
    assert!(h.pax(0).unwrap().on_lift);
    assert_eq!(h.pax(0).unwrap().inside, None);
    h.lift.as_mut().unwrap().goal = LiftGoal::Ground;
    run(
        &mut h,
        &bus,
        DOWN_SECONDS + LIFT_ROLL_S as f32 * 2.0 + 1.5,
        &mut task,
    );
    assert!(
        h.pax(0)
            .is_none_or(|p| p.task != Task::InBusToExit && !p.on_lift),
        "off the lift"
    );
    let kerb = bus.world(h.lift_now().unwrap().kerb_spot());
    assert!(
        (h.people[0].position - kerb).truncate().length() < 1.0,
        "on the kerb by the lift"
    );
}

#[test]
fn a_rider_in_the_wheelchair_space_parks_facing_the_rear_belted_in() {
    // a standing place on open floor 1.5 m behind the lift's (middle) door: the space
    let cabin = "[entry]\n0\n\n[exit]\n1\n\n[exit]\n2\n\n[passpos]\n0.6\n-1.5\n0.5\n0\n0\n\n";
    let (mut h, mut bus) = bus_with_cabin_entries("lift-bay", cabin);
    bus.exit_open = vec![true; bus.cabin.exits.len()];
    h.lift_on = true;
    h.make_wheelchair(0);
    h.lift_frame(0.0, std::slice::from_ref(&bus));
    let bay = h.bay_of(&bus).expect("the bus has a wheelchair space");
    assert!(!bus.cabin.seats[bay].seated);
    assert_eq!(
        h.reserve_chair_place(&bus, &[], None),
        Some(bay),
        "the rider's place is the space"
    );
    let world = crate::world_data::WorldData::default();
    let buses = vec![bus.clone()];
    let bix = ix(&bus);
    {
        let p = h.pax_mut(0).unwrap();
        p.inside = Some(BusId::Player);
        p.seat = Some(bay);
    }
    h.set_task(0, Task::SittingInBus, &buses, &bix, &world);
    let p = h.pax(0).unwrap();
    assert!(p.belted, "belted in");
    assert!(
        (p.yaw - std::f64::consts::PI).abs() < 1e-9,
        "facing the rear"
    );
    assert_eq!(p.seat_h, WHEELCHAIR_SEAT);
    // asking to get off: the belt undone first
    h.set_task(0, Task::InBusToExit, &buses, &bix, &world);
    assert!(!h.pax(0).unwrap().belted);
}

#[test]
fn a_bus_without_a_lift_has_no_wheelchair_space() {
    let cabin = "[entry]\n0\n\n[exit]\n1\n\n[exit]\n2\n\n[passpos]\n0.6\n-1.5\n0.5\n0\n0\n\n";
    let (h, bus) = bus_with_cabin_entries("lift-none", cabin);
    assert_eq!(h.bay_of(&bus), None);
}

#[test]
fn a_bus_whose_doors_name_no_path_point_still_has_a_lift() {
    // entries/exits naming points the paths file has not: no door point at all
    let cabin = "[entry]\n99\n\n[exit]\n98\n\n[passpos]\n-0.6\n0.5\n0.5\n0\n0\n\n";
    let (mut h, mut bus) = bus_with_cabin_entries("lift-no-point", cabin);
    assert!(
        bus.cabin
            .entries
            .iter()
            .chain(&bus.cabin.exits)
            .all(|d| d.point.is_none())
    );
    bus.exit_open = vec![true; bus.cabin.exits.len()];
    h.stops
        .get_mut(&42)
        .unwrap()
        .buses
        .push((BusId::Player, true));
    h.lift_on = true;
    h.make_wheelchair(0);
    h.lift_frame(0.0, std::slice::from_ref(&bus));
    let lift = *h.lift_now().expect("a lift on every bus");
    // the threshold from the path network: the point nearest the middle
    assert_eq!(lift.point, Some(1));
    assert!((lift.at.y).abs() < 1e-5 && lift.at.z > 0.0);
    // Alt+L works, gated on a door being open
    assert_eq!(h.lift_command(), Some(LiftGoal::Ground));
    bus.entry_open = vec![false; bus.cabin.entries.len()];
    bus.exit_open = vec![false; bus.cabin.exits.len()];
    run(&mut h, &bus, 1.0, &mut |_| {});
    assert!(h.lift_now().unwrap().stowed(), "every door shut");
    bus.exit_open = vec![true; bus.cabin.exits.len()];
    run(&mut h, &bus, OUT_SECONDS + DOWN_SECONDS, &mut |_| {});
    assert!(h.lift_now().unwrap().down(), "out and down at the kerb");
}

#[test]
fn a_wheelchair_user_boards_a_bus_whose_doors_name_no_path_point() {
    let cabin = "[entry]\n99\n\n[exit]\n98\n\n[passpos]\n-0.6\n0.5\n0.5\n0\n0\n\n";
    let (mut h, mut bus) = bus_with_cabin_entries("lift-no-point-boards", cabin);
    bus.exit_open = vec![true; bus.cabin.exits.len()];
    h.stops
        .get_mut(&42)
        .unwrap()
        .buses
        .push((BusId::Player, true));
    h.lift_on = true;
    h.make_wheelchair(0);
    h.lift_frame(0.0, std::slice::from_ref(&bus));
    let world = crate::world_data::WorldData::default();
    let buses = vec![bus.clone()];
    let bix = ix(&bus);
    let off = vec![false; bus.cabin.seats.len()];
    let place = h.reserve_chair_place(&bus, &off, None);
    assert!(place.is_some(), "a place reserved");
    {
        let p = h.pax_mut(0).unwrap();
        p.task = Task::WalkingToBus;
        p.seat = place;
        p.st = 3;
    }
    h.task_to_bus(0, &buses, &bix, &world);
    assert!(!h.pax(0).unwrap().on_lift, "waiting for the platform");
    h.lift_command();
    let mut task = |h: &mut PeopleSim| {
        if h.pax(0).is_some_and(|p| p.task == Task::WalkingToBus) {
            h.task_to_bus(0, &buses, &bix, &world);
        }
    };
    run(&mut h, &bus, OUT_SECONDS + DOWN_SECONDS, &mut task);
    assert!(h.pax(0).unwrap().on_lift, "on the generic platform");
    h.lift_command();
    run(
        &mut h,
        &bus,
        DOWN_SECONDS + LIFT_ROLL_S as f32 + 1.5,
        &mut task,
    );
    let p = h.pax(0).unwrap();
    assert_eq!(p.task, Task::InBusToPlace);
    assert_eq!(p.inside, Some(BusId::Player));
}

#[test]
fn a_bus_with_no_door_in_its_cabin_file_still_has_a_lift() {
    let cabin = "[passpos]\n-0.6\n0.5\n0.5\n0\n0\n\n";
    let (mut h, bus) = bus_with_cabin_entries("lift-no-door", cabin);
    assert!(bus.cabin.entries.is_empty() && bus.cabin.exits.is_empty());
    h.lift_on = true;
    h.lift_frame(0.0, std::slice::from_ref(&bus));
    assert!(h.lift_now().is_some(), "a lift on every bus");
    assert_eq!(h.lift_command(), Some(LiftGoal::Ground));
    run(&mut h, &bus, OUT_SECONDS + DOWN_SECONDS, &mut |_| {});
    assert!(h.lift_now().unwrap().down());
}

#[test]
fn a_timetable_bus_shows_its_platform_while_the_ramp_clock_runs() {
    assert_eq!(ramp_platform(-1.0), None);
    assert_eq!(ramp_platform(0.0), Some((0.0, 0.0)));
    assert_eq!(ramp_platform(f64::from(OUT_SECONDS)), Some((1.0, 0.0)));
    let cycle = f64::from(OUT_SECONDS + DOWN_SECONDS);
    assert_eq!(
        ramp_platform(cycle),
        Some((1.0, 1.0)),
        "down when the rider rolls"
    );
    assert_eq!(ramp_platform(cycle + 6.0), Some((1.0, 1.0)), "held down");
    assert_eq!(
        ramp_platform(cycle + 6.0 + f64::from(DOWN_SECONDS)),
        Some((1.0, 0.0))
    );
    assert_eq!(ramp_platform(cycle + 6.0 + cycle), None, "stowed for good");

    let (mut h, mut bus) = lift_bus("ai");
    bus.id = BusId::Ai(7);
    let since = h.time - 4.0;
    {
        let p = h.pax_mut(0).unwrap();
        p.task = Task::WalkingToBus;
        p.bus = Some(BusId::Ai(7));
        p.door = Some(0);
        p.ramp_since = Some(since);
    }
    let lifts = h.ai_lifts(std::slice::from_ref(&bus));
    assert_eq!(lifts.len(), 1);
    assert_eq!(lifts[0].0, BusId::Ai(7));
    assert!(
        lifts[0].1.out >= 1.0 && lifts[0].1.low > 0.0 && lifts[0].1.low < 1.0,
        "out and on its way down: {:?}",
        lifts[0].1
    );
    // the door shut: no platform out
    bus.entry_open = vec![false; bus.cabin.entries.len()];
    assert!(h.ai_lifts(std::slice::from_ref(&bus)).is_empty());
    // the bus rolling: none either
    bus.entry_open = vec![true; bus.cabin.entries.len()];
    bus.speed = 2.0;
    assert!(h.ai_lifts(std::slice::from_ref(&bus)).is_empty());
    // the player's bus is Alt+L's, not this
    bus.speed = 0.0;
    bus.id = BusId::Player;
    h.pax_mut(0).unwrap().bus = Some(BusId::Player);
    assert!(h.ai_lifts(std::slice::from_ref(&bus)).is_empty());
}

#[test]
fn a_press_while_the_rider_waits_at_the_kerb_does_not_send_the_lift_away() {
    let (mut h, bus) = lift_bus("press-waits");
    let world = crate::world_data::WorldData::default();
    let buses = vec![bus.clone()];
    let bix = ix(&bus);
    let place = h.reserve_chair_place(&bus, &vec![false; bus.cabin.seats.len()], None);
    {
        let p = h.pax_mut(0).unwrap();
        p.task = Task::WalkingToBus;
        p.seat = place;
        p.st = 3;
    }
    h.lift_command();
    run(&mut h, &bus, OUT_SECONDS + DOWN_SECONDS + 1.0, &mut |_| {});
    assert!(h.lift_now().unwrap().down());
    // the driver presses again before the rider has rolled on: it stays down
    assert_eq!(h.lift_command(), Some(LiftGoal::Ground));
    assert_eq!(h.lift_now().unwrap().goal, LiftGoal::Ground);
    // and the rider rolls on over the flap, position continuous, never a teleport
    let mut last = h.pax(0).unwrap().pos;
    let mut task = |h: &mut PeopleSim| {
        if h.pax(0).is_some_and(|p| p.task == Task::WalkingToBus) {
            h.task_to_bus(0, &buses, &bix, &world);
        }
    };
    for _ in 0..30 {
        run(&mut h, &bus, 0.1, &mut task);
        let pos = h.pax(0).unwrap().pos;
        assert!((pos - last).length() < 0.35, "rolled, not teleported");
        last = pos;
    }
    assert!(h.pax(0).unwrap().on_lift && h.pax(0).unwrap().lift_roll.is_none());
}

#[test]
fn the_flap_locks_the_chair_before_the_platform_rises() {
    let (mut h, bus) = lift_bus("flap-locks");
    h.lift_command();
    run(&mut h, &bus, OUT_SECONDS + DOWN_SECONDS + 1.0, &mut |_| {});
    let l = *h.lift_now().unwrap();
    assert!(l.down() && l.flap > 0.99, "flap open as a ramp at the kerb");
    h.lift.as_mut().unwrap().goal = LiftGoal::Level;
    run(&mut h, &bus, 0.4, &mut |_| {});
    let l = *h.lift_now().unwrap();
    assert!(
        l.low >= 1.0 && l.flap < 1.0,
        "still down while the flap shuts"
    );
    run(&mut h, &bus, DOWN_SECONDS + 0.5, &mut |_| {});
    assert!(h.lift_now().unwrap().level());
    assert_eq!(h.lift_now().unwrap().flap, 0.0);
}

#[test]
fn a_rider_left_halfway_is_taken_to_the_nearer_end() {
    let (mut h, bus) = lift_bus("rescue");
    // on the platform, halfway down, the bus's own switches having left it there
    {
        let lift = h.lift.as_mut().unwrap();
        lift.place(1.0, 0.4);
        lift.goal = LiftGoal::Ground;
        lift.mirrored = true;
    }
    h.on_platform(0, &bus, &h.lift.unwrap());
    assert!(h.pax(0).unwrap().on_lift);
    run(&mut h, &bus, 10.0, &mut |_| {});
    let l = *h.lift_now().unwrap();
    assert!(
        l.level(),
        "rescued up to the floor, not stuck halfway: {l:?}"
    );
    assert!(!l.mirrored, "taken over from the bus's own switches");
}

#[test]
fn a_lift_stowed_under_a_boarding_rider_leaves_them_inside() {
    let (mut h, bus) = lift_bus("stowed-under");
    let world = crate::world_data::WorldData::default();
    let buses = vec![bus.clone()];
    let bix = ix(&bus);
    let place = h.reserve_chair_place(&bus, &vec![false; bus.cabin.seats.len()], None);
    {
        let p = h.pax_mut(0).unwrap();
        p.task = Task::WalkingToBus;
        p.seat = place;
        p.on_lift = true;
    }
    h.task_to_bus(0, &buses, &bix, &world);
    let p = h.pax(0).unwrap();
    assert_eq!(p.task, Task::InBusToPlace);
    assert!(!p.on_lift, "inside, not stuck in the fold");
}

#[test]
fn the_interlock_holds_traction_in_every_phase_but_rest() {
    let (h, _bus) = lift_bus("interlock");
    let base = *h.lift_now().unwrap();
    // (out, low, flap, goal): one standing place per phase 0..=8
    let places = [
        (0.0, 0.0, 0.0, LiftGoal::Stowed),
        (0.5, 0.0, 0.0, LiftGoal::Ground),
        (1.0, 0.5, 0.0, LiftGoal::Ground),
        (1.0, 1.0, 0.5, LiftGoal::Ground),
        (1.0, 1.0, 1.0, LiftGoal::Ground),
        (1.0, 1.0, 0.5, LiftGoal::Level),
        (1.0, 0.5, 0.0, LiftGoal::Level),
        (1.0, 0.0, 0.0, LiftGoal::Level),
        (0.5, 0.0, 0.0, LiftGoal::Stowed),
    ];
    for (n, (out, low, flap, goal)) in places.into_iter().enumerate() {
        let mut lift = base;
        lift.place(out, low);
        lift.flap = flap;
        lift.goal = goal;
        lift.moving = !matches!(n, 0 | 4 | 7);
        assert_eq!(lift.phase().number(), n as f32, "phase {n}");
        assert_eq!(lift.interlocked(), n != 0, "interlock in phase {n}");
        let tt = crate::vehicle::traction_torque;
        let on = lift.interlocked();
        if n == 0 {
            assert_eq!(tt(900.0, on, 0.0), 900.0, "stowed: the bus drives");
            assert_eq!(tt(-900.0, on, 0.0), -900.0, "stowed: the bus reverses");
        } else {
            // standing: neither forwards nor the reverse gear moves it off
            assert_eq!(tt(900.0, on, 0.0), 0.0, "phase {n}: no drive forwards");
            assert_eq!(tt(-900.0, on, 0.0), 0.0, "phase {n}: no drive in reverse");
            // rolling: what speeds it up goes, what holds it back stays
            assert_eq!(
                tt(900.0, on, 0.5),
                0.0,
                "phase {n}: no speeding up forwards"
            );
            assert_eq!(
                tt(-900.0, on, -0.5),
                0.0,
                "phase {n}: no speeding up backwards"
            );
            assert_eq!(
                tt(-900.0, on, 0.5),
                -900.0,
                "phase {n}: braking forwards stays"
            );
            assert_eq!(
                tt(900.0, on, -0.5),
                900.0,
                "phase {n}: braking backwards stays"
            );
        }
    }
}

#[test]
fn the_mechanism_runs_the_same_at_any_frame_rate() {
    let (h, _bus) = lift_bus("fps");
    let run_at = |dt: f32| {
        let mut lift = *h.lift_now().unwrap();
        lift.goal = LiftGoal::Ground;
        let mut t = 0.0f32;
        let mut down_at = f32::MAX;
        while t < 14.0 {
            lift.step(dt, true);
            t += dt;
            if lift.down() && lift.flap > 0.99 && down_at == f32::MAX {
                down_at = t;
            }
        }
        (lift, down_at)
    };
    let (slow, slow_down) = run_at(1.0 / 15.0);
    let (fast, fast_down) = run_at(1.0 / 144.0);
    assert!(slow.down() && fast.down());
    assert!((slow.out - fast.out).abs() < 1e-4 && (slow.low - fast.low).abs() < 1e-4);
    assert!((slow.flap - fast.flap).abs() < 1e-4, "same final state");
    assert!(
        (slow_down - fast_down).abs() <= 1.0 / 15.0,
        "down within one coarse frame: {slow_down} vs {fast_down}"
    );
}

#[test]
fn saving_and_loading_mid_phase_restores_the_same_state() {
    let (h, _bus) = lift_bus("save-load");
    let base = *h.lift_now().unwrap();
    for kind in [
        LiftKind::Escada,
        LiftKind::Gaveta,
        LiftKind::Dobravel,
        LiftKind::Paralelo,
        LiftKind::Geladeira,
        LiftKind::Rampa,
    ] {
        for (out, low, flap, goal) in [
            (0.0, 0.0, 0.0, LiftGoal::Stowed),
            (0.5, 0.0, 0.0, LiftGoal::Ground),
            (1.0, 0.5, 0.0, LiftGoal::Ground),
            (1.0, 1.0, 0.5, LiftGoal::Ground),
            (1.0, 1.0, 1.0, LiftGoal::Ground),
            (1.0, 0.5, 0.0, LiftGoal::Level),
            (1.0, 0.0, 0.0, LiftGoal::Level),
            (0.5, 0.0, 0.0, LiftGoal::Stowed),
        ] {
            let mut lift = base;
            lift.kind = kind;
            lift.place(out, low);
            lift.flap = flap;
            lift.goal = goal;
            let line = lift.save_line();
            let mut back = base;
            assert!(back.restore_line(&line), "{line}");
            assert_eq!(back.kind, kind);
            assert_eq!(back.goal, goal);
            assert!((back.out - out).abs() < 1e-5 && (back.low - low).abs() < 1e-5);
            assert!((back.flap - flap).abs() < 1e-5);
            assert_eq!(back.phase().number(), lift.phase().number(), "{line}");
        }
    }
}

#[test]
fn a_mod_with_no_kind_declared_behaves_as_before() {
    // no [elevador_tipo], no hint: the Brazilian stair-platform, and the
    // long-standing seconds and extremes a 0.1.6 mod script reads
    assert_eq!(LiftKind::default(), LiftKind::Escada);
    assert_eq!(LiftKind::Escada.seconds().0, OUT_SECONDS);
    assert_eq!(LiftKind::Escada.seconds().1, DOWN_SECONDS);
    let (mut h, bus) = lift_bus("no-kind");
    assert_eq!(h.lift_now().unwrap().kind, LiftKind::Escada);
    h.lift_command();
    run(&mut h, &bus, OUT_SECONDS, &mut |_| {});
    assert!(h.lift_now().unwrap().level(), "out at the floor, as before");
    run(&mut h, &bus, DOWN_SECONDS + 1.0, &mut |_| {});
    let l = *h.lift_now().unwrap();
    assert!(l.down() && l.out == 1.0 && l.low == 1.0, "same extremes");
}

#[test]
fn the_watchdog_ends_a_phase_that_would_last_for_ever() {
    let (mut h, mut bus) = lift_bus("watchdog");
    // rider on the platform halfway, door shut on it: nothing may move, and
    // the phase would last for ever without the watchdog
    {
        let lift = h.lift.as_mut().unwrap();
        lift.place(1.0, 0.4);
        lift.goal = LiftGoal::Ground;
        lift.mirrored = true;
    }
    h.on_platform(0, &bus, &h.lift.unwrap());
    bus.exit_open = vec![false; bus.cabin.exits.len()];
    run(&mut h, &bus, 30.0, &mut |_| {});
    let l = *h.lift_now().unwrap();
    assert_eq!(l.goal, LiftGoal::Level, "taken to the nearer end: {l:?}");
    assert!(!l.mirrored);
    // door open again: it completes, the rider ends at a valid end
    bus.exit_open = vec![true; bus.cabin.exits.len()];
    run(&mut h, &bus, DOWN_SECONDS + 1.0, &mut |_| {});
    assert!(h.lift_now().unwrap().level());
    assert!(h.pax(0).unwrap().on_lift, "still on it, at the floor");
}
