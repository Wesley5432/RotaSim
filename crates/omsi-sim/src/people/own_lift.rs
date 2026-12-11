//! RotaSim: the wheelchair lift and the wheelchair a bus's own model has, used in place of
//! RotaSim's made-up ones.
//!
//! Many OMSI 2 buses come with a lift of their own (a Brazilian city bus's `elevador`, a
//! German low-floor bus's `Rampe`). Its variables are whatever the author called them
//! (`cp_dummy_sw02` on the Caio Apache VIP IV), so the lift is found by the file names of its
//! meshes. The variables those meshes are animated by are then driven by RotaSim's lift
//! (`people::lift`) while the driver works it with RotaSim's key, and left to the bus's own
//! script and switches otherwise.
//!
//! A wheelchair modelled in the bus (`interior_cadeira1.o3d` and its wheels on the VIP IV) is
//! drawn under RotaSim's passengers in a wheelchair, in place of nothing.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use omsi_model::{MeshDef, Model};

use super::lift::Lift;

/// Words of a lift's mesh files (`elev` the short of `elevador`, `pcd` and `acessib` what
/// Brazilian mods call the wheelchair's lift, `ascensor` the Spanish).
const LIFT_WORDS: &[&str] = &[
    "elev",
    "pcd",
    "acessib",
    "ascensor",
    "rampa",
    "rampe",
    "ramp",
    "lift",
    "plataforma",
    "platform",
    "hubli",
];
/// The lift words that make it a ramp (folded out to the kerb) rather than a platform.
const RAMP_WORDS: &[&str] = &["rampa", "rampe", "ramp"];
/// The words of a platform that goes up and down (a lift proper).
/// (`sobe`, `desce`: the Caio's `Rampa2sobe` goes up and down: a platform called a ramp)
const PLATFORM_WORDS: &[&str] = &[
    "elev",
    "pcd",
    "acessib",
    "ascensor",
    "lift",
    "plataforma",
    "platform",
    "hubli",
    "sobe",
    "desce",
];
/// The meshes a lift may hang on that are no part of it (a door leaf, the body).
const NOT_LIFT_PARENT: &[&str] = &[
    "door",
    "tuer",
    "tür",
    "porta",
    "puerta",
    "body",
    "karosserie",
    "carroceria",
    "chassi",
];
/// How far up the meshes a lift hangs on are looked through for its animations.
const PARENT_DEPTH: usize = 4;
/// Words of a wheelchair's mesh files (Portuguese, English, German, Spanish).
const CHAIR_WORDS: &[&str] = &["cadeira", "cadeirante", "wheelchair", "rollstuhl", "silla"];
/// The words that make a wheelchair a wheelchair even unanimated: "cadeira" alone is any
/// chair, a seat of the saloon among them.
const SURELY_CHAIR: &[&str] = &[
    "cadeirante",
    "wheelchair",
    "rollstuhl",
    "cadeira_rodas",
    "cadeiraderodas",
];
/// The cab's buttons and lamps for a lift, the axle that lifts: no part of the platform.
const NOT_LIFT: &[&str] = &[
    "bot", "button", "knopf", "taster", "controle", "control", "schalter", "switch", "chave",
    "luz", "light", "lamp", "led", "sound", "snd", "tecla", "achse", "axle", "aviso", "warn",
];
/// The person sitting in a modelled wheelchair: RotaSim draws its own passenger in it.
const PERSON_WORDS: &[&str] = &[
    "humano", "human", "homem", "mulher", "pessoa", "person", "passag", "fahrgast", "mensch",
    "cabeca", "cabeça", "head", "kopf", "corpo", "body",
];

/// Which of RotaSim's lift movements a variable of the bus's lift follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiftPart {
    /// Out of the floor (0 .. 1): `Lift::out`.
    Out,
    /// Down to the kerb (0 .. 1): `Lift::low`.
    Low,
    /// The whole way, out and down, in one (0 .. 1).
    Whole,
}

/// What a bus's own model has of a lift and a wheelchair.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnLift {
    /// The variables its lift's meshes are animated by, and what each follows.
    pub drives: Vec<(String, LiftPart)>,
    /// RotaSim: what each of `drives` is multiplied by: the variable of a rotation turned
    /// by 1 a degree (`factor` about 1) takes degrees, a quarter turn for the whole way
    /// (written 0 .. 1 it moved the lift by one degree: it seemed not to move at all).
    pub scale: Vec<f32>,
    /// The meshes of its wheelchair (indices into `model.meshes`), the chair itself first,
    /// without anybody sitting in it.
    pub chair: Vec<usize>,
    /// Its lift is a ramp, folded out to the kerb and back (no platform going up and down).
    pub ramp: bool,
    /// RotaSim: the meshes of a lift the model has but does not animate (named as a lift,
    /// moved by no variable: nothing in `drives`), with the parts hung on them: RotaSim moves
    /// them itself (`moved_shift`) as its lift goes, out of the door and down to the kerb,
    /// from where the model has them (stowed in the doorway, at the floor).
    pub moved: Vec<usize>,
    /// RotaSim: the meshes (indices into `model.meshes`) its own animations move with the
    /// lift (`drives`): where its platform is now is worked out from them (`lift_mesh::
    /// deck_now`), the rider carried on it.
    pub lifted: Vec<usize>,
    /// The wheelchair spaces it has modelled: its wheelchairs, those shown one instead of the
    /// other (by the same `[visible]` variable, the VIP IV's two layouts) counted once.
    pub spaces: usize,
}

