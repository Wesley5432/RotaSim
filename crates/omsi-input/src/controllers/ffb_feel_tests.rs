//! The wheel as a real vehicle's (frente 4): the aligning torque, the bellows' sway and the
//! wheel torque's bounds - apart from `ffb_tests.rs`, which had grown past its size budget.

#[test]
fn aligning_torque_follows_speed_front_load_and_grip() {
    use super::{aligning_scale, parking_scale};
    // dry, rest load, town speed: the old calibration, exactly
    assert_eq!(aligning_scale(30.0, 1.0, 1.0, 0.0), 1.0);
    assert_eq!(
        aligning_scale(30.0, 0.0, 0.0, 0.0),
        1.0,
        "unsupplied = dry rest"
    );
    // speed firms it, a loaded front axle pulls harder, a light one less
    assert!(aligning_scale(70.0, 1.0, 1.0, 0.0) > aligning_scale(10.0, 1.0, 1.0, 0.0));
    assert!(aligning_scale(30.0, 1.4, 1.0, 0.0) > 1.15);
    assert!(aligning_scale(30.0, 0.6, 1.0, 0.0) < 0.75);
    // wet road and standing water lighten the wheel; snow/ice much more
    assert!(aligning_scale(30.0, 1.0, 0.7, 0.0) < 0.85);
    assert!(aligning_scale(30.0, 1.0, 0.45, 0.0) < aligning_scale(30.0, 1.0, 0.7, 0.0));
    assert!(aligning_scale(30.0, 1.0, 0.2, 0.0) >= 0.3, "never vanishes");
    // near the grip limit the trail collapses: more lateral demand, less pull
    assert!(aligning_scale(50.0, 1.0, 1.0, 7.0) < aligning_scale(50.0, 1.0, 1.0, 2.0));
    assert!(aligning_scale(50.0, 1.0, 0.5, 4.0) < aligning_scale(50.0, 1.0, 1.0, 4.0));
    // parked scrub: heavier and grippier is heavier, wet is lighter
    assert_eq!(parking_scale(1.0, 1.0), 1.0);
    assert!(parking_scale(1.4, 1.0) > 1.25);
    assert!(parking_scale(1.0, 0.6) < 0.8);
    assert!(parking_scale(2.0, 2.0) <= 1.4 && parking_scale(0.15, 0.15) >= 0.45);
    // and through the wheel: wet at speed pulls back less than dry
    let force = |grip| {
        let f = super::FfInput {
            on: true,
            kmh: 40.0,
            front_load: 1.0,
            grip,
            dt: 1.0 / 60.0,
            ..Default::default()
        };
        super::wheel_force(&f, 0.4, 0.4, &mut 0.0, 1.0, 0.0)
    };
    assert!(
        force(1.0) < force(0.6) && force(0.6) < 0.0,
        "{} {}",
        force(1.0),
        force(0.6)
    );
}

#[test]
fn the_bellows_sway_reaches_the_wheel_only_while_rolling() {
    let force = |kmh, sway| {
        let f = super::FfInput {
            on: true,
            kmh,
            articulation_sway: sway,
            dt: 1.0 / 60.0,
            ..Default::default()
        };
        super::wheel_force(&f, 0.0, 0.0, &mut 0.0, 1.0, 0.0)
    };
    assert_eq!(force(0.0, 1.0), 0.0, "parked, the joint says nothing");
    assert!(force(40.0, 1.0) < -0.02, "section pushing right pulls left");
    assert!(force(40.0, -1.0) > 0.02);
    assert!(
        force(40.0, 1.0).abs() > force(10.0, 1.0).abs(),
        "grows with speed"
    );
}

/// External review criteria: the torque told to a wheel is bounded, its rate
/// of change is bounded, a parked wheel is not made to oscillate, and the
/// driver's own force is preserved (assisted turning out, never fought with
/// more than the held-wheel torque).
#[test]
fn wheel_torque_is_bounded_rate_limited_and_quiet_when_parked() {
    use super::{FF_MAX_SLEW, slew_limit};
    // Bounded whatever the bus, script or device asks for.
    for kmh in [0.0, 30.0, 130.0] {
        for x in [-1.0, -0.3, 0.0, 0.7, 1.0] {
            let f = super::FfInput {
                on: true,
                kmh,
                lateral_accel: 9.0,
                front_load: 2.0,
                grip: 2.0,
                articulation_sway: 1.0,
                wheel_bump: 1.0,
                curb_kick: 1.0,
                vib_amp: 1.0,
                vib_period: 2.0,
                micro: 1.0,
                dt: 1.0 / 60.0,
                ..Default::default()
            };
            let force = super::wheel_force(&f, x, x - 0.05, &mut 0.0, 2.0, 2.0);
            assert!(force.is_finite() && force.abs() <= 1.0, "{force}");
        }
    }
    // Rate: a full reversal is spread over frames, never a step, and the
    // steady force is still reached exactly (the limit delays, not eats).
    let dt = 1.0 / 60.0;
    let mut force = -1.0f32;
    let mut frames = 0;
    while force < 1.0 {
        let next = slew_limit(force, 1.0, dt);
        assert!(next - force <= FF_MAX_SLEW * dt + 1e-6, "{force} -> {next}");
        force = next;
        frames += 1;
        assert!(frames <= 6, "full reversal in {frames} frames at 60 Hz");
    }
    assert_eq!(slew_limit(0.5, f32::NAN, dt), 0.5 - FF_MAX_SLEW * dt);
    assert_eq!(
        slew_limit(0.0, 5.0, 1.0),
        1.0,
        "still bounded after a pause"
    );
    // Parked and held: no centring, no oscillation, frame after frame.
    let parked = super::FfInput {
        on: true,
        kmh: 0.0,
        lateral_accel: 1.5,
        articulation_sway: 1.0,
        dt,
        ..Default::default()
    };
    let mut t = 0.0;
    for _ in 0..120 {
        assert_eq!(super::wheel_force(&parked, 0.3, 0.3, &mut t, 1.0, 1.0), 0.0);
    }
    // The driver's force is preserved: turning out is assisted, so it takes
    // less hand force than holding the same angle against the aligning torque.
    let rolling = super::FfInput {
        on: true,
        kmh: 40.0,
        front_load: 1.0,
        grip: 1.0,
        dt,
        ..Default::default()
    };
    let held = super::wheel_force(&rolling, 0.4, 0.4, &mut 0.0, 1.0, 0.0);
    let turning_out = super::wheel_force(&rolling, 0.4, 0.4 - 0.02, &mut 0.0, 1.0, 0.0);
    assert!(held < 0.0 && turning_out < 0.0, "{held} {turning_out}");
    assert!(
        turning_out.abs() < held.abs(),
        "assisted out: {turning_out} against held {held}"
    );
}
