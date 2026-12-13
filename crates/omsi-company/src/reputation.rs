//! Each trip's evaluation (the Busbetrieb-Simulator's tour evaluation) and the company's
//! reputation made of them: punctuality, smooth driving, the vehicle's upkeep and no crashes.
//! The reputation brings passengers and loads (the fares a line earns) and opens the bank's
//! credit and the better concessions.

use serde::{Deserialize, Serialize};

/// One trip as it went, each part 0 (bad) to 1 (perfect).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evaluation {
    /// Stops (or the delivery, the ride's arrival) on time.
    pub punctuality: f32,
    /// No hard braking, kerbs or jolts.
    pub smoothness: f32,
    /// The vehicle's condition when it left.
    pub vehicle_condition: f32,
    pub crashes: u32,
}

impl Evaluation {
    /// The trip's score, 0 to 100: punctuality 40 %, smoothness 35 %, upkeep 25 %, and 15
    /// points off for each crash.
    pub fn score(&self) -> f32 {
        let base = 40.0 * self.punctuality.clamp(0.0, 1.0)
            + 35.0 * self.smoothness.clamp(0.0, 1.0)
            + 25.0 * self.vehicle_condition.clamp(0.0, 1.0);
        (base - 15.0 * self.crashes as f32).clamp(0.0, 100.0)
    }
}

/// The company's name with passengers and clients, 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reputation {
    pub value: f32,
    pub trips: u32,
}

impl Default for Reputation {
    fn default() -> Self {
        Reputation {
            value: 50.0,
            trips: 0,
        }
    }
}

impl Reputation {
    /// A trip's score moves the reputation: the first trips count much (a new company is
    /// judged quickly), later ones a fiftieth each.
    pub fn add(&mut self, e: &Evaluation) {
        self.trips += 1;
        let w = 1.0 / (self.trips.min(50) as f32).max(5.0);
        self.value += (e.score() - self.value) * w;
        self.value = self.value.clamp(0.0, 100.0);
    }

    /// What the reputation does to the fares a line earns: 0.7 at 0, 1 at 50, 1.25 at 100.
    pub fn demand_factor(&self) -> f64 {
        let r = self.value.clamp(0.0, 100.0) as f64 / 100.0;
        if r < 0.5 {
            0.7 + 0.6 * r
        } else {
            1.0 + 0.5 * (r - 0.5)
        }
    }

    /// The word for it on the office computer.
    pub fn label(&self) -> &'static str {
        match self.value as u32 {
            0..=24 => "Péssima",
            25..=44 => "Ruim",
            45..=64 => "Regular",
            65..=84 => "Boa",
            _ => "Excelente",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trip(p: f32, s: f32, v: f32, crashes: u32) -> Evaluation {
        Evaluation {
            punctuality: p,
            smoothness: s,
            vehicle_condition: v,
            crashes,
        }
    }

    #[test]
    fn a_perfect_trip_scores_100_and_a_crash_costs() {
        assert_eq!(trip(1.0, 1.0, 1.0, 0).score(), 100.0);
        assert_eq!(trip(1.0, 1.0, 1.0, 1).score(), 85.0);
        assert_eq!(trip(0.0, 0.0, 0.0, 3).score(), 0.0);
    }

    #[test]
    fn upkeep_and_driving_build_the_name_and_neglect_ruins_it() {
        let mut good = Reputation::default();
        let mut bad = Reputation::default();
        for _ in 0..40 {
            good.add(&trip(0.95, 0.9, 0.95, 0));
            bad.add(&trip(0.6, 0.4, 0.35, 0));
        }
        assert!(
            good.value > 85.0 && good.label() == "Excelente",
            "{}",
            good.value
        );
        assert!(bad.value < 50.0, "{}", bad.value);
        assert!(good.demand_factor() > 1.0 && bad.demand_factor() < 1.0);
        assert!((Reputation::default().demand_factor() - 1.0).abs() < 1e-9);
    }
}
