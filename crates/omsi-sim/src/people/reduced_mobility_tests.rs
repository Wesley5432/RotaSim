//! RotaSim: passengers with reduced mobility (see `reduced_mobility`).

use super::entry_doors_tests::bus_with_cabin_entries;
use super::reduced_mobility::*;
use super::*;

/// An entry and an exit at the front (path point 0, y 4); a standing place by it (0),
/// a seat at the rear (1), a seat near the door (2), a seat in the middle (3), and
/// the fixture's own seat (4).
const CABIN: &str = "[entry]\n0\n\n[exit]\n0\n\n\
    [passpos]\n-0.6\n3.5\n0.5\n0\n0\n\n\
    [passpos]\n-0.6\n-3.5\n0.5\n0.45\n0\n\n\
    [passpos]\n-0.6\n2.5\n0.5\n0.45\n0\n\n\
    [passpos]\n-0.6\n0.5\n0.5\n0.45\n0\n\n";

fn reduced_bus(tag: &str) -> (PeopleSim, BusNow) {
    let (mut h, bus) = bus_with_cabin_entries(&format!("reduced-{tag}"), CABIN);
    assert_eq!(bus.cabin.seats.len(), 5);
    assert!(!bus.cabin.seats[0].seated && bus.cabin.seats[1..].iter().all(|s| s.seated));
    h.stops
        .get_mut(&42)
        .unwrap()
        .buses
        .push((BusId::Player, true));
    h.make_reduced_mobility(0);
    (h, bus)
}

fn ix(bus: &BusNow) -> HashMap<BusId, usize> {
    [(bus.id, 0)].into_iter().collect()
}

#[test]
fn a_share_of_the_adults_at_the_stop_has_reduced_mobility() {
    let (mut h, _) = bus_with_cabin_entries("reduced-share", CABIN);
    // none by default here, and nobody is drawn while the share is none
    h.reduced_mobility_share = 0.0;
    h.maybe_reduced_mobility(0);
    assert!(!h.reduced_mobility(0));
    // everybody, at a share of one: slower, on foot and as a passenger
    h.reduced_mobility_share = 1.0;
    h.maybe_reduced_mobility(0);
    assert!(h.reduced_mobility(0));
    assert_eq!(h.people[0].pace, f64::from(REDUCED_PACE));
    assert_eq!(h.pax(0).unwrap().walk_speed, REDUCED_PACE);
    assert!(REDUCED_PACE < 0.9, "slower than anybody else walks");
    // a wheelchair user is not drawn again as reduced mobility, nor a child
    let (mut h, _) = bus_with_cabin_entries("reduced-share-chair", CABIN);
    h.reduced_mobility_share = 1.0;
    h.make_wheelchair(0);
    h.maybe_reduced_mobility(0);
    assert!(!h.reduced_mobility(0));
    let (mut h, _) = bus_with_cabin_entries("reduced-share-child", CABIN);
    h.reduced_mobility_share = 1.0;
    h.people[0].age = 10.0;
    h.maybe_reduced_mobility(0);
    assert!(!h.reduced_mobility(0));
}

#[test]
fn priority_boarding_puts_wheelchair_then_reduced_mobility_first() {
    let (mut h, _) = reduced_bus("priority");
    assert_eq!(priority_rank(&h, 0), 1);
    h.pax_mut(0).unwrap().reduced_mobility = false;
    assert_eq!(priority_rank(&h, 0), 2, "everybody else");
    h.make_wheelchair(0);
    assert_eq!(priority_rank(&h, 0), 0, "wheelchair users first of all");
}

#[test]
fn the_preferential_seat_is_the_free_seat_nearest_a_door() {
    let (mut h, bus) = reduced_bus("seat");
    let off = vec![false; bus.cabin.seats.len()];
    // the seat near the front door, not the standing place beside it, not the rear
    assert_eq!(h.reserve_priority_place(&bus, &off, None), Some(2));
    // then the middle seats, nearest first; the rear seat last of the seats
    let next = h.reserve_priority_place(&bus, &off, None).unwrap();
    assert!(bus.cabin.seats[next].seated && next != 1, "a middle seat");
    let next = h.reserve_priority_place(&bus, &off, None).unwrap();
    assert!(
        bus.cabin.seats[next].seated && next != 1,
        "the other middle seat"
    );
    assert_eq!(h.reserve_priority_place(&bus, &off, None), Some(1));
    // every seat taken: the standing place by the door, as close to it as can be
    assert_eq!(h.reserve_priority_place(&bus, &off, None), Some(0));
    assert_eq!(h.reserve_priority_place(&bus, &off, None), None);
}

#[test]
fn they_board_to_the_preferential_seat_at_their_own_pace() {
    let (mut h, bus) = reduced_bus("boards");
    // a short ride stands by a door for anybody else; not for them
    h.short_rides_stand = true;
    h.pax_mut(0).unwrap().task = Task::ToBus;
    let world = crate::world_data::WorldData::default();
    let at_stops: HashMap<BusId, BusAtStops> = HashMap::new();
    let (mut taken, mut remove) = (false, Vec::new());
    h.time += 0.1;
    h.pax_task(
        0,
        0.1,
        &world,
        std::slice::from_ref(&bus),
        &ix(&bus),
        &at_stops,
        None,
        &mut taken,
        &mut remove,
    );
    let p = h.pax(0).unwrap();
    assert_eq!(p.task, Task::WalkingToBus);
    assert_eq!(p.seat, Some(2), "the preferential seat by the door");
    assert_eq!(p.walk_speed, REDUCED_PACE);
    // on their way to the doors they hold a timetable bus at its stop, as anybody
    // boarding does - and no longer than anybody: that hold is capped in
    // `ai_traffic::bus_service` (`people_at_the_doors_hold_a_bus_a_minute_past_its_time_at_most`),
    // so a slow passenger never keeps a bus there for good
    let mut x = p.clone();
    x.bus = Some(BusId::Ai(7));
    x.stop = Some(42);
    assert_eq!(holds_bus(&x, BusId::Ai(7)), Some(Some(42)));
    x.task = Task::InBusToExit;
    x.inside = Some(BusId::Ai(7));
    assert_eq!(
        holds_bus(&x, BusId::Ai(7)),
        Some(None),
        "and on the way out"
    );
}

#[test]
fn they_ask_for_their_stop_earlier_than_anybody_else() {
    let stop = RequestStop {
        id: 42,
        name: "Kerb".into(),
        alias: String::new(),
        pos: DVec3::new(200.0, 0.0, 0.0),
    };
    let ask = |reduced: bool| {
        let mut x = Pax::new(REDUCED_PACE, 0.0);
        x.dest = Some("Kerb".into());
        x.reduced_mobility = reduced;
        // 200 m out, under way: the point they ask at is drawn
        assert!(!x.wants_stop_at(&stop, DVec3::ZERO, true));
        // 140 m out: reduced mobility has asked, anybody else not yet
        x.wants_stop_at(&stop, DVec3::new(60.0, 0.0, 0.0), true)
    };
    assert!(ask(true), "up and asking with time to walk to the exit");
    assert!(!ask(false));
}
