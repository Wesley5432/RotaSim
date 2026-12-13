use super::*;

#[test]
fn suspension_blocks_pick_the_strut_of_each_axle() {
    let v = Vehicle::parse(&CfgFile::from_str(
        "x.bus",
        "[mass]\n10\n[suspension]\ntype air\nlevel_time 6\nanti_roll 0.4\ncornering_factor 1.2\n[suspension]\naxle 1\ntype leaf // rear\nfriction 3000\n[eixo_direcional]\naxle 2\nmax_angle_deg 11\nmode same\nfixed_axle 1\n[articulacao]\ndamping 0.5\nanti_jackknife 0\n[boundingbox]\n2.5\n11\n3.7\n0\n0\n2\n",
    ));
    assert_eq!(v.suspensions.len(), 2);
    assert!(
        v.bounding_box.is_some(),
        "the block does not swallow its neighbour"
    );
    let front = Suspension::for_axle(&v.suspensions, 0).unwrap();
    let rear = Suspension::for_axle(&v.suspensions, 1).unwrap();
    assert_eq!((front.kind, front.level_time), (SuspensionKind::Air, 6.0));
    assert_eq!((rear.kind, rear.friction), (SuspensionKind::Leaf, 3000.0));
    assert_eq!((front.anti_roll, front.cornering_factor), (0.4, 1.2));
    assert_eq!(v.directional_axles[0].mode, DirectionalMode::SameDirection);
    assert_eq!(v.fixed_axles, vec![1]);
    assert_eq!(
        (v.articulation.damping, v.articulation.anti_jackknife),
        (0.5, false)
    );
    // (declared, the keys it leaves out take the reference values)
    assert_eq!(
        v.articulation.lateral_gain,
        Articulation::REFERENCE.lateral_gain
    );
    // no `[articulacao]` at all: the joint of 0.1.6, nothing added
    let plain = Vehicle::parse(&CfgFile::from_str("x.bus", "[mass]\n10\n"));
    assert_eq!(
        plain.articulation,
        Articulation {
            damping: 0.0,
            lateral_gain: 0.0,
            anti_jackknife: false
        }
    );
    assert!(Suspension::for_axle(&[], 0).is_none());
}

#[test]
fn a_vehicle_declares_its_transport_modes() {
    let v = Vehicle::parse(&CfgFile::from_str(
        "x.bus",
        "[mass]\n10\n[Tram_Transport]\n[boogies]\n1\n",
    ));
    assert_eq!(v.transport.describe(), "tram");
    assert!(v.unknown_keywords.is_empty());
    assert!(
        Vehicle::parse(&CfgFile::from_str("x.bus", "[mass]\n10\n"))
            .transport
            .is_empty()
    );
}

/// `[mass]` is tonnes however large (Omsi.exe works with it times 1000): a locomotive of
/// 122 t is not 122 kg.
#[test]
fn mass_is_tonnes_however_large() {
    let mass = |text: &str| Vehicle::parse(&CfgFile::from_str("x.ovh", text)).mass_kg();
    assert_eq!(mass("[mass]\n10.9\n"), 10_900.0);
    assert_eq!(mass("[mass]\n122\n"), 122_000.0);
    // a file without `[mass]`: 1 t, as before
    assert_eq!(mass("[friendlyname]\nx\n"), 1000.0);
}

#[test]
fn vehicle_scripts_are_listed_beside_the_file() {
    let v = Vehicle::parse(&CfgFile::from_str(
        "Vehicles/Bus/x.bus",
        "[mass]\n10\n[vehicle_script]\nscripts/main.lua\n[vehicle_script]\nextra.oop\n",
    ));
    assert_eq!(v.script_files.len(), 2);
    assert!(
        v.script_files[0].ends_with("scripts/main.lua") && v.script_files[1].ends_with("extra.oop")
    );
}

