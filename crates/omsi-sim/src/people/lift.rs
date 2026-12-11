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
//! The app draws the platform unless the bus's own model has one, and hands its state to the
//! bus's script (`RotaSim_Lift_Out`, `RotaSim_Lift_Low`, `RotaSim_Lift_Goal`).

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
    /// Its door: the threshold point (bus frame), its path point, its side (+1 right, -1
    /// left), the bus side's distance from the middle there, and its number front to back
    /// among the bus's doors (from 0, for the driver's notes).
    pub at: Vec3,
    pub point: usize,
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
    pub fn at_door(cabin: usize, d: &Door, door: usize) -> Option<Lift> {
        Some(Lift {
            cabin,
            at: d.inside,
            point: d.point?,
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
        })
    }

    /// One step of `dt` seconds towards the goal; none unless `may_move` (the bus still, the
    /// door open). True when it moved.
    pub fn step(&mut self, dt: f32, may_move: bool) -> bool {
        if !may_move || dt <= 0.0 {
            return false;
        }
        let before = (self.out, self.low);
        let (dout, dlow) = (dt / OUT_SECONDS, dt / DOWN_SECONDS);
        match self.goal {
            LiftGoal::Ground if self.out < 1.0 => self.out = (self.out + dout).min(1.0),
            LiftGoal::Ground => self.low = (self.low + dlow).min(1.0),
            LiftGoal::Level if self.low > 0.0 => self.low = (self.low - dlow).max(0.0),
            LiftGoal::Level => self.out = (self.out + dout).min(1.0),
            LiftGoal::Stowed if self.low > 0.0 => self.low = (self.low - dlow).max(0.0),
            LiftGoal::Stowed => self.out = (self.out - dout).max(0.0),
        }
        // (the steps' sums fall a hair short of the end)
        let snap = |v: f32| {
            if v < 1e-4 {
                0.0
            } else if v > 1.0 - 1e-4 {
                1.0
            } else {
                v
            }
        };
        (self.out, self.low) = (snap(self.out), snap(self.low));
        before != (self.out, self.low)
    }

    pub fn stowed(&self) -> bool {
        self.out <= 0.0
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

/// The door the lift of a bus is at: of its doors with a path point on the kerb side (on
/// the right, on the left where the traffic keeps left), the one nearest the middle of the
/// bus (`centre_y`, bus frame); with none there, of all of them. With its number front to
/// back among the bus's doors.
pub fn lift_door(cabin: &Cabin, centre_y: f32) -> Option<(&Door, usize)> {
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
        return Some((*d, k));
    }
    let gap = |d: &Door| (d.inside.y - centre_y).abs();
    let nearest = |kerb_only: bool| {
        doors
            .iter()
            .enumerate()
            .filter(|(_, d)| !kerb_only || d.side == kerb)
            .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)))
            .map(|(k, d)| (*d, k))
    };
    nearest(true).or_else(|| nearest(false))
}

