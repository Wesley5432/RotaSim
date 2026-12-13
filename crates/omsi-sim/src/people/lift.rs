//! RotaSim: a wheelchair lift at a door of the player's bus, worked by the driver (the
//! `wheelchair_lift` shortcut, Alt+L by default, or the touch button).
//!
//! The platform lies stowed under the floor by the door on the kerb side nearest the middle
//! of the bus (`lift_door`). A press sends it where its rider needs it (`LiftGoal::next_for`):
//! out and down to the kerb for one getting on, then up with them, then away; out at the
//! floor for one getting off, then down with them, then away. It moves only while the bus stands still with that
//! door open, `OUT_SECONDS` to come out or go in and `DOWN_SECONDS` to go down or up.
//!
//! With the lift on (`lift_on`, the settings' `pax_wheelchair_lift`), a wheelchair passenger
//! of the player's bus waits on the kerb in front of it, rolls on once it is down, rides it up
//! and rolls in once it is at the floor; getting off, the other way round. Timetable buses
//! keep the ramp that goes out by itself (`wheelchair`).
//!
//! The app draws the platform unless the bus's own model has a working one, and hands its
//! state to the bus's script (`RotaSim_Lift_Out`, `RotaSim_Lift_Low`, `RotaSim_Lift_Goal`).
//!
//! RotaSim: the lift is universal. A bus whose doors name no path point (or which has no
//! door in its cabin file at all) still gets one, at a threshold worked out from the cabin
//! it does have - the path point nearest the middle on the kerb side, else the floor by
//! its places - so Alt+L and a wheelchair rider work on every bus, animated lift or not.
//! A timetable bus shows the same platform while its ramp clock runs (`ai_lifts`).

use super::lift_anim::{LiftPhase, eased, flap_step, phase_of, uneased};
pub use super::lift_anim::LiftKind;
use super::wheelchair::{WHEELCHAIR_SEAT, WheelchairNote};
use super::*;

/// The platform: across the bus (out from its side) and along it (m).
pub const PLATFORM_OUT: f32 = 1.1;
pub const PLATFORM_ALONG: f32 = 0.9;
/// Seconds to come out from under the floor (or go back), and to go down to the kerb (or up).
pub const OUT_SECONDS: f32 = 3.0;
pub const DOWN_SECONDS: f32 = 5.0;
/// Slower than this (m/s) the bus stands still for the lift.
const LIFT_STILL: f64 = 0.3;
/// Seconds between warnings while the bus rolls with the lift still out: the driver
/// is told again and again, not once and then left to forget the platform.
pub const LIFT_WARN_EVERY: f64 = 5.0;
/// How far under the floor the stowed platform lies (m).
const STOWED_BELOW: f32 = 0.12;
/// Seconds a rider may stand on a lift that travels nowhere between its ends before
/// RotaSim takes it over and sends it to the nearer end (`lift_frame`'s rescue).
const LIFT_RESCUE_S: f64 = 3.0;
/// No travelling phase with a rider lasts longer than this before the watchdog
/// takes the platform to the nearer end.
const LIFT_WATCHDOG_S: f64 = 25.0;
/// Seconds a wheelchair rolls between kerb and platform, or platform and floor.
pub const LIFT_ROLL_S: f64 = 1.8;

/// Where the driver sends the lift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiftGoal {
    /// Under the floor.
    #[default]
    Stowed,
    /// Out at the door, at the floor's height.
    Level,
    /// Out and down at the kerb.
    Ground,
}

impl LiftGoal {
    /// The next press of the lift key: out and down, up, away. A ramp has no floor stop:
    /// out to the kerb, away.
    pub fn next(self, ramp: bool) -> LiftGoal {
        match self {
            LiftGoal::Stowed => LiftGoal::Ground,
            _ if ramp => LiftGoal::Stowed,
            LiftGoal::Ground => LiftGoal::Level,
            LiftGoal::Level => LiftGoal::Stowed,
        }
    }

    /// The next press of the lift key, by who is at the lift: a ramp out and away; a
    /// platform out and down to the kerb, or up to the floor first for a rider leaving the bus;
    /// with a rider on it, on to the other end (the floor from the kerb, the kerb from the
    /// floor); with nobody on it, away.
    pub fn next_for(self, ramp: bool, on_it: bool, leaving: bool) -> LiftGoal {
        if ramp {
            return self.next(true);
        }
        match self {
            LiftGoal::Stowed if leaving => LiftGoal::Level,
            LiftGoal::Stowed => LiftGoal::Ground,
            LiftGoal::Ground if on_it => LiftGoal::Level,
            LiftGoal::Level if on_it => LiftGoal::Ground,
            LiftGoal::Ground | LiftGoal::Level => LiftGoal::Stowed,
        }
    }

    /// The value the bus's script reads (`RotaSim_Lift_Goal`).
    pub fn number(self) -> f32 {
        match self {
            LiftGoal::Stowed => 0.0,
            LiftGoal::Level => 1.0,
            LiftGoal::Ground => 2.0,
        }
    }
}

/// The lift of the player's bus.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lift {
    /// The cabin it was made for (`Arc::as_ptr`): a new bus gets a new lift.
    pub cabin: usize,
    /// Its door: the threshold point (bus frame), its path point (none where the cabin
    /// names none and has no path network either: the threshold is worked out, see
    /// `lift_door`), its side (+1 right, -1 left), the bus side's distance from the middle
    /// there, and its number front to back among the bus's doors (from 0, for the
    /// driver's notes).
    pub at: Vec3,
    pub point: Option<usize>,
    pub side: f32,
    pub half: f32,
    pub door: usize,
    /// 0 stowed under the floor .. 1 out at the door, at the floor's height.
    pub out: f32,
    /// 0 at the floor .. 1 down at the kerb.
    pub low: f32,
    pub goal: LiftGoal,
    /// The driver was told the lift is still out (the door shut on it, or the bus
    /// moved off with it out), and when (`PeopleSim::time`): while the bus rolls it
    /// is said again every `LIFT_WARN_EVERY` seconds.
    pub warned: bool,
    pub warned_at: f64,
    /// Last frame: the bus was rolling, its door was shut (the lift held still).
    pub rolling: bool,
    pub door_shut: bool,
    /// The bus's own lift (`own_lift`) was moved by this one last frame.
    pub own_driven: bool,
    /// RotaSim: the bus's own lift is moved by its own switches (not Alt+L): this one
    /// follows it (`follow_own_lift`), and riders use it as it stands.
    pub mirrored: bool,
    /// RotaSim: the top of the bus's own platform now, the middle of its floor (bus frame),
    /// where its model has one RotaSim moves (`lift_mesh`): the rider rides on it, not on
    /// RotaSim's own platform's place.
    pub deck: Option<Vec3>,
    /// The bus's own lift is a ramp (`OwnLift::ramp`): out to the kerb and away, a wheelchair
    /// rolling straight between the kerb and the floor over it.
    pub ramp: bool,
    /// RotaSim: the bus's own platform is there to be seen (its meshes shown, moved by
    /// this lift, by its scripts, or by `RotaSim_Lift_Out`): the app draws RotaSim's
    /// generic platform only where this is false, so a lift found by name alone - a
    /// variable no mesh reads, meshes of another layout hidden - never leaves the bus
    /// with no platform at all. Set by `drive_own_lift`.
    pub own_shown: bool,
    /// RotaSim: which mechanism it is (`lift_anim`): the generic platform is drawn as
    /// that mechanism and the axes take its seconds. The Brazilian stair-platform
    /// unless the bus's accessibility file or its meshes say otherwise.
    pub kind: LiftKind,
    /// The outer flap: 0 shut as a roll-stop locking the chair, 1 open as a ramp at
    /// the kerb (`lift_anim::flap_step`).
    pub flap: f32,
    /// The axes' linear progress behind `out`/`low`'s eased place (`lift_anim::eased`).
    pub lin_out: f32,
    pub lin_low: f32,
    /// It travelled last step (the warning light's and `RotaSim_Lift_Moving`'s truth).
    pub moving: bool,
    /// A chair is rolling on or off over the flap: the platform holds still for them.
    pub hold: bool,
    /// Since when (`PeopleSim::time`) a rider has stood on it with it neither at the
    /// floor nor at the kerb and not travelling (0: not so): the rescue clock that
    /// keeps nobody stuck on it for ever (`lift_rescue`).
    pub stuck_since: f64,
    /// Watchdog: the phase last seen and since when (`PeopleSim::time`), so no
    /// phase with a rider on it lasts for ever (`lift_watchdog`).
    pub phase_seen: f32,
    pub phase_since: f64,
}

