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
        point: 0,
        side: 1.0,
        half: 1.0,
        door: 0,
        out: 1.0,
        low: 0.5,
        goal: LiftGoal::Ground,
        warned: false,
        rolling: false,
        door_shut: false,
        own_driven: false,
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
