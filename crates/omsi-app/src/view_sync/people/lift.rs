//! RotaSim: the wheelchair lift of the player's bus, drawn (where it is, how far out and how
//! far down is omsi-sim's `people::lift`).
//!
//! The platform is made here, not read from a file: a dark metal deck with low yellow side
//! guards and a roll-stop at its outer edge, and yellow handrails that rise once it is out.
//! It follows the section of the bus its door is in, as the people inside do. A bus whose
//! own model has a lift that is there to be seen (its platform meshes shown and moved by
//! RotaSim's lift, its scripts, or `RotaSim_Lift_Out`: `Lift::own_shown`) draws its own:
//! then nothing is drawn here. A lift found by name alone - a variable no shown mesh
//! reads, meshes of another layout hidden - is no platform, and this generic one is
//! drawn in its place, so every bus has a working lift. Timetable buses draw this one
//! while a wheelchair rider's ramp runs (`PeopleSim::ai_lifts`), their own lift meshes
//! not being driven.

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{AlphaMode, Renderer, Scene};
use omsi_sim::VehicleInstance;
use omsi_sim::people::cabin::{Cabin, DrawnBus};
use omsi_sim::people::lift::{Lift, PLATFORM_ALONG, PLATFORM_OUT};
use omsi_sim::people::lift_anim::LiftKind;

/// Deck thickness, side guard and roll-stop height, handrail height (m).
const DECK: f32 = 0.05;
const GUARD: f32 = 0.08;
const ROLL_STOP: f32 = 0.12;
/// The outer flap's length as a ramp (m), the warning lamp's amber.
const FLAP: f32 = 0.3;
const AMBER: [f32; 4] = [1.0, 0.55, 0.05, 1.0];
const RAIL: f32 = 0.9;
/// Steel and safety yellow.
const STEEL: [f32; 4] = [0.33, 0.34, 0.36, 1.0];
const YELLOW: [f32; 4] = [0.95, 0.74, 0.08, 1.0];

/// The lift's two instances: the platform, and its handrails (scaled up from the deck as it
/// comes out).
pub(crate) struct LiftDrawn {
    deck: usize,
    rails: usize,
    flap: usize,
    arms: usize,
    steps: usize,
    lamp: usize,
    shown: bool,
}