/// RotaSim: the top of the platform of bus `bus`'s own animated lift where it is now
/// (`lift_mesh::deck_now`), of the meshes shown; none far off the door's inside `at`.
fn deck_of_bus(bus: &crate::VehicleInstance, at: Vec3) -> Option<Vec3> {
    super::lift_mesh::points_of(&bus.ty.model.path)
        .and_then(|pts| {
            let shown = |k: usize| bus.mesh_props.get(k).is_none_or(|p| p.visible);
            super::lift_mesh::deck_now(&pts, &bus.mesh_transforms, shown)
        })
        .filter(|d| d.truncate().distance(at.truncate()) < DECK_REACH)
}

/// RotaSim: the farthest (m, in plan) the top of a bus's own animated platform may be from
/// its door's inside to be taken for it.
const DECK_REACH: f32 = 3.0;

impl Lift {
    /// A lift, stowed, at door `d` of a bus whose cabin is `cabin` (its address), the door
    /// numbered `door` front to back.
    pub fn at_door(cabin: usize, d: &Door, door: usize) -> Lift {
        Lift {
            cabin,
            at: d.inside,
            point: d.point,
            side: d.side,
            half: (d.outside.x.abs() - DOOR_OUT).max(0.5),
            door,
            out: 0.0,
            low: 0.0,
            goal: LiftGoal::Stowed,
            warned: false,
            warned_at: 0.0,
            rolling: false,
            door_shut: false,
            own_driven: false,
            mirrored: false,
            deck: None,
            ramp: false,
            own_shown: false,
            kind: LiftKind::default(),
            flap: 0.0,
            lin_out: 0.0,
            lin_low: 0.0,
            moving: false,
            hold: false,
            stuck_since: 0.0,
            phase_seen: 0.0,
            phase_since: 0.0,
        }
    }

    /// One step of `dt` seconds towards the goal; none unless `may_move` (the bus still, the
    /// door open). True when it moved. The axes follow the mechanism's curve
    /// (`lift_anim::eased`: settle, accelerate, brake, settle, inside the kind's
    /// seconds), the flap opens only down at the kerb and shuts - locking the chair -
    /// before the platform may rise or fold, and while a chair rolls over it (`hold`)
    /// the platform stands still. A reversal retraces the same curve, no jump.
    pub fn step(&mut self, dt: f32, may_move: bool) -> bool {
        self.moving = false;
        if dt <= 0.0 {
            return false;
        }
        // (set from outside - the bus's own switches, a timetable clock: resume the
        // curve from where the platform stands)
        if (eased(self.lin_out) - self.out).abs() > 0.02 {
            self.lin_out = uneased(self.out);
        }
        if (eased(self.lin_low) - self.low).abs() > 0.02 {
            self.lin_low = uneased(self.low);
        }
        let before = (self.out, self.low, self.flap);
        // the flap first: open at the kerb while staying there (or while a chair is
        // still rolling over it), shut before anything else may travel
        let flap_open =
            self.out >= 1.0 && self.low > 0.8 && (self.goal == LiftGoal::Ground || self.hold);
        if may_move {
            self.flap = flap_step(self.flap, dt, self.kind, flap_open);
        }
        if !may_move || self.hold {
            self.moving = before != (self.out, self.low, self.flap);
            return self.moving;
        }
        if self.flap > 0.0 && !flap_open {
            // still locking the chair: the platform does not rise under an open flap
            self.moving = before != (self.out, self.low, self.flap);
            return self.moving;
        }
        let (out_s, down_s, _) = self.kind.seconds();
        let (dout, dlow) = (dt / out_s, dt / down_s);
        match self.goal {
            LiftGoal::Ground if self.lin_out < 1.0 => self.lin_out = (self.lin_out + dout).min(1.0),
            LiftGoal::Ground => self.lin_low = (self.lin_low + dlow).min(1.0),
            LiftGoal::Level if self.lin_low > 0.0 => self.lin_low = (self.lin_low - dlow).max(0.0),
            LiftGoal::Level => self.lin_out = (self.lin_out + dout).min(1.0),
            LiftGoal::Stowed if self.lin_low > 0.0 => self.lin_low = (self.lin_low - dlow).max(0.0),
            LiftGoal::Stowed => self.lin_out = (self.lin_out - dout).max(0.0),
        }
        (self.out, self.low) = (eased(self.lin_out), eased(self.lin_low));
        self.moving = before != (self.out, self.low, self.flap);
        self.moving
    }

    /// Where in its cycle it is (`lift_anim::LiftPhase`).
    pub fn phase(&self) -> LiftPhase {
        phase_of(
            self.out,
            self.low,
            self.flap,
            self.goal.number(),
            self.moving,
        )
    }

    /// Set where it stands from outside (the bus's own switches followed, a timetable
    /// bus's clock): the curve and the flap follow, so the phase reads true.
    pub fn place(&mut self, out: f32, low: f32) {
        (self.out, self.low) = (out.clamp(0.0, 1.0), low.clamp(0.0, 1.0));
        (self.lin_out, self.lin_low) = (uneased(self.out), uneased(self.low));
        self.flap = if self.down() { 1.0 } else { 0.0 };
    }

    /// Its state as one line (kind, goal, out, low, flap), and back: saving and
    /// loading in the middle of any phase restores the same mechanism state.
    pub fn save_line(&self) -> String {
        format!(
            "{:?} {} {:.6} {:.6} {:.6}",
            self.kind,
            self.goal.number(),
            self.out,
            self.low,
            self.flap
        )
    }
    pub fn restore_line(&mut self, line: &str) -> bool {
        let mut it = line.split_whitespace();
        let (Some(kind), Some(goal), Some(out), Some(low), Some(flap)) =
            (it.next(), it.next(), it.next(), it.next(), it.next())
        else {
            return false;
        };
        let (Ok(goal), Ok(out), Ok(low), Ok(flap)) = (
            goal.parse::<f32>(),
            out.parse::<f32>(),
            low.parse::<f32>(),
            flap.parse::<f32>(),
        ) else {
            return false;
        };
        self.kind = match kind {
            "Gaveta" => LiftKind::Gaveta,
            "Dobravel" => LiftKind::Dobravel,
            "Paralelo" => LiftKind::Paralelo,
            "Geladeira" => LiftKind::Geladeira,
            "Rampa" => LiftKind::Rampa,
            _ => LiftKind::Escada,
        };
        self.goal = match goal as i32 {
            1 => LiftGoal::Level,
            2 => LiftGoal::Ground,
            _ => LiftGoal::Stowed,
        };
        self.place(out, low);
        self.flap = flap.clamp(0.0, 1.0);
        self.moving = false;
        true
    }