#[test]
fn axles_with_and_without_keywords() {
    let keyed = "[newachse]\nachse_long\n2.943\nachse_raddurchmesser\n1.023\n1.05\nachse_feder\n240\nachse_antrieb\n0\n[newachse]\n-2.577\n2.4\n1.4\n1.023\n280\n116\n20\n1\n0.015\n\n[mass]\n10.9\n[cog]\n0\n0.2\n0.8\n";
    let v = Vehicle::parse(&CfgFile::from_str("x.bus", keyed));
    assert_eq!(v.axles.len(), 2);
    assert_eq!(
        (
            v.axles[0].long,
            v.axles[0].wheel_diameter,
            v.axles[0].spring,
            v.axles[0].driven
        ),
        (2.943, 1.023, 240.0, false)
    );
    let b = &v.axles[1];
    assert_eq!(
        (
            b.long,
            b.max_width,
            b.min_width,
            b.wheel_diameter,
            b.spring,
            b.max_force,
            b.damper,
            b.driven,
            b.inertia_inv
        ),
        (-2.577, 2.4, 1.4, 1.023, 280.0, 116.0, 20.0, true, 0.015)
    );
    assert_eq!(v.mass, 10.9);
    assert_eq!(v.cog, Some([0.0, 0.2, 0.8]));
}

/// The trolleybus blocks: their lines are `key value`, and the keywords around them are read as ever.
#[test]
fn trolley_blocks_are_read_and_do_not_swallow_their_neighbours() {
    let text = "[mass]\n11\n[trolley_pole]\nside left\npos -0.3 1.0 4.1\nlength 6.7\nmotor 1\n[trolley_pole]\nside right\npos 0.3 1.0 4.1\n[trolley_async]\nmax_force 28000\n[trolley_battery]\nkwh 3\n[boundingbox]\n2.5\n11\n3.7\n0\n0\n2\n";
    let v = Vehicle::parse(&CfgFile::from_str("x.bus", text));
    assert_eq!(v.mass, 11.0);
    assert_eq!(v.trolley.poles.len(), 2);
    assert_eq!(v.trolley.poles[0].side, -1);
    assert!(v.trolley.poles[0].motor && !v.trolley.poles[1].motor);
    assert!(
        matches!(&v.trolley.drive, Some(omsi_trolley::DriveKind::Async(a)) if a.max_force == 28000.0)
    );
    assert_eq!(v.trolley.battery.as_ref().map(|b| b.kwh), Some(3.0));
    assert_eq!(v.bounding_box.map(|b| b[1]), Some(11.0));
    // an ordinary vehicle has none of it
    assert!(
        Vehicle::parse(&CfgFile::from_str("y.bus", "[mass]\n11\n"))
            .trolley
            .is_empty()
    );
}

/// `[add_camera_reflexion_static]` is one more reflection camera, numbered with the
/// mirrors, that keeps its direction.
#[test]
fn a_static_reflexion_camera_counts_with_the_mirrors() {
    let text = "[add_camera_reflexion]\n-1.2\n5.5\n2\n0\n30\n201\n-2\n\n[add_camera_reflexion_static]\n0.9\n-1\n2.6\n0\n70\n90\n-40\n\n[add_camera_reflexion_2]\n1.2\n5.5\n2\n0\n30\n159\n-2\n0.2\n";
    let v = Vehicle::parse(&CfgFile::from_str("x.bus", text));
    let c = &v.cameras_reflexion;
    assert_eq!(c.len(), 3);
    assert_eq!(
        c.iter().map(|c| c.fixed).collect::<Vec<_>>(),
        [false, true, false]
    );
    assert_eq!(
        (c[1].pos, c[1].fov, c[1].yaw, c[1].pitch, c[1].extra),
        ([0.9, -1.0, 2.6], 70.0, 90.0, -40.0, None)
    );
    assert_eq!(c[2].extra, Some(0.2));
}

#[test]
fn a_bounding_box_given_negative_is_its_size() {
    let v = Vehicle::parse(&CfgFile::from_str(
        "x.bus",
        "[boundingbox]\n-2.62\n12.2\n-3.4\n0\n-0.3\n1.7\n",
    ));
    assert_eq!(v.bounding_box, Some([2.62, 12.2, 3.4, 0.0, -0.3, 1.7]));
}