/// A box from `lo` to `hi` into `m`, drawn with material slot `slot`.
pub(crate) fn add_box(m: &mut MeshData, lo: Vec3, hi: Vec3, slot: u32) {
    let first = m.indices.len() as u32;
    let faces: [(Vec3, [Vec3; 4]); 6] = [
        (
            Vec3::X,
            [
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(hi.x, hi.y, lo.z),
                Vec3::new(hi.x, hi.y, hi.z),
                Vec3::new(hi.x, lo.y, hi.z),
            ],
        ),
        (
            -Vec3::X,
            [
                Vec3::new(lo.x, hi.y, lo.z),
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(lo.x, hi.y, hi.z),
            ],
        ),
        (
            Vec3::Y,
            [
                Vec3::new(hi.x, hi.y, lo.z),
                Vec3::new(lo.x, hi.y, lo.z),
                Vec3::new(lo.x, hi.y, hi.z),
                Vec3::new(hi.x, hi.y, hi.z),
            ],
        ),
        (
            -Vec3::Y,
            [
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(hi.x, lo.y, hi.z),
                Vec3::new(lo.x, lo.y, hi.z),
            ],
        ),
        (
            Vec3::Z,
            [
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(hi.x, lo.y, hi.z),
                Vec3::new(hi.x, hi.y, hi.z),
                Vec3::new(lo.x, hi.y, hi.z),
            ],
        ),
        (
            -Vec3::Z,
            [
                Vec3::new(lo.x, hi.y, lo.z),
                Vec3::new(hi.x, hi.y, lo.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(lo.x, lo.y, lo.z),
            ],
        ),
    ];
    for (n, quad) in faces {
        let base = m.positions.len() as u32;
        m.positions.extend(quad);
        m.normals.extend([n; 4]);
        m.uvs.extend([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]);
        m.indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
    }
    let count = m.indices.len() as u32 - first;
    match m.ranges.last_mut() {
        Some(r) if r.2 == slot && r.0 + r.1 == first => r.1 += count,
        _ => m.ranges.push((first, count, slot)),
    }
}

/// The platform (frame: the middle of its top at the origin, x out from the bus side, z up):
/// the deck (slot 0), then the side guards and the roll-stop (slot 1).
pub(crate) fn deck_mesh() -> MeshData {
    let (x, y) = (PLATFORM_OUT * 0.5, PLATFORM_ALONG * 0.5);
    let mut m = MeshData::default();
    add_box(&mut m, Vec3::new(-x, -y, -DECK), Vec3::new(x, y, 0.0), 0);
    for s in [-1.0, 1.0] {
        let (a, b) = (s * (y - 0.03), s * y);
        add_box(
            &mut m,
            Vec3::new(-x, a.min(b), 0.0),
            Vec3::new(x, a.max(b), GUARD),
            1,
        );
    }
    m
}

/// The outer flap, hinged at the deck's outer edge (the origin): shut it stands up
/// as the roll-stop locking the chair, open it lies out as a little ramp to the kerb.
pub(crate) fn flap_mesh() -> MeshData {
    let y = PLATFORM_ALONG * 0.5;
    let mut m = MeshData::default();
    add_box(
        &mut m,
        Vec3::new(0.0, -y, -0.03),
        Vec3::new(FLAP, y, 0.0),
        0,
    );
    add_box(
        &mut m,
        Vec3::new(FLAP - 0.04, -y, 0.0),
        Vec3::new(FLAP, y, 0.04),
        0,
    );
    m
}

/// The parallel arms / carriage sides under the deck's edges, and the lift's frame
/// back to the bus: the mechanism the platform hangs on.
pub(crate) fn arms_mesh() -> MeshData {
    let (x, y) = (PLATFORM_OUT * 0.5, PLATFORM_ALONG * 0.5);
    let mut m = MeshData::default();
    for s in [-1.0f32, 1.0] {
        let yy = s * (y + 0.03);
        add_box(
            &mut m,
            Vec3::new(-x - 0.25, yy - 0.025, -0.28),
            Vec3::new(x, yy + 0.025, -0.06),
            0,
        );
        add_box(
            &mut m,
            Vec3::new(x - 0.06, yy - 0.025, -0.28),
            Vec3::new(x, yy + 0.025, 0.0),
            0,
        );
    }
    m
}

/// The Brazilian stair-platform's two steps under the deck, aligning into it.
pub(crate) fn steps_mesh() -> MeshData {
    let y = PLATFORM_ALONG * 0.5;
    let mut m = MeshData::default();
    add_box(
        &mut m,
        Vec3::new(-0.55, -y, -0.36),
        Vec3::new(-0.05, y, -0.3),
        0,
    );
    add_box(
        &mut m,
        Vec3::new(-0.05, -y, -0.18),
        Vec3::new(0.45, y, -0.12),
        0,
    );
    m
}

/// The amber warning lamp at the deck's inner edge, blinking while it travels.
pub(crate) fn lamp_mesh() -> MeshData {
    let mut m = MeshData::default();
    add_box(
        &mut m,
        Vec3::new(-PLATFORM_OUT * 0.5, -0.06, 0.0),
        Vec3::new(-PLATFORM_OUT * 0.5 + 0.08, 0.06, 0.09),
        0,
    );
    m
}

/// The handrails, one each side: two posts and a bar, from the deck up (slot 0).
pub(crate) fn rails_mesh() -> MeshData {
    let (x, y) = (PLATFORM_OUT * 0.5, PLATFORM_ALONG * 0.5);
    let (near, far, w) = (-x + 0.08, x - 0.15, 0.035);
    let mut m = MeshData::default();
    for s in [-1.0f32, 1.0] {
        let yy = s * (y - 0.05);
        let (y0, y1) = (yy - w * 0.5, yy + w * 0.5);
        for px in [near, far] {
            add_box(
                &mut m,
                Vec3::new(px - w * 0.5, y0, 0.0),
                Vec3::new(px + w * 0.5, y1, RAIL),
                0,
            );
        }
        add_box(
            &mut m,
            Vec3::new(near - w * 0.5, y0, RAIL - w),
            Vec3::new(far + w * 0.5, y1, RAIL),
            0,
        );
    }
    m
}

/// How far up the handrails stand (0 .. 1): they rise over the last part of the way out.
pub(crate) fn rails_up(lift: &Lift) -> f32 {
    ((lift.out - 0.7) / 0.3).clamp(0.0, 1.0)
}

impl LiftDrawn {
    fn new(renderer: &Renderer, scene: &mut Scene) -> LiftDrawn {
        let steel = renderer.add_material(scene, None, AlphaMode::Opaque, STEEL, false);
        let yellow = renderer.add_material(scene, None, AlphaMode::Opaque, YELLOW, false);
        let amber = renderer.add_material(scene, None, AlphaMode::Opaque, AMBER, false);
        let deck = renderer.add_mesh(scene, &deck_mesh());
        let rails = renderer.add_mesh(scene, &rails_mesh());
        let flap = renderer.add_mesh(scene, &flap_mesh());
        let arms = renderer.add_mesh(scene, &arms_mesh());
        let steps = renderer.add_mesh(scene, &steps_mesh());
        let lamp = renderer.add_mesh(scene, &lamp_mesh());
        LiftDrawn {
            deck: renderer.add_instance(
                scene,
                deck,
                DVec3::ZERO,
                Mat4::IDENTITY,
                vec![steel, yellow],
            ),
            rails: renderer.add_instance(scene, rails, DVec3::ZERO, Mat4::IDENTITY, vec![yellow]),
            flap: renderer.add_instance(scene, flap, DVec3::ZERO, Mat4::IDENTITY, vec![yellow]),
            arms: renderer.add_instance(scene, arms, DVec3::ZERO, Mat4::IDENTITY, vec![steel]),
            steps: renderer.add_instance(scene, steps, DVec3::ZERO, Mat4::IDENTITY, vec![steel]),
            lamp: renderer.add_instance(scene, lamp, DVec3::ZERO, Mat4::IDENTITY, vec![amber]),
            shown: true,
        }
    }

    fn show(&mut self, renderer: &Renderer, scene: &mut Scene, on: [bool; 6]) {
        for (inst, on) in [
            self.deck, self.rails, self.flap, self.arms, self.steps, self.lamp,
        ]
        .into_iter()
        .zip(on)
        {
            renderer.set_params(scene, inst, &[], on, &[]);
        }
        self.shown = on[0];
    }
}

/// The lift this frame: drawn where it is on bus `bus` (its cabin `cabin`), hidden while
/// stowed, while the bus draws its own working platform (`own_shown`, the player's bus;
/// a timetable bus's own meshes are not driven, so its generic platform always draws),
/// or with none.
pub(crate) fn sync(
    drawn: &mut Option<LiftDrawn>,
    lift: Option<&Lift>,
    cabin: Option<&Cabin>,
    renderer: &Renderer,
    scene: &mut Scene,
    bus: &VehicleInstance,
    own_shown: bool,
    warn: bool,
) {
    let (Some(lift), Some(cabin)) = (lift, cabin) else {
        hide(drawn, renderer, scene);
        return;
    };
    if lift.stowed() || own_shown {
        hide(drawn, renderer, scene);
        return;
    }
    let d = drawn.get_or_insert_with(|| LiftDrawn::new(renderer, scene));
    let top = lift.platform_top();
    let section = DrawnBus::of(bus, cabin);
    let at = section.world(top);
    let rot = section.tilt_at(top)
        * Mat4::from_rotation_z((-section.heading_at(top)).to_radians() as f32)
        // (the meshes point out of the right side; turned round for a lift on the left)
        * Mat4::from_rotation_z(if lift.side < 0.0 { std::f32::consts::PI } else { 0.0 });
    // the mechanism by kind: one stowed upright swings down to horizontal as it
    // unfolds (dobravel, paralelo, geladeira), the stair's steps align under the
    // deck, the cassette's carriage and the parallel arms hang below it, the flap
    // lies out as a ramp at the kerb and stands up locking the chair, the handrails
    // swing up instead of stretching, and the amber lamp blinks while it travels
    let swing = if lift.kind.swings() {
        (1.0 - lift.out) * 1.35
    } else if lift.kind == LiftKind::Rampa {
        (1.0 - lift.low) * 0.5
    } else {
        0.0
    };
    let deck_rot = rot * Mat4::from_rotation_y(swing);
    let up = rails_up(lift);
    let blink = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.subsec_millis())
        < 500;
    d.show(
        renderer,
        scene,
        [
            true,
            up > 0.01,
            true,
            lift.kind != LiftKind::Escada,
            lift.kind == LiftKind::Escada && lift.out < 0.98,
            warn && lift.moving && blink,
        ],
    );
    renderer.set_transform(scene, d.deck, at, deck_rot);
    renderer.set_transform(
        scene,
        d.rails,
        at,
        deck_rot * Mat4::from_rotation_x((1.0 - up) * 1.35),
    );
    renderer.set_transform(
        scene,
        d.flap,
        at,
        deck_rot
            * Mat4::from_translation(Vec3::new(PLATFORM_OUT * 0.5, 0.0, 0.0))
            * Mat4::from_rotation_y(-(1.0 - lift.flap) * 1.45),
    );
    renderer.set_transform(scene, d.arms, at, rot);
    renderer.set_transform(
        scene,
        d.steps,
        at,
        rot * Mat4::from_translation(Vec3::new(0.0, 0.0, -(1.0 - lift.out) * 0.1)),
    );
    renderer.set_transform(scene, d.lamp, at, deck_rot);
    // (out in the daylight, not lit by the saloon's lamps)
    for inst in [d.deck, d.rails, d.flap, d.arms, d.steps, d.lamp] {
        renderer.set_interior(scene, inst, 0.0);
    }
}

