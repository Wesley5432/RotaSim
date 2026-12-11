use super::*;

fn rider() -> Person {
    let dir = std::env::temp_dir().join(format!("omsi-bad-driving-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("person.hum"), "[model]\nmodel.cfg\n").unwrap();
    std::fs::write(dir.join("model.cfg"), "").unwrap();
    let ty = Arc::new(HumanType::load(&dir.join("person.hum")).unwrap());
    std::fs::remove_dir_all(&dir).ok();
    let mut pax = Pax::new(1.1, 0.5);
    pax.bus = Some(BusId::Player);
    pax.inside = Some(BusId::Player);
    pax.task = Task::SittingInBus;
    pax.bad_at = [0.05, 0.3, 0.9];
    Person {
        id: 1,
        ty,
        variant: 0,
        position: DVec3::ZERO,
        heading: 0.0,
        lheading: 0.0,
        place: Place::Ground,
        vel: DVec2::ZERO,
        pace: 1.1,
        activity: Activity::Stand,
        anim: OmsiAnim::default(),
        state: State::Pax(Box::new(pax)),
        t_state: 0.0,
        interior: 0.0,
        tilt: Mat4::IDENTITY,
        age: 40.0,
        stuck: 0.0,
        ghost: 0.0,
        stuck_total: 0.0,
        car_wait: 0.0,
        detour: 0.0,
        detour_side: 0.0,
        why: "",
        puppet: None,
        remote: false,
        wheelchair: false,
    }
}

fn emergency_stop(on: bool) -> (u8, f32) {
    let world = crate::world_data::WorldData::default();
    let mut h = PeopleSim::new(Path::new("/nonexistent"), 200);
    h.bad_driving = on;
    h.time = 10.0;
    h.people = vec![rider()];
    let bus = PlayerBusView {
        position: DVec3::ZERO,
        heading: 0.0,
        rot: Mat4::IDENTITY,
        speed: 14.0,
        speed_kmh: 50.4,
        a_trans: Vec3::new(0.0, -7.0, 0.0),
        bounding_box: None,
        interior: 1.0,
        air: CabinAir::default(),
        given_ticket: None,
        terminus: None,
        tt_stop: None,
        act_busstop: String::new(),
        route: None,
        cabin: None,
    };
    for _ in 0..100 {
        h.time += 0.02;
        h.ride_comfort(0.02, Some(&bus), &[], &HashMap::new(), &world);
    }
    let p = h.pax(0).unwrap();
    (p.complaint, p.discomfort)
}

#[test]
fn riders_complain_about_an_emergency_stop_unless_the_setting_is_off() {
    let (said, toll) = emergency_stop(true);
    assert_eq!(said, 1);
    assert!(toll > 0.05, "{toll}");
    assert_eq!(emergency_stop(false), (0, 0.0));
}


#[test]
fn sharp_cornering_is_reported_before_the_slow_lateral_filter_catches_up() {
    let mut comfort = RideComfort::default();
    let mut reaction = 0.0_f32;
    for frame in 0..10 {
        let now_ms = 1_000.0 + frame as f64 * 20.0;
        reaction = reaction.max(comfort.step(0.02, now_ms, 14.0, 4.0, 0.0));
    }

    assert_eq!(reaction, 0.1);
    assert!(
        comfort.slow_lat.abs() < 3.0,
        "the slow filter should still be below the hard-corner threshold"
    );
    assert!(
        comfort.fast_lat.abs() > 3.0,
        "the short filter should have detected the sharp corner"
    );
}
