//! Line concessions (the Busbetrieb-Simulator's "map concessions", bought on the office
//! computer): the right to run a line of a map, bought once and kept with a monthly fee, and
//! the fares its trips bring in.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Concession {
    /// The map's folder as the game knows it.
    pub map: String,
    /// The line as the map's timetable names it.
    pub line: String,
    /// Price of the concession (cents).
    pub price: i64,
    /// The city's fee a month (cents).
    pub monthly_fee: i64,
    /// What a trip of it earns at a reputation of 50 (cents): the fares of its usual load.
    pub trip_fares: i64,
    /// One trip's length (km) and time (hours).
    pub trip_km: f64,
    pub trip_hours: f64,
    /// The reputation the city asks for before it grants this line.
    pub min_reputation: f32,
}

impl Concession {
    /// A line's offer from what the map tells: a longer line is worth more and costs more.
    pub fn offer(map: &str, line: &str, trip_km: f64, trip_hours: f64, stops: u32) -> Concession {
        let km = trip_km.max(1.0);
        // fares: R$ 5 a passenger, 1.6 boarding per stop on average
        let trip_fares = (5_00.0 * 1.6 * stops.max(2) as f64) as i64;
        Concession {
            map: map.to_string(),
            line: line.to_string(),
            price: (60_000_00.0 + 4_000_00.0 * km) as i64,
            monthly_fee: (2_000_00.0 + 150_00.0 * km) as i64,
            trip_fares,
            trip_km: km,
            trip_hours: trip_hours.max(0.1),
            min_reputation: if km > 25.0 { 60.0 } else { 0.0 },
        }
    }

    /// What one trip earns (cents): the fares by the reputation's pull and how well it was
    /// driven (a late, jolting trip loses riders on the way).
    pub fn trip_revenue(&self, demand_factor: f64, score: f32) -> i64 {
        let driven = 0.75 + 0.25 * (score.clamp(0.0, 100.0) as f64 / 100.0);
        (self.trip_fares as f64 * demand_factor.clamp(0.5, 1.5) * driven) as i64
    }

    /// Running cost of a trip (cents): diesel and tyres by the kilometre.
    pub fn trip_running_cost(&self) -> i64 {
        (self.trip_km * 4_20.0) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_longer_line_costs_more_and_asks_for_a_name() {
        let short = Concession::offer("Grundorf", "1", 8.0, 0.4, 12);
        let long = Concession::offer("Spandau", "X34", 30.0, 1.2, 40);
        assert!(long.price > short.price && long.monthly_fee > short.monthly_fee);
        assert_eq!(short.min_reputation, 0.0);
        assert!(long.min_reputation > 0.0);
    }

    #[test]
    fn a_well_driven_trip_with_a_good_name_earns_more() {
        let c = Concession::offer("Grundorf", "1", 8.0, 0.4, 12);
        assert!(c.trip_revenue(1.2, 95.0) > c.trip_revenue(1.0, 95.0));
        assert!(c.trip_revenue(1.0, 95.0) > c.trip_revenue(1.0, 30.0));
        assert!(
            c.trip_revenue(1.0, 80.0) > c.trip_running_cost(),
            "a trip pays for itself"
        );
    }
}
