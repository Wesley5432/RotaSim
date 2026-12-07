//! RotaSim: the wheelchair under a passenger in a wheelchair, taken from the player's bus
//! when its model has one (`omsi_sim::people::own_lift`): the Caio Apache VIP IV's
//! `interior_cadeira1.o3d` and its wheels, put together as the bus shows them at rest, with
//! the bus's own textures.
//!
//! A bus without one draws its riders seated as before.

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
        self.hide_rest(renderer, scene);
        self.pool.clear();
        self.source = None;
        let own = omsi_sim::people::own_lift::cached(path, &bus.ty.model);
        if own.chair.is_empty() {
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
        if let Some(mesh) = chair_mesh(&parts) {
            log::info!("RotaSim: the bus's own wheelchair ({} meshes) under its riders", parts.len());
            self.source = Some((renderer.add_mesh(scene, &mesh), mats));
        }
    }

    /// Before the riders are placed.
    pub(crate) fn begin(&mut self) {
        self.used = 0;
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

    /// After the riders: the chairs nobody sits in out of the picture.
    pub(crate) fn end(&mut self, renderer: &Renderer, scene: &mut Scene) {
        self.hide_rest(renderer, scene);
    }

    fn hide_rest(&mut self, renderer: &Renderer, scene: &mut Scene) {
        for &inst in self.pool.iter().take(self.shown).skip(self.used) {
            renderer.set_params(scene, inst, &[], false, &[]);
        }
        self.shown = self.used;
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
}