/// The lift out of the picture (kept for when it comes out again).
pub(crate) fn hide(drawn: &mut Option<LiftDrawn>, renderer: &Renderer, scene: &mut Scene) {
    if let Some(d) = drawn.as_mut().filter(|d| d.shown) {
        d.show(renderer, scene, [false; 6]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every index within the vertices, every triangle in one material range, in order.
    fn well_made(m: &MeshData, slots: u32) {
        assert_eq!(m.positions.len(), m.normals.len());
        assert_eq!(m.positions.len(), m.uvs.len());
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
        let mut next = 0;
        for &(first, count, slot) in &m.ranges {
            assert_eq!(first, next, "ranges back to back");
            assert!(slot < slots);
            next += count;
        }
        assert_eq!(next as usize, m.indices.len(), "every triangle drawn");
    }

    fn bounds(m: &MeshData) -> (Vec3, Vec3) {
        m.positions
            .iter()
            .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
                (lo.min(*p), hi.max(*p))
            })
    }

    #[test]
    fn the_platform_is_a_deck_the_lift_s_size_with_its_guards_on_top() {
        let deck = deck_mesh();
        well_made(&deck, 2);
        assert_eq!(deck.ranges.len(), 2, "steel, then yellow");
        let (lo, hi) = bounds(&deck);
        assert!((hi.x - lo.x - PLATFORM_OUT).abs() < 1e-5);
        assert!((hi.y - lo.y - PLATFORM_ALONG).abs() < 1e-5);
        assert!((lo.z + DECK).abs() < 1e-5 && (hi.z - GUARD).abs() < 1e-5);
        let rails = rails_mesh();
        well_made(&rails, 1);
        let (lo, hi) = bounds(&rails);
        assert!(lo.z.abs() < 1e-5 && (hi.z - RAIL).abs() < 1e-5);
        assert!(lo.x > -PLATFORM_OUT * 0.5 && hi.x < PLATFORM_OUT * 0.5);
    }

    #[test]
    fn the_mechanism_meshes_are_well_made() {
        for m in [flap_mesh(), arms_mesh(), steps_mesh(), lamp_mesh()] {
            well_made(&m, 1);
        }
        let (lo, hi) = bounds(&flap_mesh());
        assert!(
            lo.x.abs() < 1e-5 && (hi.x - FLAP).abs() < 1e-5,
            "hinged at the edge"
        );
        let _ = ROLL_STOP;
    }

    #[test]
    fn the_handrails_rise_over_the_last_of_the_way_out() {
        let mut l = Lift {
            cabin: 0,
            at: Vec3::new(1.2, 0.0, 0.35),
            point: Some(0),
            side: 1.0,
            half: 1.25,
            door: 1,
            out: 0.0,
            low: 0.0,
            goal: Default::default(),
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
        assert_eq!(rails_up(&l), 0.0);
        l.out = 0.5;
        assert_eq!(rails_up(&l), 0.0);
        l.out = 0.85;
        assert!((rails_up(&l) - 0.5).abs() < 1e-5);
        l.out = 1.0;
        assert_eq!(rails_up(&l), 1.0);
    }
}