    pub fn stowed(&self) -> bool {
        self.out <= 0.0
    }
    /// The interlock: not stowed - in any phase but rest - the bus gets no
    /// traction (`vehicle::traction_torque`) and `RotaSim_Lift_Interlock` reads 1.
    pub fn interlocked(&self) -> bool {
        !self.stowed()
    }
    /// Out at the floor: a wheelchair rolls between it and the bus.
    pub fn level(&self) -> bool {
        self.out >= 1.0 && self.low <= 0.0
    }
    /// Down at the kerb: a wheelchair rolls on or off.
    pub fn down(&self) -> bool {
        self.out >= 1.0 && self.low >= 1.0
    }

    /// The middle of the platform's top (bus frame): from under the floor out past the bus
    /// side at the floor's height, then down to the ground (the bus frame's z 0).
    pub fn platform_top(&self) -> Vec3 {
        if let Some(d) = self.deck {
            return d;
        }
        let x_in = self.half - PLATFORM_OUT * 0.5 - 0.05;
        let x_out = self.half + PLATFORM_OUT * 0.5 + 0.02;
        let x = x_in + (x_out - x_in) * self.out;
        let floor = self.at.z.max(0.0);
        let z = floor - STOWED_BELOW * (1.0 - self.out);
        Vec3::new(self.side * x, self.at.y, z * (1.0 - self.low))
    }

    /// Where a wheelchair waits on the kerb for the platform, in front of it (bus frame).
    pub fn kerb_spot(&self) -> Vec3 {
        if let Some(d) = self.deck {
            // (in front of the bus's own platform, where it comes down)
            let out = self.half.max(d.x.abs() - 0.4) + PLATFORM_OUT + 0.6;
            return Vec3::new(self.side * out, d.y, 0.0);
        }
        let x = self.half + PLATFORM_OUT + 0.6;
        Vec3::new(self.side * x, self.at.y, 0.0)
    }

    /// The heading (degrees, the bus frame's) of somebody facing into the bus from the lift.
    pub fn facing_in(&self) -> f64 {
        -90.0 * f64::from(self.side)
    }
}

/// The door the lift of a bus is at, with its number front to back among the bus's doors:
/// of its doors with a path point on the kerb side (on the right, on the left where the
/// traffic keeps left), the one nearest the middle of the bus (`centre_y`, bus frame);
/// with none there, of all of them.
///
/// RotaSim: every bus has one. Where no door names a path point, the door nearest the
/// middle is taken and its threshold worked out from the cabin's path network (the point
/// nearest the middle on that side, at a floor's height); where there is no path network
/// either, from its places' floor; where the cabin has no door at all, a threshold on the
/// kerb side at the middle, as wide as its places say. The platform, Alt+L and the rider
/// then work as on any other bus instead of the wheelchair passenger being left with no
/// lift because the mod's cabin file is thin.
pub fn lift_door(cabin: &Cabin, centre_y: f32) -> (Door, usize) {
    let kerb = if LEFT_HAND.load(std::sync::atomic::Ordering::Relaxed) {
        -1.0
    } else {
        1.0
    };
    // the doors front to back, an entry that is an exit too once
    let mut doors: Vec<&Door> = Vec::new();
    for d in cabin
        .entries
        .iter()
        .chain(&cabin.exits)
        .filter(|d| d.point.is_some())
    {
        if !doors.iter().any(|u| u.point == d.point) {
            doors.push(d);
        }
    }
    doors.sort_by(|a, b| b.inside.y.total_cmp(&a.inside.y));
    // (RotaSim: the bus's accessibility file names it)
    if let Some(k) = cabin.access.as_ref().and_then(|a| a.door)
        && let Some(d) = doors.get(k)
    {
        return ((*d).clone(), k);
    }
    let gap = |d: &Door| (d.inside.y - centre_y).abs();
    let nearest = |kerb_only: bool| {
        doors
            .iter()
            .enumerate()
            .filter(|(_, d)| !kerb_only || d.side == kerb)
            .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)))
            .map(|(k, d)| ((*d).clone(), k))
    };
    if let Some(found) = nearest(true).or_else(|| nearest(false)) {
        return found;
    }
    // No door with a path point: the doors there are, front to back, an entry that is an
    // exit too (same side, same place) once. Their `inside` is a made-up place where the
    // point was missing, so only their side and their outside (the bus's width) are read.
    let mut plain: Vec<&Door> = Vec::new();
    for d in cabin.entries.iter().chain(&cabin.exits) {
        if !plain
            .iter()
            .any(|u| u.side == d.side && (u.inside.y - d.inside.y).abs() < 0.01)
        {
            plain.push(d);
        }
    }
    plain.sort_by(|a, b| b.inside.y.total_cmp(&a.inside.y));
    let named = cabin.access.as_ref().and_then(|a| a.door);
    let pick = named
        .and_then(|k| plain.get(k).map(|d| (*d, k)))
        .or_else(|| {
            plain
                .iter()
                .enumerate()
                .filter(|(_, d)| d.side == kerb)
                .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)))
                .map(|(k, d)| (*d, k))
        })
        .or_else(|| plain.first().map(|d| (*d, 0)));
    let (side, half, door) = match pick {
        Some((d, k)) => (d.side, (d.outside.x.abs() - DOOR_OUT).max(0.5), k),
        // no door at all: the kerb side, as wide as the places (a city bus's 1.25 m
        // where it has none either)
        None => (
            kerb,
            cabin
                .seats
                .iter()
                .map(|s| s.pos.x.abs() + 0.35)
                .fold(1.25f32, f32::max)
                .clamp(0.5, 1.6),
            0,
        ),
    };
    // The threshold: the path point nearest the middle on that side at a floor's height
    // (the rider walks the paths from it), else the floor by the places nearest the
    // middle, else a city bus's floor at the middle.
    let points = &cabin.graph.points;
    let point = points
        .iter()
        .enumerate()
        .filter(|(_, p)| p.x * side > 0.3 && (0.05..=1.6).contains(&p.z))
        .min_by(|a, b| {
            (a.1.y - centre_y)
                .abs()
                .total_cmp(&(b.1.y - centre_y).abs())
        })
        .map(|(k, _)| k)
        .or_else(|| {
            points
                .iter()
                .enumerate()
                .filter(|(_, p)| (0.05..=1.6).contains(&p.z))
                .min_by(|a, b| {
                    (a.1.y - centre_y)
                        .abs()
                        .total_cmp(&(b.1.y - centre_y).abs())
                })
                .map(|(k, _)| k)
        });
    let inside = match point {
        Some(k) => {
            let p = points[k];
            Vec3::new(
                side * (half - 0.1).max(p.x.abs().min(half - 0.05)),
                p.y,
                p.z,
            )
        }
        None => {
            let floor = cabin
                .seats
                .iter()
                .map(|s| s.floor.z)
                .filter(|z| (0.05..=1.6).contains(z))
                .fold(f32::MAX, f32::min);
            let y = cabin
                .seats
                .iter()
                .map(|s| s.pos.y)
                .min_by(|a, b| (a - centre_y).abs().total_cmp(&(b - centre_y).abs()))
                .unwrap_or(centre_y);
            Vec3::new(
                side * (half - 0.1),
                y,
                if floor == f32::MAX { 0.4 } else { floor },
            )
        }
    };
    let number = door;
    let door = Door {
        inside,
        point,
        outside: Vec3::new(side * (half + DOOR_OUT), inside.y, 0.0),
        side,
        queue_dir: -1.0,
        sells: false,
        button: false,
        wait: inside,
        group: 0,
        part: (0, number),
    };
    (door, number)
}

