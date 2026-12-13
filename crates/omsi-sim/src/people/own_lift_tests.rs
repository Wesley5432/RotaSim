//! RotaSim: a bus's own lift and wheelchair found in its model.cfg (`own_lift`).

use super::lift::{Lift, LiftGoal};
use super::own_lift::*;
use glam::Vec3;

fn model(text: &str) -> omsi_model::Model {
    let f = omsi_cfg::CfgFile::from_bytes("model.cfg", text.as_bytes());
    omsi_model::Model::parse(&f)
}

/// Laid out as a Brazilian bus with a lift is (the variables are the author's switches).
const BUS: &str = "
[mesh]
interior\\interior_seats.o3d

[mesh]
interior\\interior_cadeira_passageiros.o3d

[mesh]
interior\\interior_Rampa2.o3d
[mesh_ident]
Rampa2
[newanim]
origin_trans
0.46
-0.18
0.51
anim_trans
cp_dummy_sw02
-0.25

[mesh]
interior\\interior_Rampa2sobe.o3d
[animparent]
Rampa2
[newanim]
anim_trans
cp_dummy_sw02
-0.46

[mesh]
interior\\interior_Rampa2P2.o3d
[mesh_ident]
Rampa3
[newanim]
anim_trans
cp_dummy_sw03
0.87

[mesh]
interior\\interior_rampatudoP2.o3d
[mouseevent]
peca_2

[mesh]
interior\\interior_botao_elevador.o3d
[newanim]
anim_rot
cp_dummy_sw04
20

[mesh]
interior\\interior_cadeira1.o3d
[mesh_ident]
cadeira
[newanim]
anim_trans
cp_dummy_sw03
0.87

[mesh]
interior\\interior_humano1.o3d
[animparent]
cadeira

[mesh]
interior\\interior_rodacadeira1.o3d
[animparent]
cadeira
[newanim]
anim_rot
wheel_turn
180

[mesh]
interior\\interior_cabecainv1.o3d
[animparent]
cadeira
";

#[test]
fn the_lift_is_found_by_its_meshes_whatever_its_variables_are_called() {
    let own = OwnLift::of(&model(BUS));
    assert!(own.has_lift());
    let names: Vec<&str> = own.drives.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        ["cp_dummy_sw02", "cp_dummy_sw03"],
        "each once; not the cab's button"
    );
    assert!(own.drives.iter().all(|(_, p)| *p == LiftPart::Whole));
}

#[test]
fn the_wheelchair_is_the_chair_and_its_wheels_without_the_person_in_it() {
    let m = model(BUS);
    let own = OwnLift::of(&m);
    let files: Vec<&str> = own
        .chair
        .iter()
        .map(|&i| m.meshes[i].file.as_str())
        .collect();
    assert_eq!(
        files,
        [
            "interior\\interior_cadeira1.o3d",
            "interior\\interior_rodacadeira1.o3d"
        ],
        "not the saloon's seats (cadeira_passageiros), not the person"
    );
}

#[test]
fn a_bus_without_a_lift_or_chair_has_none() {
    let own = OwnLift::of(&model(
        "[mesh]\nbody.o3d\n[newanim]\nanim_rot\ndoor_0\n90\n",
    ));
    assert_eq!(own, OwnLift::default());
    assert!(!own.has_lift());
}

#[test]
fn a_lift_variable_follows_what_its_name_says() {
    assert_eq!(part_of("elevador_desce"), LiftPart::Low);
    assert_eq!(part_of("Rampe_ausklappen"), LiftPart::Out);
    assert_eq!(part_of("cp_dummy_sw02"), LiftPart::Whole);
    let lift = Lift {
        cabin: 0,
        at: Vec3::ZERO,
        point: Some(0),
        side: 1.0,
        half: 1.0,
        door: 0,
        out: 1.0,
        low: 0.5,
        goal: LiftGoal::Ground,
        warned: false,
        warned_at: 0.0,
        rolling: false,
        door_shut: false,
        own_driven: false,
        mirrored: false,
        deck: None,
        ramp: false,
        own_shown: false,
        kind: Default::default(),
        flap: 0.0,
        lin_out: 0.0,
        lin_low: 0.0,
        moving: false,
        hold: false,
        stuck_since: 0.0,
            phase_seen: 0.0,
            phase_since: 0.0,
    };
    assert_eq!(LiftPart::Out.value(&lift), 1.0);
    assert_eq!(LiftPart::Low.value(&lift), 0.5);
    assert_eq!(LiftPart::Whole.value(&lift), 0.75);
}