/// Whether the door at path point `pt` of bus `bn` is open (an entry or an exit there).
fn open_at(bn: &BusNow, pt: usize) -> bool {
    let open = |doors: &[Door], states: &[bool]| {
        doors
            .iter()
            .zip(states)
            .any(|(d, o)| d.point == Some(pt) && *o)
    };
    open(&bn.cabin.entries, &bn.entry_open) || open(&bn.cabin.exits, &bn.exit_open)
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
            self.lift =
                lift_door(&bn.cabin, centre).and_then(|(d, k)| Lift::at_door(cabin_key(bn), d, k));
        }
        let Some(lift) = self.lift.as_mut() else {
            return;
        };
        let still = bn.speed.abs() < LIFT_STILL;
        let open = open_at(bn, lift.point);
        (lift.rolling, lift.door_shut) = (!still, !open);
        // (the bus's own lift moved by its own switches: where it is, not where it goes)
        if !lift.mirrored {
            lift.step(dt, still && open);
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
            on_it |= p.on_lift;
            if self.people[i].wheelchair {
                leaving |= p.task == Task::InBusToExit && p.inside == Some(BusId::Player);
                boarding |= p.task == Task::WalkingToBus && p.bus == Some(BusId::Player);
            }
        }
        (on_it, leaving && !boarding)
    }

    /// The lift of the player's bus, as it is now.
    pub fn lift_now(&self) -> Option<&Lift> {
        self.lift.as_ref()
    }

    /// RotaSim: the lift bus `bus`'s own model has (`own_lift`) moved as this one is, while
    /// this one is out or on its way; once it is stowed again, set down at 0 a last time and
    /// left to the bus's own switches.
    pub fn drive_own_lift(&mut self, bus: &mut crate::VehicleInstance) {
        let Some(lift) = self.lift.as_mut() else {
            return;
        };
        let own = super::own_lift::cached(&bus.ty.model.path, &bus.ty.model);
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
            bus.lift_shift = Some((moving, super::own_lift::OwnLift::moved_shift(lift)));
            lift.deck = deck_of_bus(bus, lift.at);
            return;
        }
        // (RotaSim: a lift the model does not animate is moved by this one, always)
        if !own.moved.is_empty() {
            lift.mirrored = false;
            // (the rider on the bus's own platform, as far out and down as it is now)
            lift.deck = None;
            bus.lift_shift = Some(match super::lift_mesh::split_of(&bus.ty.model.path) {
                // (split as the bus was loaded: the platform out past the bus side, down to
                // the road)
                Some(s) => {
                    let by = super::lift_mesh::shift(
                        lift.side, lift.half, s.inner, s.bottom, lift.out, lift.low,
                    );
                    lift.deck = s.deck.map(|d| d + by);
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
        // front of it on the kerb; one far off the door is no platform)
        lift.deck = deck_of_bus(bus, lift.at);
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

    /// The lift's door of bus `bn`, if wheelchair users get on by its lift.
    pub(super) fn lift_door_of(&self, bn: &BusNow) -> Option<Door> {
        let lift = self
            .lift
            .filter(|l| bn.id == BusId::Player && l.cabin == cabin_key(bn))?;
        bn.cabin
            .entries
            .iter()
            .chain(&bn.cabin.exits)
            .find(|d| d.point == Some(lift.point))
            .cloned()
    }

    /// Seated in the chair on the platform (the world: they are outside the bus).
    fn on_platform(&mut self, i: usize, bn: &BusNow, lift: &Lift) {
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
            p.pax_state = 1.0;
            p.pos = at;
        }
    }

    /// Task 3 for a wheelchair user boarding the player's bus by its lift: to the kerb in
    /// front of it, on once it is down, up with it, in once it is at the floor. The bus gone,
    /// or the place lost: back to the stop.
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
        if p.on_lift {
            if lift.level() {
                // at the floor: in, along the paths to the place
                self.off_platform(i, bn.world(lift.at));
                self.greet_or_complain(i, bn);
                self.set_task(i, Task::InBusToPlace, buses, bus_ix, world);
            } else {
                self.on_platform(i, bn, &lift);
            }
            return;
        }
        if p.st == 3 {
            if lift.down() && lift.ramp {
                // over the ramp: straight in, along the paths to the place
                self.off_platform(i, bn.world(lift.at));
                self.greet_or_complain(i, bn);
                self.set_task(i, Task::InBusToPlace, buses, bus_ix, world);
                return;
            }
            if lift.down() {
                self.on_platform(i, bn, &lift);
                return;
            }
            // waiting on the kerb: the driver is told, the door asked for
            let pp = self.pax_mut(i).unwrap();
            if pp.chair_told & super::wheelchair::TOLD_RAMP == 0 {
                pp.chair_told |= super::wheelchair::TOLD_RAMP;
                self.wheelchair_note = Some(WheelchairNote::Lift { door: lift.door });
            }
            if let Some(k) = bn
                .cabin
                .entries
                .iter()
                .position(|d| d.point == Some(lift.point))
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
    /// paths to its door, on once it is out at the floor at a stop, down with it, off once it
    /// is at the kerb. False: not theirs to do here.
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
        if p.on_lift {
            if lift.down() {
                // at the kerb: off, and away along the pavement
                let out = lift.kerb_spot();
                let at = bn.world(out);
                self.off_platform(i, at);
                if let Some(pp) = self.pax_mut(i) {
                    pp.inside = None;
                }
                let h = bn.heading_at(out) - lift.facing_in();
                let away = bn.world(out + Vec3::X * lift.side * 2.0);
                self.walk_street_from_bus(i, at, h, at_stop, away, world, remove);
            } else {
                self.on_platform(i, bn, &lift);
            }
            return;
        }
        if p.st == 7 && lift.ramp && lift.down() && at_stop.is_some() && bn.speed.abs() < LIFT_STILL
        {
            // over the ramp: straight out to the kerb, and away along the pavement
            let out = lift.kerb_spot();
            let at = bn.world(out);
            self.off_platform(i, at);
            if let Some(pp) = self.pax_mut(i) {
                pp.inside = None;
            }
            let h = bn.heading_at(out) - lift.facing_in();
            let away = bn.world(out + Vec3::X * lift.side * 2.0);
            self.walk_street_from_bus(i, at, h, at_stop, away, world, remove);
            return;
        }
        if p.st == 7 && lift.level() && at_stop.is_some() && bn.speed.abs() < LIFT_STILL {
            if let Some(pp) = self.pax_mut(i) {
                pp.inside = None;
            }
            self.on_platform(i, bn, &lift);
            return;
        }
        let pp = self.pax_mut(i).unwrap();
        pp.short = false;
        if pp.pt_target != Some(lift.point) {
            pp.pt_target = Some(lift.point);
            if pp.st == 7 {
                pp.st = 5;
            }
        }
        if let Some(k) = bn
            .cabin
            .exits
            .iter()
            .position(|d| d.point == Some(lift.point))
        {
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
                if def.animations.iter().any(|a| a.variable.trim().eq_ignore_ascii_case(name)) {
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
    if values
        .iter()
        .zip(&seen.last)
        .any(|(v, l)| (v - l).abs() > 1e-3)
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
        } else if f >= 0.95 && settled {
            1.0
        } else {
            f.min(0.99)
        }
    };
    let (out, low) = (snap(out), snap(low));
    if out <= 0.0 && low <= 0.0 {
        if lift.mirrored {
            (lift.out, lift.low, lift.goal, lift.mirrored) = (0.0, 0.0, LiftGoal::Stowed, false);
        }
        return;
    }
    lift.mirrored = true;
    (lift.out, lift.low) = (out, low);
    lift.goal = if low >= 1.0 {
        LiftGoal::Ground
    } else if out >= 1.0 {
        LiftGoal::Level
    } else {
        lift.goal
    };
}