/// How far out and down a timetable bus's platform is `elapsed` seconds into its ramp
/// clock (`ai_lifts`): out over `OUT_SECONDS`, down over `DOWN_SECONDS` (together the
/// ramp's `RAMP_SECONDS`, when the rider rolls), down while they roll in or out, then up
/// and away over the same seconds again. None once it is stowed for good.
pub fn ramp_platform(elapsed: f64) -> Option<(f32, f32)> {
    const HOLD: f64 = 6.0;
    let (out_s, down_s) = (f64::from(OUT_SECONDS), f64::from(DOWN_SECONDS));
    let cycle = out_s + down_s;
    if !(0.0..cycle + HOLD + cycle).contains(&elapsed) {
        return None;
    }
    let (o, low) = if elapsed < out_s {
        (elapsed / out_s, 0.0)
    } else if elapsed < cycle {
        (1.0, (elapsed - out_s) / down_s)
    } else if elapsed < cycle + HOLD {
        (1.0, 1.0)
    } else if elapsed < cycle + HOLD + down_s {
        (1.0, 1.0 - (elapsed - cycle - HOLD) / down_s)
    } else {
        (1.0 - (elapsed - cycle - HOLD - down_s) / out_s, 0.0)
    };
    Some((eased(o as f32), eased(low as f32)))
}

/// Whether the lift's door of bus `bn` is open: the entry or exit at its path point; a
/// worked-out threshold (`lift_door`) is open while any door of the bus is, and a bus
/// with no door in its cabin file counts as open while it stands (the lift's own still
/// check is what holds it then) - never a platform that cannot move at all.
fn open_at(bn: &BusNow, lift: &Lift) -> bool {
    if let Some(pt) = lift.point
        && bn
            .cabin
            .entries
            .iter()
            .chain(&bn.cabin.exits)
            .any(|d| d.point == Some(pt))
    {
        let open = |doors: &[Door], states: &[bool]| {
            doors
                .iter()
                .zip(states)
                .any(|(d, o)| d.point == Some(pt) && *o)
        };
        return open(&bn.cabin.entries, &bn.entry_open) || open(&bn.cabin.exits, &bn.exit_open);
    }
    bn.entry_open.iter().chain(&bn.exit_open).any(|o| *o)
        || (bn.cabin.entries.is_empty() && bn.cabin.exits.is_empty())
}

fn cabin_key(bn: &BusNow) -> usize {
    Arc::as_ptr(&bn.cabin) as usize
}

impl PeopleSim {
    /// The lift this frame (`pax_frame`): made for the player's bus when it has none (or a
    /// new bus), moved towards its goal while the bus stands with the door open; the driver
    /// told once when the bus moves off with it out.
    pub(super) fn lift_frame(&mut self, dt: f32, buses: &[BusNow]) {
        if !self.lift_on {
            self.lift = None;
            return;
        }
        let Some(bn) = buses.iter().find(|b| b.id == BusId::Player) else {
            return;
        };
        if self.lift.is_none_or(|l| l.cabin != cabin_key(bn)) {
            let centre = bn.centre.y as f32;
            let (d, k) = lift_door(&bn.cabin, centre);
            self.lift = Some(Lift::at_door(cabin_key(bn), &d, k));
        }
        let (rolling_on, rider_on) = self.lift_rider_state();
        let Some(lift) = self.lift.as_mut() else {
            return;
        };
        // which mechanism it is: the bus's accessibility file first, a low threshold
        // a ramp, else the Brazilian stair-platform (`lift_anim`); the bus's own
        // meshes may still hint one in `drive_own_lift`
        if let Some(kind) = bn.cabin.access.as_ref().and_then(|a| a.kind) {
            lift.kind = kind;
            lift.ramp = kind == LiftKind::Rampa;
        } else if lift.ramp || lift.at.z < 0.32 {
            lift.kind = LiftKind::Rampa;
        }
        let still = bn.speed.abs() < LIFT_STILL;
        let open = open_at(bn, lift);
        (lift.rolling, lift.door_shut) = (!still, !open);
        // a chair rolling on or off holds the platform still; a rider standing on it
        // is never folded away with it, and never left stuck between the ends: a lift
        // that stands neither at the floor nor at the kerb with a rider on it - the
        // bus's own switches left it halfway, a goal of stowed under them - is taken
        // over after a few seconds and sent to the nearer end, where they get on or
        // off. (Rolling with the bus or a shut door holds it as before, with the
        // warning below; the rescue runs once it stands with the door open again.)
        lift.hold = rolling_on;
        if rider_on && !rolling_on {
            if lift.goal == LiftGoal::Stowed && !lift.stowed() {
                lift.mirrored = false;
                lift.goal = if lift.low < 0.5 {
                    LiftGoal::Level
                } else {
                    LiftGoal::Ground
                };
            }
            if lift.level() || lift.down() || lift.stowed() {
                lift.stuck_since = 0.0;
            } else if still && open && !lift.moving {
                if lift.stuck_since == 0.0 {
                    lift.stuck_since = self.time;
                } else if self.time - lift.stuck_since >= LIFT_RESCUE_S {
                    lift.mirrored = false;
                    lift.goal = if lift.low < 0.5 {
                        LiftGoal::Level
                    } else {
                        LiftGoal::Ground
                    };
                    lift.stuck_since = 0.0;
                }
            }
        } else {
            lift.stuck_since = 0.0;
        }
        // (watchdog: no phase with a rider on it lasts for ever - a door shut on
        // it, the bus rolling, the bus's own switches leaving it halfway: after
        // `LIFT_WATCHDOG_S` in one travelling phase it is taken to the nearer
        // end, where the rider can always get off or in)
        {
            let phase = lift.phase().number();
            if phase != lift.phase_seen {
                lift.phase_seen = phase;
                lift.phase_since = self.time;
            } else if (rider_on || rolling_on)
                && !matches!(phase, 0.0 | 4.0 | 7.0)
                && self.time - lift.phase_since >= LIFT_WATCHDOG_S
            {
                lift.mirrored = false;
                lift.goal = if lift.low < 0.5 {
                    LiftGoal::Level
                } else {
                    LiftGoal::Ground
                };
                lift.phase_since = self.time;
            }
        }
        // (the bus's own lift moved by its own switches: where it is, not where it goes)
        if !lift.mirrored {
            lift.step(dt, still && open);
        } else {
            lift.moving = false;
        }
        // (RotaSim: no interlock holds the player's bus - its script may make one of
        // `RotaSim_Lift_Interlock` - so the warning comes early and keeps coming:
        // as the door shuts on the platform still out, before the bus moves at all,
        // and again every few seconds while it rolls with it out. Standing with the
        // door open is the driver dealing with it: the warning is armed afresh)
        let now = self.time;
        if lift.stowed() || (still && open) {
            lift.warned = false;
        } else if !lift.warned || (!still && now - lift.warned_at >= LIFT_WARN_EVERY) {
            lift.warned = true;
            lift.warned_at = now;
            self.wheelchair_note = Some(WheelchairNote::LiftOut);
        }
    }

