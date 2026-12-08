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
        side * across * out.clamp(0.0, 1.0),
        0.0,
        -bottom.max(0.0) * low.clamp(0.0, 1.0),
    )
}
