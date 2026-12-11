//! RotaSim: passengers with reduced mobility (PCD and priority passengers who are not
//! in a wheelchair: older people, pregnancy, an injury, a visual impairment). OMSI 2
//! has none; wheelchair users are `wheelchair`.
//!
//! A share of the adults who come to wait at a stop (`reduced_mobility_share`, the
//! settings' `pax_reduced_mobility_percent`, 8 % by default; with none nothing is
//! drawn, and the game runs on the random numbers it always had) have reduced
//! mobility. They:
//! - walk at `REDUCED_PACE`, boarding and alighting more slowly than everybody else,
//!   so a timetable bus is held for them as for anybody walking up to its doors - and
//!   no longer than anybody: the hold a timetable bus gives boarding passengers is
//!   capped (`HOLD_MAX` in `ai_traffic::bus_service`), so they never keep a bus at
//!   its stop for good;
//! - board and alight with priority: in each frame's passenger tick they go before
//!   the crowd (wheelchair users first of all), so they reserve their place and set
//!   off for the doors first;
//! - take the preferential seat: the free seat nearest a door they may use, never a
//!   standing place by choice (not even on a short ride), and never a wheelchair
//!   space; with no seat free they stand by a door, as close to it as they can;
//! - ask for their stop earlier (`Pax::wants_stop_at`), so the slower walk to the
//!   exit is not all done with the bus already standing at the stop.
//!
//! They pay as anybody does: the ticket pack's age ranges already price an older
//! passenger's ticket, and no fare is invented here. The flag itself is not sent to
//! the others of a LAN game, as with the wheelchair flag.

use super::*;

/// Walking pace (m/s); people walk at 0.9 .. 1.3, a wheelchair rolls at 0.8.
pub const REDUCED_PACE: f32 = 0.7;
/// The youngest and the oldest with reduced mobility (the `.hum`'s `[age]`), as for
/// wheelchair users: a child is not drawn as one.
const ADULT: std::ops::Range<f32> = 16.0..90.0;

/// The order of a frame's passenger tick (`pax_frame`): wheelchair users first, then
/// reduced mobility, then everybody else.
pub(super) fn priority_rank(sim: &PeopleSim, i: usize) -> u8 {
    if sim.people[i].wheelchair {
        0
    } else if sim.pax(i).is_some_and(|x| x.reduced_mobility) {
        1
    } else {
        2
    }
}

impl PeopleSim {
    /// Person `i` was just put at a stop to wait (`spawn_waiting`): an adult who did
    /// not come in a wheelchair has reduced mobility with the chance
    /// `reduced_mobility_share`.
    pub(super) fn maybe_reduced_mobility(&mut self, i: usize) {
        if self.reduced_mobility_share <= 0.0
            || self.people[i].wheelchair
            || !ADULT.contains(&self.people[i].age)
        {
            return;
        }
        if self.rand_f() < f64::from(self.reduced_mobility_share) {
            self.make_reduced_mobility(i);
        }
    }

    /// Person `i` has reduced mobility from now on.
    pub fn make_reduced_mobility(&mut self, i: usize) {
        self.people[i].pace = f64::from(REDUCED_PACE);
        if let Some(p) = self.pax_mut(i) {
            p.reduced_mobility = true;
            p.walk_speed = REDUCED_PACE;
        }
    }

    /// Whether person `i` has reduced mobility.
    pub fn reduced_mobility(&self, i: usize) -> bool {
        self.pax(i).is_some_and(|x| x.reduced_mobility)
    }

    /// The preferential place of bus `bn` for a passenger with reduced mobility,
    /// reserved (none free: none): the free seat nearest a door on the stop's side
    /// (`side`), in the seat's own section; with no seat free, the standing place
    /// nearest a door. `off` the places out of use. A wheelchair space is never
    /// theirs.
    pub(super) fn reserve_priority_place(
        &mut self,
        bn: &BusNow,
        off: &[bool],
        side: Option<f32>,
    ) -> Option<usize> {
        let places = &bn.cabin.seats;
        let taken = self.seats.get(&bn.id);
        let free = |k: usize| {
            !taken.is_some_and(|t| t.get(k).copied().unwrap_or(false))
                && !off.get(k).copied().unwrap_or(false)
                && !places[k].wheelchair
        };
        let gap = |s: &Seat| {
            bn.cabin
                .entries
                .iter()
                .chain(&bn.cabin.exits)
                .filter(|d| {
                    d.point.is_some()
                        && d.group == s.group
                        && super::pax_stops::entry_on_platform(side, d.side)
                })
                .map(|d| d.inside.truncate().distance(s.floor.truncate()))
                .fold(f32::INFINITY, f32::min)
        };
        // (a seat first, the nearest a door; only then a standing place by a door)
        let k = [true, false].into_iter().find_map(|seated| {
            (0..places.len())
                .filter(|&k| places[k].seated == seated && free(k) && gap(&places[k]).is_finite())
                .min_by(|&a, &b| gap(&places[a]).total_cmp(&gap(&places[b])))
        })?;
        let seats = self
            .seats
            .entry(bn.id)
            .or_insert_with(|| vec![false; places.len()]);
        if seats.len() < places.len() {
            seats.resize(places.len(), false);
        }
        seats[k] = true;
        Some(k)
    }
}
