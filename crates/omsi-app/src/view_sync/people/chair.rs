//! RotaSim: the wheelchair under a passenger in a wheelchair, taken from the player's bus
//! when its model has one (`omsi_sim::people::own_lift`): the Caio Apache VIP IV's
//! `interior_cadeira1.o3d` and its wheels, put together as the bus shows them at rest, with
//! the bus's own textures.
//!
//! A bus without one (most mods) gets RotaSim's own (`made_chair`): a plain wheelchair of
//! the usual size, so that its riders do not sit on thin air.

use std::path::PathBuf;

use glam::{DVec3, Mat4, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{MaterialId, Renderer, Scene};
use omsi_scene::VehicleRender;
use omsi_sim::VehicleInstance;

/// The bus's wheelchair as one mesh, and one instance of it per rider shown.
#[derive(Default)]
pub(crate) struct Chairs {
    /// The model the chair was taken from, and the chair (None: that bus has none).
    made_for: Option<PathBuf>,
    source: Option<(omsi_render::MeshId, Vec<MaterialId>)>,
    /// The instances, the first `used` placed this frame, the rest hidden.
    pool: Vec<usize>,
    used: usize,
    shown: usize,
    /// RotaSim: the belt of a rider in the wheelchair space (with the space's backrest on a
    /// bus whose model has no lift of its own), and its instances.
    belt: Option<(omsi_render::MeshId, Vec<MaterialId>)>,
    belts: Vec<usize>,
    belts_used: usize,
    belts_shown: usize,
}

/// The parts of a chair (each its mesh, its pose in the bus, its number of materials) as
/// one mesh standing on the origin, facing +y, its materials one after the other.
///
/// Which way it faces: from its biggest part (the drive wheels, the frame) to its smallest
/// (the castors at the front), along the nearer of the bus's axes.
pub(crate) fn chair_mesh(parts: &[(&MeshData, Mat4, u32)]) -> Option<MeshData> {
    let mut out = MeshData::default();
    let mut slot_base = 0;
    // each part's horizontal middle and size, posed
    let mut spots: Vec<(Vec3, f32)> = Vec::new();
    for &(m, pose, slots) in parts {
        if m.positions.is_empty() || m.indices.is_empty() {
            slot_base += slots;
            continue;
        }
        let base = out.positions.len() as u32;
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for &p in &m.positions {
            let q = pose.transform_point3(p);
            lo = lo.min(q);
            hi = hi.max(q);
            out.positions.push(q);
        }
        out.normals.extend(m.normals.iter().map(|&n| pose.transform_vector3(n).normalize_or_zero()));
        out.uvs.extend_from_slice(&m.uvs);
        out.uvs.resize(out.positions.len(), glam::Vec2::ZERO);
        out.normals.resize(out.positions.len(), Vec3::Z);
        let first = out.indices.len() as u32;
        out.indices.extend(m.indices.iter().map(|&i| base + i));
        out.ranges.extend(m.ranges.iter().map(|&(f, c, s)| (first + f, c, slot_base + s)));
        slot_base += slots;
        spots.push(((lo + hi) * 0.5, (hi - lo).length()));
    }
    if out.positions.is_empty() {
        return None;
    }
    let (lo, hi) = out
        .positions
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let foot = Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z);
    let turn = Mat4::from_rotation_z(facing_turn(&spots));
    for p in &mut out.positions {
        *p = turn.transform_point3(*p - foot);
    }
    for n in &mut out.normals {
        *n = turn.transform_vector3(*n);
    }
    // (the order of the bus's ranges is kept: a part's slots stay its own)
    Some(out)
}

/// Tyres, the seat's and backrest's fabric, the frame (RotaSim's own chair).
const RUBBER: [f32; 4] = [0.04, 0.04, 0.045, 1.0];
const FABRIC: [f32; 4] = [0.07, 0.08, 0.14, 1.0];
const STEEL: [f32; 4] = [0.55, 0.56, 0.58, 1.0];

