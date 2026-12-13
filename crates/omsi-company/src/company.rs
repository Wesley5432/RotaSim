//! The company itself: who founded it (name, company, logo, font), its cash and loans, its
//! fleet, staff, line concessions and shifts, and the day that runs them. Every rule the
//! office computer's apps show (Banco, Frota, Funcionários, Linhas, Escala) is a method here.

use serde::{Deserialize, Serialize};

use crate::concession::Concession;
use crate::fleet::{FleetVehicle, VehicleOffer};
use crate::loan::{Loan, credit_limit};
use crate::progress::{Progress, Unlock, trip_xp};
use crate::reputation::{Evaluation, Reputation};
use crate::staff::{Conditions, Employee};

/// The legal minimum a month (cents), under which no salary may be set.
pub const MINIMUM_WAGE: i64 = 1_518_00;

/// Which career the company is founded for (they share the company: the other careers open
/// later, `Unlock::OtherCareers`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CareerKind {
    Bus,
    Trucker,
    AppDriver,
}

/// What the player wrote in the founding wizard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub owner: String,
    pub company: String,
    /// A square image the player imported (a path in the company's folder), if any.
    pub logo: Option<String>,
    /// A font installed on the system, by its family name, for the company's name on the
    /// vehicles and the computer (never copied into a save shared with others).
    pub font: Option<String>,
}

/// A shift on the roster: who drives (None: the player), which vehicle, which line, when it
/// starts (minutes after midnight, game time) and how many trips it runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shift {
    pub employee: Option<u32>,
    pub vehicle: u32,
    pub line: usize,
    pub start_minute: u32,
    pub trips: u32,
}

