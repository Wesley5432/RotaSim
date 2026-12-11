//! RotaSim: a bus's own one-mesh lift split into what stands and what moves (`lift_mesh`).

use super::lift_mesh::*;
use glam::Vec3;
use omsi_geometry::MeshData;

/// A box of two triangles per face (enough for joined pieces): `lo` .. `hi`, slot `slot`.
fn piece(m: &mut MeshData, lo: Vec3, hi: Vec3, slot: u32) {
    let base = m.positions.len() as u32;
    for z in [lo.z, hi.z] {
        for (x, y) in [(lo.x, lo.y), (hi.x, lo.y), (hi.x, hi.y), (lo.x, hi.y)] {
            m.positions.push(Vec3::new(x, y, z));
            m.normals.push(Vec3::Z);
            m.uvs.push(glam::Vec2::ZERO);
        }
    }
    let first = m.indices.len() as u32;
    for q in [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [3, 2, 6, 7]] {
        m.indices
            .extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|k| base + k));
    }
    m.ranges.push((first, 24, slot));
}

/// As `TS_Elevador.o3d` is: two posts in the doorway up to the roof, a bolt on one, the
/// platform on the floor between them and a rail on it.
fn one_mesh_lift() -> MeshData {
    let mut m = MeshData::default();
    piece(
        &mut m,
        Vec3::new(0.44, -1.21, 0.47),
        Vec3::new(0.65, -1.1, 2.45),
        0,
    );
    piece(
        &mut m,
        Vec3::new(0.44, 0.0, 0.47),
        Vec3::new(0.65, 0.1, 2.45),
        0,
    );
    piece(
        &mut m,
        Vec3::new(0.65, -1.18, 1.05),
        Vec3::new(0.667, -1.12, 1.1),
        0,
    );
    piece(
        &mut m,
        Vec3::new(0.48, -1.09, 0.365),
        Vec3::new(1.2, -0.03, 0.46),
        1,
    );
    piece(
        &mut m,
        Vec3::new(0.45, -0.12, 0.71),
        Vec3::new(1.06, -0.07, 1.07),
        1,
    );
    m
}

#[test]
fn the_platform_moves_and_the_posts_stand() {
    let m = one_mesh_lift();
    let tris = moving_triangles(&m).expect("split");
    // 8 triangles a piece: posts, bolt still; platform, rail moving
    let per: Vec<bool> = tris.chunks(8).map(|c| c[0]).collect();
    assert_eq!(per, [false, false, false, true, true]);
    let moving = triangles_of(&m, &tris);
    assert_eq!(moving.indices.len(), 2 * 24);
    assert_eq!(
        moving.ranges,
        vec![(0, 24, 1), (24, 24, 1)],
        "the moving part keeps its materials"
    );
}

#[test]
fn a_lift_of_one_piece_moves_whole() {
    let mut m = MeshData::default();
    piece(
        &mut m,
        Vec3::new(0.5, -1.0, 0.4),
        Vec3::new(1.2, 0.0, 0.45),
        0,
    );
    assert_eq!(moving_triangles(&m), None);
}

#[test]
fn the_bus_keeps_the_posts_and_gets_the_platform_as_a_mesh_of_its_own() {
    let mut meshes = vec![(0usize, MeshData::default()), (3usize, one_mesh_lift())];
    let s = split_lift(&mut meshes, &[3], |m| m.0, |m| &mut m.1).expect("moved");
    assert_eq!(meshes.len(), 3);
    assert_eq!(s.moving, vec![2]);
    assert_eq!(meshes[2].0, 3, "the same model mesh");
    assert_eq!(
        meshes[1].1.indices.len(),
        3 * 24,
        "the posts and the bolt stay"
    );
    assert!(
        (s.inner - 0.45).abs() < 1e-5 && (s.bottom - 0.365).abs() < 1e-5,
        "{s:?}"
    );
    // out past the bus side (1.22 from the middle), then down to the road
    let out = shift(1.0, 1.22, s.inner, s.bottom, 1.0, 0.0);
    assert!(s.inner + out.x > 1.22 && out.z == 0.0);
    let halfway = shift(1.0, 1.22, s.inner, s.bottom, 0.25, 0.0);
    assert!(
        (halfway.x - out.x * 0.15625).abs() < 1e-5,
        "eased mesh travel"
    );
    let down = shift(1.0, 1.22, s.inner, s.bottom, 1.0, 1.0);
    assert!((down.z + 0.365).abs() < 1e-5);
    assert_eq!(shift(-1.0, 1.22, s.inner, s.bottom, 0.0, 0.0), Vec3::ZERO);
    // a wheelchair stands on the platform's floor, not on its rail
    let deck = s.deck.expect("a deck");
    assert!(
        (deck.x - 0.84).abs() < 1e-4 && (deck.y + 0.56).abs() < 1e-4,
        "{deck:?}"
    );
    assert!((deck.z - 0.46).abs() < 1e-5);
}

/// An animated lift's platform is where its animations have it now, of the layout shown;
/// an invisible pivot is none of it.
#[test]
fn the_deck_of_an_animated_lift_follows_its_animation() {
    use glam::Mat4;
    let plate = vec![
        Vec3::new(0.8, -0.5, 0.6),
        Vec3::new(1.4, -0.5, 0.6),
        Vec3::new(0.8, 0.5, 0.6),
        Vec3::new(1.4, 0.5, 0.6),
        // its rail
        Vec3::new(1.4, 0.5, 1.5),
    ];
    let other = vec![Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.5, 3.0, 0.0)];
    let points = LiftPoints {
        meshes: vec![(2, plate), (5, other)],
    };
    let mut t = vec![Mat4::IDENTITY; 6];
    let only = |k: usize| k == 2;
    let rest = deck_now(&points, &t, only).unwrap();
    assert!((rest - Vec3::new(1.1, 0.0, 0.6)).length() < 1e-5, "{rest}");
    // out by 0.3 and down to the road
    t[2] = Mat4::from_translation(Vec3::new(0.3, 0.0, -0.6));
    let down = deck_now(&points, &t, only).unwrap();
    assert!((down - Vec3::new(1.4, 0.0, 0.0)).length() < 1e-5, "{down}");
    assert!(deck_now(&points, &t, |_| false).is_none(), "nothing shown");
    assert!(invisible(&["invisivel.png"]) && !invisible(&["elevador1.png", "invisivel.png"]));
}

/// A variable that raises the platform at its end is upside down; one that lowers it, or
/// moves only what is no part of it, is not.
#[test]
fn a_platform_raised_by_its_variable_is_upside_down() {
    use glam::Mat4;
    let plate = vec![
        Vec3::new(0.8, -0.5, 0.3),
        Vec3::new(1.4, -0.5, 0.3),
        Vec3::new(1.1, 0.5, 0.3),
    ];
    let points = LiftPoints {
        meshes: vec![(0, plate)],
    };
    let rest = vec![Mat4::IDENTITY; 2];
    let up = vec![
        Mat4::from_translation(Vec3::new(-0.6, 0.0, 0.6)),
        Mat4::IDENTITY,
    ];
    let down = vec![
        Mat4::from_translation(Vec3::new(0.3, 0.0, -0.3)),
        Mat4::IDENTITY,
    ];
    let other = vec![Mat4::IDENTITY, Mat4::from_translation(Vec3::Z)];
    assert!(rises(&points, &rest, &up));
    assert!(!rises(&points, &rest, &down));
    assert!(!rises(&points, &rest, &other), "the platform did not move");
}
