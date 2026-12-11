//! RotaSim: a bus's own lift modelled as one mesh and animated by nothing (most Brazilian
//! mods' `TS_Elevador.o3d`), moved by RotaSim's lift (see `own_lift::OwnLift::moved`).
//!
//! Such a mesh holds the lift whole: the posts and handrails standing in the doorway up to
//! the roof, the control box, and the platform with its side rails, stowed in the doorway at
//! the floor. Moved whole, the posts would go out of the bus with the platform. So the mesh
//! is split as the bus is loaded: its parts (pieces of joined triangles) that rise well above
//! the floor stay, and so does whatever touches them (a bolt on a post, a handrail's foot);
//! the rest - the platform, its rails and handles - moves out of the door and down to the
//! kerb.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use glam::Vec3;
use omsi_geometry::MeshData;

/// A part rising more than this over the lift's lowest point (m) stands still: a post.
const STANDS_ABOVE: f32 = 0.75;
/// Parts nearer than this (m) touch.
const TOUCH: f32 = 0.002;

/// How a bus's own lift is moved: the meshes (indices into `VehicleType::meshes`) that move,
/// and how far: the inner edge of the platform (|x|, bus frame) and its lowest point.
#[derive(Debug, Clone, PartialEq)]
pub struct LiftSplit {
    pub moving: Vec<usize>,
    pub inner: f32,
    pub bottom: f32,
    /// The top of its platform where the model has it, the middle of its floor (bus frame):
    /// where a wheelchair stands on it (see `deck_of`).
    pub deck: Option<Vec3>,
}

/// How high over the moving part's lowest point (m) its floor may lie: the platform's deck
/// and its lip, not its rails and handles.
const DECK_DEPTH: f32 = 0.15;

/// The top of the platform of moving lift part `points` (bus frame): the middle, in plan, of
/// its lowest `DECK_DEPTH`, at the highest point of that.
pub fn deck_of(points: &[Vec3]) -> Option<Vec3> {
    let bottom = points.iter().map(|p| p.z).fold(f32::MAX, f32::min);
    let (lo, hi) = points
        .iter()
        .filter(|p| p.z <= bottom + DECK_DEPTH)
        .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
    (lo.x <= hi.x).then(|| Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, hi.z))
}

