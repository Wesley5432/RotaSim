//! RotaSim: a bus's accessibility file (`access_cfg`).

use super::access_cfg::*;
use super::own_lift::{LiftPart, OwnLift};
use glam::Vec3;

const FILE: &str = "\
# Caio Apache VIP IV
[elevador]
2

[elevador_variavel]
cp_dummy_sw02
tudo
1
0

[elevador_variavel]
cp_dummy_sw03   # the second layout
descida
0,87
1

[elevador_malha]
interior\\interior_Rampa2.o3d

[box_cadeirante]
-0.94
-0.92
0.30

[box_cadeirante]
-0.59
-0.92
0.30

[cobrador]
0.80
3.10
1.20

[algo_novo]
1
";

#[test]
fn the_file_says_what_the_lift_the_spaces_and_the_conductors_seat_are() {
    let cfg = AccessCfg::parse(FILE);
    assert_eq!(cfg.ramp, Some(false));
    assert_eq!(cfg.door, Some(1), "the second door, counted from 0");
    assert_eq!(
        cfg.vars,
        [
            LiftVar {
                name: "cp_dummy_sw02".into(),
                part: LiftPart::Whole,
                full: 1.0,
                inverted: false,
            },
            LiftVar {
                name: "cp_dummy_sw03".into(),
                part: LiftPart::Low,
                full: 0.87,
                inverted: true,
            },
        ]
    );
    assert_eq!(cfg.meshes, ["interior/interior_rampa2.o3d"]);
    assert_eq!(
        cfg.bays,
        [Vec3::new(-0.94, -0.92, 0.3), Vec3::new(-0.59, -0.92, 0.3)]
    );
    assert_eq!(cfg.conductor, Some(Vec3::new(0.8, 3.1, 1.2)));
    let ramp = AccessCfg::parse("[rampa]\n0\n");
    assert_eq!(
        (ramp.ramp, ramp.door),
        (Some(true), None),
        "0: RotaSim's choice"
    );
    assert_eq!(AccessCfg::parse(""), AccessCfg::default());
}

#[test]
fn a_space_is_the_standing_place_nearest_it() {
    let places = [
        (Vec3::new(-0.9, -0.9, 0.3), true), // a seat
        (Vec3::new(-0.95, -1.0, 0.3), false),
        (Vec3::new(-0.6, -0.9, 0.3), false),
        (Vec3::new(0.5, 2.0, 0.3), false),
    ];
    let bays = [
        Vec3::new(-0.94, -0.92, 0.3),
        Vec3::new(-0.59, -0.92, 0.3),
        // nothing near it
        Vec3::new(3.0, 3.0, 0.3),
    ];
    assert_eq!(bay_places(&places, &bays), [1, 2]);
}

fn model(text: &str) -> omsi_model::Model {
    let f = omsi_cfg::CfgFile::from_bytes("model.cfg", text.as_bytes());
    omsi_model::Model::parse(&f)
}

const BUS: &str = "
[mesh]
interior\\interior_Rampa2.o3d
[newanim]
anim_trans
cp_dummy_sw02
-0.25

[mesh]
interior\\degrau.o3d
[newanim]
anim_trans
cp_dummy_sw02
-0.46

[mesh]
interior\\TS_Elevador.o3d
";

#[test]
fn the_file_names_the_lifts_variables_and_meshes() {
    let m = model(BUS);
    let mut own = OwnLift::of(&m);
    own.apply(&AccessCfg::parse(FILE), &m);
    let names: Vec<&str> = own.drives.iter().map(|d| d.0.as_str()).collect();
    assert_eq!(names, ["cp_dummy_sw02", "cp_dummy_sw03"]);
    assert_eq!(own.scale, [1.0, 0.87]);
    assert_eq!(own.lifted, [0], "the platform named, not the step");
    assert!(own.moved.is_empty() && !own.ramp);

    // the variables alone: every mesh they move is the platform
    let mut own = OwnLift::of(&m);
    own.apply(
        &AccessCfg::parse("[elevador_variavel]\ncp_dummy_sw02\n"),
        &m,
    );
    assert_eq!(own.lifted, [0, 1]);

    // a mesh alone, animated by nothing: RotaSim moves it
    let mut own = OwnLift::of(&m);
    own.apply(
        &AccessCfg::parse("[rampa]\n\n[elevador_malha]\ninterior/ts_elevador.o3d\n"),
        &m,
    );
    assert!(own.drives.is_empty());
    assert_eq!(own.moved, [2]);
    assert!(own.ramp);
}

/// The example file in docs/ reads as the docs say.
#[test]
fn the_example_file_reads() {
    let text = include_str!("../../../../docs/examples/accessibility/rotasim_acessibilidade.cfg");
    let cfg = AccessCfg::parse(text);
    assert_eq!((cfg.ramp, cfg.door), (Some(false), Some(1)));
    let vars: Vec<(&str, bool)> = cfg
        .vars
        .iter()
        .map(|v| (v.name.as_str(), v.inverted))
        .collect();
    assert_eq!(vars, [("cp_dummy_sw02", false), ("cp_dummy_sw03", true)]);
    assert_eq!(cfg.bays, [Vec3::new(-0.71935, -0.06193, 1.25482)]);
    assert!(cfg.meshes.is_empty() && cfg.conductor.is_none());
}

/// `[elevador_animar]`: RotaSim moves the lift's meshes itself, those named or else the lift
/// found, the mod's own animations of them left at rest.
#[test]
fn the_file_can_have_rotasim_animate_any_lift() {
    let m = model(BUS);
    let cfg = AccessCfg::parse("[elevador_animar]\n");
    assert!(cfg.animate);
    let mut own = OwnLift::of(&m);
    own.apply(&cfg, &m);
    assert!(own.drives.is_empty() && own.lifted.is_empty());
    assert_eq!(own.moved, [0], "the lift found (Rampa2), moved by RotaSim");
    let mut own = OwnLift::of(&m);
    own.apply(
        &AccessCfg::parse("[elevador_animar]\n\n[elevador_malha]\ninterior\\degrau.o3d\n"),
        &m,
    );
    assert_eq!(own.moved, [1], "the mesh named, animated or not");
    assert!(own.has_lift());
}

#[test]
fn the_file_names_the_lift_mechanism() {
    use super::lift_anim::LiftKind;
    assert_eq!(
        AccessCfg::parse("[elevador_tipo]\ngeladeira\n").kind,
        Some(LiftKind::Geladeira)
    );
    assert_eq!(
        AccessCfg::parse("[lift_kind]\nfridge\n").kind,
        Some(LiftKind::Geladeira)
    );
    let ramp = AccessCfg::parse("[elevador_tipo]\nrampa\n");
    assert_eq!((ramp.kind, ramp.ramp), (Some(LiftKind::Rampa), Some(true)));
    assert_eq!(AccessCfg::parse("[elevador_tipo]\nbanana\n").kind, None);
    assert_eq!(
        AccessCfg::parse("").kind,
        None,
        "no word: the default stands"
    );
}
