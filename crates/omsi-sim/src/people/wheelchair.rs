//! RotaSim: passengers in a wheelchair (PCD, "cadeirantes"). OMSI 2 has none.
//!
//! A share of the adults who come to wait at a stop (`wheelchair_share`, the settings'
//! `pax_wheelchair_percent`, 3 % by default; with none nothing is drawn, and the game runs on
//! the random numbers it always had) come in a wheelchair. They:
//! - wait at the stop seated in their own chair, in front of a bench or at a standing place;
//! - get on only where a standing place is free near an entry they may use (the wheelchair
//!   space by the middle door of most buses), never on a seat, and no more of them than the
//!   bus has wheelchair spaces (those its model shows, see `own_lift`, else `CHAIR_SPACES`);
//!   with none free they stay at the stop for the next bus, and the driver of the player's
//!   bus is told so;
//! - board by the entry nearest that place, once the bus stands still with that door open for
//!   `RAMP_SECONDS` (the ramp folded out); a timetable bus waits for them as for anybody walking
//!   up to its doors, and a door shut meanwhile starts the ramp again;
//! - in the player's bus with a lift, take its wheelchair space when it has one (`chair_bay`:
//!   open floor by the lift's door), parked facing the rear against the backrest, belted in;
//! - ride free (no ticket, as the disabled do in Brazil and on most fares) - a ticket plugin is
//!   still asked about them;
//! - ask for the pram and wheelchair space as well as for the stop (the player's bus gets the
//!   trigger `int_kinderwagenwunsch` with `int_haltewunsch`), and get off by the nearest exit
//!   once the ramp is out there too;
//! - are drawn seated at the chair's height (`WHEELCHAIR_SEAT`) wherever they are, rolling at
//!   `WHEELCHAIR_PACE` without footsteps. OMSI's humans have no wheelchair model: the chair
//!   is drawn only where the player's bus models one (it is drawn under them, see the app's
//!   `view_sync::people::chair`).
//!
//! The others of a LAN game see the host's people as the host draws them; the flag itself
//! is not sent.

use super::*;

/// The seat of a wheelchair over the floor (m): the height the person is drawn seated at.
pub const WHEELCHAIR_SEAT: f32 = 0.5;
/// Seconds a door stands open with the bus still before a wheelchair user rolls through it:
/// the ramp folded out (or the bus knelt) and back in.
pub const RAMP_SECONDS: f64 = 8.0;
/// Rolling pace (m/s); people walk at 0.9 .. 1.3.
pub const WHEELCHAIR_PACE: f32 = 0.8;
/// Slower than this (m/s) the bus stands still for the ramp.
const RAMP_STILL: f64 = 0.3;
/// The wheelchair spaces of a bus whose model shows none (`own_lift`): the one space a
/// city bus has by law in Brazil and most of Europe.
pub const CHAIR_SPACES: usize = 1;
/// The youngest and the oldest who come in a wheelchair (the `.hum`'s `[age]`).
const ADULT: std::ops::Range<f32> = 16.0..90.0;

/// What the driver of the player's bus is told about a wheelchair passenger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelchairNote {
    /// At entry `door` (from 0): the ramp is going out, the door is to stay open.
    Ramp { door: usize },
    /// No standing place free by an entry: they stay at the stop for the next bus.
    NoRoom,
    /// They get off at the next stop, by exit `door` (from 0) where it is known.
    WantsOff { door: Option<usize> },
    /// Waiting on the kerb in front of the lift at door `door` (from 0, front to back).
    Lift { door: usize },
    /// They get off at the next stop by the lift at door `door`.
    LiftOff { door: usize },
    /// The bus moves off with the lift still out.
    LiftOut,
}

/// Bits of `Pax::chair_told`: what the driver was told while this bus was at the stop.
pub(super) const TOLD_RAMP: u8 = 1;
const TOLD_NO_ROOM: u8 = 2;

