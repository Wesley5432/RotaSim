//! RotaSim: the wheelchair lift of the player's bus, drawn (where it is, how far out and how
//! far down is omsi-sim's `people::lift`).
//!
//! The platform is made here, not read from a file: a dark metal deck with low yellow side
//! guards and a roll-stop at its outer edge, and yellow handrails that rise once it is out.
//! It follows the section of the bus its door is in, as the people inside do. A bus whose
//! own model has a lift (it names `RotaSim_Lift_Out`, which its script or its animations
//! read, or it has lift meshes of its own: `omsi_sim::people::own_lift`) draws its own: then
//! nothing is drawn here.

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{AlphaMode, Renderer, Scene};
use omsi_sim::VehicleInstance;
use omsi_sim::people::cabin::{Cabin, DrawnBus};
use omsi_sim::people::lift::{Lift, PLATFORM_ALONG, PLATFORM_OUT};

/// Deck thickness, side guard and roll-stop height, handrail height (m).
const DECK: f32 = 0.05;
const GUARD: f32 = 0.08;
const ROLL_STOP: f32 = 0.12;
const RAIL: f32 = 0.9;
/// Steel and safety yellow.
const STEEL: [f32; 4] = [0.33, 0.34, 0.36, 1.0];
const YELLOW: [f32; 4] = [0.95, 0.74, 0.08, 1.0];

/// The lift's two instances: the platform, and its handrails (scaled up from the deck as it
/// comes out).
pub(crate) struct LiftDrawn {
    deck: usize,
    rails: usize,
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
    add_box(
        &mut m,
        Vec3::new(x - 0.03, -y, 0.0),
        Vec3::new(x, y, ROLL_STOP),
        1,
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
    omsi_sim::people::lift::smooth_progress((lift.out - 0.7) / 0.3)
}

/// Whether the bus's own model has a lift: then it draws that one.
pub(crate) fn bus_has_own(bus: &VehicleInstance) -> bool {
    bus.var("RotaSim_Lift_Out").is_some()
        || omsi_sim::people::own_lift::cached(&bus.ty.model.path, &bus.ty.model).has_lift()
}

impl LiftDrawn {
    fn new(renderer: &Renderer, scene: &mut Scene) -> LiftDrawn {
        let steel = renderer.add_material(scene, None, AlphaMode::Opaque, STEEL, false);
        let yellow = renderer.add_material(scene, None, AlphaMode::Opaque, YELLOW, false);
        let deck = renderer.add_mesh(scene, &deck_mesh());
        let rails = renderer.add_mesh(scene, &rails_mesh());
        LiftDrawn {
            deck: renderer.add_instance(
                scene,
                deck,
                DVec3::ZERO,
                Mat4::IDENTITY,
                vec![steel, yellow],
            ),
            rails: renderer.add_instance(scene, rails, DVec3::ZERO, Mat4::IDENTITY, vec![yellow]),
            shown: true,
        }
    }

    fn show(&mut self, renderer: &Renderer, scene: &mut Scene, on: [bool; 2]) {
        for (inst, on) in [self.deck, self.rails].into_iter().zip(on) {
            renderer.set_params(scene, inst, &[], on, &[]);
        }
        self.shown = on[0];
    }
}

/// The lift this frame: drawn where it is on bus `bus` (the player's, its cabin `cabin`),
/// hidden while stowed, while the bus draws its own, or with none.
pub(crate) fn sync(
    drawn: &mut Option<LiftDrawn>,
    lift: Option<&Lift>,
    cabin: Option<&Cabin>,
    renderer: &Renderer,
    scene: &mut Scene,
    bus: &VehicleInstance,
) {
    let (Some(lift), Some(cabin)) = (lift, cabin) else {
        hide(drawn, renderer, scene);
        return;
    };
    if lift.stowed() || bus_has_own(bus) {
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
    let up = rails_up(lift);
    d.show(renderer, scene, [true, up > 0.01]);
    renderer.set_transform(scene, d.deck, at, rot);
    renderer.set_transform(
        scene,
        d.rails,
        at,
        rot * Mat4::from_scale(Vec3::new(1.0, 1.0, up.max(0.01))),
    );
    // (out in the daylight, not lit by the saloon's lamps)
    renderer.set_interior(scene, d.deck, 0.0);
    renderer.set_interior(scene, d.rails, 0.0);
}

/// The lift out of the picture (kept for when it comes out again).
pub(crate) fn hide(drawn: &mut Option<LiftDrawn>, renderer: &Renderer, scene: &mut Scene) {
    if let Some(d) = drawn.as_mut().filter(|d| d.shown) {
        d.show(renderer, scene, [false; 2]);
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
        assert!((lo.z + DECK).abs() < 1e-5 && (hi.z - ROLL_STOP).abs() < 1e-5);
        let rails = rails_mesh();
        well_made(&rails, 1);
        let (lo, hi) = bounds(&rails);
        assert!(lo.z.abs() < 1e-5 && (hi.z - RAIL).abs() < 1e-5);
        assert!(lo.x > -PLATFORM_OUT * 0.5 && hi.x < PLATFORM_OUT * 0.5);
    }

    #[test]
    fn the_handrails_rise_over_the_last_of_the_way_out() {
        let mut l = Lift {
            cabin: 0,
            at: Vec3::new(1.2, 0.0, 0.35),
            point: 0,
            side: 1.0,
            half: 1.25,
            door: 1,
            out: 0.0,
            low: 0.0,
            goal: Default::default(),
            warned: false,
            rolling: false,
            door_shut: false,
            own_driven: false,
            mirrored: false,
            deck: None,
            ramp: false,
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