fn has_any(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
}

/// Whether a variable is named as a lift's or a ramp's (`elevador_pos`, `rampe_winkel`) and
/// not as its button's or lamp's.
fn lift_variable(v: &str) -> bool {
    let v = v.trim().to_lowercase();
    has_any(&v, LIFT_WORDS)
        && !has_any(&v, NOT_LIFT)
        && !has_any(&v, CHAIR_WORDS)
        && !v.starts_with("rotasim_")
}

/// What a lift animation's variable is multiplied by for the whole way (see `OwnLift::scale`).
pub fn anim_scale(a: &omsi_model::Animation) -> f32 {
    match a.kind {
        Some(omsi_model::AnimKind::Rot) if a.factor.abs() <= 2.0 => 90.0,
        _ => 1.0,
    }
}

/// A mesh's file name, lower case, without its folder.
fn file_name(m: &MeshDef) -> String {
    let f = m.file.replace('\\', "/").to_lowercase();
    f.rsplit('/').next().unwrap_or(&f).to_string()
}

/// What variable `name` of a lift moves, by its name: down, out, or, said by neither, both.
pub fn part_of(name: &str) -> LiftPart {
    let n = name.to_lowercase();
    if has_any(
        &n,
        &[
            "desc", "baix", "down", "senk", "low", "hoehe", "hohe", "altura", "vert", "sobe",
        ],
    ) {
        LiftPart::Low
    } else if has_any(
        &n,
        &[
            "abre", "abert", "open", "aus", "out", "fold", "klapp", "horiz", "extend", "dobra",
        ],
    ) {
        LiftPart::Out
    } else {
        LiftPart::Whole
    }
}

impl LiftPart {
    /// The value the bus's variable takes for lift `lift`.
    pub fn value(self, lift: &Lift) -> f32 {
        match self {
            LiftPart::Out => super::lift::smooth_progress(lift.out),
            LiftPart::Low => super::lift::smooth_progress(lift.low),
            LiftPart::Whole => {
                (super::lift::smooth_progress(lift.out)
                    + super::lift::smooth_progress(lift.low))
                    * 0.5
            }
        }
        .clamp(0.0, 1.0)
    }
}

impl OwnLift {
    /// What model `model` has: its lift's variables, its wheelchair's meshes.
    pub fn of(model: &Model) -> OwnLift {
        let mut own = OwnLift::default();
        // (what the lift's meshes and variables are called: a ramp, a platform)
        let mut names = String::new();
        for (mi, m) in model.meshes.iter().enumerate() {
            let f = file_name(m);
            if has_any(&f, NOT_LIFT) || has_any(&f, CHAIR_WORDS) {
                continue;
            }
            // a lift's mesh by its file's name, or by its variable's (`rampe_winkel` on a
            // mesh called anything)
            let by_file = has_any(&f, LIFT_WORDS);
            let by_var = m.animations.iter().any(|a| lift_variable(&a.variable));
            if !by_file && !by_var {
                continue;
            }
            for a in &m.animations {
                if by_file || lift_variable(&a.variable) {
                    own.drive_anim(a);
                }
            }
            // (moved by a variable already driven counts too: two meshes on one switch)
            let mut moves = m.animations.iter().any(|a| own.driven(&a.variable));
            // moved by what it hangs on: a pivot (a dummy) the author animated in its place
            if !moves && by_file {
                let mut parent = m.anim_parent.clone();
                for _ in 0..PARENT_DEPTH {
                    let Some(id) = parent.as_deref().map(str::trim) else {
                        break;
                    };
                    let Some(up) = model.meshes.iter().find(|u| {
                        u.mesh_ident
                            .as_deref()
                            .is_some_and(|i| i.trim().eq_ignore_ascii_case(id))
                    }) else {
                        break;
                    };
                    let uf = file_name(up);
                    if has_any(&uf, NOT_LIFT_PARENT) || has_any(&uf, NOT_LIFT) {
                        break;
                    }
                    for a in &up.animations {
                        own.drive_anim(a);
                    }
                    if up.animations.iter().any(|a| own.driven(&a.variable)) {
                        moves = true;
                        break;
                    }
                    parent = up.anim_parent.clone();
                }
            }
            if moves && !own.lifted.contains(&mi) {
                own.lifted.push(mi);
            }
            if moves {
                names.push_str(&f);
                for a in &m.animations {
                    names.push(' ');
                    names.push_str(&a.variable.to_lowercase());
                }
                names.push(' ');
            }
        }
        if own.drives.is_empty() {
            own.moved = unanimated_lift(model);
        }
        own.ramp = has_any(&names, RAMP_WORDS) && !has_any(&names, PLATFORM_WORDS);
        own.chair = chair_meshes(model);
        own.spaces = chair_spaces(model);
        // (RotaSim: the bus's accessibility file says what its lift is)
        if let Some(cfg) = super::access_cfg::AccessCfg::for_model(&model.path) {
            own.apply(&cfg, model);
        }
        own
    }