/// The ramp's clock at a door: since when it has stood open with the bus still (`since` the
/// clock as it was), none while it is shut or the bus moves.
pub fn ramp_clock(since: Option<f64>, now: f64, door_open: bool, speed: f64) -> Option<f64> {
    (door_open && speed.abs() < RAMP_STILL).then(|| since.unwrap_or(now))
}

/// Whether the ramp is out: the door open and the bus still for `RAMP_SECONDS`.
pub fn ramp_out(since: Option<f64>, now: f64) -> bool {
    since.is_some_and(|s| now - s >= RAMP_SECONDS)
}

/// How far behind the stop's sign (m) the door with the lift or the ramp stands once a bus
/// has stopped with its front door at the sign: the middle door of a city bus.
pub const LIFT_DOOR_BACK: f64 = 5.0;
/// How far apart wheelchair users wait one behind the other (m).
const CHAIR_GAP: f64 = 1.3;

/// Where a wheelchair user waits at a stop at `pos` heading `heading` (degrees) whose people
/// gather at `gather` (a metre out towards the road, a metre along): out at the kerb as they
/// do, `LIFT_DOOR_BACK` behind the sign, `before` others in a wheelchair ahead of them; and
/// the heading (radians) that faces the road.
pub fn kerb_spot(pos: DVec3, heading: f64, gather: DVec3, before: usize) -> (DVec3, f64) {
    let h = heading.to_radians();
    let fwd = glam::DVec2::new(h.sin(), h.cos());
    // (the gather point less its metre along: the kerb across from the sign)
    let out = gather.truncate() - pos.truncate() - fwd;
    let back = LIFT_DOOR_BACK + CHAIR_GAP * before as f64;
    let at = gather.truncate() - fwd * (1.0 + back);
    let yaw = if out.length_squared() > 1e-6 {
        out.x.atan2(out.y)
    } else {
        h
    };
    (DVec3::new(at.x, at.y, pos.z), yaw)
}

/// Of the entries `list` lets a passenger use (their path points, none for the others), the
/// one nearest place `seat` of bus `bn`: a wheelchair user boards right by their space.
pub(super) fn chair_entry(
    bn: &BusNow,
    list: &[Option<usize>],
    seat: Option<usize>,
    open: &[bool],
) -> Option<usize> {
    let at = bn.cabin.seats.get(seat?)?.pos;
    list.iter()
        .enumerate()
        .filter_map(|(k, pt)| Some((k, *pt.as_ref()?, bn.cabin.entries.get(k)?)))
        // Prefer an open entry; among entries with the same state, keep the one nearest
        // the reserved wheelchair place. If every allowed entry is shut, retain the
        // nearest one so the passenger can still request it and wait as before.
        .min_by(|a, b| {
            let a_open = open.get(a.0).copied().unwrap_or(false);
            let b_open = open.get(b.0).copied().unwrap_or(false);
            b_open
                .cmp(&a_open)
                .then_with(|| a.2.inside.distance(at).total_cmp(&b.2.inside.distance(at)))
        })
        .map(|(_, pt, _)| pt)
}

impl PeopleSim {
    /// Person `i` was just put at a stop to wait (`spawn_waiting`): an adult comes in a
    /// wheelchair with the chance `wheelchair_share`.
    pub(super) fn maybe_wheelchair(&mut self, i: usize) {
        if self.wheelchair_share <= 0.0 || !ADULT.contains(&self.people[i].age) {
            return;
        }
        if self.rand_f() < f64::from(self.wheelchair_share) {
            self.make_wheelchair(i);
        }
    }

    /// Person `i` comes in a wheelchair from now on.
    pub fn make_wheelchair(&mut self, i: usize) {
        let p = &mut self.people[i];
        p.wheelchair = true;
        p.pace = f64::from(WHEELCHAIR_PACE);
        if let State::Pax(x) = &mut p.state {
            x.walk_speed = WHEELCHAIR_PACE;
        }
    }

