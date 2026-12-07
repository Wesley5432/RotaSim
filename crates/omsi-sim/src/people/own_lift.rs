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

/// Words of a lift's mesh files.
const LIFT_WORDS: &[&str] = &[
    "elevador",
    "rampa",
    "rampe",
    "ramp",
    "lift",
    "plataforma",
    "platform",
    "hubli",
];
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
    /// The meshes of its wheelchair (indices into `model.meshes`), the chair itself first,
    /// without anybody sitting in it.
    pub chair: Vec<usize>,
    /// The wheelchair spaces it has modelled: its wheelchairs, those shown one instead of the
    /// other (by the same `[visible]` variable, the VIP IV's two layouts) counted once.
    pub spaces: usize,
}

fn has_any(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| s.contains(w))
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
            LiftPart::Out => lift.out,
            LiftPart::Low => lift.low,
            LiftPart::Whole => (lift.out + lift.low) * 0.5,
        }
        .clamp(0.0, 1.0)
    }
}

impl OwnLift {
    /// What model `model` has: its lift's variables, its wheelchair's meshes.
    pub fn of(model: &Model) -> OwnLift {
        let mut own = OwnLift::default();
        for m in &model.meshes {
            let f = file_name(m);
            if !has_any(&f, LIFT_WORDS) || has_any(&f, NOT_LIFT) || has_any(&f, CHAIR_WORDS) {
                continue;
            }
            for a in &m.animations {
                let v = a.variable.trim();
                if v.is_empty()
                    || v.parse::<f32>().is_ok()
                    || v.to_lowercase().starts_with("rotasim_")
                    || own.drives.iter().any(|(d, _)| d.eq_ignore_ascii_case(v))
                {
                    continue;
                }
                own.drives.push((v.to_string(), part_of(v)));
            }
        }
        own.chair = chair_meshes(model);
        own.spaces = chair_spaces(model);
        own
    }

    /// Whether the bus has a lift of its own (then RotaSim draws none).
    pub fn has_lift(&self) -> bool {
        !self.drives.is_empty()
    }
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
        .or_insert_with(|| Arc::new(OwnLift::of(model)))
        .clone()
}