/// Which triangles of `m` move (see the module): None when the mesh has nothing standing
/// still, or nothing moving - it moves whole.
pub fn moving_triangles(m: &MeshData) -> Option<Vec<bool>> {
    let tris = m.indices.len() / 3;
    if tris == 0 {
        return None;
    }
    // the pieces: triangles joined by their corners (corners at one place are one, the seams
    // of the texture split them in the file)
    let key = |p: Vec3| {
        (
            (p.x * 1000.0).round() as i32,
            (p.y * 1000.0).round() as i32,
            (p.z * 1000.0).round() as i32,
        )
    };
    let mut at: HashMap<(i32, i32, i32), usize> = HashMap::new();
    let mut parent: Vec<usize> = Vec::new();
    fn root(parent: &mut [usize], mut a: usize) -> usize {
        while parent[a] != a {
            parent[a] = parent[parent[a]];
            a = parent[a];
        }
        a
    }
    let mut corner = |i: u32, parent: &mut Vec<usize>| {
        let p = m.positions.get(i as usize).copied().unwrap_or(Vec3::ZERO);
        *at.entry(key(p)).or_insert_with(|| {
            parent.push(parent.len());
            parent.len() - 1
        })
    };
    let mut tri_corner = Vec::with_capacity(tris);
    for t in m.indices.chunks_exact(3) {
        let c: Vec<usize> = t.iter().map(|&i| corner(i, &mut parent)).collect();
        for &o in &c[1..] {
            let (a, b) = (root(&mut parent, c[0]), root(&mut parent, o));
            parent[a] = b;
        }
        tri_corner.push(c[0]);
    }
    // each piece's box
    let mut piece_of: HashMap<usize, usize> = HashMap::new();
    let mut boxes: Vec<(Vec3, Vec3)> = Vec::new();
    let mut tri_piece = Vec::with_capacity(tris);
    for (t, idx) in m.indices.chunks_exact(3).enumerate() {
        let r = root(&mut parent, tri_corner[t]);
        let k = *piece_of.entry(r).or_insert_with(|| {
            boxes.push((Vec3::MAX, Vec3::MIN));
            boxes.len() - 1
        });
        for &i in idx {
            let p = m.positions.get(i as usize).copied().unwrap_or(Vec3::ZERO);
            boxes[k].0 = boxes[k].0.min(p);
            boxes[k].1 = boxes[k].1.max(p);
        }
        tri_piece.push(k);
    }
    let floor = boxes.iter().map(|b| b.0.z).fold(f32::MAX, f32::min);
    let mut still: Vec<bool> = boxes.iter().map(|b| b.1.z - floor > STANDS_ABOVE).collect();
    let touch = |a: &(Vec3, Vec3), b: &(Vec3, Vec3)| {
        (0..3).all(|i| a.0[i] < b.1[i] + TOUCH && b.0[i] < a.1[i] + TOUCH)
    };
    loop {
        let mut more = false;
        for k in 0..boxes.len() {
            if !still[k] && (0..boxes.len()).any(|j| still[j] && touch(&boxes[k], &boxes[j])) {
                still[k] = true;
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    if still.iter().all(|s| *s) || still.iter().all(|s| !*s) {
        return None;
    }
    Some(tri_piece.iter().map(|&k| !still[k]).collect())
}

/// The triangles of `m` that `keep` says (by triangle), its vertices all kept.
pub fn triangles_of(m: &MeshData, keep: &[bool]) -> MeshData {
    let mut out = m.clone();
    out.indices.clear();
    out.ranges.clear();
    for &(first, count, slot) in &m.ranges {
        let start = out.indices.len() as u32;
        for t in (first as usize / 3)..((first + count) as usize / 3) {
            if keep.get(t).copied().unwrap_or(false) {
                out.indices.extend_from_slice(&m.indices[t * 3..t * 3 + 3]);
            }
        }
        let n = out.indices.len() as u32 - start;
        if n > 0 {
            out.ranges.push((start, n, slot));
        }
    }
    out
}

/// Split the meshes of `meshes` (the bus's, as `VehicleType::meshes` holds them: each its
/// model mesh's index and its data) whose model mesh is in `moved` (`OwnLift::moved`): the
/// part standing still stays in place, the moving part is appended (a copy of the mesh with
/// those triangles). The meshes that move, and how far, are returned.
pub fn split_lift<M>(
    meshes: &mut Vec<M>,
    moved: &[usize],
    def_of: impl Fn(&M) -> usize,
    data_of: impl Fn(&mut M) -> &mut MeshData,
) -> Option<LiftSplit>
where
    M: Clone,
{
    let mut moving = Vec::new();
    let (mut inner, mut bottom) = (f32::MAX, f32::MAX);
    let mut points: Vec<Vec3> = Vec::new();
    for k in 0..meshes.len() {
        if !moved.contains(&def_of(&meshes[k])) {
            continue;
        }
        let data = data_of(&mut meshes[k]).clone();
        let at = match moving_triangles(&data) {
            Some(tris) => {
                let still: Vec<bool> = tris.iter().map(|m| !m).collect();
                *data_of(&mut meshes[k]) = triangles_of(&data, &still);
                let mut part = meshes[k].clone();
                *data_of(&mut part) = triangles_of(&data, &tris);
                meshes.push(part);
                meshes.len() - 1
            }
            None => k,
        };
        let part = data_of(&mut meshes[at]);
        for &i in &part.indices {
            let p = part
                .positions
                .get(i as usize)
                .copied()
                .unwrap_or(Vec3::ZERO);
            inner = inner.min(p.x.abs());
            bottom = bottom.min(p.z);
            points.push(p);
        }
        moving.push(at);
    }
    (!moving.is_empty()).then(|| LiftSplit {
        moving,
        inner,
        bottom,
        deck: deck_of(&points),
    })
}

fn registry() -> &'static Mutex<HashMap<PathBuf, Arc<LiftSplit>>> {
    static SPLITS: std::sync::OnceLock<Mutex<HashMap<PathBuf, Arc<LiftSplit>>>> =
        std::sync::OnceLock::new();
    SPLITS.get_or_init(Default::default)
}

/// The split of the lift of the model at `path` as its bus was loaded (`split_lift`).
pub fn remember(path: &Path, split: Option<LiftSplit>) {
    let mut r = registry().lock().unwrap_or_else(|e| e.into_inner());
    match split {
        Some(s) => {
            log::info!(
                "RotaSim: the lift of {} is moved by RotaSim: {} meshes, inner edge {:.2} m, lowest {:.2} m",
                path.display(),
                s.moving.len(),
                s.inner,
                s.bottom
            );
            r.insert(path.to_path_buf(), Arc::new(s));
        }
        None => {
            r.remove(path);
        }
    }
}

/// The split [`remember`]ed for the model at `path`.
pub fn split_of(path: &Path) -> Option<Arc<LiftSplit>> {
    registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .cloned()
}

/// The shift (bus frame) of the moving part of a lift on side `side` (+1 right) of a bus
/// `half` from its middle to its side there, whose platform's inner edge is `inner` from the
/// middle and lowest point `bottom` over the road: `out` (0 .. 1) of the way across until
/// that edge is past the bus side, then `low` (0 .. 1) of the way down to the road.
pub fn shift(side: f32, half: f32, inner: f32, bottom: f32, out: f32, low: f32) -> Vec3 {
    let across = (half - inner + 0.03).clamp(0.3, 1.6);
    Vec3::new(
        side * across * super::lift::smooth_progress(out),
        0.0,
        -bottom.max(0.0) * super::lift::smooth_progress(low),
    )
}

/// RotaSim: the most points of one mesh of an animated lift kept (`sample`).
const SAMPLE: usize = 256;

/// The points of a bus's own lift its model animates (`OwnLift::lifted`), as its meshes
/// have them before their animations: the meshes (indices into `VehicleType::meshes`) and
/// each one's points. Where its platform is now is worked out from them (`deck_now`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiftPoints {
    pub meshes: Vec<(usize, Vec<Vec3>)>,
}

/// Up to `SAMPLE` of the points of mesh `m`, spread over all of them.
pub fn sample(m: &MeshData) -> Vec<Vec3> {
    let step = m.positions.len().div_ceil(SAMPLE).max(1);
    m.positions.iter().step_by(step).copied().collect()
}

/// Whether a mesh is drawn with nothing but an invisible texture (`invisivel.png`): the
/// author's pivot for an animation, no part of the platform.
pub fn invisible(textures: &[&str]) -> bool {
    !textures.is_empty()
        && textures.iter().all(|t| {
            let t = t.to_lowercase();
            t.contains("invis") || t.contains("unsicht") || t.contains("dummy")
        })
}

/// The top of the platform of the animated lift `points` now (bus frame), its meshes placed
/// by `transforms` (`VehicleInstance::mesh_transforms`) and shown where `shown` says (a bus
/// with two layouts shows one lift of two).
pub fn deck_now(
    points: &LiftPoints,
    transforms: &[glam::Mat4],
    shown: impl Fn(usize) -> bool,
) -> Option<Vec3> {
    let mut now = Vec::new();
    for (k, pts) in &points.meshes {
        let Some(t) = transforms.get(*k).filter(|_| shown(*k)) else {
            continue;
        };
        now.extend(pts.iter().map(|p| t.transform_point3(*p)));
    }
    deck_of(&now).filter(|d| d.is_finite())
}

fn animated() -> &'static Mutex<HashMap<PathBuf, Arc<LiftPoints>>> {
    static POINTS: std::sync::OnceLock<Mutex<HashMap<PathBuf, Arc<LiftPoints>>>> =
        std::sync::OnceLock::new();
    POINTS.get_or_init(Default::default)
}

