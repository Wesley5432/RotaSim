//! RotaSim: the lift mechanism's kinds, phases and easing (see `lift_anim`).

use super::lift_anim::*;

#[test]
fn every_kind_is_named_in_portuguese_and_english() {
    for (word, kind) in [
        ("escada", LiftKind::Escada),
        ("stair", LiftKind::Escada),
        ("gaveta", LiftKind::Gaveta),
        ("cassette", LiftKind::Gaveta),
        ("dobrável", LiftKind::Dobravel),
        ("folding", LiftKind::Dobravel),
        ("paralelo", LiftKind::Paralelo),
        ("paratransit", LiftKind::Paralelo),
        ("geladeira", LiftKind::Geladeira),
        ("fridge", LiftKind::Geladeira),
        ("rampa", LiftKind::Rampa),
        ("ramp", LiftKind::Rampa),
    ] {
        assert_eq!(LiftKind::parse(word), Some(kind), "{word}");
    }
    assert_eq!(LiftKind::parse("banana"), None);
    assert_eq!(
        LiftKind::default(),
        LiftKind::Escada,
        "the Brazilian default"
    );
}

#[test]
fn mesh_names_hint_the_kind() {
    assert_eq!(
        LiftKind::hinted_by("interior/elevador_geladeira.o3d"),
        Some(LiftKind::Geladeira)
    );
    assert_eq!(
        LiftKind::hinted_by("interior/degrau2.o3d"),
        Some(LiftKind::Escada)
    );
    assert_eq!(
        LiftKind::hinted_by("interior/rampa.o3d"),
        Some(LiftKind::Rampa)
    );
    // a platform called a ramp that goes up and down hints nothing
    assert_eq!(LiftKind::hinted_by("interior/rampa2sobe.o3d"), None);
    assert_eq!(LiftKind::hinted_by("interior/elevador.o3d"), None);
}

#[test]
fn the_easing_settles_at_the_ends_and_never_goes_back() {
    assert_eq!(eased(0.0), 0.0);
    assert_eq!(eased(1.0), 1.0);
    assert_eq!(eased(0.05), 0.0, "settling before it moves");
    assert_eq!(eased(0.95), 1.0, "settled before its seconds are out");
    let mut last = 0.0;
    for k in 0..=100 {
        let v = eased(k as f32 / 100.0);
        assert!(v >= last, "monotonic at {k}");
        last = v;
    }
    // slow-fast-slow: the middle covers more than the ends
    assert!(eased(0.6) - eased(0.4) > eased(0.2) - eased(0.0));
    // and the inverse retraces it (a reversal halfway, a lift set from outside)
    for k in 1..100 {
        let p = k as f32 / 100.0;
        assert!((eased(uneased(eased(p))) - eased(p)).abs() < 1e-5, "{p}");
    }
}

#[test]
fn the_phases_run_the_real_cycle() {
    use LiftPhase::*;
    // out and down to the kerb, flap opens, wait, flap shuts, up, fold away
    assert_eq!(phase_of(0.0, 0.0, 0.0, 2.0, false), Stowed);
    assert_eq!(phase_of(0.5, 0.0, 0.0, 2.0, true), Unfolding);
    assert_eq!(phase_of(1.0, 0.0, 0.0, 2.0, true), Lowering);
    assert_eq!(phase_of(1.0, 0.5, 0.0, 2.0, true), Lowering);
    assert_eq!(phase_of(1.0, 1.0, 0.5, 2.0, false), FlapOpening);
    assert_eq!(phase_of(1.0, 1.0, 1.0, 2.0, false), AtKerb);
    assert_eq!(phase_of(1.0, 1.0, 0.5, 1.0, false), FlapClosing);
    assert_eq!(phase_of(1.0, 1.0, 0.0, 1.0, true), Raising);
    assert_eq!(phase_of(1.0, 0.5, 0.0, 1.0, true), Raising);
    assert_eq!(phase_of(1.0, 0.0, 0.0, 1.0, false), AtFloor);
    assert_eq!(phase_of(0.5, 0.0, 0.0, 0.0, true), Folding);
    for p in [
        Unfolding,
        Lowering,
        FlapOpening,
        FlapClosing,
        Raising,
        Folding,
    ] {
        assert!(p.moving(), "{p:?} warns");
    }
    for p in [Stowed, AtKerb, AtFloor] {
        assert!(!p.moving(), "{p:?} rests");
    }
}

#[test]
fn the_flap_opens_only_at_the_kerb_and_locks_before_rising() {
    let mut flap = 0.0;
    for _ in 0..20 {
        flap = flap_step(flap, 0.1, LiftKind::Geladeira, true);
    }
    assert_eq!(flap, 1.0, "open in its seconds");
    for _ in 0..20 {
        flap = flap_step(flap, 0.1, LiftKind::Geladeira, false);
    }
    assert_eq!(flap, 0.0, "shut again, locking the chair");
}