/// The road dirt's keywords (openOMSI): off, its rate and its own box; none of them,
/// the vehicle as any other.
#[test]
fn procedural_dirt_keywords() {
    let v = Vehicle::parse(&CfgFile::from_str(
        "x.bus",
        "[procedural_dirt_off]\n\n[procedural_dirt_rate]\n0,5\n\n[procedural_dirt_box]\n2.5\n-12\n3\n0\n0\n1.6\n",
    ));
    assert!(v.procedural_dirt_off);
    assert_eq!(v.procedural_dirt_rate, Some(0.5));
    assert_eq!(v.procedural_dirt_box, Some([2.5, 12.0, 3.0, 0.0, 0.0, 1.6]));
    let plain = Vehicle::parse(&CfgFile::from_str("x.bus", "[mass]\n10\n"));
    assert!(!plain.procedural_dirt_off);
    assert_eq!(plain.procedural_dirt_rate, None);
    assert_eq!(plain.procedural_dirt_box, None);
}

#[test]
fn a_share_of_the_drive_is_a_driven_axle() {
    let text = "[newachse]\nachse_long\n-2.9\nachse_antrieb\n0.2\n[newachse]\nachse_long\n2.9\nachse_antrieb\n0\n";
    let v = Vehicle::parse(&CfgFile::from_str("x.bus", text));
    assert_eq!(
        v.axles.iter().map(|a| a.driven).collect::<Vec<_>>(),
        vec![true, false]
    );
}