    /// Seated in the chair on the floor at `floor` (the world at a stop, the bus frame in it).
    fn chair_on(&mut self, i: usize, floor: DVec3) {
        let model = self.people[i].ty.def.seat_height;
        if let Some(p) = self.pax_mut(i) {
            p.seat_h = WHEELCHAIR_SEAT;
            p.pos = floor + DVec3::Z * f64::from(WHEELCHAIR_SEAT - model);
            p.pax_state = 2.0;
        }
    }

    /// Waiting at the stop (`Task::WaitingForBus`) of stop `stop`: at the kerb where the door
    /// with the lift or the ramp (the middle door of most buses) comes to stand, facing the
    /// road (`kerb_spot`), a little further back for each other wheelchair user waiting
    /// there; without a stop at waiting place `sp`, else where they are. What the driver was
    /// told about them goes with the bus that left.
    pub(super) fn chair_wait(&mut self, i: usize, sp: Option<&WaitSpot>, stop: Option<i64>) {
        let stop_info = stop.and_then(|s| self.stops.get(&s));
        let stop_z = stop_info.map(|s| s.pos.z);
        let before = (0..i)
            .filter(|&j| {
                self.people[j].wheelchair
                    && matches!(&self.people[j].state, State::Pax(x)
                        if x.stop == stop && x.task == Task::WaitingForBus)
            })
            .count();
        let kerb = stop_info.map(|s| kerb_spot(s.pos, s.heading, s.gather, before));
        let Some(p) = self.pax_mut(i) else { return };
        p.chair_told = 0;
        p.ramp_since = None;
        let floor = match (kerb, sp) {
            (Some((at, yaw)), _) => {
                p.yaw = yaw;
                at
            }
            (None, Some(sp)) => DVec3::new(
                sp.pos.x,
                sp.pos.y,
                place_floor(sp, stop_z.unwrap_or(sp.pos.z)),
            ),
            (None, None) => p.pos,
        };
        self.chair_on(i, floor);
    }

    /// Riding at the standing place at `place` (bus frame): seated in the chair there.
    pub(super) fn chair_ride(&mut self, i: usize, place: Vec3) {
        self.chair_on(i, place.as_dvec3());
    }

    /// A standing place of bus `bn` by one of the entries a wheelchair user may use, reserved
    /// (none free: none). `off` the places out of use, `side` the side the stop is on.
    pub(super) fn reserve_chair_place(
        &mut self,
        bn: &BusNow,
        off: &[bool],
        side: Option<f32>,
    ) -> Option<usize> {
        // (no more riders in a wheelchair than the bus has spaces for: the player's bus has
        // those its model shows, any other one)
        let spaces = match bn.id {
            BusId::Player => self.player_chair_spaces.max(1),
            _ => CHAIR_SPACES,
        };
        if self.chair_riders(bn.id) >= spaces {
            return None;
        }
        // (the player's bus with its lift: its wheelchair space, else by the lift's door)
        if let Some(k) = self
            .bays_of(bn)
            .into_iter()
            .find(|&k| self.place_free(bn.id, off, k))
        {
            self.take_place(bn.id, bn.cabin.seats.len(), k);
            return Some(k);
        }
        if let Some(d) = self.lift_door_of(bn) {
            if let Some(k) = self.reserve_by_a_door(bn.id, &bn.cabin.seats, off, &[d]) {
                return Some(k);
            }
        }
        let count = bn.cabin.entries.len();
        let player = bn.id == BusId::Player;
        let doors: Vec<Door> = bn
            .cabin
            .entries
            .iter()
            .enumerate()
            .filter(|(k, d)| {
                super::pax_stops::entry_on_platform(side, d.side)
                    && (!player || self.entry_doors.allows(*k, count))
            })
            .map(|(_, d)| d.clone())
            .collect();
        self.reserve_by_a_door(bn.id, &bn.cabin.seats, off, &doors)
            .or_else(|| self.reserve_any_place(bn.id, &bn.cabin.seats, off))
    }

