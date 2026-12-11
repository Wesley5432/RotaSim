//! RotaSim: passengers in a wheelchair (see `wheelchair`).

use super::entry_doors::EntryDoors;
use super::entry_doors_tests::bus_with_cabin_entries;
use super::wheelchair::*;
use super::*;

/// Entries at the front (path point 0, y 4) and the rear (point 2, y -4), an exit at the
/// rear; standing places by the front door (0), in the middle (1), and the fixture's seat (2).
const CABIN: &str = "[entry]\n0\n\n[entry]\n2\n\n[exit]\n2\n\n\
    [passpos]\n-0.6\n3.5\n0.5\n0\n0\n\n[passpos]\n-0.6\n-0.5\n0.5\n0\n0\n\n";

fn chair_bus(tag: &str) -> (PeopleSim, BusNow) {
    let (mut h, bus) = bus_with_cabin_entries(&format!("chair-{tag}"), CABIN);
    assert_eq!(bus.cabin.seats.len(), 3, "two standing places and a seat");
    assert!(!bus.cabin.seats[0].seated && !bus.cabin.seats[1].seated && bus.cabin.seats[2].seated);
    h.stops
        .get_mut(&42)
        .unwrap()
        .buses
        .push((BusId::Player, true));
    h.make_wheelchair(0);
    (h, bus)
}

fn ix(bus: &BusNow) -> HashMap<BusId, usize> {
    [(bus.id, 0)].into_iter().collect()
}

/// One step of the passenger's task.
fn task_step(h: &mut PeopleSim, bus: &BusNow, dt: f64) {
    let world = crate::world_data::WorldData::default();
    let at_stops: HashMap<BusId, BusAtStops> = HashMap::new();
    let mut taken = false;
    let mut remove = Vec::new();
    h.time += dt;
    h.pax_task(
        0,
        dt as f32,
        &world,
        std::slice::from_ref(bus),
        &ix(bus),
        &at_stops,
        None,
        &mut taken,
        &mut remove,
    );
}

#[test]
fn the_ramp_is_out_once_the_door_stood_open_with_the_bus_still() {
    let since = ramp_clock(None, 10.0, true, 0.0);
    assert_eq!(since, Some(10.0));
    // the clock keeps its start while the door stays open and the bus still
    assert_eq!(ramp_clock(since, 12.0, true, 0.1), Some(10.0));
    assert!(!ramp_out(since, 10.0 + RAMP_SECONDS - 0.1));
    assert!(ramp_out(since, 10.0 + RAMP_SECONDS));
    // a door shut, or the bus rolling, starts it again
    assert_eq!(ramp_clock(since, 12.0, false, 0.0), None);
    assert_eq!(ramp_clock(since, 12.0, true, 1.0), None);
    assert!(!ramp_out(None, 100.0));
}

#[test]
fn a_wheelchair_user_takes_a_standing_place_by_an_entry_never_a_seat() {
    let (mut h, bus) = chair_bus("places");
    let off = vec![false; bus.cabin.seats.len()];
    // the place by the front door, then the middle one; the seat is never theirs
    assert_eq!(h.reserve_chair_place(&bus, &off, None), Some(0));
    assert_eq!(h.reserve_chair_place(&bus, &off, None), Some(1));
    assert_eq!(h.reserve_chair_place(&bus, &off, None), None);
    // the player lets people in by the rear door only: the place nearest it
    let (mut h, bus) = chair_bus("places-rear");
    h.entry_doors = EntryDoors::Last;
    assert_eq!(h.reserve_chair_place(&bus, &off, None), Some(1));
}

#[test]
fn a_wheelchair_user_boards_free_at_the_door_by_their_place() {
    let (mut h, bus) = chair_bus("boards");
    // the place by the front door taken: they get the middle one, nearer the rear door
    h.seats.insert(BusId::Player, vec![true, false, false]);
    {
        let p = h.pax_mut(0).unwrap();
        p.task = Task::ToBus;
        p.ticket = TICKET_BUY;
    }
    task_step(&mut h, &bus, 0.1);
    let p = h.pax(0).unwrap();
    assert_eq!(p.task, Task::WalkingToBus);
    assert_eq!(
        p.seat,
        Some(1),
        "the standing place nearest an entry, not the seat"
    );
    assert_eq!(p.ticket, TICKET_NONE, "no ticket");
    // the rear entry, the one by their place, though the front one is as open
    assert_eq!(p.door, Some(1));
    assert_eq!(p.walk_speed, WHEELCHAIR_PACE);
}

#[test]
fn with_no_standing_place_by_an_entry_they_stay_and_the_driver_is_told_once() {
    let (mut h, bus) = chair_bus("no-room");
    h.seats.insert(BusId::Player, vec![true, true, false]);
    h.pax_mut(0).unwrap().task = Task::ToBus;
    task_step(&mut h, &bus, 0.1);
    assert_eq!(
        h.pax(0).unwrap().task,
        Task::ToBus,
        "the free seat is not for them"
    );
    assert_eq!(h.pax(0).unwrap().seat, None);
    assert_eq!(h.take_wheelchair_note(), Some(WheelchairNote::NoRoom));
    task_step(&mut h, &bus, 0.1);
    assert_eq!(h.take_wheelchair_note(), None);
}

