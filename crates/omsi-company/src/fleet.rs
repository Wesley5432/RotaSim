//! The company's vehicles: bought new or used (Busbetrieb-Simulator's dealer), worn by every
//! kilometre and by how they are driven, kept up at the workshop (both games' maintenance),
//! and worth less the more they have run.

use serde::{Deserialize, Serialize};

/// Kilometres between services before a vehicle is due.
pub const SERVICE_INTERVAL_KM: f64 = 15_000.0;
/// Below this condition a vehicle is due at the workshop whatever its kilometres.
pub const SERVICE_CONDITION: f32 = 0.6;
/// Below this it may not go out on a line at all (the inspection would stop it).
pub const UNFIT_CONDITION: f32 = 0.3;

/// A vehicle the dealer offers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VehicleOffer {
    /// The vehicle's file as the game knows it (a `.bus` / `.ovh` path).
    pub model: String,
    pub name: String,
    /// Price (cents).
    pub price: i64,
    /// 0 for a new vehicle.
    pub km: f64,
    /// 1 for a new vehicle.
    pub condition: f32,
}

impl VehicleOffer {
    pub fn is_new(&self) -> bool {
        self.km <= 0.0
    }

    /// A used one of `new`: its price falls with the kilometres and the wear.
    pub fn used(new: &VehicleOffer, km: f64, condition: f32) -> VehicleOffer {
        let condition = condition.clamp(UNFIT_CONDITION, 1.0);
        VehicleOffer {
            price: resale(new.price, km, condition),
            km: km.max(1.0),
            condition,
            ..new.clone()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FleetVehicle {
    pub id: u32,
    pub model: String,
    pub name: String,
    /// The number plate the company gave it.
    pub plate: String,
    /// What it cost when it joined the fleet (cents), and what it cost new.
    pub price_paid: i64,
    pub price_new: i64,
    pub km: f64,
    /// Hours in service (the game's clock).
    pub hours: f64,
    /// 1 = as new, 0 = scrap.
    pub condition: f32,
    pub km_since_service: f64,
}

impl FleetVehicle {
    pub fn from_offer(id: u32, offer: &VehicleOffer, price_new: i64, plate: String) -> Self {
        FleetVehicle {
            id,
            model: offer.model.clone(),
            name: offer.name.clone(),
            plate,
            price_paid: offer.price,
            price_new,
            km: offer.km.max(0.0),
            hours: 0.0,
            condition: offer.condition.clamp(0.0, 1.0),
            km_since_service: 0.0,
        }
    }

    /// A stretch driven: `km` in `hours`, `harshness` 0 (smooth) to 1 (hard braking, kerbs,
    /// a crash's share). Wear: a hundredth per 1000 km driven smoothly, three times that
    /// driven hard.
    pub fn drive(&mut self, km: f64, hours: f64, harshness: f32) {
        let km = km.max(0.0);
        self.km += km;
        self.km_since_service += km;
        self.hours += hours.max(0.0);
        let per_1000 = 0.01 * (1.0 + 2.0 * harshness.clamp(0.0, 1.0) as f64);
        self.condition = (self.condition as f64 - per_1000 * km / 1000.0).max(0.0) as f32;
    }

    /// A crash's damage: `severity` 0 (a scrape) to 1 (written off).
    pub fn damage(&mut self, severity: f32) {
        self.condition = (self.condition - 0.5 * severity.clamp(0.0, 1.0)).max(0.0);
    }

    pub fn service_due(&self) -> bool {
        self.km_since_service >= SERVICE_INTERVAL_KM || self.condition < SERVICE_CONDITION
    }

    pub fn fit_for_service(&self) -> bool {
        self.condition >= UNFIT_CONDITION
    }

    /// What a full service costs now (cents): a base of 0.4 % of its price new, and the wear
    /// to put right on top.
    pub fn service_cost(&self) -> i64 {
        let wear = (1.0 - self.condition as f64).max(0.0);
        (self.price_new as f64 * (0.004 + 0.12 * wear)) as i64
    }

    /// The workshop's service: the interval starts again and the condition comes back (a
    /// vehicle that has run much never comes back quite as new).
    pub fn service(&mut self) -> i64 {
        let cost = self.service_cost();
        let ceiling = (1.0 - (self.km / 2_000_000.0)).clamp(0.7, 1.0) as f32;
        self.condition = ceiling.max(self.condition);
        self.km_since_service = 0.0;
        cost
    }

    /// What the dealer pays for it now (cents).
    pub fn resale_value(&self) -> i64 {
        resale(self.price_new, self.km, self.condition)
    }
}

/// A vehicle's worth (cents): 15 % less every 60.000 km, and half of it hangs on its condition.
fn resale(price_new: i64, km: f64, condition: f32) -> i64 {
    let age = 0.85f64.powf(km.max(0.0) / 60_000.0);
    let state = 0.5 + 0.5 * condition.clamp(0.0, 1.0) as f64;
    (price_new as f64 * age * state).max(0.0) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus() -> FleetVehicle {
        let offer = VehicleOffer {
            model: "Vehicles/Citaro/Citaro.bus".into(),
            name: "Citaro".into(),
            price: 900_000_00,
            km: 0.0,
            condition: 1.0,
        };
        FleetVehicle::from_offer(1, &offer, offer.price, "ROT-1A01".into())
    }

    #[test]
    fn hard_driving_wears_three_times_faster() {
        let (mut smooth, mut hard) = (bus(), bus());
        smooth.drive(10_000.0, 300.0, 0.0);
        hard.drive(10_000.0, 300.0, 1.0);
        let (ws, wh) = (1.0 - smooth.condition, 1.0 - hard.condition);
        assert!((ws - 0.1).abs() < 1e-4, "{ws}");
        assert!((wh / ws - 3.0).abs() < 1e-3, "{wh} {ws}");
        assert_eq!(smooth.km, 10_000.0);
        assert_eq!(smooth.hours, 300.0);
    }

    #[test]
    fn a_service_falls_due_by_kilometres_or_by_wear_and_restores_it() {
        let mut b = bus();
        b.drive(14_000.0, 1.0, 0.0);
        assert!(!b.service_due());
        b.drive(1_000.0, 1.0, 0.0);
        assert!(b.service_due(), "15.000 km");
        let cost = b.service();
        assert!(cost > 0);
        assert!(!b.service_due() && b.condition > 0.99);
        b.damage(0.9);
        assert!(b.service_due() && b.fit_for_service() == (b.condition >= UNFIT_CONDITION));
        assert!(b.service_cost() > cost, "more wear costs more");
    }

    #[test]
    fn a_used_vehicle_is_cheaper_and_resale_falls_with_kilometres() {
        let new = VehicleOffer {
            model: "x.bus".into(),
            name: "X".into(),
            price: 800_000_00,
            km: 0.0,
            condition: 1.0,
        };
        let used = VehicleOffer::used(&new, 300_000.0, 0.7);
        assert!(!used.is_new() && new.is_new());
        assert!(used.price < new.price / 2, "{}", used.price);
        let mut b = bus();
        let fresh = b.resale_value();
        b.drive(120_000.0, 4_000.0, 0.2);
        assert!(b.resale_value() < fresh);
    }
}
