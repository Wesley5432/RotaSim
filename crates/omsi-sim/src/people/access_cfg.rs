//! RotaSim: a bus's accessibility file, `rotasim_acessibilidade.cfg` (see docs/ACCESSIBILITY.md).
//!
//! RotaSim finds a bus's own lift, its wheelchair spaces and its conductor's seat by itself
//! (`own_lift`, `lift_mesh`, `chair_bay`), by the names and shapes of what the mod has. Where
//! it guesses wrong, the file next to the bus's `.bus` (or its model's `model.cfg`) says what
//! is what, and RotaSim takes it as written:
//!
//! ```text
//! [elevador]              (or [rampa])
//! 2                       the lift's door, counted from the front, 1 first (0: RotaSim's choice)
//!
//! [elevador_variavel]     one block per variable of the mod's lift
//! cp_dummy_sw02           the variable
//! tudo                    what it does: saida (out), descida (down) or tudo (both)
//! 1                       its value with the lift out and down at the kerb
//! 0                       1: the other way round (at that value stowed, at 0 down)
//!
//! [elevador_tipo]         the mechanism: escada (the Brazilian stair-platform, the
//! escada                  default), gaveta, dobravel, paralelo, geladeira or rampa
//!
//! [elevador_malha]        one block per mesh of the platform
//! interior\interior_Rampa2.o3d
//!
//! [box_cadeirante]        one block per wheelchair space (bus frame, as passengercabin.cfg)
//! -0.94
//! -0.92
//! 0.30
//!
//! [cobrador]              where the conductor sits (bus frame)
//! 0.80
//! 3.10
//! 1.20
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use glam::Vec3;

use super::lift_anim::LiftKind;
use super::own_lift::LiftPart;

/// How often (s) the disk is looked at again for the file.
const RECHECK: std::time::Duration = std::time::Duration::from_secs(2);

/// The file's name.
pub const FILE_NAME: &str = "rotasim_acessibilidade.cfg";

/// One variable of the mod's lift (`[elevador_variavel]`).
#[derive(Debug, Clone, PartialEq)]
pub struct LiftVar {
    pub name: String,
    pub part: LiftPart,
    /// Its value out and down at the kerb.
    pub full: f32,
    /// Stowed at `full`, down at 0.
    pub inverted: bool,
}

/// What a bus's accessibility file says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AccessCfg {
    /// Its lift is a ramp (`[rampa]`), a platform (`[elevador]`), or the file does not say.
    pub ramp: Option<bool>,
    /// The lift's door, 0 the frontmost.
    pub door: Option<usize>,
    pub vars: Vec<LiftVar>,
    /// The platform's mesh files, lower case, with `/`.
    pub meshes: Vec<String>,
    /// The wheelchair spaces (bus frame).
    pub bays: Vec<Vec3>,
    /// Where the conductor sits (bus frame).
    pub conductor: Option<Vec3>,
    /// `[elevador_animar]`: RotaSim moves the lift's meshes itself, out of the door and
    /// down to the road, whatever the mod's own animations of them.
    pub animate: bool,
    /// `[elevador_tipo]`: which mechanism the lift is (see `lift_anim`), where named.
    pub kind: Option<LiftKind>,
}

/// A mesh file as the file and the model name it: lower case, `/`, no `./`.
pub fn mesh_key(file: &str) -> String {
    let f = file.trim().replace('\\', "/").to_lowercase();
    f.trim_start_matches("./").to_string()
}

fn part_named(word: &str) -> LiftPart {
    let w = word.trim().to_lowercase();
    match w.as_str() {
        "saida" | "saída" | "out" | "abre" => LiftPart::Out,
        "descida" | "desce" | "down" | "low" | "altura" => LiftPart::Low,
        _ => LiftPart::Whole,
    }
}

impl AccessCfg {
    /// The file's text read.
    pub fn parse(text: &str) -> AccessCfg {
        let lines: Vec<String> = omsi_cfg::split_lines(text);
        let mut cfg = AccessCfg::default();
        let mut i = 0;
        // the lines of the block after line `i` (up to the next keyword), without comments
        // and blank lines
        let block = |i: usize| -> Vec<&str> {
            lines[i + 1..]
                .iter()
                .map(|l| l.split('#').next().unwrap_or("").trim())
                .take_while(|l| omsi_cfg::keyword_with(l, omsi_cfg::KeywordRule::AnyCase).is_none())
                .filter(|l| !l.is_empty())
                .collect()
        };
        let num = |s: Option<&&str>| s.and_then(|s| s.replace(',', ".").parse::<f32>().ok());
        let point = |b: &[&str]| Some(Vec3::new(num(b.first())?, num(b.get(1))?, num(b.get(2))?));
        while i < lines.len() {
            let line = lines[i].trim();
            let Some(kw) = omsi_cfg::keyword_with(line, omsi_cfg::KeywordRule::AnyCase) else {
                i += 1;
                continue;
            };
            let b = block(i);
            match kw.trim().to_lowercase().as_str() {
                k @ ("elevador" | "rampa" | "lift" | "ramp") => {
                    cfg.ramp = Some(matches!(k, "rampa" | "ramp"));
                    cfg.door = num(b.first()).filter(|n| *n >= 1.0).map(|n| n as usize - 1);
                }
                "elevador_variavel" | "lift_var" => {
                    if let Some(name) = b.first().filter(|n| !n.is_empty()) {
                        cfg.vars.push(LiftVar {
                            name: name.to_string(),
                            part: b.get(1).map_or(LiftPart::Whole, |w| part_named(w)),
                            full: num(b.get(2)).unwrap_or(1.0),
                            inverted: num(b.get(3)).is_some_and(|v| v >= 0.5),
                        });
                    }
                }
                "elevador_malha" | "lift_mesh" => {
                    if let Some(f) = b.first() {
                        cfg.meshes.push(mesh_key(f));
                    }
                }
                "box_cadeirante" | "wheelchair_space" => {
                    if let Some(p) = point(&b) {
                        cfg.bays.push(p);
                    }
                }
                "cobrador" | "conductor" => cfg.conductor = point(&b),
                "elevador_animar" | "lift_animate" => cfg.animate = true,
                "elevador_tipo" | "lift_kind" | "lift_type" => {
                    cfg.kind = b.first().and_then(|w| LiftKind::parse(w));
                    if cfg.kind == Some(LiftKind::Rampa) {
                        cfg.ramp = Some(true);
                    }
                }
                other => log::warn!("{FILE_NAME}: unknown [{other}] left out"),
            }
            i += 1;
        }
        cfg
    }