#[test]
fn wheelchairs_shown_one_instead_of_the_other_are_one_space() {
    // the bus above: one chair; with a second shown by the same switch, still one
    assert_eq!(OwnLift::of(&model(BUS)).spaces, 1);
    let two_layouts = BUS.replace(
        "[mesh_ident]\ncadeira\n",
        "[mesh_ident]\ncadeira\n[visible]\npeca_4\n0\n",
    ) + "\n[mesh]\ninterior\\interior_cadeira2.o3d\n[mesh_ident]\ncadeira1\n[visible]\npeca_4\n1\n";
    assert_eq!(OwnLift::of(&model(&two_layouts)).spaces, 1);
    let two_spaces = BUS.to_string() + "\n[mesh]\ninterior\\interior_cadeirante_2.o3d\n";
    assert_eq!(OwnLift::of(&model(&two_spaces)).spaces, 2);
    assert_eq!(OwnLift::of(&model("[mesh]\nbody.o3d\n")).spaces, 0);
}

/// A ramp hung on a pivot the author animated in its place (a dummy mesh, the variable a
/// cab switch's): the pivot's variable is driven, and it is a ramp.
#[test]
fn a_ramp_moved_by_the_pivot_it_hangs_on_is_found() {
    let own = OwnLift::of(&model(
        "[mesh]\ndummy.o3d\n[mesh_ident]\npivot_r\n[newanim]\nanim_rot\ncp_sw07\n-90\n\n\
         [mesh]\nRampe.o3d\n[animparent]\npivot_r\n",
    ));
    let names: Vec<&str> = own.drives.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["cp_sw07"]);
    assert!(own.ramp, "a ramp, not a platform");
}

/// A ramp's mesh called anything, its variable named as a ramp's: found by the variable.
#[test]
fn a_ramp_is_found_by_its_variable_name() {
    let own = OwnLift::of(&model(
        "[mesh]\nboden_klappe.o3d\n[newanim]\nanim_rot\nrampe_winkel\n180\n\n\
         [mesh]\ncockpit_knopf.o3d\n[newanim]\nanim_rot\nrampe_schalter\n10\n",
    ));
    let names: Vec<&str> = own.drives.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["rampe_winkel"], "not the cab's switch");
    assert!(own.ramp);
}

/// A platform lift (`elevador`) is no ramp; a ramp hung on a door leaf takes nothing of the
/// door's.
#[test]
fn a_platform_is_no_ramp_and_a_door_is_no_lift() {
    let lift = OwnLift::of(&model(
        "[mesh]\nelevador_base.o3d\n[newanim]\nanim_trans\nelev_desce\n-0.8\n",
    ));
    assert!(lift.has_lift() && !lift.ramp);
    let door = OwnLift::of(&model(
        "[mesh]\ntuer_2.o3d\n[mesh_ident]\ntuer2\n[newanim]\nanim_rot\ndoor_2\n90\n\n\
         [mesh]\nrampa_porta.o3d\n[animparent]\ntuer2\n",
    ));
    assert!(!door.has_lift(), "{:?}", door.drives);
}

/// A ramp goes out to the kerb and away: no stop at the floor.
#[test]
fn a_ramp_goes_out_and_away() {
    assert_eq!(LiftGoal::Stowed.next(true), LiftGoal::Ground);
    assert_eq!(LiftGoal::Ground.next(true), LiftGoal::Stowed);
    assert_eq!(LiftGoal::Ground.next(false), LiftGoal::Level);
    assert_eq!(LiftGoal::Level.next(false), LiftGoal::Stowed);
}

/// A platform lift goes where its rider needs it: to the kerb first for one getting on, to the
/// floor first for one getting off, on to the other end with somebody on it, away once empty.
#[test]
fn the_lift_goes_where_its_rider_needs_it() {
    use LiftGoal::*;
    // getting on: out and down, up with the rider, away
    assert_eq!(Stowed.next_for(false, false, false), Ground);
    assert_eq!(Ground.next_for(false, true, false), Level);
    assert_eq!(Level.next_for(false, false, false), Stowed);
    // getting off: up at the floor, down with the rider, away
    assert_eq!(Stowed.next_for(false, false, true), Level);
    assert_eq!(Level.next_for(false, true, true), Ground);
    assert_eq!(Ground.next_for(false, false, false), Stowed);
    // a ramp: out and away, whoever is on it
    assert_eq!(Stowed.next_for(true, false, true), Ground);
    assert_eq!(Ground.next_for(true, true, false), Stowed);
}