    /// The driver pressed the lift key: its next goal (out and down, up, away). None: the
    /// player's bus has no lift (the option off, or no door for one).
    pub fn lift_command(&mut self) -> Option<LiftGoal> {
        // a chair rolling on or off, or waiting at the kerb with the platform down
        // for them, or at the door with it level: the press waits - sending the
        // platform away under them is how a rider was left stuck at the lift
        // rolling on or off: the press queues where the platform goes next - the
        // hold and the flap keep it still until the chair is settled, then it goes
        if let Some(way) = (0..self.people.len())
            .find_map(|i| self.pax(i).and_then(|p| p.lift_roll).map(|(way, _, _)| way))
        {
            let lift = self.lift.as_mut()?;
            lift.mirrored = false;
            lift.goal = match way {
                0 => LiftGoal::Level,
                2 => LiftGoal::Ground,
                _ => LiftGoal::Stowed,
            };
            return Some(lift.goal);
        }
        if let Some(lift) = self.lift
            && ((lift.down() && self.lift_waiting(true))
                || (lift.level() && self.lift_waiting(false)))
        {
            return Some(lift.goal);
        }
        let (on_it, leaving) = self.lift_riders();
        let lift = self.lift.as_mut()?;
        // (Alt+L takes over from the bus's own switches)
        lift.mirrored = false;
        lift.goal = lift.goal.next_for(lift.ramp, on_it, leaving);
        Some(lift.goal)
    }

    /// Who is at the lift of the player's bus: somebody on its platform; a wheelchair rider in
    /// the bus on the way out (and nobody on the kerb waiting to get on).
    fn lift_riders(&self) -> (bool, bool) {
        let (mut on_it, mut leaving, mut boarding) = (false, false, false);
        for i in 0..self.people.len() {
            let Some(p) = self.pax(i) else { continue };
            on_it |= p.on_lift || p.lift_roll.is_some();
            if self.people[i].wheelchair {
                leaving |= p.task == Task::InBusToExit && p.inside == Some(BusId::Player);
                boarding |= p.task == Task::WalkingToBus && p.bus == Some(BusId::Player);
            }
        }
        (on_it, leaving && !boarding)
    }

    /// A chair rolling on or off the lift, and a rider standing on its platform.
    fn lift_rider_state(&self) -> (bool, bool) {
        let (mut rolling, mut on) = (false, false);
        for i in 0..self.people.len() {
            if let Some(p) = self.pax(i) {
                rolling |= p.lift_roll.is_some();
                on |= p.on_lift;
            }
        }
        (rolling, on)
    }

    /// A wheelchair rider about to use the platform as it stands: waiting at the kerb
    /// to get on (`boarding`), or at the lift's door inside to get off.
    fn lift_waiting(&self, boarding: bool) -> bool {
        (0..self.people.len()).any(|i| {
            self.people[i].wheelchair
                && self.pax(i).is_some_and(|p| {
                    if boarding {
                        p.task == Task::WalkingToBus
                            && p.bus == Some(BusId::Player)
                            && p.st == 3
                            && !p.on_lift
                    } else {
                        p.task == Task::InBusToExit && p.st == 7 && !p.on_lift
                    }
                })
        })
    }

    /// The lift of the player's bus, as it is now.
    pub fn lift_now(&self) -> Option<&Lift> {
        self.lift.as_ref()
    }

    /// RotaSim: the lifts of timetable (AI) buses to draw now, one per bus: while a
    /// wheelchair rider's ramp clock runs at its door (`wheelchair::chair_ramp`, the
    /// `RAMP_SECONDS` the bus stands with the door open), the generic platform comes out
    /// and down over the same seconds the player's does (`OUT_SECONDS` + `DOWN_SECONDS`
    /// is the ramp's clock), stays down while the rider rolls in or out, then goes up
    /// and away - all of it only while the bus stands with that door open, so it never
    /// rolls with the bus. The rider's own timing is untouched: this is the platform
    /// made visible, where before the ramp was only a wait. A timetable bus's own lift
    /// meshes are not driven, so the generic platform is drawn for it as for a bus with
    /// none.
    pub fn ai_lifts(&self, buses: &[BusNow]) -> Vec<(BusId, Lift)> {
        let mut out = Vec::new();
        self.ai_lifts_into(buses, &mut out);
        out
    }

    /// `ai_lifts` into `out` (cleared first, its buffer kept: the frame snapshot's).
    pub fn ai_lifts_into(&self, buses: &[BusNow], out: &mut Vec<(BusId, Lift)>) {
        out.clear();
        for (i, person) in self.people.iter().enumerate() {
            if !person.wheelchair {
                continue;
            }
            let Some(p) = self.pax(i) else { continue };
            let Some(since) = p.ramp_since else { continue };
            let (bus, leaving) = match p.task {
                Task::WalkingToBus => (p.bus, false),
                Task::InBusToExit | Task::InBusToPlace => (p.inside.or(p.bus), true),
                _ => continue,
            };
            let Some(bus) = bus.filter(|b| *b != BusId::Player) else {
                continue;
            };
            let Some(bn) = buses.iter().find(|b| b.id == bus) else {
                continue;
            };
            if bn.speed.abs() >= LIFT_STILL {
                continue;
            }
            let doors = if leaving && p.task == Task::InBusToExit {
                &bn.cabin.exits
            } else {
                &bn.cabin.entries
            };
            let states = if leaving && p.task == Task::InBusToExit {
                &bn.exit_open
            } else {
                &bn.entry_open
            };
            // the rider's door, else the lift door of the cabin as the player's is found
            let (door, number) = match p.door.and_then(|k| doors.get(k).map(|d| (d.clone(), k))) {
                Some(found) => found,
                None => lift_door(&bn.cabin, bn.centre.y as f32),
            };
            let open = match p.door {
                Some(k) => states.get(k).copied().unwrap_or(false),
                None => states.iter().any(|o| *o),
            };
            if !open {
                continue;
            }
            let Some((o, low)) = ramp_platform(self.time - since) else {
                continue;
            };
            let mut lift = Lift::at_door(cabin_key(bn), &door, number);
            if let Some(kind) = bn.cabin.access.as_ref().and_then(|a| a.kind) {
                lift.kind = kind;
                lift.ramp = kind == LiftKind::Rampa;
            } else if lift.at.z < 0.32 {
                lift.kind = LiftKind::Rampa;
                lift.ramp = true;
            }
            lift.place(o, low);
            lift.moving = low < 1.0 || o < 1.0;
            lift.goal = if low >= 1.0 {
                LiftGoal::Ground
            } else if o >= 1.0 {
                LiftGoal::Level
            } else {
                LiftGoal::Stowed
            };
            // one platform per bus: the one furthest along its way
            match out.iter_mut().find(|(b, _)| *b == bus) {
                Some((_, had)) if had.out + had.low >= lift.out + lift.low => {}
                Some(slot) => slot.1 = lift,
                None => out.push((bus, lift)),
            }
        }
    }

