//! Passenger exchange at a rail platform.
//!
//! This is a simulation-level vertical slice, independent of rendering and map parsing.
//! A map adapter can populate platforms from its station/platform data and call
//! `StationPlatform::exchange` with the train's live stop state. Existing OMSI bus stops
//! and the road-passenger state machine are deliberately untouched.

use std::collections::VecDeque;

/// Stable identifier of a platform within a loaded map.
pub type PlatformId = u32;

/// A passenger waiting for a particular rail service and destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailPassenger {
    pub id: u64,
    pub destination: String,
    pub line: String,
    /// -1 and 1 represent the two directions of a line.
    pub direction: i8,
    /// Requires a step-free path between platform and vehicle.
    pub requires_step_free_access: bool,
}

/// Live information about a train stopped alongside a platform.
#[derive(Debug, Clone, PartialEq)]
pub struct RailTrainStop {
    pub platform: Option<PlatformId>,
    pub line: String,
    pub direction: i8,
    pub speed_mps: f32,
    pub doors_open: bool,
    pub remaining_capacity: usize,
    pub onboard: Vec<RailPassenger>,
}

/// The result of one safe passenger exchange.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PassengerExchange {
    pub boarded: Vec<u64>,
    pub alighted: Vec<u64>,
}

/// A platform serves one line and direction. Passengers for other services stay queued.
#[derive(Debug, Clone)]
pub struct StationPlatform {
    pub id: PlatformId,
    pub station: String,
    pub line: String,
    pub direction: i8,
    pub step_free_access: bool,
    waiting: VecDeque<RailPassenger>,
}

impl StationPlatform {
    pub fn new(
        id: PlatformId,
        station: impl Into<String>,
        line: impl Into<String>,
        direction: i8,
        step_free_access: bool,
    ) -> Self {
        Self {
            id,
            station: station.into(),
            line: line.into(),
            direction: direction.signum(),
            step_free_access,
            waiting: VecDeque::new(),
        }
    }

    /// Add a passenger only when the request is valid for this platform.
    pub fn enqueue(&mut self, passenger: RailPassenger) -> Result<(), RailPassenger> {
        if passenger.destination.trim().is_empty()
            || passenger.line != self.line
            || passenger.direction.signum() != self.direction
        {
            return Err(passenger);
        }
        self.waiting.push_back(passenger);
        Ok(())
    }

    pub fn waiting_count(&self) -> usize {
        self.waiting.len()
    }

    /// Let passengers off at their destination, then board matching waiting passengers.
    ///
    /// Exchange is refused unless the train is aligned with this platform, stopped and has
    /// its doors open. The speed threshold avoids boarding a train that is merely passing.
    /// Alighting happens before boarding so newly freed capacity can be used immediately.
    pub fn exchange(&mut self, train: &mut RailTrainStop) -> PassengerExchange {
        let mut result = PassengerExchange::default();
        if train.platform != Some(self.id)
            || train.line != self.line
            || train.direction.signum() != self.direction
            || !train.doors_open
            || !train.speed_mps.is_finite()
            || train.speed_mps.abs() > 0.1
        {
            return result;
        }

        let mut staying = Vec::with_capacity(train.onboard.len());
        for passenger in train.onboard.drain(..) {
            if passenger.destination == self.station {
                result.alighted.push(passenger.id);
                train.remaining_capacity = train.remaining_capacity.saturating_add(1);
            } else {
                staying.push(passenger);
            }
        }
        train.onboard = staying;

        let mut still_waiting = VecDeque::with_capacity(self.waiting.len());
        while let Some(passenger) = self.waiting.pop_front() {
            let service_matches = passenger.line == train.line
                && passenger.direction.signum() == train.direction.signum();
            let access_matches =
                !passenger.requires_step_free_access || self.step_free_access;
            if service_matches && access_matches && train.remaining_capacity > 0 {
                result.boarded.push(passenger.id);
                train.remaining_capacity -= 1;
                train.onboard.push(passenger);
            } else {
                still_waiting.push_back(passenger);
            }
        }
        self.waiting = still_waiting;
        result
    }
}