#[test]
fn rear_sections_are_not_listed_and_lead_to_their_front() {
    let dir = std::env::temp_dir().join(format!("omsi_vehicle_couple_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("G Main.bus"), "[friendlyname]\nMB\nO530G\nDefault\n\n[coupling_back]\n0\n-4\n0.3\n\n[couple_back]\ng trail.BUS\nfalse\n").unwrap();
    std::fs::write(
        dir.join("G Trail.bus"),
        "[scriptshare]\n\n[coupling_front]\n0\n4\n0.3\n",
    )
    .unwrap();
    std::fs::write(dir.join("Solo.bus"), "[friendlyname]\nMB\nO530\nDefault\n").unwrap();
    std::fs::write(dir.join("Solo_KI.bus"), "[model]\nx.cfg\n").unwrap();
    let main = Vehicle::load(&dir.join("G Main.bus")).unwrap();
    let trail = Vehicle::load(&dir.join("G Trail.bus")).unwrap();
    let ki = Vehicle::load(&dir.join("Solo_KI.bus")).unwrap();
    assert!(main.is_selectable() && !main.is_rear_section());
    assert!(!trail.is_selectable() && trail.is_rear_section() && trail.script_share);
    assert!(!ki.is_selectable() && !ki.is_rear_section());
    // the case of the [couple_back] name does not matter
    assert!(
        main.couple_back_path()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with("g trail.bus")
    );
    let fronts = front_sections_of(&dir.join("G Trail.bus"));
    assert_eq!(fronts.len(), 1);
    assert_eq!(fronts[0].file_name().unwrap(), "G Main.bus");
    assert!(front_sections_of(&dir.join("Solo.bus")).is_empty());
    // a rear section that carries the front's [friendlyname] is still not offered
    std::fs::write(
        dir.join("L Main.bus"),
        "[friendlyname]\nMB\nO530GL\nDefault\n\n[couple_back]\nL Trail.bus\nfalse\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("L Trail.bus"),
        "[friendlyname]\nMB\nO530GL\nDefault\n\n[coupling_front]\n0\n4\n0.3\n",
    )
    .unwrap();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    let offered: Vec<String> = offered_vehicles(&files)
        .iter()
        .map(|(f, _)| f.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert_eq!(offered, vec!["G Main.bus", "L Main.bus", "Solo.bus"]);
    assert_eq!(front_sections_of(&dir.join("L Trail.bus")).len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An `.ovh` that leaves the registration affixes out (`[registration_automatic]` with
/// nothing but a blank line before `[model]`, as the Urumqi AI cars write it): the
/// `[model]` is a keyword, not the postfix, so the vehicle keeps its model.
#[test]
fn an_empty_registration_affix_keeps_the_next_keyword() {
    let v = Vehicle::parse(&CfgFile::from_str(
        "x.ovh",
        "[registration_free]\n\n[registration_automatic]\n\n[model]\nmodel\\model.cfg\n\n[sound]\ns.cfg\n",
    ));
    assert_eq!(v.registration_mode, 3);
    assert_eq!(v.registration_affix, (String::new(), String::new()));
    assert_eq!(v.model.as_deref(), Some("model\\model.cfg"));
    // the stock shape (prefix "B-V ", blank postfix) is unchanged
    let s = Vehicle::parse(&CfgFile::from_str(
        "y.bus",
        "[registration_automatic]\nB-V \n\n[model]\nm.cfg\n",
    ));
    assert_eq!(s.registration_affix, ("B-V ".to_string(), String::new()));
    assert_eq!(s.model.as_deref(), Some("m.cfg"));
}

/// A repaint's own `[registration_list]` followed by the template's
/// `[registration_automatic]`: the list's plate still wins (Omsi.exe 0x7e7a80 reads the
/// list file whatever the mode), prefix + number only where the list has none.
#[test]
fn list_plate_wins_over_a_later_automatic_mode() {
    let dir = std::env::temp_dir().join(format!("omsi_vehicle_regs_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Nos.org"), "E1\nE2\n").unwrap();
    std::fs::write(dir.join("Regs.org"), "AB12 CDE\n").unwrap();
    std::fs::write(dir.join("x.bus"), "[number]\nNos.org\n\n[registration_list]\nRegs.org\n\n\n\n[registration_automatic]\nB-V \n\n").unwrap();
    let v = Vehicle::load(&dir.join("x.bus")).unwrap();
    assert_eq!(v.registration_mode, 3);
    assert_eq!(v.plate_of_number("E1"), "AB12 CDE");
    assert_eq!(v.plate_of_number("E2"), "B-V E2");
    // the player's bus too (#1584): the list's plate, prefix + number where it has none
    assert_eq!(v.chosen_plate_of_number("E1"), "AB12 CDE");
    assert_eq!(v.chosen_plate_of_number("E2"), "B-V E2");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rail_vehicle_is_recognized_by_type_or_rail_features() {
    let v_type2 = Vehicle::parse(&CfgFile::from_str("train.ovh", "[type]\n2\n"));
    assert!(v_type2.is_rail());

    let v_bogie = Vehicle::parse(&CfgFile::from_str("tram.ovh", "[boogies]\n5.0\n0\n1\n"));
    assert!(v_bogie.is_rail());

    let v_bus = Vehicle::parse(&CfgFile::from_str(
        "bus.bus",
        "[friendlyname]\nMAN\nSD200\nStandard\n",
    ));
    assert!(!v_bus.is_rail());
}

#[test]
fn ai_vehicle_with_indented_friendlyname_is_not_selectable() {
    let text = "\t[friendlyname]\r\nSolaris\r\nUrbino\r\nWhite\r\n\t[type]\r\n0\r\n";
    let v = Vehicle::parse(&CfgFile::from_str("test.ovh", text));
    assert!(!v.is_selectable());
}

#[test]
fn rail_vehicles_with_couplings_are_offered() {
    let dir = std::env::temp_dir().join(format!("omsi-rail-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    // Lead rail car with front and rear couplings
    std::fs::write(dir.join("Tram_1.ovh"), "[friendlyname]\nTatra\nKT4D\nDefault\n[type]\n2\n[coupling_front]\n0\n5\n0.3\n[coupling_back]\n0\n-5\n0.3\n").unwrap();
    // Consist vehicle coupling Tram_1
    std::fs::write(
        dir.join("Tram_Consist.ovh"),
        "[couple_back]\nTram_1.ovh\nfalse\n",
    )
    .unwrap();
    let files = vec![dir.join("Tram_1.ovh"), dir.join("Tram_Consist.ovh")];
    let offered = offered_vehicles(&files);
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].0.file_name().unwrap(), "Tram_1.ovh");
    let _ = std::fs::remove_dir_all(&dir);
}