    /// RotaSim: the lift bus `bus`'s own model has (`own_lift`) moved as this one is, while
    /// this one is out or on its way; once it is stowed again, set down at 0 a last time and
    /// left to the bus's own switches.
    pub fn drive_own_lift(&mut self, bus: &mut crate::VehicleInstance) {
        let Some(lift) = self.lift.as_mut() else {
            return;
        };
        let own = super::own_lift::cached(&bus.ty.model.path, &bus.ty.model);
        // the mechanism its own meshes hint at (a fridge compartment, steps, a ramp),
        // where the accessibility file did not name one
        if lift.kind == LiftKind::Escada
            && let Some(kind) = own
                .moved
                .iter()
                .chain(&own.lifted)
                .filter_map(|&k| bus.ty.model.meshes.get(k))
                .find_map(|m| LiftKind::hinted_by(&m.file))
        {
            lift.kind = kind;
        }
        if lift.ramp != own.ramp {
            lift.ramp = own.ramp;
            // (a ramp has no floor stop: one sent there goes out to the kerb)
            if lift.ramp && lift.goal == LiftGoal::Level {
                lift.goal = LiftGoal::Ground;
            }
        }
        // (RotaSim: a lift the model animates by variables none of the bus's scripts has
        // never moves: moved by this one, as one it does not animate)
        let dead = !own.drives.is_empty()
            && !own.lifted.is_empty()
            && own.drives.iter().all(|(n, _)| bus.var_slot(n).is_none());
        if dead {
            lift.mirrored = false;
            let moving: Vec<usize> = (0..bus.ty.meshes.len())
                .filter(|&k| own.lifted.contains(&bus.ty.meshes[k].def_index))
                .collect();
            lift.own_shown = moving
                .iter()
                .any(|&k| bus.mesh_props.get(k).is_none_or(|p| p.visible));
            bus.lift_shift = Some((moving, super::own_lift::OwnLift::moved_shift(lift)));
            lift.deck = deck_of_bus(bus, lift.at);
            return;
        }
        // (RotaSim: a lift the model does not animate is moved by this one, always)
        if !own.moved.is_empty() {
            lift.mirrored = false;
            // (the rider on the bus's own platform, as far out and down as it is now;
            // meshes of another layout, hidden, are no platform: the generic one is
            // drawn and ridden instead)
            lift.deck = None;
            lift.own_shown = (0..bus.ty.meshes.len()).any(|k| {
                own.moved.contains(&bus.ty.meshes[k].def_index)
                    && bus.mesh_props.get(k).is_none_or(|p| p.visible)
            });
            bus.lift_shift = Some(match super::lift_mesh::split_of(&bus.ty.model.path) {
                // (split as the bus was loaded: the platform out past the bus side, down to
                // the road)
                Some(s) => {
                    let by = super::lift_mesh::shift(
                        lift.side, lift.half, s.inner, s.bottom, lift.out, lift.low,
                    );
                    if lift.own_shown {
                        lift.deck = s.deck.map(|d| d + by);
                    }
                    (s.moving.clone(), by)
                }
                None => (
                    (0..bus.ty.meshes.len())
                        .filter(|&k| own.moved.contains(&bus.ty.meshes[k].def_index))
                        .collect(),
                    super::own_lift::OwnLift::moved_shift(lift),
                ),
            });
            return;
        }
        bus.lift_shift = None;
        // (RotaSim: the platform its model animates: the rider rides where it is now, in
        // front of it on the kerb; one far off the door is no platform. Shown only where
        // a mesh it moves is shown, or a mesh reads RotaSim's own lift variables: a
        // variable named as a lift that no shown mesh follows is no platform, and the
        // generic one is drawn in its place)
        lift.deck = deck_of_bus(bus, lift.at);
        lift.own_shown = (0..bus.ty.meshes.len()).any(|k| {
            bus.mesh_props.get(k).is_none_or(|p| p.visible)
                && (own.lifted.contains(&bus.ty.meshes[k].def_index)
                    || bus
                        .ty
                        .model
                        .meshes
                        .get(bus.ty.meshes[k].def_index)
                        .is_some_and(|def| {
                            def.animations.iter().any(|a| {
                                a.variable
                                    .trim()
                                    .to_lowercase()
                                    .starts_with("rotasim_lift_")
                            })
                        }))
        });
        // (RotaSim: a variable the model takes up as the lift goes down, upside down: set
        // stowed once as the lift is made, driven the other way round)
        let upside = super::lift_mesh::upside_down(bus, &own);
        if self.own_lift_seen.primed != Some(lift.cabin) {
            self.own_lift_seen.primed = Some(lift.cabin);
            for (k, (name, _)) in own.drives.iter().enumerate() {
                if upside[k] && lift.stowed() {
                    bus.set_var(name, own.scale.get(k).copied().unwrap_or(1.0));
                }
            }
        }
        let busy = (!lift.stowed() || lift.goal != LiftGoal::Stowed) && !lift.mirrored;
        if !busy && !lift.own_driven {
            // RotaSim: idle here: the bus's own switches may move its lift - followed
            let now = self.time;
            follow_own_lift(lift, &own, bus, &mut self.own_lift_seen, now, &upside);
            return;
        }
        for (k, (name, _)) in own.drives.iter().enumerate() {
            let v = if busy { own.value_of(k, lift) } else { 0.0 };
            let full = own.scale.get(k).copied().unwrap_or(1.0);
            bus.set_var(name, if upside[k] { full - v } else { v });
        }
        lift.own_driven = busy;
    }

    /// Whether wheelchair user `i` uses the lift of bus `bn` (the player's, with the option
    /// on and a lift made for it).
    pub(super) fn uses_lift(&self, i: usize, bn: &BusNow) -> bool {
        self.people[i].wheelchair
            && bn.id == BusId::Player
            && self.lift.is_some_and(|l| l.cabin == cabin_key(bn))
    }

    /// The lift's door of bus `bn`, if wheelchair users get on by its lift: the cabin's
    /// own door at its path point, else the worked-out threshold as a door (so the
    /// wheelchair space is still found by it on a bus with no door point).
    pub(super) fn lift_door_of(&self, bn: &BusNow) -> Option<Door> {
        let lift = self
            .lift
            .filter(|l| bn.id == BusId::Player && l.cabin == cabin_key(bn))?;
        if let Some(d) = bn
            .cabin
            .entries
            .iter()
            .chain(&bn.cabin.exits)
            .find(|d| d.point.is_some() && d.point == lift.point)
        {
            return Some(d.clone());
        }
        Some(Door {
            inside: lift.at,
            point: lift.point,
            outside: Vec3::new(lift.side * (lift.half + DOOR_OUT), lift.at.y, 0.0),
            side: lift.side,
            queue_dir: -1.0,
            sells: false,
            button: false,
            wait: lift.at,
            group: 0,
            part: (0, lift.door),
        })
    }

    /// Seated in the chair on the platform (the world: they are outside the bus).
    pub(super) fn on_platform(&mut self, i: usize, bn: &BusNow, lift: &Lift) {
        let top = lift.platform_top();
        let floor = bn.world(top);
        let model = self.people[i].ty.def.seat_height;
        let yaw = (bn.heading_at(top) + lift.facing_in()).to_radians();
        if let Some(p) = self.pax_mut(i) {
            p.on_lift = true;
            p.st = 0;
            p.speed = 0.0;
            p.seat_h = WHEELCHAIR_SEAT;
            p.pax_state = 2.0;
            p.pos = floor + DVec3::Z * f64::from(WHEELCHAIR_SEAT - model);
            p.yaw = yaw;
        }
    }

    /// Off the platform again, the feet (the chair's wheels) on the ground or the floor at `at`.
    fn off_platform(&mut self, i: usize, at: DVec3) {
        if let Some(p) = self.pax_mut(i) {
            p.on_lift = false;
            p.lift_roll = None;
            p.pax_state = 1.0;
            p.pos = at;
        }
    }