/// A wheel (a short many-sided prism about the x axis) of `radius` and `width` at `centre`.
fn add_wheel(m: &mut MeshData, centre: Vec3, radius: f32, width: f32, slot: u32) {
    const SIDES: u32 = 16;
    let first = m.indices.len() as u32;
    let rim = |k: u32| {
        let a = k as f32 / SIDES as f32 * std::f32::consts::TAU;
        (a.cos(), a.sin())
    };
    // the tread
    for k in 0..SIDES {
        let ((c0, s0), (c1, s1)) = (rim(k), rim(k + 1));
        let base = m.positions.len() as u32;
        for (c, s, x) in [(c0, s0, -0.5), (c1, s1, -0.5), (c1, s1, 0.5), (c0, s0, 0.5)] {
            m.positions.push(centre + Vec3::new(x * width, c * radius, s * radius));
            m.normals.push(Vec3::new(0.0, c, s));
            m.uvs.push(glam::Vec2::ZERO);
        }
        m.indices.extend([0, 2, 1, 0, 3, 2].map(|i| base + i));
    }
    // the two faces
    for side in [-0.5f32, 0.5] {
        let base = m.positions.len() as u32;
        m.positions.push(centre + Vec3::X * side * width);
        m.normals.push(Vec3::X * side.signum());
        m.uvs.push(glam::Vec2::ZERO);
        for k in 0..SIDES {
            let (c, s) = rim(k);
            m.positions.push(centre + Vec3::new(side * width, c * radius, s * radius));
            m.normals.push(Vec3::X * side.signum());
            m.uvs.push(glam::Vec2::ZERO);
        }
        for k in 0..SIDES {
            let (a, b) = (base + 1 + k, base + 1 + (k + 1) % SIDES);
            if side > 0.0 {
                m.indices.extend([base, a, b]);
            } else {
                m.indices.extend([base, b, a]);
            }
        }
    }
    let count = m.indices.len() as u32 - first;
    m.ranges.push((first, count, slot));
}

/// RotaSim's own wheelchair (standing on the origin, facing +y, its seat at the riders'
/// `WHEELCHAIR_SEAT`): the drive wheels and castors (slot 0), seat and backrest (1), the
/// frame, push handles and footrest (2).
pub(crate) fn made_chair() -> MeshData {
    use super::lift::add_box;
    let seat = omsi_sim::people::wheelchair::WHEELCHAIR_SEAT;
    let mut m = MeshData::default();
    for x in [-0.31f32, 0.31] {
        add_wheel(&mut m, Vec3::new(x, -0.08, 0.3), 0.3, 0.035, 0);
        add_wheel(&mut m, Vec3::new(x * 0.7, 0.3, 0.075), 0.075, 0.03, 0);
    }
    add_box(&mut m, Vec3::new(-0.23, -0.2, seat - 0.05), Vec3::new(0.23, 0.22, seat - 0.01), 1);
    add_box(&mut m, Vec3::new(-0.23, -0.26, seat), Vec3::new(0.23, -0.22, seat + 0.42), 1);
    let t = 0.012;
    for x in [-0.25f32, 0.25] {
        // the side rail under the seat, the back post up to the push handle, the front leg
        add_box(&mut m, Vec3::new(x - t, -0.26, seat - 0.07), Vec3::new(x + t, 0.3, seat - 0.05), 2);
        add_box(&mut m, Vec3::new(x - t, -0.27, 0.15), Vec3::new(x + t, -0.25, seat + 0.48), 2);
        add_box(&mut m, Vec3::new(x - t, -0.38, seat + 0.46), Vec3::new(x + t, -0.25, seat + 0.48), 2);
        add_box(&mut m, Vec3::new(x * 0.7 - t, 0.29, 0.15), Vec3::new(x * 0.7 + t, 0.31, seat - 0.05), 2);
        // the armrest
        add_box(&mut m, Vec3::new(x - 0.02, -0.18, seat + 0.2), Vec3::new(x + 0.02, 0.15, seat + 0.23), 2);
    }
    add_box(&mut m, Vec3::new(-0.2, 0.3, 0.12), Vec3::new(0.2, 0.42, 0.14), 2);
    m
}

/// Whether `m` (standing on the origin) is the size of a wheelchair: 0.4 .. 1.0 m across,
/// 0.5 .. 1.5 m long, 0.6 .. 1.6 m tall (with somebody modelled in it).
fn chair_sized(m: &MeshData) -> bool {
    let (lo, hi) = m
        .positions
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let s = hi - lo;
    (0.4..=1.0).contains(&s.x.min(s.y))
        && (0.5..=1.5).contains(&s.x.max(s.y))
        && (0.6..=1.6).contains(&s.z)
}