/// RotaSim: a rotation turned a degree per unit takes degrees (a quarter turn for the whole
/// way); one with its own factor, and a translation, take 0 .. 1.
#[test]
fn a_lift_turned_by_degrees_is_driven_in_degrees() {
    let rot = |factor: f32| omsi_model::Animation {
        kind: Some(omsi_model::AnimKind::Rot),
        variable: "elevador_ang".into(),
        factor,
        ..Default::default()
    };
    assert_eq!(super::own_lift::anim_scale(&rot(1.0)), 90.0);
    assert_eq!(super::own_lift::anim_scale(&rot(-1.0)), 90.0);
    assert_eq!(super::own_lift::anim_scale(&rot(90.0)), 1.0);
    let trans = omsi_model::Animation {
        kind: Some(omsi_model::AnimKind::Trans),
        variable: "elevador_desce".into(),
        ..Default::default()
    };
    assert_eq!(super::own_lift::anim_scale(&trans), 1.0);
}

#[test]
fn a_lift_the_model_does_not_animate_is_moved_by_rotasim() {
    let m = model(
        "
[mesh]
interior\\elevador_plataforma.o3d
[mesh_ident]
plat

[mesh]
interior\\elevador_guarda.o3d
[animparent]
plat

[mesh]
interior\\elevador_botao.o3d
[mouseevent]
ev_elevador

[mesh]
interior\\bancos.o3d
",
    );
    let own = OwnLift::of(&m);
    assert!(own.drives.is_empty());
    assert_eq!(
        own.moved,
        vec![0, 1],
        "the platform and its guard, not the button"
    );
    assert!(own.has_lift(), "RotaSim draws no platform of its own");
    let mut lift = Lift {
        out: 1.0,
        low: 1.0,
        side: 1.0,
        at: Vec3::new(1.2, 0.0, 0.9),
        cabin: 0,
        point: Some(0),
        half: 1.2,
        door: 0,
        goal: LiftGoal::Ground,
        warned: false,
        warned_at: 0.0,
        rolling: false,
        door_shut: false,
        own_driven: false,
        mirrored: false,
        deck: None,
        ramp: false,
        own_shown: false,
        kind: Default::default(),
        flap: 0.0,
        lin_out: 0.0,
        lin_low: 0.0,
        moving: false,
        hold: false,
        stuck_since: 0.0,
            phase_seen: 0.0,
            phase_since: 0.0,
    };
    let s = OwnLift::moved_shift(&lift);
    assert!(
        s.x > 1.0 && (s.z + 0.9).abs() < 1e-5,
        "out and down to the kerb: {s:?}"
    );
    lift.out = 0.0;
    lift.low = 0.0;
    assert_eq!(
        OwnLift::moved_shift(&lift),
        Vec3::ZERO,
        "stowed where modelled"
    );
    // an animated lift is the model's own: nothing moved by RotaSim
    assert!(OwnLift::of(&model(BUS)).moved.is_empty());
}

/// Every mesh the lift's switches move is the lift's, a second one on a switch already
/// driven too (the Caio's `Rampa2sobe` on `Rampa2`'s); a platform that goes up and down
/// (`sobe`) is no ramp, whatever its files are called.
#[test]
fn every_mesh_the_lift_moves_is_its_platform() {
    let m = model(BUS);
    let own = OwnLift::of(&m);
    let files: Vec<&str> = own
        .lifted
        .iter()
        .map(|&i| m.meshes[i].file.as_str())
        .collect();
    assert_eq!(
        files,
        [
            "interior\\interior_Rampa2.o3d",
            "interior\\interior_Rampa2sobe.o3d",
            "interior\\interior_Rampa2P2.o3d"
        ],
        "not its button, not the wheelchair"
    );
    assert!(!own.ramp, "Rampa2sobe goes up and down");
}

#[test]
fn a_lift_called_pcd_or_elev_is_a_lift() {
    for (file, var) in [
        ("interior\\plat_pcd.o3d", "porta_pcd_pos"),
        ("interior\\elev_1.o3d", "sw_07"),
        ("interior\\acessibilidade_base.o3d", "sw_08"),
        ("interior\\ascensor.o3d", "sw_09"),
    ] {
        let own = OwnLift::of(&model(&format!(
            "[mesh]\n{file}\n[newanim]\nanim_trans\n{var}\n0.5\n"
        )));
        assert!(own.has_lift(), "{file}");
        assert!(!own.ramp, "{file}: a platform");
        assert_eq!(own.drives[0].0, var);
    }
    // (its button is no part of it)
    let own = OwnLift::of(&model(
        "[mesh]\ninterior\\botao_pcd.o3d\n[newanim]\nanim_rot\nsw_10\n20\n",
    ));
    assert!(!own.has_lift());
}