    /// Another rider on the platform or rolling over its flap: one chair at a time,
    /// as on a real lift - the next waits instead of the two being glued together.
    fn lift_busy_by_other(&self, i: usize) -> bool {
        (0..self.people.len()).any(|k| {
            k != i
                && self
                    .pax(k)
                    .is_some_and(|p| p.on_lift || p.lift_roll.is_some())
        })
    }

    /// Start rolling between kerb, platform and floor: 0 kerb onto the platform,
    /// 1 platform into the bus, 2 floor onto the platform, 3 platform to the kerb.
    /// The chair is the lift's from here (`on_lift`), the platform holds still for
    /// the roll (`Lift::hold`), and the metre is rolled, not teleported.
    fn start_roll(&mut self, i: usize, bn: &BusNow, lift: &Lift, way: u8) {
        let from = self.pax(i).map_or(DVec3::ZERO, |p| p.pos);
        let now = self.time;
        if let Some(p) = self.pax_mut(i) {
            p.on_lift = true;
            p.st = 0;
            p.speed = 0.0;
            p.seat_h = WHEELCHAIR_SEAT;
            p.pax_state = 2.0;
            p.lift_roll = Some((way, now, from));
        }
        self.roll_step(i, bn, lift);
    }

    /// One frame of the roll towards `dest` (the world): the chair eased along it.
    /// True once there. The destination is read afresh each frame, so a platform
    /// that settles under them is followed, never left behind.
    fn roll_step(&mut self, i: usize, bn: &BusNow, lift: &Lift) -> bool {
        let Some((way, since, from)) = self.pax(i).and_then(|p| p.lift_roll) else {
            return true;
        };
        let model = self.people[i].ty.def.seat_height;
        let seat = DVec3::Z * f64::from(WHEELCHAIR_SEAT - model);
        let dest = match way {
            0 | 2 => bn.world(lift.platform_top()) + seat,
            1 => bn.world(lift.at) + seat,
            _ => bn.world(lift.kerb_spot()) + seat,
        };
        let t = ((self.time - since) / LIFT_ROLL_S).clamp(0.0, 1.0) as f32;
        let e = f64::from(super::lift_anim::eased(t));
        if let Some(p) = self.pax_mut(i) {
            p.pos = from + (dest - from) * e;
            p.yaw = (bn.heading_at(lift.platform_top()) + lift.facing_in()).to_radians();
            if t >= 1.0 {
                p.lift_roll = None;
            }
        }
        t >= 1.0
    }

    /// Task 3 for a wheelchair user boarding the player's bus by its lift: to the kerb in
    /// front of it, on once it is down and its flap is open, up with it, in once it is at
    /// the floor - rolling each metre. The bus gone, or the place lost: back to the stop.
    pub(super) fn board_by_lift(
        &mut self,
        i: usize,
        bn: &BusNow,
        buses: &[BusNow],
        bus_ix: &HashMap<BusId, usize>,
        world: &dyn World,
    ) {
        let Some(lift) = self.lift else { return };
        let p = self.pax(i).unwrap().clone();
        let here = p.stop.is_some_and(|s| self.in_stop_box(s, bn.id)) && bn.speed.abs() < 3.0;
        if p.seat.is_none() || !here {
            if p.on_lift {
                self.off_platform(i, bn.world(lift.kerb_spot()));
            }
            if let Some(k) = p.seat {
                self.free_seat(bn.id, k);
            }
            self.pax_mut(i).unwrap().seat = None;
            let next = if p.seat.is_some() && bn.speed.abs() >= 3.0 {
                Task::ToBus
            } else {
                Task::WalkingToBusstop
            };
            self.set_task(i, next, buses, bus_ix, world);
            return;
        }
        if let Some((way, _, _)) = p.lift_roll {
            if self.roll_step(i, bn, &lift) {
                if way == 1 {
                    self.off_platform(i, bn.world(lift.at));
                    self.greet_or_complain(i, bn);
                    self.set_task(i, Task::InBusToPlace, buses, bus_ix, world);
                } else {
                    self.on_platform(i, bn, &lift);
                }
            }
            return;
        }
        if p.on_lift {
            if lift.level() {
                // at the floor: roll in, then along the paths to the place
                self.start_roll(i, bn, &lift, 1);
            } else if lift.stowed() {
                // the bus's own switches stowed it under them: they are in the
                // doorway, inside - on to their place, never stuck in the fold
                self.off_platform(i, bn.world(lift.at));
                self.greet_or_complain(i, bn);
                self.set_task(i, Task::InBusToPlace, buses, bus_ix, world);
            } else {
                self.on_platform(i, bn, &lift);
            }
            return;
        }
        if p.st == 3 {
            if lift.down() && lift.flap > 0.8 && !self.lift_busy_by_other(i) {
                // over the flap as a ramp: onto the platform, or over a ramp
                // straight in
                self.start_roll(i, bn, &lift, if lift.ramp { 1 } else { 0 });
                return;
            }
            // waiting on the kerb: the driver is told, and told again while they
            // wait, so a rider is never left there in silence
            let now = self.time;
            let pp = self.pax_mut(i).unwrap();
            if pp.chair_told & super::wheelchair::TOLD_RAMP == 0 || now - pp.lift_told_at >= 15.0 {
                pp.chair_told |= super::wheelchair::TOLD_RAMP;
                pp.lift_told_at = now;
                self.wheelchair_note = Some(WheelchairNote::Lift { door: lift.door });
            }
            // (a worked-out threshold names no entry: the lift's door by number is asked
            // for, so the driver still gets the request on a thin cabin file)
            let asked = bn
                .cabin
                .entries
                .iter()
                .position(|d| d.point.is_some() && d.point == lift.point)
                .or_else(|| {
                    (!bn.cabin.entries.is_empty())
                        .then(|| lift.door.min(bn.cabin.entries.len() - 1))
                });
            if let Some(k) = asked
                && let Some(r) = self.pax_req.get_mut(&bn.id).and_then(|(e, _)| e.get_mut(k))
            {
                *r = true;
            }
            return;
        }
        let pp = self.pax_mut(i).unwrap();
        pp.clamp = false;
        pp.short = false;
        pp.target = lift.kerb_spot().as_dvec3();
        pp.target_bus = true;
        pp.target_yaw = lift.facing_in().to_radians();
        pp.st = 1;
        pp.pax_state = 1.0;
    }