    /// What accessibility file `cfg` says of the lift of `model`, in place of what was found.
    pub fn apply(&mut self, cfg: &super::access_cfg::AccessCfg, model: &Model) {
        use super::access_cfg::mesh_key;
        let listed: Vec<usize> = (0..model.meshes.len())
            .filter(|&i| cfg.meshes.contains(&mesh_key(&model.meshes[i].file)))
            .collect();
        if cfg.animate {
            // (RotaSim moves them itself: those named, else the lift found, its own
            // animations left at rest)
            let found: Vec<usize> = self.lifted.iter().chain(&self.moved).copied().collect();
            let meshes = if listed.is_empty() { found } else { listed };
            if !meshes.is_empty() {
                self.drives.clear();
                self.scale.clear();
                self.lifted.clear();
                self.moved = meshes;
            }
        } else if !cfg.vars.is_empty() {
            self.drives = cfg.vars.iter().map(|v| (v.name.clone(), v.part)).collect();
            self.scale = cfg.vars.iter().map(|v| v.full).collect();
            self.moved.clear();
            self.lifted = if listed.is_empty() {
                (0..model.meshes.len())
                    .filter(|&i| {
                        model.meshes[i]
                            .animations
                            .iter()
                            .any(|a| self.driven(&a.variable))
                    })
                    .collect()
            } else {
                listed
            };
        } else if !listed.is_empty() {
            let animated = listed
                .iter()
                .any(|&i| !model.meshes[i].animations.is_empty());
            self.drives.clear();
            self.scale.clear();
            self.moved.clear();
            self.lifted.clear();
            if animated {
                for &i in &listed {
                    for a in &model.meshes[i].animations {
                        self.drive_anim(a);
                    }
                }
                self.lifted = listed;
            } else {
                // (unanimated: RotaSim moves them, and what hangs on them)
                self.moved = listed;
            }
        }
        if let Some(r) = cfg.ramp {
            self.ramp = r;
        }
    }

    /// The variable of animation `a` driven with the lift, in its units (see `scale`).
    fn drive_anim(&mut self, a: &omsi_model::Animation) {
        let before = self.drives.len();
        self.drive(&a.variable);
        if self.drives.len() > before {
            self.scale.push(anim_scale(a));
        }
    }

    /// Whether variable `v` is one of `drives`.
    fn driven(&self, v: &str) -> bool {
        let v = v.trim();
        self.drives.iter().any(|(d, _)| d.eq_ignore_ascii_case(v))
    }

    /// What variable `name` takes for the lift as it is now.
    pub fn value_of(&self, k: usize, lift: &super::lift::Lift) -> f32 {
        let (_, part) = &self.drives[k];
        part.value(lift) * self.scale.get(k).copied().unwrap_or(1.0)
    }

    /// Variable `v` driven with the lift, unless it is no variable (a number), RotaSim's
    /// own or already driven.
    fn drive(&mut self, v: &str) {
        let v = v.trim();
        if v.is_empty()
            || v.parse::<f32>().is_ok()
            || v.to_lowercase().starts_with("rotasim_")
            || self.drives.iter().any(|(d, _)| d.eq_ignore_ascii_case(v))
        {
            return;
        }
        self.drives.push((v.to_string(), part_of(v)));
    }

    /// Whether the bus has a lift of its own (then RotaSim draws none).
    pub fn has_lift(&self) -> bool {
        !self.drives.is_empty() || !self.moved.is_empty()
    }

    /// The shift (bus frame) of the `moved` meshes for lift `lift`: across out of the door by
    /// the platform's depth, then down by the floor's height to the kerb.
    pub fn moved_shift(lift: &Lift) -> glam::Vec3 {
        let out = super::lift::smooth_progress(lift.out) * super::lift::PLATFORM_OUT;
        let down = super::lift::smooth_progress(lift.low) * lift.at.z.max(0.0);
        glam::Vec3::new(lift.side * out, 0.0, -down)
    }
}

