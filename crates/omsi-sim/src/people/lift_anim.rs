//! RotaSim: how a wheelchair lift moves, by kind - the mechanism a real one has, as seen
//! in videos of them working (and, for the Brazilian stair-platform, its manual).
//!
//! The lift's truth stays `Lift::out` / `Lift::low` (0..1) and its goal; this is the
//! curve those follow and the phases a mod (or the generic platform's drawing) reads:
//! unfold, go down, the outer flap opens as a little ramp, wait, the flap shuts and
//! locks the chair, go up, fold away. Each axis eases in and out with a short settle
//! at both ends inside its seconds, so nothing starts or stops with a jerk, and a
//! reversal halfway retraces the same curve with no jump.
//!
//! Kinds, as they work in the real world:
//! - `Escada`: the Brazilian high-floor centre-door stair-platform (ABNT NBR 15646):
//!   stowed as two steps in the doorway, the steps align into a flat platform at the
//!   floor, it goes down to the kerb, the front ramp-stop folds down for the chair and
//!   up to lock it, and at the floor it is a stair again. Manual figures: 0.08-0.10 m/s,
//!   1.1 m of travel, 45 s for the whole stair-platform-stair change. The game runs it
//!   at roughly 40-50 % of that time (the down leg's 5 s for ~1 m is about twice the
//!   manual's speed), so a stop does not stall for a minute.
//! - `Gaveta`: a cassette under the floor: the carriage slides out flat, the handrails
//!   swing up, it goes down level, the outer flap folds down as a ramp.
//! - `Dobravel`: stowed upright inside the door, it swings out to horizontal at the
//!   floor and goes down on parallel arms; the outer barrier folds down as a ramp and
//!   up first to lock the chair before rising. (Video estimate: unfold 5-8 s, down
//!   8-12 s; the game about half.)
//! - `Paralelo`: the paratransit parallel-arm lift at a side or rear door, same
//!   kinematics as `Dobravel` on a bigger platform.
//! - `Geladeira`: stowed upright in its compartment, it opens swinging out like a
//!   fridge door until horizontal, goes down level with the outer flap as a ramp, and
//!   stows in the reverse order, shutting into the compartment.
//! - `Rampa`: a low-floor ramp unfolding to the kerb; no up and down, the chair rolls
//!   straight between kerb and floor.
//!
//! Times for kinds other than `Escada` are video/observation estimates, scaled the
//! same way; none is a measurement.

/// Which mechanism a bus's lift is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiftKind {
    /// Brazilian stair-platform at a high-floor centre door: the default.
    #[default]
    Escada,
    /// Cassette sliding out from under the floor.
    Gaveta,
    /// Folded upright in the doorway, swinging out.
    Dobravel,
    /// Paratransit parallel arms.
    Paralelo,
    /// Upright in a compartment, opening like a fridge door.
    Geladeira,
    /// Low-floor ramp.
    Rampa,
}

impl LiftKind {
    /// The kind a word names (`[elevador_tipo]` in `rotasim_acessibilidade.cfg`, in
    /// Portuguese or English), none for a word that names no kind.
    pub fn parse(word: &str) -> Option<LiftKind> {
        let w = word
            .trim()
            .to_lowercase()
            .replace(['á', 'à', 'â'], "a")
            .replace(['é', 'ê'], "e")
            .replace('í', "i")
            .replace(['ó', 'ô'], "o")
            .replace('ú', "u")
            .replace('ç', "c");
        Some(match w.as_str() {
            "escada" | "stair" | "degrau" | "plataforma-escada" | "escada-plataforma" => {
                LiftKind::Escada
            }
            "gaveta" | "cassete" | "cassette" | "drawer" | "underfloor" | "sob-piso" => {
                LiftKind::Gaveta
            }
            "dobravel" | "folding" | "fold-out" | "foldout" => LiftKind::Dobravel,
            "paralelo" | "parallel" | "paratransit" | "bracos-paralelos" => LiftKind::Paralelo,
            "geladeira" | "fridge" | "refrigerator" | "compartimento" => LiftKind::Geladeira,
            "rampa" | "ramp" => LiftKind::Rampa,
            _ => return None,
        })
    }

    /// The kind a lift mesh's file name hints at, where it hints at one: a stair's
    /// steps, a fridge compartment, a ramp. None: no hint (the caller defaults).
    pub fn hinted_by(mesh_file: &str) -> Option<LiftKind> {
        let f = mesh_file.to_lowercase();
        if f.contains("geladeira") || f.contains("fridge") || f.contains("compartimento") {
            Some(LiftKind::Geladeira)
        } else if f.contains("degrau") || f.contains("escada") || f.contains("stair") {
            Some(LiftKind::Escada)
        } else if f.contains("gaveta") || f.contains("cassete") || f.contains("cassette") {
            Some(LiftKind::Gaveta)
        } else if f.contains("rampa") || f.contains("rampe") || f.contains("ramp") {
            // (a platform called a ramp that goes up and down, the Caio's `Rampa2sobe`,
            // is no ramp: `own_lift` already tells those apart by the platform words)
            if ["sobe", "desce", "elev", "plataforma", "platform"]
                .iter()
                .any(|w| f.contains(w))
            {
                None
            } else {
                Some(LiftKind::Rampa)
            }
        } else {
            None
        }
    }