/// A strap from `a` to `b`, `width` wide and `thick` thick, its flat side facing +y or -y
/// (across a rider's chest or lap).
fn add_strap(m: &mut MeshData, a: Vec3, b: Vec3, width: f32, thick: f32, slot: u32) {
    let len = a.distance(b);
    if len < 1e-4 {
        return;
    }
    let mut s = MeshData::default();
    super::lift::add_box(
        &mut s,
        Vec3::new(-width * 0.5, -thick * 0.5, 0.0),
        Vec3::new(width * 0.5, thick * 0.5, len),
        slot,
    );
    let dir = (b - a) / len;
    let across = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let face = across.cross(dir);
    let to = Mat4::from_cols(across.extend(0.0), face.extend(0.0), dir.extend(0.0), a.extend(1.0));
    let base = m.positions.len() as u32;
    let first = m.indices.len() as u32;
    m.positions.extend(s.positions.iter().map(|&p| to.transform_point3(p)));
    m.normals.extend(s.normals.iter().map(|&n| to.transform_vector3(n)));
    m.uvs.extend_from_slice(&s.uvs);
    m.indices.extend(s.indices.iter().map(|&i| base + i));
    m.ranges.push((first, s.indices.len() as u32, slot));
}

/// The belt of a rider in the wheelchair space (the chair's frame: standing on the origin,
/// facing +y): across the chest from the right hip to the left shoulder, and across the lap
/// (slot 0). With `backrest`, the space's padded backrest behind the chair (slot 1) on its
/// post (slot 2): RotaSim's own space, in a bus that models none.
pub(crate) fn belt_mesh(backrest: bool) -> MeshData {
    let seat = omsi_sim::people::wheelchair::WHEELCHAIR_SEAT;
    let mut m = MeshData::default();
    add_strap(&mut m, Vec3::new(0.24, 0.16, seat + 0.1), Vec3::new(-0.2, 0.14, seat + 0.62), 0.05, 0.012, 0);
    add_strap(&mut m, Vec3::new(0.25, 0.2, seat + 0.14), Vec3::new(-0.25, 0.2, seat + 0.14), 0.05, 0.012, 0);
    if backrest {
        use super::lift::add_box;
        // (the board behind the push handles, padded, at the back's height; its post down
        // to the floor)
        add_box(&mut m, Vec3::new(-0.26, -0.52, seat + 0.1), Vec3::new(0.26, -0.44, seat + 0.78), 1);
        add_box(&mut m, Vec3::new(-0.03, -0.56, 0.0), Vec3::new(0.03, -0.52, seat + 0.7), 2);
        add_box(&mut m, Vec3::new(-0.15, -0.6, 0.0), Vec3::new(0.15, -0.5, 0.01), 2);
    }
    m
}

/// The belt's webbing, the backrest's padding, its post.
const WEBBING: [f32; 4] = [0.03, 0.03, 0.035, 1.0];
const PADDING: [f32; 4] = [0.32, 0.33, 0.36, 1.0];

/// The turn (about z, radians) that points a chair whose parts lie at `spots` (middle,
/// size) to +y.
pub(crate) fn facing_turn(spots: &[(Vec3, f32)]) -> f32 {
    let big = spots.iter().max_by(|a, b| a.1.total_cmp(&b.1));
    let small = spots.iter().min_by(|a, b| a.1.total_cmp(&b.1));
    let (Some(big), Some(small)) = (big, small) else {
        return 0.0;
    };
    let d = small.0 - big.0;
    if d.x.abs().max(d.y.abs()) < 0.05 {
        return 0.0;
    }
    // (the nearer axis: a chair stands square in its bay)
    let forward = if d.x.abs() > d.y.abs() {
        Vec3::X * d.x.signum()
    } else {
        Vec3::Y * d.y.signum()
    };
    // the angle that takes `forward` to +y
    forward.x.atan2(forward.y)
}