/// The meshes of a lift `model` has but animates by nothing (see `OwnLift::moved`): named as
/// a lift, hung on nothing, no button (`[mouseevent]`), lamp or wheelchair; then the meshes
/// hung on them.
fn unanimated_lift(model: &Model) -> Vec<usize> {
    let mut moved: Vec<usize> = (0..model.meshes.len())
        .filter(|&i| {
            let m = &model.meshes[i];
            let f = file_name(m);
            has_any(&f, LIFT_WORDS)
                && !has_any(&f, NOT_LIFT)
                && !has_any(&f, CHAIR_WORDS)
                && m.mouse_event.is_none()
                && m.animations.is_empty()
                // (one hung on something is moved with it: a ramp on a door leaf)
                && m.anim_parent.is_none()
        })
        .collect();
    let mut k = 0;
    while k < moved.len() {
        let id = model.meshes[moved[k]].mesh_ident.as_deref().map(str::trim);
        if let Some(id) = id.filter(|s| !s.is_empty()) {
            for (i, m) in model.meshes.iter().enumerate() {
                let hung = m
                    .anim_parent
                    .as_deref()
                    .is_some_and(|p| p.trim().eq_ignore_ascii_case(id));
                if hung && !moved.contains(&i) {
                    moved.push(i);
                }
            }
        }
        k += 1;
    }
    moved
}

/// The meshes of the first wheelchair in `model` (see [`chair_roots`]), then the parts hung
/// on it, nobody sitting in it.
fn chair_meshes(model: &Model) -> Vec<usize> {
    let Some(&root) = chair_roots(model).first() else {
        return Vec::new();
    };
    let mut chair = vec![root];
    // (the parts of parts too: a wheel hung on a frame hung on the chair)
    let mut idents: Vec<String> = model.meshes[root]
        .mesh_ident
        .iter()
        .map(|s| s.to_lowercase())
        .collect();
    let mut k = 0;
    while k < idents.len() {
        for (i, m) in model.meshes.iter().enumerate() {
            let child = m
                .anim_parent
                .as_deref()
                .is_some_and(|p| p.trim().eq_ignore_ascii_case(&idents[k]));
            let f = file_name(m);
            if child && !chair.contains(&i) && !has_any(&f, PERSON_WORDS) && !has_any(&f, NOT_LIFT)
            {
                chair.push(i);
                if let Some(id) = &m.mesh_ident {
                    idents.push(id.to_lowercase());
                }
            }
        }
        k += 1;
    }
    chair
}

/// The wheelchairs of `model`: chair-named meshes that are wheelchairs (named so for sure, or
/// moved by an animation or carrying parts: a seat of the saloon is neither), hung on nothing.
fn chair_roots(model: &Model) -> Vec<usize> {
    let is_chair = |m: &MeshDef| {
        let f = file_name(m);
        has_any(&f, CHAIR_WORDS) && !has_any(&f, PERSON_WORDS) && !has_any(&f, NOT_LIFT)
    };
    (0..model.meshes.len())
        .filter(|&i| {
            let m = &model.meshes[i];
            is_chair(m)
                && m.anim_parent.is_none()
                && (has_any(&file_name(m), SURELY_CHAIR)
                    || !m.animations.is_empty()
                    || m.mesh_ident.is_some())
        })
        .collect()
}

/// How many wheelchair spaces `model` has modelled (see [`OwnLift::spaces`]).
fn chair_spaces(model: &Model) -> usize {
    let mut seen: Vec<String> = Vec::new();
    let mut spaces = 0;
    for i in chair_roots(model) {
        match model.meshes[i]
            .visible
            .as_ref()
            .map(|(v, _)| v.to_lowercase())
        {
            Some(v) if seen.contains(&v) => {}
            Some(v) => {
                seen.push(v);
                spaces += 1;
            }
            None => spaces += 1,
        }
    }
    spaces
}

/// [`OwnLift::of`] the model at `path`, worked out once per model.
pub fn cached(path: &PathBuf, model: &Model) -> Arc<OwnLift> {
    static SEEN: Mutex<Option<HashMap<PathBuf, Arc<OwnLift>>>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    seen.get_or_insert_with(HashMap::new)
        .entry(path.clone())
        .or_insert_with(|| {
            let own = OwnLift::of(model);
            if own.has_lift() || !own.chair.is_empty() {
                log::info!(
                    "own lift of {}: driven {:?} (scaled {:?}), moved by RotaSim {}, ramp {}, chair meshes {}, spaces {}",
                    path.display(),
                    own.drives,
                    own.scale,
                    own.moved.len(),
                    own.ramp,
                    own.chair.len(),
                    own.spaces
                );
            } else {
                log::info!("own lift of {}: none (RotaSim's own is drawn)", path.display());
            }
            Arc::new(own)
        })
        .clone()
}