#[cfg(test)]
mod station_tests {
    use super::*;

    fn passenger(id: u64, destination: &str, step_free: bool) -> RailPassenger {
        RailPassenger {
            id,
            destination: destination.into(),
            line: "M1".into(),
            direction: 1,
            requires_step_free_access: step_free,
        }
    }

    fn train(platform: Option<u32>) -> RailTrainStop {
        RailTrainStop {
            platform,
            line: "M1".into(),
            direction: 1,
            speed_mps: 0.0,
            doors_open: true,
            remaining_capacity: 2,
            onboard: vec![passenger(90, "CENTRO", false)],
        }
    }

    #[test]
    fn exchanges_passengers_only_at_their_destination_and_boards_matching_service() {
        let mut platform = StationPlatform::new(7, "CENTRO", "M1", 1, true);
        platform.enqueue(passenger(1, "AEROPORTO", false)).unwrap();
        platform.enqueue(passenger(2, "BAIRRO", false)).unwrap();
        let mut train = train(Some(7));

        let exchange = platform.exchange(&mut train);

        assert_eq!(exchange.alighted, vec![90]);
        assert_eq!(exchange.boarded, vec![1, 2]);
        assert_eq!(train.remaining_capacity, 1);
        assert_eq!(platform.waiting_count(), 0);
    }

    #[test]
    fn refuses_exchange_when_train_is_moving_or_doors_are_closed() {
        for (speed, doors_open) in [(0.5, true), (0.0, false)] {
            let mut platform = StationPlatform::new(7, "CENTRO", "M1", 1, true);
            platform.enqueue(passenger(1, "AEROPORTO", false)).unwrap();
            let mut train = train(Some(7));
            train.speed_mps = speed;
            train.doors_open = doors_open;

            assert_eq!(platform.exchange(&mut train), PassengerExchange::default());
            assert_eq!(platform.waiting_count(), 1);
            assert_eq!(train.onboard.len(), 1);
        }
    }

    #[test]
    fn refuses_wrong_platform_or_wrong_direction() {
        let mut platform = StationPlatform::new(7, "CENTRO", "M1", 1, true);
        platform.enqueue(passenger(1, "AEROPORTO", false)).unwrap();
        let mut train = train(Some(8));
        assert_eq!(platform.exchange(&mut train), PassengerExchange::default());
        train.platform = Some(7);
        train.direction = -1;
        assert_eq!(platform.exchange(&mut train), PassengerExchange::default());
        assert_eq!(platform.waiting_count(), 1);
    }

    #[test]
    fn capacity_and_step_free_access_are_respected() {
        let mut platform = StationPlatform::new(7, "CENTRO", "M1", 1, false);
        platform.enqueue(passenger(1, "AEROPORTO", true)).unwrap();
        platform.enqueue(passenger(2, "AEROPORTO", false)).unwrap();
        platform.enqueue(passenger(3, "AEROPORTO", false)).unwrap();
        let mut train = train(Some(7));
        train.onboard.clear();
        train.remaining_capacity = 1;

        let exchange = platform.exchange(&mut train);

        assert_eq!(exchange.boarded, vec![2]);
        assert_eq!(platform.waiting_count(), 2);
        assert_eq!(train.remaining_capacity, 0);
    }

    #[test]
    fn rejects_passengers_for_another_line_or_direction() {
        let mut platform = StationPlatform::new(7, "CENTRO", "M1", 1, true);
        let mut other_line = passenger(1, "AEROPORTO", false);
        other_line.line = "M2".into();
        assert!(platform.enqueue(other_line).is_err());
        let mut other_direction = passenger(2, "AEROPORTO", false);
        other_direction.direction = -1;
        assert!(platform.enqueue(other_direction).is_err());
        assert_eq!(platform.waiting_count(), 0);
    }
}