    /// Task 5 for a wheelchair user getting off the player's bus by its lift: along the
    /// paths to its door, on once it is out at the floor where the bus stands, down with
    /// it, off over its flap once it is at the kerb - rolling each metre.
    pub(super) fn leave_by_lift(
        &mut self,
        i: usize,
        bn: &BusNow,
        at_stop: Option<i64>,
        world: &dyn World,
        remove: &mut Vec<usize>,
    ) {
        let Some(lift) = self.lift else { return };
        let p = self.pax(i).unwrap().clone();
        if bn.id == BusId::Player && !p.on_lift {
            self.stop_request = true;
        }
        let mut off_to_kerb = |h: &mut Self, i: usize| {
            let out = lift.kerb_spot();
            let at = bn.world(out);
            h.off_platform(i, at);
            if let Some(pp) = h.pax_mut(i) {
                pp.inside = None;
            }
            let heading = bn.heading_at(out) - lift.facing_in();
            let away = bn.world(out + Vec3::X * lift.side * 2.0);
            h.walk_street_from_bus(i, at, heading, at_stop, away, world, remove);
        };
        if let Some((way, _, _)) = p.lift_roll {
            if self.roll_step(i, bn, &lift) {
                if way == 3 {
                    off_to_kerb(self, i);
                } else {
                    self.on_platform(i, bn, &lift);
                }
            }
            return;
        }
        if p.on_lift {
            if lift.down() && lift.flap > 0.8 {
                // at the kerb, the flap open as a ramp: roll off and away
                self.start_roll(i, bn, &lift, 3);
            } else if lift.stowed() {
                // stowed under them by the bus's own switches: back inside at the
                // door to wait for it level again, never stuck in the fold
                self.off_platform(i, bn.world(lift.at));
                if let Some(pp) = self.pax_mut(i) {
                    pp.inside = Some(BusId::Player);
                    pp.st = 7;
                }
            } else {
                self.on_platform(i, bn, &lift);
            }
            return;
        }
        // where the bus stands with the platform ready is where they get off: a
        // driver who stopped and lowered it between stops is not refused
        if p.st == 7
            && bn.speed.abs() < LIFT_STILL
            && !self.lift_busy_by_other(i)
            && ((lift.ramp && lift.down() && lift.flap > 0.8) || lift.level())
        {
            if let Some(pp) = self.pax_mut(i) {
                pp.inside = None;
            }
            self.start_roll(i, bn, &lift, if lift.ramp { 3 } else { 2 });
            return;
        }
        let pp = self.pax_mut(i).unwrap();
        pp.short = false;
        if lift.point.is_none() {
            // No path network to walk: at the lift's threshold by construction once the
            // bus stands at the stop (the level check above takes them on).
            pp.st = 7;
        } else if pp.pt_target != lift.point {
            pp.pt_target = lift.point;
            if pp.st == 7 {
                pp.st = 5;
            }
        }
        let asked = bn
            .cabin
            .exits
            .iter()
            .position(|d| d.point.is_some() && d.point == lift.point)
            .or_else(|| {
                (!bn.cabin.exits.is_empty()).then(|| lift.door.min(bn.cabin.exits.len() - 1))
            });
        if let Some(k) = asked {
            pp.door = Some(k);
            if let Some(r) = self.pax_req.get_mut(&bn.id).and_then(|(_, x)| x.get_mut(k)) {
                *r = true;
            }
        }
    }
}

/// RotaSim: what is known of a bus's own lift moved by its own switches: each driven
/// variable's largest value seen (its end), the values last frame, and since when they stand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OwnLiftSeen {
    pub max: Vec<f32>,
    pub last: Vec<f32>,
    pub still_since: f64,
    /// RotaSim: the lift (its `Lift::cabin`) whose upside-down variables (`lift_mesh::
    /// upside_down`) were set to stowed when it was made.
    pub primed: Option<usize>,
}

/// How long the bus's own lift's variables stand before it counts as where they say (s):
/// a script may set the end at once and let the animation take its time.
pub const OWN_SETTLE_S: f64 = 2.5;

/// RotaSim: `lift` follows the bus's own lift, moved by the bus's own switches (its scripts),
/// read from its variables at `now`: stowed, out at the floor or down at the kerb, as they
/// stand; on the way while they change. Without it a mod whose lift the player lowered with
/// the bus's own button left the wheelchair riders waiting by it for ever.
/// For each of the own lift's `drives`, whether a mesh it animates is shown now (true where
/// none is found: a variable the meshes don't name directly).
pub fn drives_shown(own: &super::own_lift::OwnLift, bus: &crate::VehicleInstance) -> Vec<bool> {
    let model = &bus.ty.model;
    own.drives
        .iter()
        .map(|(name, _)| {
            let mut found = false;
            for (k, m) in bus.ty.meshes.iter().enumerate() {
                let Some(def) = model.meshes.get(m.def_index) else {
                    continue;
                };
                if def
                    .animations
                    .iter()
                    .any(|a| a.variable.trim().eq_ignore_ascii_case(name))
                {
                    found = true;
                    if bus.mesh_props.get(k).is_none_or(|p| p.visible) {
                        return true;
                    }
                }
            }
            !found
        })
        .collect()
}

pub fn follow_own_lift(
    lift: &mut Lift,
    own: &super::own_lift::OwnLift,
    bus: &crate::VehicleInstance,
    seen: &mut OwnLiftSeen,
    now: f64,
    upside: &[bool],
) {
    let n = own.drives.len();
    if n == 0 {
        return;
    }
    if seen.max.len() != n {
        *seen = OwnLiftSeen {
            max: vec![0.0; n],
            last: vec![0.0; n],
            still_since: now,
            primed: seen.primed,
        };
    }
    let shown = drives_shown(own, bus);
    let values: Vec<f32> = own
        .drives
        .iter()
        .enumerate()
        .map(|(k, (name, _))| {
            // (a layout not shown, the VIP IV's other lift: its switch does not count)
            if !shown[k] {
                return 0.0;
            }
            let v = bus.var(name).filter(|v| v.is_finite()).unwrap_or(0.0).abs();
            // (one upside down: at its full value stowed, at 0 out and down)
            match upside.get(k) {
                Some(true) => (own.scale.get(k).copied().unwrap_or(1.0) - v).max(0.0),
                _ => v,
            }
        })
        .collect();
    // (a variable jittering by a hair at its end is standing, not travelling:
    // counted as moving for ever it never settled, the platform read 0.99 for ever
    // and a rider on it - or waiting for it - was stuck at a lift that was down)
    if values
        .iter()
        .zip(&seen.last)
        .any(|(v, l)| (v - l).abs() > 0.01)
    {
        seen.still_since = now;
    }
    seen.last.clone_from(&values);
    for (m, v) in seen.max.iter_mut().zip(&values) {
        *m = m.max(*v);
    }
    let frac = |k: usize| {
        if seen.max[k] > 1e-3 {
            values[k] / seen.max[k]
        } else {
            0.0
        }
    };
    let part = |p: super::own_lift::LiftPart| {
        (0..n)
            .filter(|&k| own.drives[k].1 == p)
            .map(frac)
            .fold(None, |a: Option<f32>, f| Some(a.map_or(f, |a| a.max(f))))
    };
    use super::own_lift::LiftPart;
    let (out, low) = match (
        part(LiftPart::Out),
        part(LiftPart::Low),
        part(LiftPart::Whole),
    ) {
        (o, Some(l), w) => (o.or(w).unwrap_or(if l > 0.02 { 1.0 } else { 0.0 }), l),
        // (a ramp, or a lift moved by one variable: its end is at the kerb)
        (o, None, w) => {
            let f = o.unwrap_or(0.0).max(w.unwrap_or(0.0));
            (f, f)
        }
    };
    let settled = now - seen.still_since >= OWN_SETTLE_S;
    let snap = |f: f32| {
        if f <= 0.02 {
            0.0
        } else if f >= 0.98 || (f >= 0.92 && settled) {
            1.0
        } else {
            f.min(0.99)
        }
    };
    let (out, low) = (snap(out), snap(low));
    if out <= 0.0 && low <= 0.0 {
        if lift.mirrored {
            lift.place(0.0, 0.0);
            (lift.goal, lift.mirrored) = (LiftGoal::Stowed, false);
        }
        return;
    }
    lift.mirrored = true;
    lift.place(out, low);
    lift.goal = if low >= 1.0 {
        LiftGoal::Ground
    } else if out >= 1.0 {
        LiftGoal::Level
    } else {
        lift.goal
    };
}