    /// RotaSim: a bus with no free standing place by a door a wheelchair may use (many mods'
    /// articulated buses have none in the lift's section, some none at all): any free
    /// standing place, else - in a bus with no standing place at all - any free seat: the
    /// chair stands there. Without it the rider
    /// was never called to the bus, and did not even wait for its lift.
    pub(super) fn reserve_any_place(
        &mut self,
        bus: BusId,
        places: &[Seat],
        off: &[bool],
    ) -> Option<usize> {
        let taken = self.seats.get(&bus);
        let free = |k: usize| {
            !taken.is_some_and(|t| t.get(k).copied().unwrap_or(false))
                && !off.get(k).copied().unwrap_or(false)
        };
        // (a seat only in a bus with no standing place at all: one whose standing places
        // are all taken is full, as before)
        let standing = places.iter().any(|p| !p.seated);
        let k = (0..places.len())
            .find(|&k| !places[k].seated && free(k))
            .or_else(|| (0..places.len()).find(|&k| !standing && free(k)))?;
        self.take_place(bus, places.len(), k);
        Some(k)
    }

    /// Whether place `k` of bus `bus` is free (not taken, not out of use by `off`).
    fn place_free(&self, bus: BusId, off: &[bool], k: usize) -> bool {
        !self
            .seats
            .get(&bus)
            .is_some_and(|t| t.get(k).copied().unwrap_or(false))
            && !off.get(k).copied().unwrap_or(false)
    }

    /// Place `k` of bus `bus` (of `n` places) taken.
    fn take_place(&mut self, bus: BusId, n: usize, k: usize) {
        let seats = self.seats.entry(bus).or_insert_with(|| vec![false; n]);
        if seats.len() < n.max(k + 1) {
            seats.resize(n.max(k + 1), false);
        }
        seats[k] = true;
    }

    /// RotaSim: the wheelchair space of bus `bn` (a place of its cabin), if it has one: the
    /// player's bus with a lift, and open floor by the lift's door (`chair_bay`).
    pub fn bay_of(&self, bn: &BusNow) -> Option<usize> {
        self.bays_of(bn).first().copied()
    }

    /// RotaSim: every wheelchair space of bus `bn`, the best first (`chair_bay::find_bays`):
    /// the places its cabin file marks for wheelchairs, else the one worked out.
    /// A wheelchair rider who has come on board settles at their place: in the bus's
    /// wheelchair space they park there, belted (RotaSim), elsewhere they ride free.
    pub(crate) fn chair_settle(&mut self, i: usize, bn: &BusNow, place: Vec3) {
        let seat = self.pax(i).and_then(|p| p.seat);
        if seat.is_some_and(|k| self.bays_of(bn).contains(&k)) {
            self.chair_park(i, place);
        } else {
            self.chair_ride(i, place);
        }
    }

    pub fn bays_of(&self, bn: &BusNow) -> Vec<usize> {
        match self.lift_door_of(bn) {
            Some(door) => {
                // (one wheelchair in the box, unless the accessibility file names several)
                let named = bn.cabin.access.as_ref().is_some_and(|a| !a.bays.is_empty());
                super::chair_bay::find_bays(&bn.cabin.seats, &door, named)
            }
            None => Vec::new(),
        }
    }

    /// Parked in the wheelchair space at place `place` (bus frame): by the wall, facing the
    /// rear, belted in.
    pub(super) fn chair_park(&mut self, i: usize, place: Vec3) {
        let half = self.lift.map_or(1.25, |l| l.half);
        self.chair_on(i, super::chair_bay::bay_spot(place, half).as_dvec3());
        if let Some(p) = self.pax_mut(i) {
            p.yaw = super::chair_bay::BAY_YAW;
            p.belted = true;
        }
    }

    /// How many wheelchair users have a place in bus `bus`: riding it, or on their way in.
    pub fn chair_riders(&self, bus: BusId) -> usize {
        self.people
            .iter()
            .filter(|p| {
                p.wheelchair
                    && matches!(&p.state, State::Pax(x)
                        if x.seat.is_some() && x.inside.or(x.bus) == Some(bus))
            })
            .count()
    }