#[test]
fn a_wheelchair_user_rolls_in_once_the_ramp_is_out() {
    let (mut h, mut bus) = chair_bus("ramp");
    let world = crate::world_data::WorldData::default();
    h.seats.insert(BusId::Player, vec![false, true, false]);
    {
        let p = h.pax_mut(0).unwrap();
        p.task = Task::WalkingToBus;
        p.seat = Some(1);
        p.door = Some(1);
        p.st = 3;
    }
    let step = |h: &mut PeopleSim, bus: &BusNow, dt: f64| {
        h.time += dt;
        h.task_to_bus(0, std::slice::from_ref(bus), &ix(bus), &world);
    };
    step(&mut h, &bus, 1.0);
    assert_eq!(h.pax(0).unwrap().task, Task::WalkingToBus);
    assert_eq!(
        h.take_wheelchair_note(),
        Some(WheelchairNote::Ramp { door: 1 })
    );
    for _ in 0..5 {
        step(&mut h, &bus, 1.0);
    }
    assert_eq!(
        h.pax(0).unwrap().task,
        Task::WalkingToBus,
        "the ramp is still going out"
    );
    assert_eq!(h.take_wheelchair_note(), None, "told once");
    // the door shut and opened again (t = 7, 8): the ramp starts again
    bus.entry_open[1] = false;
    step(&mut h, &bus, 1.0);
    bus.entry_open[1] = true;
    for _ in 0..7 {
        step(&mut h, &bus, 1.0);
    }
    // (t = 14: six seconds of the eight; then 8.5)
    assert_eq!(h.pax(0).unwrap().task, Task::WalkingToBus);
    step(&mut h, &bus, 2.5);
    assert_eq!(h.pax(0).unwrap().task, Task::InBusToPlace);
    // an ordinary passenger in the same doorway walks in at once
    let (mut h, bus) = bus_with_cabin_entries("chair-ordinary", CABIN);
    h.stops
        .get_mut(&42)
        .unwrap()
        .buses
        .push((BusId::Player, true));
    {
        let p = h.pax_mut(0).unwrap();
        p.task = Task::WalkingToBus;
        p.seat = Some(1);
        p.door = Some(1);
        p.st = 3;
    }
    step(&mut h, &bus, 0.1);
    assert_eq!(h.pax(0).unwrap().task, Task::InBusToPlace);
}

#[test]
fn a_wheelchair_rider_asks_for_the_space_and_sits_in_the_chair() {
    let (mut h, bus) = chair_bus("ride");
    let world = crate::world_data::WorldData::default();
    let buses = std::slice::from_ref(&bus);
    {
        let p = h.pax_mut(0).unwrap();
        p.inside = Some(BusId::Player);
        p.seat = Some(1);
    }
    h.set_task(0, Task::SittingInBus, buses, &ix(&bus), &world);
    let model = h.people[0].ty.def.seat_height;
    let p = h.pax(0).unwrap();
    assert_eq!(p.pax_state, 2.0, "seated in the chair at a standing place");
    assert_eq!(p.seat_h, WHEELCHAIR_SEAT);
    let floor = bus.cabin.seats[1].pos.z as f64;
    assert!((p.pos.z - (floor + f64::from(WHEELCHAIR_SEAT - model))).abs() < 1e-5);
    h.set_task(0, Task::InBusToExit, buses, &ix(&bus), &world);
    assert!(
        h.stop_request && h.wheelchair_request,
        "the stop and the wheelchair space"
    );
    assert!(matches!(
        h.take_wheelchair_note(),
        Some(WheelchairNote::WantsOff { .. })
    ));
}

#[test]
fn wheelchair_users_are_drawn_seated_where_they_roll() {
    let (mut h, _) = chair_bus("drawn");
    let model = h.people[0].ty.def.seat_height;
    {
        let p = h.pax_mut(0).unwrap();
        p.pax_state = 1.0;
    }
    let person = &mut h.people[0];
    person.place = Place::Bus(BusId::Player, Vec3::new(0.0, 1.0, 0.5));
    let d = WHEELCHAIR_SEAT - model;
    assert_eq!(person.chair_drop(), Some(d));
    let (at, place) = person.drawn_at();
    assert!((at.z - (person.position.z + f64::from(d))).abs() < 1e-6);
    assert_eq!(
        place,
        Place::Bus(BusId::Player, Vec3::new(0.0, 1.0, 0.5 + d))
    );
    let facts = person.pose_facts();
    assert_eq!(facts.activity, crate::human::Activity::Sit);
    assert!(facts.seat.is_some());
    assert_eq!(facts.seated_level, Some(f64::from(model - WHEELCHAIR_SEAT)));
    // seated already (waiting, riding): drawn where the simulation has them
    if let State::Pax(x) = &mut person.state {
        x.pax_state = 2.0;
    }
    assert_eq!(person.chair_drop(), None);
    assert_eq!(person.drawn_at(), (person.position, person.place));
    // anybody else: as before
    person.wheelchair = false;
    if let State::Pax(x) = &mut person.state {
        x.pax_state = 1.0;
    }
    assert_eq!(person.chair_drop(), None);
    assert_eq!(person.pose_facts().activity, crate::human::Activity::Walk);
}

