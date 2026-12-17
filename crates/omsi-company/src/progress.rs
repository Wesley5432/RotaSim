//! Levels: experience from every trip driven and every month the company stays afloat, and
//! what each level opens (the Busbetrieb-Simulator's levels unlocking company areas).

use serde::{Deserialize, Serialize};

/// Experience needed for each level from 2 on (level 1 is the start).
pub const LEVELS: [u32; 9] = [
    1_000, 3_000, 6_000, 10_000, 15_000, 22_000, 30_000, 40_000, 55_000,
];

/// What a level opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unlock {
    /// The dealer's used vehicles (from the start).
    UsedVehicles,
    /// The dealer's new vehicles.
    NewVehicles,
    /// Hiring drivers who run the company's other vehicles.
    HireDrivers,
    /// A second line, and one more every two levels.
    MoreLines,
    /// The company's own workshop: services a quarter cheaper.
    Workshop,
    /// A bigger depot: room for more vehicles.
    DepotExpansion,
    /// Freight contracts and app rides run by the company's staff too.
    OtherCareers,
}

impl Unlock {
    pub fn level(self) -> u32 {
        match self {
            Unlock::UsedVehicles => 1,
            Unlock::NewVehicles => 2,
            Unlock::HireDrivers => 2,
            Unlock::MoreLines => 3,
            Unlock::Workshop => 4,
            Unlock::DepotExpansion => 5,
            Unlock::OtherCareers => 6,
        }
    }

    pub const ALL: [Unlock; 7] = [
        Unlock::UsedVehicles,
        Unlock::NewVehicles,
        Unlock::HireDrivers,
        Unlock::MoreLines,
        Unlock::Workshop,
        Unlock::DepotExpansion,
        Unlock::OtherCareers,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub xp: u32,
}

impl Progress {
    pub fn level(&self) -> u32 {
        1 + LEVELS.iter().filter(|&&need| self.xp >= need).count() as u32
    }

    /// Experience still needed for the next level (None at the top).
    pub fn to_next(&self) -> Option<u32> {
        LEVELS
            .iter()
            .find(|&&need| self.xp < need)
            .map(|&need| need - self.xp)
    }

    /// Experience earned: the levels reached by it (empty when none).
    pub fn add(&mut self, xp: u32) -> Vec<u32> {
        let before = self.level();
        self.xp = self.xp.saturating_add(xp);
        (before + 1..=self.level()).collect()
    }

    pub fn has(&self, u: Unlock) -> bool {
        self.level() >= u.level()
    }

    /// Lines the company may hold at this level: 1, 2 from level 3, one more every two levels.
    pub fn max_lines(&self) -> usize {
        let l = self.level();
        if l < 3 { 1 } else { 2 + ((l - 3) / 2) as usize }
    }

    /// Vehicles the depot holds: 3, 8 with the expansion, and 2 more a level after it.
    pub fn depot_capacity(&self) -> usize {
        let l = self.level();
        if l < Unlock::DepotExpansion.level() {
            3
        } else {
            8 + 2 * (l - Unlock::DepotExpansion.level()) as usize
        }
    }
}

/// Experience for a trip: its score, more for a longer one.
pub fn trip_xp(score: f32, km: f64) -> u32 {
    (score.clamp(0.0, 100.0) as f64 * (1.0 + km.max(0.0) / 20.0)).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_experience_and_open_areas() {
        let mut p = Progress::default();
        assert_eq!(p.level(), 1);
        assert!(p.has(Unlock::UsedVehicles) && !p.has(Unlock::HireDrivers));
        assert_eq!(p.to_next(), Some(1_000));
        assert_eq!(p.add(999), Vec::<u32>::new());
        assert_eq!(p.add(2_100), vec![2, 3]);
        assert!(p.has(Unlock::HireDrivers) && p.has(Unlock::MoreLines));
        assert_eq!(p.max_lines(), 2);
        p.add(1_000_000);
        assert_eq!(p.level(), 10);
        assert_eq!(p.to_next(), None);
        assert!(Unlock::ALL.iter().all(|&u| p.has(u)));
        assert!(p.depot_capacity() > 8);
    }

    #[test]
    fn a_good_long_trip_earns_more() {
        assert!(trip_xp(90.0, 30.0) > trip_xp(90.0, 5.0));
        assert!(trip_xp(90.0, 10.0) > trip_xp(40.0, 10.0));
        assert_eq!(trip_xp(0.0, 50.0), 0);
    }
}