impl Chairs {
    /// The chair of bus `bus` (drawn as `render`) ready, made the first time it is driven.
    pub(crate) fn prepare(
        &mut self,
        renderer: &Renderer,
        scene: &mut Scene,
        bus: &VehicleInstance,
        render: &VehicleRender,
    ) {
        let path = &bus.ty.model.path;
        if self.made_for.as_ref() == Some(path) {
            return;
        }
        self.made_for = Some(path.clone());
        // (the riders of the bus before go out of the picture: their chair was that bus's)
        self.used = 0;
        self.belts_used = 0;
        self.hide_rest(renderer, scene);
        self.pool.clear();
        self.belts.clear();
        self.source = None;
        let own = omsi_sim::people::own_lift::cached(path, &bus.ty.model);
        // (a bus with a lift of its own has its own wheelchair space: only the belt)
        let belt_mats = [WEBBING, PADDING, STEEL]
            .map(|c| renderer.add_material(scene, None, omsi_render::AlphaMode::Opaque, c, false))
            .to_vec();
        self.belt = Some((renderer.add_mesh(scene, &belt_mesh(!own.has_lift())), belt_mats));
        let made = |renderer: &Renderer, scene: &mut Scene| {
            let mats = [RUBBER, FABRIC, STEEL]
                .map(|c| renderer.add_material(scene, None, omsi_render::AlphaMode::Opaque, c, false))
                .to_vec();
            Some((renderer.add_mesh(scene, &made_chair()), mats))
        };
        if own.chair.is_empty() {
            log::info!("RotaSim: the bus has no wheelchair of its own: RotaSim's under its riders");
            self.source = made(renderer, scene);
            return;
        }
        let rest = bus.rest_pose();
        let mut datas = Vec::new();
        let mut mats: Vec<MaterialId> = Vec::new();
        for &def in &own.chair {
            for (k, m) in bus.ty.meshes.iter().enumerate() {
                if m.def_index != def || !m.skin.is_empty() {
                    continue;
                }
                let (Some(data), Some(&inst)) = (bus.ty.mesh_data(k), render.instances.get(k)) else {
                    continue;
                };
                let Some(i) = scene.instances.get(inst) else { continue };
                let own_mats = i.materials.clone();
                let pose = rest.get(k).copied().unwrap_or(Mat4::IDENTITY);
                datas.push((data.into_owned(), pose, own_mats.len() as u32));
                mats.extend(own_mats);
            }
        }
        let parts: Vec<(&MeshData, Mat4, u32)> = datas.iter().map(|(d, p, n)| (d, *p, *n)).collect();
        match chair_mesh(&parts).filter(chair_sized) {
            Some(mesh) => {
                log::info!("RotaSim: the bus's own wheelchair ({} meshes) under its riders", parts.len());
                self.source = Some((renderer.add_mesh(scene, &mesh), mats));
            }
            // (its meshes not loaded, or what was taken for one no wheelchair - a seat, a
            // whole row: RotaSim's own, rather than a rider on thin air)
            None => {
                log::info!("RotaSim: the bus's wheelchair could not be used: RotaSim's under its riders");
                self.source = made(renderer, scene);
            }
        }
    }

    /// Before the riders are placed.
    pub(crate) fn begin(&mut self) {
        self.used = 0;
        self.belts_used = 0;
    }

    /// A chair under a rider standing at `at`, turned by `xf`, lit `lit` by the saloon.
    pub(crate) fn place(&mut self, renderer: &Renderer, scene: &mut Scene, at: DVec3, xf: Mat4, lit: f32) {
        let Some((mesh, mats)) = self.source.as_ref() else {
            return;
        };
        if self.used == self.pool.len() {
            self.pool.push(renderer.add_instance(scene, *mesh, at, xf, mats.clone()));
        }
        let inst = self.pool[self.used];
        self.used += 1;
        if self.used > self.shown {
            renderer.set_params(scene, inst, &[], true, &[]);
        }
        renderer.set_transform(scene, inst, at, xf);
        renderer.set_interior(scene, inst, lit);
    }

    /// The belt (and RotaSim's backrest) of a rider parked in the wheelchair space, with the
    /// chair placed just before (`place`).
    pub(crate) fn place_belt(&mut self, renderer: &Renderer, scene: &mut Scene, at: DVec3, xf: Mat4, lit: f32) {
        let Some((mesh, mats)) = self.belt.as_ref() else {
            return;
        };
        if self.belts_used == self.belts.len() {
            self.belts.push(renderer.add_instance(scene, *mesh, at, xf, mats.clone()));
        }
        let inst = self.belts[self.belts_used];
        self.belts_used += 1;
        if self.belts_used > self.belts_shown {
            renderer.set_params(scene, inst, &[], true, &[]);
        }
        renderer.set_transform(scene, inst, at, xf);
        renderer.set_interior(scene, inst, lit);
    }

    /// After the riders: the chairs nobody sits in out of the picture.
    pub(crate) fn end(&mut self, renderer: &Renderer, scene: &mut Scene) {
        self.hide_rest(renderer, scene);
    }

