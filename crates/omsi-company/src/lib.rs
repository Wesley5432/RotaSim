//! RotaSim's career mode (frente 7): the player starts alone with a financed vehicle and
//! grows a company - fleet, staff, line concessions, a depot - whose reputation follows how
//! its vehicles are kept and driven.
//!
//! The mechanics follow two references, each where it is strongest:
//! * OMSI 2's Busbetrieb-Simulator add-on: founding a company, buying and selling new and
//!   used buses, maintenance, levels that unlock company areas, buying route concessions and
//!   a tour evaluation that drives the rewards;
//! * The Bus's economy mode: investing in vehicles, hiring staff, maintenance and repairs,
//!   income from contracts and ticket sales.
//!
//! Three careers share the company: bus, trucker and app driver (`CareerKind`).
//!
//! This crate is the rules and the data only - money in cents (`i64`), time in game days and
//! minutes - so every rule is tested without the game. The game (`omsi-app`) shows it on the
//! depot office's computer and feeds it the trips driven.

pub mod company;
pub mod concession;
pub mod fleet;
pub mod loan;
pub mod progress;
pub mod reputation;
pub mod staff;

pub use company::{CareerKind, Company, CompanyError, Profile, Shift};
pub use concession::Concession;
pub use fleet::{FleetVehicle, VehicleOffer};
pub use loan::Loan;
pub use progress::{Progress, Unlock};
pub use reputation::{Evaluation, Reputation};
pub use staff::{Conditions, Employee};

/// Cents as the company's book writes them: `R$ 1.234,56`.
pub fn reais(cents: i64) -> String {
    let neg = cents < 0;
    let c = cents.unsigned_abs();
    let (whole, frac) = (c / 100, c % 100);
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    format!("{}R$ {grouped},{frac:02}", if neg { "-" } else { "" })
}

#[cfg(test)]
mod tests {
    #[test]
    fn money_reads_as_reais() {
        assert_eq!(super::reais(0), "R$ 0,00");
        assert_eq!(super::reais(123_456), "R$ 1.234,56");
        assert_eq!(super::reais(-5), "-R$ 0,05");
        assert_eq!(super::reais(100_000_000), "R$ 1.000.000,00");
    }
}