    /// No room in bus `bus` for wheelchair user `i`: the driver of the player's bus is told,
    /// once while it stands at the stop.
    pub(super) fn chair_no_room(&mut self, i: usize, bus: BusId) {
        let Some(p) = self.pax_mut(i) else { return };
        if bus == BusId::Player && p.chair_told & TOLD_NO_ROOM == 0 {
            p.chair_told |= TOLD_NO_ROOM;
            self.wheelchair_note = Some(WheelchairNote::NoRoom);
        }
    }

    /// Wheelchair user `i` waits at a door of bus `bn` for the ramp (`entry`: getting on,
    /// else off; `door_open` that door's state): its clock goes on, true once it is out. The
    /// driver of the player's bus is told once when the ramp starts going out at an entry.
    pub(super) fn chair_ramp(
        &mut self,
        i: usize,
        bn: &BusNow,
        door_open: bool,
        entry: bool,
    ) -> bool {
        let now = self.time;
        let Some(p) = self.pax_mut(i) else {
            return true;
        };
        p.ramp_since = ramp_clock(p.ramp_since, now, door_open, bn.speed);
        let out = ramp_out(p.ramp_since, now);
        if entry
            && bn.id == BusId::Player
            && p.ramp_since.is_some()
            && !out
            && p.chair_told & TOLD_RAMP == 0
        {
            p.chair_told |= TOLD_RAMP;
            let door = p.door.unwrap_or(0);
            self.wheelchair_note = Some(WheelchairNote::Ramp { door });
        }
        out
    }

    /// Wheelchair user `i` wants to get off bus `bus` (`Task::InBusToExit`): the ramp starts
    /// afresh at the exit, and the player's bus is asked for the pram and wheelchair space.
    pub(super) fn chair_asks_off(&mut self, i: usize, bn: &BusNow) {
        let lift = self.uses_lift(i, bn).then_some(self.lift).flatten();
        let Some(p) = self.pax_mut(i) else { return };
        p.ramp_since = None;
        // (the belt undone before the chair rolls out)
        p.belted = false;
        let door = p.door;
        if bn.id == BusId::Player {
            self.wheelchair_request = true;
            self.wheelchair_note = Some(match lift {
                Some(l) => WheelchairNote::LiftOff { door: l.door },
                None => WheelchairNote::WantsOff { door },
            });
        }
    }

    /// What the driver of the player's bus is to be told now about a wheelchair passenger.
    pub fn take_wheelchair_note(&mut self) -> Option<WheelchairNote> {
        self.wheelchair_note.take()
    }
}

impl Person {
    /// RotaSim: parked in the bus's wheelchair space, belted in (see `chair_bay`).
    pub fn belted(&self) -> bool {
        self.wheelchair && matches!(&self.state, State::Pax(x) if x.belted)
    }

    /// How far a wheelchair user is drawn lower than the simulation has them (m, below zero):
    /// where it has their feet on the floor (rolling, or out of a bus), the model is anchored
    /// as a person seated at the chair's height. None for everybody else, and for one already
    /// anchored seated (waiting, riding).
    pub fn chair_drop(&self) -> Option<f32> {
        if !self.wheelchair || matches!(&self.state, State::Pax(x) if x.pax_state.round() >= 1.5) {
            return None;
        }
        Some(WHEELCHAIR_SEAT - self.ty.def.seat_height)
    }

    /// Where the person is drawn: `position` and `place`, a wheelchair user's lowered by
    /// `chair_drop`.
    pub fn drawn_at(&self) -> (DVec3, Place) {
        match self.chair_drop() {
            None => (self.position, self.place),
            Some(d) => (
                self.position + DVec3::Z * f64::from(d),
                match self.place {
                    Place::Bus(b, l) => Place::Bus(b, l + Vec3::Z * d),
                    g => g,
                },
            ),
        }
    }
}

/// A wheelchair user's animation: seated at the chair's height, without steps.
pub fn chair_anim(input: &mut crate::human_omsi::AnimInput) {
    input.kind = 2;
    input.seat_height = WHEELCHAIR_SEAT;
    input.speed = 0.0;
    input.moved = 0.0;
    input.reach = None;
}