    fn hide_rest(&mut self, renderer: &Renderer, scene: &mut Scene) {
        for &inst in self.pool.iter().take(self.shown).skip(self.used) {
            renderer.set_params(scene, inst, &[], false, &[]);
        }
        self.shown = self.used;
        for &inst in self.belts.iter().take(self.belts_shown).skip(self.belts_used) {
            renderer.set_params(scene, inst, &[], false, &[]);
        }
        self.belts_shown = self.belts_used;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(at: Vec3, size: f32) -> MeshData {
        let h = size * 0.5;
        MeshData {
            positions: vec![at - Vec3::splat(h), at + Vec3::splat(h), at + Vec3::new(h, -h, h)],
            normals: vec![Vec3::Z; 3],
            uvs: vec![glam::Vec2::ZERO; 3],
            ranges: vec![(0, 3, 0)],
            indices: vec![0, 1, 2],
            ..Default::default()
        }
    }

    #[test]
    fn a_chair_faces_from_its_drive_wheels_to_its_castors() {
        // as in the VIP IV: the big wheels, the castor half a metre towards +x
        let spots = [(Vec3::new(2.14, -7.13, 0.0), 1.0), (Vec3::new(2.64, -7.4, 0.0), 0.3)];
        let turn = Mat4::from_rotation_z(facing_turn(&spots));
        assert!(turn.transform_vector3(Vec3::X).abs_diff_eq(Vec3::Y, 1e-5));
        let back = [(Vec3::ZERO, 1.0), (Vec3::new(0.0, -0.5, 0.0), 0.2)];
        let turn = Mat4::from_rotation_z(facing_turn(&back));
        assert!(turn.transform_vector3(-Vec3::Y).abs_diff_eq(Vec3::Y, 1e-5));
        assert_eq!(facing_turn(&[]), 0.0);
    }

    #[test]
    fn the_parts_are_posed_put_on_the_origin_and_their_materials_follow_one_another() {
        let frame = cube(Vec3::new(5.0, 2.0, 1.0), 0.8);
        let wheel = cube(Vec3::new(5.0, 2.0, 1.0), 0.2);
        let lift = Mat4::from_translation(Vec3::new(0.0, 0.5, 0.0));
        let m = chair_mesh(&[(&frame, Mat4::IDENTITY, 2), (&wheel, lift, 1)]).expect("a chair");
        assert_eq!(m.positions.len(), 6);
        assert_eq!(m.ranges, vec![(0, 3, 0), (3, 3, 2)], "the wheel's slot after the frame's two");
        assert_eq!(m.indices[3..], [3, 4, 5]);
        let lo = m.positions.iter().fold(Vec3::MAX, |a, p| a.min(*p));
        assert!(lo.z.abs() < 1e-5, "standing on the floor");
        assert!(chair_mesh(&[]).is_none());
    }

    #[test]
    fn only_a_wheelchair_sized_mesh_is_taken_for_the_buss_own_chair() {
        assert!(chair_sized(&made_chair()));
        // the VIP IV's chair: 1.1 long, 0.63 across, 1.03 tall
        let vip = MeshData {
            positions: vec![Vec3::ZERO, Vec3::new(0.63, 1.1, 1.03)],
            ..Default::default()
        };
        assert!(chair_sized(&vip));
        // a row of seats, a tiny knob
        let row = MeshData {
            positions: vec![Vec3::ZERO, Vec3::new(2.2, 0.6, 1.1)],
            ..Default::default()
        };
        assert!(!chair_sized(&row));
        let knob = MeshData {
            positions: vec![Vec3::ZERO, Vec3::splat(0.05)],
            ..Default::default()
        };
        assert!(!chair_sized(&knob));
    }

    #[test]
    fn the_belt_crosses_the_rider_and_the_backrest_stands_behind_the_chair() {
        for backrest in [false, true] {
            let m = belt_mesh(backrest);
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
            assert_eq!(m.normals.len(), m.positions.len());
            let covered: u32 = m.ranges.iter().map(|r| r.1).sum();
            assert_eq!(covered as usize, m.indices.len());
            assert_eq!(m.ranges.iter().any(|r| r.2 == 1), backrest);
        }
        let seat = omsi_sim::people::wheelchair::WHEELCHAIR_SEAT;
        let belt = belt_mesh(false);
        let hi = belt.positions.iter().fold(Vec3::MIN, |a, p| a.max(*p));
        assert!(hi.z > seat + 0.55 && hi.z < seat + 0.7, "up to the shoulder");
        // the backrest behind the chair's push handles (-0.38), the rider facing +y
        let board = belt_mesh(true);
        let back = board.positions.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!(back < -0.44);
    }

    #[test]
    fn rotasims_own_chair_stands_on_the_floor_its_seat_at_the_riders_height() {
        let m = made_chair();
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
        assert_eq!(m.normals.len(), m.positions.len());
        assert_eq!(m.uvs.len(), m.positions.len());
        let covered: u32 = m.ranges.iter().map(|r| r.1).sum();
        assert_eq!(covered as usize, m.indices.len());
        assert!(m.ranges.iter().all(|r| r.2 < 3));
        let lo = m.positions.iter().fold(Vec3::MAX, |a, p| a.min(*p));
        let hi = m.positions.iter().fold(Vec3::MIN, |a, p| a.max(*p));
        assert!(lo.z.abs() < 1e-4, "on the floor");
        assert!((hi.x - lo.x) < 0.75 && (hi.y - lo.y) < 1.0 && hi.z < 1.05);
    }
}