    /// Seconds to unfold/out (or fold away) and to go down (or up), the flap's seconds
    /// to open or shut, scaled to the game (see the module note). `Escada` keeps the
    /// lift's long-standing 3 s / 5 s, which is that scaling of the manual's figures.
    pub fn seconds(self) -> (f32, f32, f32) {
        match self {
            LiftKind::Escada => (3.0, 5.0, 0.8),
            LiftKind::Gaveta => (4.0, 6.0, 0.8),
            LiftKind::Dobravel | LiftKind::Paralelo => (4.0, 6.0, 0.9),
            LiftKind::Geladeira => (4.5, 6.0, 0.9),
            LiftKind::Rampa => (4.0, 4.0, 0.6),
        }
    }

    /// Whether the platform swings down from upright (drawn turning, not sliding).
    pub fn swings(self) -> bool {
        matches!(
            self,
            LiftKind::Dobravel | LiftKind::Paralelo | LiftKind::Geladeira
        )
    }
}

/// Where in its cycle the lift is, for the drawing and for a mod's script
/// (`RotaSim_Lift_Phase`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiftPhase {
    /// Stowed away.
    #[default]
    Stowed,
    /// Unfolding / coming out to the floor.
    Unfolding,
    /// Going down to the kerb.
    Lowering,
    /// The outer flap opening as a ramp at the kerb.
    FlapOpening,
    /// Down at the kerb, flap open: the chair rolls on or off.
    AtKerb,
    /// The flap shutting and locking the chair before rising (or before folding).
    FlapClosing,
    /// Going up to the floor.
    Raising,
    /// Out at the floor: the chair rolls between platform and bus.
    AtFloor,
    /// Folding away.
    Folding,
}

impl LiftPhase {
    /// The value the bus's script reads (`RotaSim_Lift_Phase`).
    pub fn number(self) -> f32 {
        match self {
            LiftPhase::Stowed => 0.0,
            LiftPhase::Unfolding => 1.0,
            LiftPhase::Lowering => 2.0,
            LiftPhase::FlapOpening => 3.0,
            LiftPhase::AtKerb => 4.0,
            LiftPhase::FlapClosing => 5.0,
            LiftPhase::Raising => 6.0,
            LiftPhase::AtFloor => 7.0,
            LiftPhase::Folding => 8.0,
        }
    }

    /// Whether the mechanism is on the move (the warning light and beep's phase).
    pub fn moving(self) -> bool {
        !matches!(
            self,
            LiftPhase::Stowed | LiftPhase::AtKerb | LiftPhase::AtFloor
        )
    }
}

/// One axis eased: linear progress `p` (0..1, by time) to position, with a settle
/// held at each end inside the axis's seconds and a smooth accelerate/brake between.
/// Monotonic, 0 at 0 and 1 at 1, and retraced exactly on a reversal.
pub fn eased(p: f32) -> f32 {
    const SETTLE: f32 = 0.08;
    let p = p.clamp(0.0, 1.0);
    if p <= SETTLE {
        0.0
    } else if p >= 1.0 - SETTLE {
        1.0
    } else {
        let q = (p - SETTLE) / (1.0 - 2.0 * SETTLE);
        0.5 - 0.5 * (std::f32::consts::PI * q).cos()
    }
}

/// The linear progress an eased position came from (the inverse of `eased`, the
/// settle ends reading as their edge): where a lift set from outside (the bus's own
/// switches, a timetable bus's clock) resumes its curve from.
pub fn uneased(v: f32) -> f32 {
    const SETTLE: f32 = 0.08;
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0 {
        0.0
    } else if v >= 1.0 {
        1.0
    } else {
        let q = (1.0 - 2.0 * v).acos() / std::f32::consts::PI;
        SETTLE + q * (1.0 - 2.0 * SETTLE)
    }
}

/// The flap's place (0 shut as a roll-stop/lock, 1 open as a ramp) one step of `dt`
/// towards where it belongs: open only down at the kerb with the lift staying there,
/// shut at every other time - before rising it locks the chair, as the real one's
/// ramp-stop does. `hold_open` keeps it open while a chair is still rolling over it.
pub fn flap_step(flap: f32, dt: f32, kind: LiftKind, open: bool) -> f32 {
    let step = dt.max(0.0) / kind.seconds().2;
    if open {
        (flap + step).min(1.0)
    } else {
        (flap - step).max(0.0)
    }
}

/// The phase of a lift at (`out`, `low`, `flap`) heading for `goal` (0 stowed,
/// 1 level, 2 ground, as `LiftGoal::number`), `moving` while its axes are travelling.
pub fn phase_of(out: f32, low: f32, flap: f32, goal: f32, moving: bool) -> LiftPhase {
    if out <= 0.0 && low <= 0.0 {
        return LiftPhase::Stowed;
    }
    if out >= 1.0 && low >= 1.0 {
        return match (goal, flap) {
            (2.0, f) if f >= 1.0 => LiftPhase::AtKerb,
            (2.0, _) => LiftPhase::FlapOpening,
            _ if flap > 0.0 => LiftPhase::FlapClosing,
            _ => LiftPhase::Raising,
        };
    }
    if out >= 1.0 && low <= 0.0 {
        return if goal == 0.0 && moving {
            LiftPhase::Folding
        } else if goal == 2.0 {
            LiftPhase::Lowering
        } else {
            LiftPhase::AtFloor
        };
    }
    if low > 0.0 {
        return if goal == 2.0 {
            LiftPhase::Lowering
        } else {
            LiftPhase::Raising
        };
    }
    if goal == 0.0 {
        LiftPhase::Folding
    } else {
        LiftPhase::Unfolding
    }
}