/// A line of the company's book.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub day: u32,
    pub text: String,
    pub cents: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CompanyError {
    NotEnoughMoney { need: i64, have: i64 },
    OverCreditLimit { limit: i64 },
    Locked(Unlock),
    DepotFull,
    LineLimit,
    ReputationTooLow { need: f32 },
    UnknownVehicle,
    UnknownEmployee,
    UnknownLine,
    VehicleUnfit,
    EmptyName,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Company {
    pub profile: Profile,
    pub career: CareerKind,
    /// Cents in the bank (below zero: overdrawn).
    pub cash: i64,
    /// Days since the company was founded.
    pub day: u32,
    pub loans: Vec<Loan>,
    pub fleet: Vec<FleetVehicle>,
    pub staff: Vec<Employee>,
    pub lines: Vec<Concession>,
    pub shifts: Vec<Shift>,
    pub reputation: Reputation,
    pub progress: Progress,
    pub conditions: Conditions,
    pub book: Vec<Entry>,
    next_id: u32,
}

impl Company {
    /// The founding wizard's end: the company with the loan that pays for its first vehicle.
    pub fn found(
        profile: Profile,
        career: CareerKind,
        loan: i64,
        monthly_rate_bp: u32,
        months: u32,
    ) -> Result<Company, CompanyError> {
        if profile.owner.trim().is_empty() || profile.company.trim().is_empty() {
            return Err(CompanyError::EmptyName);
        }
        let mut c = Company {
            profile,
            career,
            cash: 0,
            day: 0,
            loans: Vec::new(),
            fleet: Vec::new(),
            staff: Vec::new(),
            lines: Vec::new(),
            shifts: Vec::new(),
            reputation: Reputation::default(),
            progress: Progress::default(),
            conditions: Conditions::default(),
            book: Vec::new(),
            next_id: 1,
        };
        c.take_loan(loan, monthly_rate_bp, months)?;
        Ok(c)
    }

    fn id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn post(&mut self, text: impl Into<String>, cents: i64) {
        self.cash += cents;
        self.book.push(Entry {
            day: self.day,
            text: text.into(),
            cents,
        });
    }

    fn pay(&mut self, text: impl Into<String>, cents: i64) -> Result<(), CompanyError> {
        if cents > self.cash {
            return Err(CompanyError::NotEnoughMoney {
                need: cents,
                have: self.cash,
            });
        }
        self.post(text, -cents);
        Ok(())
    }

    /// What is still owed on every loan (cents).
    pub fn debt(&self) -> i64 {
        self.loans.iter().map(Loan::payoff).sum()
    }

    /// A loan from the bank, within the credit its level and name allow.
    pub fn take_loan(
        &mut self,
        amount: i64,
        monthly_rate_bp: u32,
        months: u32,
    ) -> Result<(), CompanyError> {
        let limit = credit_limit(self.progress.level(), self.reputation.value);
        if amount <= 0 || self.debt() + amount > limit {
            return Err(CompanyError::OverCreditLimit { limit });
        }
        self.loans.push(Loan::new(amount, monthly_rate_bp, months));
        self.post("Empréstimo bancário", amount);
        Ok(())
    }

    /// The company's worth: cash and fleet less its debts (cents).
    pub fn net_worth(&self) -> i64 {
        self.cash
            + self
                .fleet
                .iter()
                .map(FleetVehicle::resale_value)
                .sum::<i64>()
            - self.debt()
    }

    /// A vehicle from the dealer (`price_new`: the same model's price new, for its resale).
    pub fn buy_vehicle(
        &mut self,
        offer: &VehicleOffer,
        price_new: i64,
    ) -> Result<u32, CompanyError> {
        if offer.is_new() && !self.progress.has(Unlock::NewVehicles) && !self.fleet.is_empty() {
            // (the first vehicle may be new: it is what the founding loan is for)
            return Err(CompanyError::Locked(Unlock::NewVehicles));
        }
        if self.fleet.len() >= self.progress.depot_capacity() {
            return Err(CompanyError::DepotFull);
        }
        self.pay(format!("Compra: {}", offer.name), offer.price)?;
        let id = self.id();
        let plate = format!("ROT-{}A{:02}", id / 100, id % 100);
        self.fleet.push(FleetVehicle::from_offer(
            id,
            offer,
            price_new.max(offer.price),
            plate,
        ));
        Ok(id)
    }

    fn vehicle_index(&self, id: u32) -> Result<usize, CompanyError> {
        self.fleet
            .iter()
            .position(|v| v.id == id)
            .ok_or(CompanyError::UnknownVehicle)
    }

    fn employee_index(&self, id: u32) -> Result<usize, CompanyError> {
        self.staff
            .iter()
            .position(|e| e.id == id)
            .ok_or(CompanyError::UnknownEmployee)
    }

    /// A vehicle sold to the dealer: its resale value, and its shifts go with it.
    pub fn sell_vehicle(&mut self, id: u32) -> Result<i64, CompanyError> {
        let i = self.vehicle_index(id)?;
        let v = self.fleet.remove(i);
        let value = v.resale_value();
        self.shifts.retain(|s| s.vehicle != id);
        self.post(format!("Venda: {} ({})", v.name, v.plate), value);
        Ok(value)
    }

    /// A vehicle's service at the workshop (a quarter cheaper at the company's own).
    pub fn service_vehicle(&mut self, id: u32) -> Result<i64, CompanyError> {
        let i = self.vehicle_index(id)?;
        let own = self.progress.has(Unlock::Workshop);
        let cost = self.fleet[i].service_cost() * if own { 3 } else { 4 } / 4;
        self.pay(format!("Manutenção: {}", self.fleet[i].plate), cost)?;
        self.fleet[i].service();
        Ok(cost)
    }

    /// A line's concession bought from the city.
    pub fn buy_concession(&mut self, c: Concession) -> Result<usize, CompanyError> {
        if self.lines.len() >= self.progress.max_lines() {
            return Err(CompanyError::LineLimit);
        }
        if self.reputation.value < c.min_reputation {
            return Err(CompanyError::ReputationTooLow {
                need: c.min_reputation,
            });
        }
        self.pay(format!("Concessão: linha {} ({})", c.line, c.map), c.price)?;
        self.lines.push(c);
        Ok(self.lines.len() - 1)
    }

    /// A driver hired from the job centre.
    pub fn hire(&mut self, mut e: Employee) -> Result<u32, CompanyError> {
        if !self.progress.has(Unlock::HireDrivers) {
            return Err(CompanyError::Locked(Unlock::HireDrivers));
        }
        e.id = self.id();
        e.salary = e.salary.max(MINIMUM_WAGE);
        let id = e.id;
        self.staff.push(e);
        Ok(id)
    }

    /// A driver let go: a month's salary as severance, and their shifts are left without a
    /// driver (the player's to fill).
    pub fn fire(&mut self, id: u32) -> Result<(), CompanyError> {
        let i = self.employee_index(id)?;
        let e = self.staff.remove(i);
        self.shifts.retain(|s| s.employee != Some(id));
        self.post(format!("Rescisão: {}", e.name), -e.salary);
        Ok(())
    }

    pub fn set_salary(&mut self, id: u32, cents: i64) -> Result<(), CompanyError> {
        let i = self.employee_index(id)?;
        self.staff[i].set_salary(cents, MINIMUM_WAGE);
        Ok(())
    }

    /// A shift put on the roster.
    pub fn assign(&mut self, s: Shift) -> Result<(), CompanyError> {
        self.vehicle_index(s.vehicle)?;
        if s.line >= self.lines.len() {
            return Err(CompanyError::UnknownLine);
        }
        if let Some(e) = s.employee {
            self.employee_index(e)?;
        }
        self.shifts.push(Shift {
            start_minute: s.start_minute % (24 * 60),
            trips: s.trips.max(1),
            ..s
        });
        Ok(())
    }

    /// The player's shift that starts next after `minute` today (game time), for the game to
    /// take them to the line's first stop when it is time.
    pub fn next_player_shift(&self, minute: u32) -> Option<&Shift> {
        self.shifts
            .iter()
            .filter(|s| s.employee.is_none() && s.start_minute >= minute)
            .min_by_key(|s| s.start_minute)
    }

    /// A trip driven on a line, by the player (`driver` None) or a hired driver: its fares
    /// less its running cost go to the bank, the vehicle wears by how it was driven, and the
    /// evaluation builds the name, the driver's rating and the experience. Its net (cents).
    pub fn trip_done(
        &mut self,
        line: usize,
        vehicle: u32,
        driver: Option<u32>,
        eval: &Evaluation,
    ) -> Result<i64, CompanyError> {
        let c = self
            .lines
            .get(line)
            .cloned()
            .ok_or(CompanyError::UnknownLine)?;
        let vi = self.vehicle_index(vehicle)?;
        let score = eval.score();
        let revenue = c.trip_revenue(self.reputation.demand_factor(), score);
        let net = revenue - c.trip_running_cost();
        let v = &mut self.fleet[vi];
        v.drive(
            c.trip_km,
            c.trip_hours,
            1.0 - eval.smoothness.clamp(0.0, 1.0),
        );
        if eval.crashes > 0 {
            v.damage(0.15 * eval.crashes as f32);
        }
        if let Some(id) = driver {
            let ei = self.employee_index(id)?;
            self.staff[ei].trip_done(c.trip_hours as f32, score);
        }
        self.reputation.add(eval);
        // (the staff's trips teach the company too, at half the experience)
        let xp = trip_xp(score, c.trip_km) / if driver.is_some() { 2 } else { 1 };
        let reached = self.progress.add(xp);
        self.post(format!("Viagem: linha {}", c.line), net);
        for level in reached {
            self.book.push(Entry {
                day: self.day,
                text: format!("Nível {level} alcançado"),
                cents: 0,
            });
        }
        Ok(net)
    }

    /// The hired drivers' shifts of a day, run by the rules: each trip as well as the driver
    /// drives today, the vehicle's condition counting in it. A vehicle unfit for service
    /// stays in the depot (its trips are lost).
    fn run_staff_shifts(&mut self) {
        let shifts: Vec<Shift> = self
            .shifts
            .iter()
            .filter(|s| s.employee.is_some())
            .cloned()
            .collect();
        for s in shifts {
            let (Some(id), Ok(vi)) = (s.employee, self.vehicle_index(s.vehicle)) else {
                continue;
            };
            let Ok(ei) = self.employee_index(id) else {
                continue;
            };
            for _ in 0..s.trips {
                let v = &self.fleet[vi];
                if !v.fit_for_service() {
                    let text = format!("{} fora de serviço: manutenção pendente", v.plate);
                    self.book.push(Entry {
                        day: self.day,
                        text,
                        cents: 0,
                    });
                    break;
                }
                let q = self.staff[ei].driving_quality();
                let eval = Evaluation {
                    punctuality: q,
                    smoothness: q,
                    vehicle_condition: v.condition,
                    crashes: 0,
                };
                let _ = self.trip_done(s.line, s.vehicle, Some(id), &eval);
            }
        }
    }

    /// The day's end: the staff's shifts run, the salaries of the day are paid, the week's
    /// end weighs the working conditions (a driver may give notice), the month's end pays
    /// the loans and the cities' fees. What happened, for the e-mail app.
    pub fn end_day(&mut self) -> Vec<String> {
        let mut news = Vec::new();
        self.run_staff_shifts();
        let salaries: i64 = self.staff.iter().map(|e| e.salary / 30).sum();
        if salaries > 0 {
            self.post("Salários do dia", -salaries);
        }
        self.day += 1;
        if self.day % 7 == 0 {
            let conditions = self.conditions;
            let mut leaving = Vec::new();
            for e in &mut self.staff {
                if e.end_week(&conditions) {
                    leaving.push((e.id, e.name.clone()));
                }
            }
            for (id, name) in leaving {
                self.staff.retain(|e| e.id != id);
                self.shifts.retain(|s| s.employee != Some(id));
                news.push(format!(
                    "{name} pediu demissão: salário e horas não compensavam."
                ));
            }
        }
        if self.day % 30 == 0 {
            let mut installments = 0;
            for l in &mut self.loans {
                installments += l.pay_month().unwrap_or(0);
            }
            self.loans.retain(|l| !l.is_paid());
            if installments > 0 {
                self.post("Parcelas do empréstimo", -installments);
            }
            let fees: i64 = self.lines.iter().map(|c| c.monthly_fee).sum();
            if fees > 0 {
                self.post("Taxas de concessão", -fees);
            }
            self.progress.add(if self.cash >= 0 { 200 } else { 0 });
        }
        for v in &self.fleet {
            if v.service_due() {
                news.push(format!("{} ({}) precisa de manutenção.", v.name, v.plate));
            }
        }
        if self.cash < 0 {
            news.push(
                "Conta no vermelho: o banco cobra juros e novas compras ficam bloqueadas.".into(),
            );
        }
        news
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Option<Company> {
        serde_json::from_str(text).ok()
    }
}

#[cfg(test)]
#[path = "company_tests.rs"]
mod tests;