#[test]
fn the_share_draws_adults_only_and_no_share_draws_nothing() {
    let (mut a, _) = bus_with_cabin_entries("chair-share-a", CABIN);
    let (mut b, _) = bus_with_cabin_entries("chair-share-b", CABIN);
    // none: no random number taken, the game runs on as without the feature
    a.maybe_wheelchair(0);
    assert!(!a.people[0].wheelchair);
    assert_eq!(a.rand_f(), b.rand_f());
    // all: every adult
    a.wheelchair_share = 1.0;
    a.maybe_wheelchair(0);
    assert!(a.people[0].wheelchair);
    assert_eq!(a.pax(0).unwrap().walk_speed, WHEELCHAIR_PACE);
    // a child never
    b.wheelchair_share = 1.0;
    b.people[0].age = 8.0;
    b.maybe_wheelchair(0);
    assert!(!b.people[0].wheelchair);
}

#[test]
fn no_more_wheelchair_users_get_on_than_the_bus_has_spaces() {
    let (mut h, bus) = chair_bus("spaces");
    let off = vec![false; bus.cabin.seats.len()];
    // person 0 in a wheelchair has a place on the bus: its one space is taken
    let place = h.reserve_chair_place(&bus, &off, None);
    assert_eq!(place, Some(0));
    if let State::Pax(x) = &mut h.people[0].state {
        x.seat = place;
        x.bus = Some(bus.id);
    } else {
        panic!("a passenger");
    }
    assert_eq!(h.chair_riders(bus.id), 1);
    assert_eq!(
        h.reserve_chair_place(&bus, &off, None),
        None,
        "one space, taken"
    );
    // a bus modelled with two spaces takes a second
    h.player_chair_spaces = 2;
    assert_eq!(h.reserve_chair_place(&bus, &off, None), Some(1));
}

#[test]
fn a_wheelchair_user_waits_at_the_kerb_where_the_lift_door_stops() {
    // a stop heading north (+y), its people gathering a metre out east (+x) and a metre on
    let pos = DVec3::new(10.0, 20.0, 0.2);
    let gather = DVec3::new(11.0, 21.0, 0.2);
    let (at, yaw) = kerb_spot(pos, 0.0, gather, 0);
    assert!((at.x - 11.0).abs() < 1e-9, "out at the kerb");
    assert!(
        (at.y - (20.0 - LIFT_DOOR_BACK)).abs() < 1e-9,
        "by the middle door"
    );
    assert_eq!(at.z, 0.2);
    assert!(
        (yaw - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
        "facing the road"
    );
    // the next one waits behind
    let (second, _) = kerb_spot(pos, 0.0, gather, 1);
    assert!(second.y < at.y - 1.0);
}

/// RotaSim: a bus with no standing place at all (many mods): a free seat is the chair's
/// place, rather than the rider never being called to the bus.
#[test]
fn in_a_bus_without_standing_places_the_chair_takes_a_free_seat() {
    let (mut h, bus) = chair_bus("seats-only");
    let mut places = bus.cabin.seats.clone();
    for p in &mut places {
        p.seated = true;
    }
    let off = vec![false; places.len()];
    assert!(h.reserve_any_place(BusId::Player, &places, &off).is_some());
    // standing places there, all taken: full, as before
    let standing = bus.cabin.seats.clone();
    h.seats.insert(BusId::Ai(3), vec![true; standing.len()]);
    assert_eq!(h.reserve_any_place(BusId::Ai(3), &standing, &off), None);
}


#[test]
fn a_wheelchair_user_uses_an_open_alternative_if_the_nearest_entry_is_shut() {
    let (_, mut bus) = chair_bus("open-alternative");
    // Place 1 is nearest entry 1 (path point 2), but only entry 0 is open.
    bus.entry_open[0] = true;
    bus.entry_open[1] = false;
    assert_eq!(
        chair_entry(&bus, &[Some(0), Some(2)], Some(1), &bus.entry_open),
        Some(0),
        "use the open entry rather than wait at a shut one"
    );
}

#[test]
fn a_wheelchair_user_keeps_the_nearest_entry_when_it_is_open() {
    let (_, mut bus) = chair_bus("nearest-open");
    bus.entry_open[0] = false;
    bus.entry_open[1] = true;
    assert_eq!(
        chair_entry(&bus, &[Some(0), Some(2)], Some(1), &bus.entry_open),
        Some(2),
        "keep boarding by the reserved wheelchair place"
    );
}

#[test]
fn a_wheelchair_user_keeps_waiting_at_the_nearest_entry_when_all_are_shut() {
    let (_, mut bus) = chair_bus("all-shut");
    bus.entry_open[0] = false;
    bus.entry_open[1] = false;
    assert_eq!(
        chair_entry(&bus, &[Some(0), Some(2)], Some(1), &bus.entry_open),
        Some(2),
        "do not change the existing all-doors-shut behavior"
    );
}