/// The points of the animated lift of the model at `path` as its bus was loaded.
pub fn remember_points(path: &Path, points: LiftPoints) {
    let mut r = animated().lock().unwrap_or_else(|e| e.into_inner());
    if points.meshes.is_empty() {
        r.remove(path);
    } else {
        r.insert(path.to_path_buf(), Arc::new(points));
    }
}

/// The points [`remember_points`]ed for the model at `path`.
pub fn points_of(path: &Path) -> Option<Arc<LiftPoints>> {
    animated()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .cloned()
}

/// As a bus with model `model` loads, its meshes `meshes` (see `split_lift`, `texts` their
/// textures): a lift the model has and does not animate split into what stands still and
/// the platform RotaSim's lift moves; of one it animates, the points its platform is
/// found from as it moves (`deck_now`).
pub fn prepare<M: Clone>(
    model: &omsi_model::Model,
    meshes: &mut Vec<M>,
    def_of: impl Fn(&M) -> usize,
    data_of: impl Fn(&mut M) -> &mut MeshData,
    texts: impl Fn(&M) -> Vec<String>,
) {
    let own = super::own_lift::OwnLift::of(model);
    let split = if own.moved.is_empty() {
        None
    } else {
        split_lift(meshes, &own.moved, &def_of, &data_of)
    };
    remember(&model.path, split);
    let mut points = LiftPoints::default();
    for k in 0..meshes.len() {
        let tex = texts(&meshes[k]);
        let tex: Vec<&str> = tex.iter().map(String::as_str).collect();
        if own.lifted.contains(&def_of(&meshes[k])) && !invisible(&tex) {
            points.meshes.push((k, sample(data_of(&mut meshes[k]))));
        }
    }
    remember_points(&model.path, points);
}

