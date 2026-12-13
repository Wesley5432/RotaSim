//! Rush-hour traffic (RotaSim, on top of openOMSI 0.3.60's density by weekday and
//! holiday): the street target swells at the morning and evening peaks and thins in the
//! small hours and the middle of the day, by the kind of day it is. The map's own curves
//! (`global.cfg`, `unsched_trafficdens.txt`, `extended_trafficdens.txt`) still say how
//! much traffic there is in all; this only bends that level through the day, so a map
//! whose curve is flat still has a rush hour and one whose curve already peaks is capped
//! by the same ceiling as before (see `TrafficSim::street_density`). The user's density
//! setting stays the base multiplier, and the factor moves smoothly - over an hour or
//! more - so the population system takes cars in and out of sight as it always does,
//! never in a visible mass spawn or despawn. There is no direction-to-centre in the
//! lane data the density reads, so the peaks swell both directions alike.

/// A smooth bump centred at `centre` (hour), `width` hours wide at its foot, 1 at the
/// top and 0 outside, with the ends wrapping round midnight.
fn bump(hour: f32, centre: f32, width: f32) -> f32 {
    let d = (hour - centre).rem_euclid(24.0);
    let d = d.min(24.0 - d);
    let x = (1.0 - d / (width / 2.0)).clamp(0.0, 1.0);
    // smoothstep: flat at the top and at the foot, steepest halfway
    x * x * (3.0 - 2.0 * x)
}

/// How much street traffic the time of day asks for, as a multiplier on the map's level:
/// `hour` 0..24, `weekday` 0 Monday .. 6 Sunday, `holiday` a public holiday (which
/// keeps Sunday's shape whatever day it falls on).
///
/// Weekdays peak at 8h and 18h (1.35) with a quieter middle of the day (about 0.85) and
/// a thin small-hours level (0.45). Saturday builds later and softer - a late-morning
/// and afternoon swell (1.15) and no commuter peaks. Sunday and holidays stay gentle
/// all day (about 1.05 at midday) and thinnest at night. Every change is spread over
/// hours, so consecutive minutes differ by well under a percent.
pub fn peak_factor(hour: f32, weekday: u8, holiday: bool) -> f32 {
    let hour = hour.rem_euclid(24.0);
    if holiday || weekday >= 6 {
        // Sunday / holiday: a gentle midday, a quiet night
        0.40 + 0.65 * bump(hour, 13.0, 16.0)
    } else if weekday == 5 {
        // Saturday: late morning and afternoon, no commuter peaks
        0.45 + 0.70 * bump(hour, 12.5, 13.0) + 0.15 * bump(hour, 20.0, 6.0)
    } else {
        // Weekday: the two commuter peaks over a quieter day and a thin night
        0.45 + 0.40 * bump(hour, 13.0, 18.0)
            + 0.75 * bump(hour, 8.0, 5.0)
            + 0.75 * bump(hour, 18.0, 5.0)
    }
}

#[cfg(test)]
mod tests {
    use super::peak_factor;

    #[test]
    fn weekday_peaks_are_busier_than_midday_and_the_night() {
        let (mon, sat, sun) = (0, 5, 6);
        for h in [7.5, 8.0, 8.5] {
            assert!(peak_factor(h, mon, false) > 1.25, "morning peak {h}");
        }
        for h in [17.5, 18.0, 18.5] {
            assert!(peak_factor(h, mon, false) > 1.25, "evening peak {h}");
        }
        let midday = peak_factor(13.0, mon, false);
        assert!((0.75..0.95).contains(&midday), "midday {midday}");
        assert!(peak_factor(3.0, mon, false) < 0.55, "small hours");
        assert!(peak_factor(8.0, mon, false) > peak_factor(8.0, sat, false));
        assert!(peak_factor(8.0, sat, false) > peak_factor(8.0, sun, false));
        // Saturday's busiest is late morning, Sunday's gentler still
        assert!(peak_factor(12.5, sat, false) > 1.05);
        assert!(peak_factor(13.0, sun, false) < peak_factor(12.5, sat, false));
        assert!(
            peak_factor(18.0, sun, false) < 1.0,
            "no Sunday evening peak"
        );
        // a holiday on a Wednesday keeps Sunday's shape
        assert_eq!(peak_factor(8.0, 2, true), peak_factor(8.0, sun, false));
        assert_eq!(peak_factor(13.0, 2, true), peak_factor(13.0, sun, false));
    }

    #[test]
    fn the_curve_is_smooth_bounded_and_wraps() {
        for weekday in 0..7 {
            for holiday in [false, true] {
                let mut prev = peak_factor(0.0, weekday, holiday);
                for minute in 1..=24 * 60 {
                    let f = peak_factor(minute as f32 / 60.0, weekday, holiday);
                    assert!((0.35..=1.45).contains(&f), "{weekday} {minute} {f}");
                    assert!(
                        (f - prev).abs() < 0.01,
                        "a minute's step {weekday} {minute}: {prev} -> {f}"
                    );
                    prev = f;
                }
            }
        }
        assert_eq!(peak_factor(24.0, 0, false), peak_factor(0.0, 0, false));
        assert_eq!(peak_factor(-1.0, 0, false), peak_factor(23.0, 0, false));
    }
}
