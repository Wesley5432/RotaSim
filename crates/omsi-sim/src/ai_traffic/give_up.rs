//! When a vehicle that has stood too long in the road gives up and is taken off once
//! out of sight (openOMSI 0.3.60, #4035; split out of `tick.rs` for the size budget).

use super::tick::GIVE_UP_STOOD;

/// Seconds a timetable bus stands in the road before it gives up the same way (#4035: a bus
/// stuck across its lane at an odd angle stood there for good and the traffic behind it with
/// it). Its waits at stops, termini, lights and in a queue do not count (`gives_up`), so a
/// minute and a half in the road is stuck; the timetable sends the bus again for its tour.
pub const GIVE_UP_STOOD_BUS: f32 = 90.0;

/// Whether a car that has stood `stood` s gives up and is taken off once out of sight. Never
/// while a light holds it. A random car after `GIVE_UP_STOOD`. A timetable bus after
/// `GIVE_UP_STOOD_BUS`, but not at the end of its trip (it waits for the timetable there) and
/// not in line behind another vehicle or the player's (`in_line`: a queue at a stop, a
/// terminus or in a jam), so that the one holding the queue goes, not the queue. (Its time
/// at a stop does not count: see `drive_car`.)
pub fn gives_up(stood: f32, bus: bool, trip_done: bool, in_line: bool, light_hold: bool) -> bool {
    if light_hold {
        return false;
    }
    if bus {
        stood > GIVE_UP_STOOD_BUS && !trip_done && !in_line
    } else {
        stood > GIVE_UP_STOOD
    }
}
