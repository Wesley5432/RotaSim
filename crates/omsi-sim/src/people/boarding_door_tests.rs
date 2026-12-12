//! Boarding at a door that stays shut while another door stands open: the passenger
//! must not stand in the doorway for good (nor hold a timetable bus there).

use super::pax_stops::brt_tests::setup;
use super::*;

/// Tick the passengers for `secs` of simulated time (the frame the game runs).
fn run(h: &mut PeopleSim, bus: &BusNow, secs: f64) {
    let world = crate::world_data::WorldData::default();
    let bus_ix: HashMap<BusId, usize> = [(bus.id, 0)].into_iter().collect();
    h.register_buses(std::slice::from_ref(bus), 0.0);
    let dt = 0.1f32;
    let mut t = 0.0;
    while t < secs {
        h.time += dt as f64;
        t += dt as f64;
        h.pax_frame(
            dt,
            &world,
            std::slice::from_ref(bus),
            &bus_ix,
            &HashMap::new(),
            None,
            &mut false,
            &mut Vec::new(),
        );
    }
}

fn boarding(h: &mut PeopleSim, pos: DVec3) {
    let p = h.pax_mut(0).unwrap();
    p.task = Task::WalkingToBus;
    p.seat = Some(0);
    p.pos = pos;
    p.st = 1;
    h.people[0].position = pos;
}

/// The rear-left door has a button and stays shut; the front-left door stands open.
/// As in OMSI the button door draws the passenger nearest it, but a script that never
/// opens it must not keep them pressed against it for good: after half the shut-door
/// wait they walk to the open door and board, as with `rear_door_boarding`.
#[test]
fn a_shut_button_door_gives_way_to_the_open_door_and_the_passenger_boards() {
    let (mut h, mut bus) = setup("shut-button-open-front", None);
    bus.entry_open[1] = true; // front-left open, rear-left button door shut
    boarding(&mut h, DVec3::new(-3.0, -4.0, 0.0));
    run(&mut h, &bus, 45.0);
    let p = h.pax(0).unwrap();
    assert_eq!(
        p.inside,
        Some(bus.id),
        "boarded through the open door instead of waiting at the shut one for good \
         (task {:?}, st {}, door {:?}, pos {})",
        p.task,
        p.st,
        p.door,
        p.pos
    );
}

/// Only the far side's door opens (a two-sided bus at a left platform, or a script
/// that opens the wrong side): the doors this passenger may use all stay shut, so
/// the shut-door wait runs out and they go back to waiting at the stop, giving the
/// place back - they do not stand at the shut door for good.
#[test]
fn only_the_far_side_open_still_lets_the_shut_door_wait_run_out() {
    let (mut h, mut bus) = setup("far-side-open", None);
    bus.entry_open[0] = true; // right-hand door only; the platform is on the left
    boarding(&mut h, DVec3::new(-3.0, -4.0, 0.0));
    run(&mut h, &bus, 45.0);
    let p = h.pax(0).unwrap();
    assert_eq!(p.inside, None, "nobody boards through a shut door");
    assert_ne!(
        p.task,
        Task::WalkingToBus,
        "gave up at the shut doors and went back to the stop (st {}, door {:?})",
        p.st,
        p.door
    );
    assert_eq!(p.seat, None, "the reserved place was given back");
    assert_eq!(p.shunned, Some(bus.id), "this bus is left standing");
}

/// Somebody who reaches the doorway point itself while the door is shut (it shut as
/// they stepped up, or the entry choice moved to the door they stand at) waits there
/// for it - they do not board through the shut door.
#[test]
fn reaching_the_doorway_of_a_shut_door_does_not_board_through_it() {
    let (mut h, bus) = setup("doorway-shut", None);
    boarding(&mut h, DVec3::new(-1.1, -4.0, 0.0));
    h.pax_mut(0).unwrap().st = 3;
    h.pax_mut(0).unwrap().door = Some(2);
    run(&mut h, &bus, 5.0);
    let p = h.pax(0).unwrap();
    assert_eq!(p.inside, None, "still outside the shut door");
    assert_eq!(p.task, Task::WalkingToBus, "waiting at it, asking for it");
    // and the wait there is bounded like any other shut-door wait
    run(&mut h, &bus, 40.0);
    let p = h.pax(0).unwrap();
    assert_eq!(p.inside, None);
    assert_ne!(
        p.task,
        Task::WalkingToBus,
        "the wait ran out in the doorway too"
    );

    // in the doorway of the shut button door with the front door open, half the wait
    // sends them to the open door and they board
    let (mut h, mut bus) = setup("doorway-shut-open-front", None);
    bus.entry_open[1] = true;
    boarding(&mut h, DVec3::new(-1.1, -4.0, 0.0));
    h.pax_mut(0).unwrap().st = 3;
    h.pax_mut(0).unwrap().door = Some(2);
    run(&mut h, &bus, 45.0);
    assert_eq!(
        h.pax(0).unwrap().inside,
        Some(bus.id),
        "boarded by the open door"
    );
}

/// A queue behind the passenger at the shut button door drains through the open
/// door: nobody in it is held in the doorway for good.
#[test]
fn a_queue_at_the_shut_button_door_drains_through_the_open_door() {
    let (mut h, mut bus) = setup("queue-shut-button", None);
    let (h2, _) = setup("queue-shut-button-2", None);
    bus.entry_open[1] = true;
    // a second place, so both can ride
    let extra = bus.cabin.seats[0].clone();
    Arc::get_mut(&mut bus.cabin).unwrap().seats.push(extra);
    boarding(&mut h, DVec3::new(-2.6, -4.0, 0.0));
    let mut second = h2.people.into_iter().next().unwrap();
    second.id = 2;
    if let State::Pax(x) = &mut second.state {
        x.task = Task::WalkingToBus;
        x.seat = Some(1);
        x.pos = DVec3::new(-3.4, -4.0, 0.0);
        x.st = 1;
    }
    second.position = DVec3::new(-3.4, -4.0, 0.0);
    h.people.push(second);
    run(&mut h, &bus, 75.0);
    for i in 0..2 {
        let p = h.pax(i).unwrap();
        assert_eq!(
            p.inside,
            Some(bus.id),
            "passenger {i} boarded (task {:?}, st {}, door {:?}, pos {})",
            p.task,
            p.st,
            p.door,
            p.pos
        );
    }
}