    /// The file for a bus whose folder, or its model's, is one of `dirs`: the first there is.
    pub fn find(dirs: &[&Path]) -> Option<Arc<AccessCfg>> {
        // (asked every frame: the disk looked at again once in `RECHECK`, so the file can be
        // edited with the game running)
        type Asked = HashMap<Vec<PathBuf>, (std::time::Instant, Option<Arc<AccessCfg>>)>;
        static ASKED: Mutex<Option<Asked>> = Mutex::new(None);
        let key: Vec<PathBuf> = dirs.iter().map(|d| d.to_path_buf()).collect();
        let now = std::time::Instant::now();
        if let Some((t, cfg)) = ASKED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .get(&key)
            && now.duration_since(*t) < RECHECK
        {
            return cfg.clone();
        }
        let cfg = AccessCfg::read_from(dirs);
        ASKED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(key, (now, cfg.clone()));
        cfg
    }

    fn read_from(dirs: &[&Path]) -> Option<Arc<AccessCfg>> {
        let path = dirs
            .iter()
            .map(|d| d.join(FILE_NAME))
            .find(|p| p.is_file())?;
        static SEEN: Mutex<Option<HashMap<PathBuf, (std::time::SystemTime, Arc<AccessCfg>)>>> =
            Mutex::new(None);
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let seen = seen.get_or_insert_with(HashMap::new);
        if let Some((t, cfg)) = seen.get(&path)
            && *t == stamp
        {
            return Some(cfg.clone());
        }
        let text = omsi_cfg::decode_text(&std::fs::read(&path).ok()?);
        let cfg = Arc::new(AccessCfg::parse(&text));
        log::info!("RotaSim: {} read: {cfg:?}", path.display());
        seen.insert(path, (stamp, cfg.clone()));
        Some(cfg)
    }

    /// The file for the model at `model_path` (its folder, or the bus's one above it).
    pub fn for_model(model_path: &Path) -> Option<Arc<AccessCfg>> {
        let dir = model_path.parent()?;
        let mut dirs = vec![dir];
        dirs.extend(dir.parent());
        AccessCfg::find(&dirs)
    }

    /// The file for the bus in folder `dir`.
    pub fn for_bus(dir: &Path) -> Option<Arc<AccessCfg>> {
        AccessCfg::find(&[dir])
    }

    /// Whether it says anything of the lift itself.
    pub fn has_lift(&self) -> bool {
        !self.vars.is_empty() || !self.meshes.is_empty()
    }
}

/// The places of `places` (their positions) that are the wheelchair spaces `bays`: for each,
/// the standing place nearest it within `BAY_SNAP`.
pub fn bay_places(places: &[(Vec3, bool)], bays: &[Vec3]) -> Vec<usize> {
    let mut out = Vec::new();
    for b in bays {
        let near = places
            .iter()
            .enumerate()
            .filter(|(_, (_, seated))| !seated)
            // (in plan: z as written may be the floor's or the place's)
            .map(|(k, (p, _))| (k, p.truncate().distance(b.truncate())))
            .filter(|(_, d)| *d <= BAY_SNAP)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((k, _)) if !out.contains(&k) => out.push(k),
            Some(_) => {}
            None => log::warn!(
                "{FILE_NAME}: no standing place within {BAY_SNAP} m of [box_cadeirante] {b}"
            ),
        }
    }
    out
}

/// How far (m) a `[box_cadeirante]` may be from the standing place it means.
pub const BAY_SNAP: f32 = 0.6;

/// The wheelchair spaces of `seats` as accessibility file `cfg` names them, in place of
/// those the cabin's headings mark; as they are without one, or one naming none.
pub fn mark_bays(cfg: Option<&AccessCfg>, seats: &mut [super::cabin::Seat]) {
    let Some(cfg) = cfg.filter(|a| !a.bays.is_empty()) else {
        return;
    };
    let at: Vec<(Vec3, bool)> = seats.iter().map(|s| (s.pos, s.seated)).collect();
    let bays = bay_places(&at, &cfg.bays);
    for (k, s) in seats.iter_mut().enumerate() {
        s.wheelchair = bays.contains(&k);
    }
}