/// How much higher (m) a lift's platform must stand with its variable at its end than at 0
/// for the variable to be upside down.
const RISES_BY: f32 = 0.05;

/// Whether the platform of the animated lift `points` rises as it goes from `before` to
/// `after` (`VehicleInstance::mesh_transforms` both): of the meshes that moved, the top of
/// their platform higher at the end.
pub fn rises(points: &LiftPoints, before: &[glam::Mat4], after: &[glam::Mat4]) -> bool {
    let moved = |k: usize| match (before.get(k), after.get(k)) {
        (Some(a), Some(b)) => !a.abs_diff_eq(*b, 1e-5),
        _ => false,
    };
    match (
        deck_now(points, before, moved),
        deck_now(points, after, moved),
    ) {
        (Some(a), Some(b)) => b.z > a.z + RISES_BY,
        _ => false,
    }
}

fn upside_cache() -> &'static Mutex<HashMap<PathBuf, Arc<Vec<bool>>>> {
    static UPSIDE: std::sync::OnceLock<Mutex<HashMap<PathBuf, Arc<Vec<bool>>>>> =
        std::sync::OnceLock::new();
    UPSIDE.get_or_init(Default::default)
}

/// RotaSim: which of the variables of the lift of bus `bus` (`OwnLift::drives`) are upside
/// down: taken to their end, they raise its platform (the Caio Apache VIP IV's second layout,
/// `cp_dummy_sw03`, lifts it up into the doorway at 1). RotaSim drives those the other way
/// round. Worked out once per model, by its own animations.
pub fn upside_down(bus: &crate::VehicleInstance, own: &super::own_lift::OwnLift) -> Arc<Vec<bool>> {
    let path = &bus.ty.model.path;
    // (the accessibility file says which are, of the variables it names)
    if let Some(cfg) = super::access_cfg::AccessCfg::for_model(path).filter(|c| !c.vars.is_empty())
    {
        return Arc::new(cfg.vars.iter().map(|v| v.inverted).collect());
    }
    if let Some(u) = upside_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(path)
        .filter(|u| u.len() == own.drives.len())
    {
        return u.clone();
    }
    let points = points_of(path);
    let slots: Vec<Option<usize>> = own.drives.iter().map(|(n, _)| bus.var_slot(n)).collect();
    // every mesh where its animations have it, the lift's variables at `vars`
    let place = |vars: &[f32]| {
        let mut anim = bus.animators.clone();
        let mut t: Vec<glam::Mat4> = anim.iter_mut().map(|a| a.update(1.0e3, vars)).collect();
        crate::anim::apply_parents(&anim, &mut t);
        t
    };
    let mut rest = bus.state.vars.clone();
    for s in slots.iter().flatten() {
        if let Some(v) = rest.get_mut(*s) {
            *v = 0.0;
        }
    }
    let at_rest = place(&rest);
    let upside: Vec<bool> = (0..own.drives.len())
        .map(|k| {
            let (Some(pts), Some(s)) = (points.as_deref(), slots[k]) else {
                return false;
            };
            let mut end = rest.clone();
            end[s] = own.scale.get(k).copied().unwrap_or(1.0);
            rises(pts, &at_rest, &place(&end))
        })
        .collect();
    log::info!(
        "RotaSim: the lift variables of {} turned upside down: {:?}",
        path.display(),
        own.drives
            .iter()
            .zip(&upside)
            .filter(|(_, u)| **u)
            .map(|(d, _)| &d.0)
            .collect::<Vec<_>>()
    );
    let upside = Arc::new(upside);
    upside_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(path.clone(), upside.clone());
    upside
}
