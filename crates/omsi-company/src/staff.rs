//! The company's drivers: hired at a salary the player sets, working the hours of their
//! shifts, satisfied or not with both (the working conditions), and driving the better for
//! it - what The Bus's and the Busbetrieb-Simulator's staff are, with the conditions made a
//! rule of their own.

use serde::{Deserialize, Serialize};

/// The working conditions the market sets: the salary a driver expects and the hours a week
/// the law allows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Conditions {
    /// What a driver of middling skill expects a month (cents).
    pub market_salary: i64,
    pub max_hours_week: f32,
}

impl Default for Conditions {
    fn default() -> Self {
        // (a city bus driver's pay in Brazil, roughly, and the 44-hour week)
        Conditions {
            market_salary: 3_800_00,
            max_hours_week: 44.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Employee {
    pub id: u32,
    pub name: String,
    /// What the company pays a month (cents).
    pub salary: i64,
    /// 0 to 1: how well they drive at their best.
    pub skill: f32,
    /// 0 to 1: how content they are with the pay and the hours.
    pub satisfaction: f32,
    /// Hours on shifts this week.
    pub hours_week: f32,
    /// Their trips' evaluations (0 to 100), averaged.
    pub rating: f32,
    pub trips: u32,
}

impl Employee {
    pub fn new(id: u32, name: String, skill: f32, salary: i64) -> Employee {
        Employee {
            id,
            name,
            salary: salary.max(0),
            skill: skill.clamp(0.0, 1.0),
            satisfaction: 0.7,
            hours_week: 0.0,
            rating: 60.0,
            trips: 0,
        }
    }

    /// What this driver expects a month (cents): the market's salary, more for more skill.
    pub fn expected_salary(&self, c: &Conditions) -> i64 {
        (c.market_salary as f64 * (0.8 + 0.5 * self.skill as f64)) as i64
    }

    /// How content they would be with these conditions (0 to 1): the pay against what they
    /// expect, less for every hour a week over the limit.
    pub fn satisfaction_target(&self, c: &Conditions) -> f32 {
        let pay = self.salary as f32 / self.expected_salary(c).max(1) as f32;
        let over = (self.hours_week - c.max_hours_week).max(0.0);
        (0.7 + 0.6 * (pay - 1.0) - 0.05 * over).clamp(0.0, 1.0)
    }

    /// The week's end: satisfaction moves a third of the way to what the conditions give, and
    /// the week's hours start again. True when they give notice (content under 0.2).
    pub fn end_week(&mut self, c: &Conditions) -> bool {
        let target = self.satisfaction_target(c);
        self.satisfaction += (target - self.satisfaction) / 3.0;
        self.hours_week = 0.0;
        self.satisfaction < 0.2
    }

    /// How well they drive today (0 to 1): skill counts most, but an unhappy driver drives
    /// worse.
    pub fn driving_quality(&self) -> f32 {
        (0.65 * self.skill + 0.35 * self.satisfaction).clamp(0.0, 1.0)
    }

    /// A trip they drove, with its evaluation (0 to 100).
    pub fn trip_done(&mut self, hours: f32, evaluation: f32) {
        self.hours_week += hours.max(0.0);
        self.trips += 1;
        let w = 1.0 / (self.trips.min(20) as f32);
        self.rating += (evaluation.clamp(0.0, 100.0) - self.rating) * w;
    }

    /// The salary the player sets (cents, at least the legal minimum given).
    pub fn set_salary(&mut self, cents: i64, minimum: i64) {
        self.salary = cents.max(minimum);
    }
}

/// Candidates at the job centre: a seed (the game day) gives the same list for the same day,
/// so reloading does not reroll them.
pub fn candidates(seed: u64, count: usize, c: &Conditions, first_id: u32) -> Vec<Employee> {
    const FIRST: [&str; 16] = [
        "Ana", "Bruno", "Carla", "Diego", "Elaine", "Fábio", "Gabriela", "Hugo", "Isabel", "João",
        "Karina", "Luís", "Marta", "Nelson", "Paula", "Renato",
    ];
    const LAST: [&str; 12] = [
        "Silva",
        "Santos",
        "Oliveira",
        "Souza",
        "Lima",
        "Pereira",
        "Costa",
        "Rodrigues",
        "Almeida",
        "Nascimento",
        "Barbosa",
        "Cavalcanti",
    ];
    let mut s = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let mut next = move || {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (s >> 33) as u32
    };
    (0..count)
        .map(|i| {
            let first = FIRST
                .get(next() as usize % FIRST.len())
                .copied()
                .unwrap_or("Ana");
            let last = LAST
                .get(next() as usize % LAST.len())
                .copied()
                .unwrap_or("Silva");
            let skill = 0.3 + 0.65 * (next() % 1000) as f32 / 1000.0;
            let mut e = Employee::new(first_id + i as u32, format!("{first} {last}"), skill, 0);
            e.salary = e.expected_salary(c);
            e
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fair_pay_and_hours_keep_a_driver_and_poor_ones_lose_them() {
        let c = Conditions::default();
        let mut fair = Employee::new(1, "A".into(), 0.6, 0);
        fair.salary = fair.expected_salary(&c);
        let mut poor = fair.clone();
        poor.salary = fair.salary / 2;
        let mut quit = false;
        for _ in 0..12 {
            fair.hours_week = 40.0;
            poor.hours_week = 60.0;
            assert!(!fair.end_week(&c), "a fairly paid driver stays");
            quit |= poor.end_week(&c);
        }
        assert!(
            quit,
            "half pay and 60-hour weeks: notice given ({})",
            poor.satisfaction
        );
        assert!(fair.driving_quality() > poor.driving_quality());
    }

    #[test]
    fn a_raise_makes_a_driver_more_content() {
        let c = Conditions::default();
        let mut e = Employee::new(1, "A".into(), 0.5, 0);
        e.salary = e.expected_salary(&c);
        let before = e.satisfaction_target(&c);
        e.set_salary(e.salary * 12 / 10, 1_518_00);
        assert!(e.satisfaction_target(&c) > before);
        e.set_salary(0, 1_518_00);
        assert_eq!(e.salary, 1_518_00, "never under the minimum");
    }

    #[test]
    fn the_job_centre_lists_the_same_candidates_for_the_same_day() {
        let c = Conditions::default();
        let a = candidates(42, 5, &c, 10);
        assert_eq!(a, candidates(42, 5, &c, 10));
        assert_ne!(a, candidates(43, 5, &c, 10));
        assert!(
            a.iter()
                .all(|e| (0.3..=0.95).contains(&e.skill) && e.salary > 0)
        );
        assert_eq!(a.first().map(|e| e.id), Some(10));
    }

    #[test]
    fn the_rating_follows_the_trips() {
        let mut e = Employee::new(1, "A".into(), 0.5, 0);
        for _ in 0..30 {
            e.trip_done(1.0, 90.0);
        }
        assert!(e.rating > 85.0, "{}", e.rating);
        assert_eq!(e.trips, 30);
    }
}
