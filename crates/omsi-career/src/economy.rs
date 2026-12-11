//! RotaSim: the native economy — one wallet for every transport mode, in the game
//! itself instead of in a plugin. It is the official economy plugin
//! (`docs/examples/plugins/economia`) ported to Rust: the same fares, running costs,
//! trip bonus, late fine and service/crash costs, the same per-mode ledger, and the
//! same saved shape (`saldo` + `modos`), so a player who used the plugin reads the
//! same book. The app feeds it the events the plugin heard (`passenger_board`,
//! `ticket_sold`, `trip_done`, `service`, `crash`, the `economia_movimento`
//! broadcast of `modos_de_jogo`) and the distance driven; nothing here knows the
//! game's `App`, the renderer or the plugins.
//!
//! Money is cents (`i64`): a per-kilometre cost never leaves a repeating decimal
//! in the book.

use std::path::{Path, PathBuf};

/// The modes of the ledger, in the statement's order (the plugin's order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Bus,
    Trolleybus,
    Tram,
    Train,
    Metro,
    /// Motorista de App: `modos_de_jogo` charges the passenger; its movements
    /// arrive by broadcast and are booked here.
    Uber,
    /// Caminhoneiro: the same, from `modos_de_jogo`.
    Truck,
}

impl Mode {
    pub const ALL: [Mode; 7] = [
        Mode::Bus,
        Mode::Trolleybus,
        Mode::Tram,
        Mode::Train,
        Mode::Metro,
        Mode::Uber,
        Mode::Truck,
    ];

    /// The id the plugin's book and the `economia_movimento` broadcast use.
    pub fn id(self) -> &'static str {
        match self {
            Mode::Bus => "onibus",
            Mode::Trolleybus => "trolebus",
            Mode::Tram => "bonde",
            Mode::Train => "trem",
            Mode::Metro => "metro",
            Mode::Uber => "uber",
            Mode::Truck => "caminhao",
        }
    }

    pub fn from_id(id: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.id() == id)
    }

    /// The mode's name for the player (pt-BR, as the plugin's panel).
    pub fn name(self) -> &'static str {
        match self {
            Mode::Bus => "Ônibus",
            Mode::Trolleybus => "Trólebus",
            Mode::Tram => "Bonde",
            Mode::Train => "Trem",
            Mode::Metro => "Metrô",
            Mode::Uber => "Motorista de App",
            Mode::Truck => "Caminhoneiro",
        }
    }

    /// The mode of a vehicle from what it declares (`transport_modes`, the names
    /// `omsi.vehicle_transport()` gives the plugins). A two-mode vehicle (a
    /// trolleybus is also a bus) books under its most specific mode, as the
    /// plugin did. Uber and truck are jobs, not vehicle modes: never from here.
    pub fn from_transport(names: &[&str]) -> Option<Mode> {
        let has = |n: &str| names.contains(&n);
        if has("metro") {
            Some(Mode::Metro)
        } else if has("railway") {
            Some(Mode::Train)
        } else if has("tram") {
            Some(Mode::Tram)
        } else if has("trolleybus") {
            Some(Mode::Trolleybus)
        } else if has("bus") {
            Some(Mode::Bus)
        } else {
            None
        }
    }

    fn at(self) -> usize {
        Mode::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }
}

/// Fares and costs, in reais: the plugin's defaults. Uber and truck have no fare
/// or running cost here because `modos_de_jogo` charges for them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub fare: [f64; 5],
    pub cost_km: [f64; 5],
    /// The most a completed trip's bonus pays (driving + comfort, each 0..100).
    pub trip_bonus: f64,
    /// Per minute of delay beyond the tolerance, at a stop's departure.
    pub late_fine_min: f64,
    pub fuel_litre: f64,
    pub repair_min: f64,
}

impl Default for Rates {
    fn default() -> Self {
        Rates {
            // ônibus, trólebus, bonde, trem, metrô
            fare: [5.0, 5.0, 6.0, 8.0, 6.0],
            cost_km: [1.2, 0.9, 1.5, 3.0, 2.5],
            trip_bonus: 20.0,
            late_fine_min: 2.0,
            fuel_litre: 6.0,
            repair_min: 5.0,
        }
    }
}

impl Rates {
    pub fn fare(&self, mode: Mode) -> f64 {
        self.fare.get(mode.at()).copied().unwrap_or(0.0)
    }
    pub fn cost_km(&self, mode: Mode) -> f64 {
        self.cost_km.get(mode.at()).copied().unwrap_or(0.0)
    }
}

/// One mode's page of the book.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModeStats {
    pub revenue_cents: i64,
    pub costs_cents: i64,
    pub passengers: u64,
    pub tickets: u64,
    pub trips: u64,
    pub km: f64,
}

impl ModeStats {
    pub fn net_cents(&self) -> i64 {
        self.revenue_cents - self.costs_cents
    }
    fn any(&self) -> bool {
        self.revenue_cents > 0
            || self.costs_cents > 0
            || self.passengers > 0
            || self.trips > 0
            || self.km > 0.0
    }
}

/// "R$ 1.234,50" (the plugin's Brazilian format).
pub fn reais(cents: i64) -> String {
    let neg = cents < 0;
    let abs = cents.unsigned_abs();
    let whole = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(c);
    }
    format!(
        "{}R$ {},{:02}",
        if neg { "-" } else { "" },
        grouped,
        abs % 100
    )
}

fn cents(reais: f64) -> i64 {
    if reais.is_finite() {
        (reais * 100.0).round() as i64
    } else {
        0
    }
}

/// The ledger: the balance and each mode's page, kept between sessions, plus this
/// session's and this trip's running totals for the statement.
pub struct Economy {
    pub rates: Rates,
    balance_cents: i64,
    modes: [ModeStats; 7],
    session: (i64, i64),
    trip: (i64, i64, u64, f64),
    path: Option<PathBuf>,
    dirty: bool,
}

impl Default for Economy {
    fn default() -> Self {
        Economy::new()
    }
}

impl Economy {
    pub fn new() -> Economy {
        Economy {
            rates: Rates::default(),
            balance_cents: 0,
            modes: [ModeStats::default(); 7],
            session: (0, 0),
            trip: (0, 0, 0, 0.0),
            path: None,
            dirty: false,
        }
    }

    /// The book at `path` (the plugin's saved shape), or a fresh one when there
    /// is none yet or it cannot be read.
    pub fn load(path: PathBuf) -> Economy {
        let mut e = Economy::new();
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                e.read(&v);
            }
        }
        e.path = Some(path);
        e
    }

    fn read(&mut self, v: &serde_json::Value) {
        let num = |v: &serde_json::Value| v.as_f64().filter(|n| n.is_finite()).unwrap_or(0.0);
        self.balance_cents = cents(num(&v["saldo"]));
        for mode in Mode::ALL {
            let m = &v["modos"][mode.id()];
            let s = &mut self.modes[mode.at()];
            s.revenue_cents = cents(num(&m["receita"]));
            s.costs_cents = cents(num(&m["custos"]));
            s.passengers = num(&m["passageiros"]).max(0.0) as u64;
            s.tickets = num(&m["bilhetes"]).max(0.0) as u64;
            s.trips = num(&m["viagens"]).max(0.0) as u64;
            s.km = num(&m["km"]).max(0.0);
        }
        self.dirty = false;
    }

    fn json(&self) -> serde_json::Value {
        let mut modos = serde_json::Map::new();
        for mode in Mode::ALL {
            let s = &self.modes[mode.at()];
            modos.insert(
                mode.id().into(),
                serde_json::json!({
                    "receita": s.revenue_cents as f64 / 100.0,
                    "custos": s.costs_cents as f64 / 100.0,
                    "passageiros": s.passengers,
                    "bilhetes": s.tickets,
                    "viagens": s.trips,
                    "km": s.km,
                }),
            );
        }
        serde_json::json!({ "saldo": self.balance_cents as f64 / 100.0, "modos": modos })
    }

    /// Write the book, when it changed since the last write.
    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        let Some(path) = self.path.clone() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(&self.json()) {
            Ok(text) => match std::fs::write(&path, text) {
                Ok(()) => self.dirty = false,
                Err(e) => log::warn!("economy: cannot write {}: {e}", path.display()),
            },
            Err(e) => log::warn!("economy: cannot write the book: {e}"),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn balance_cents(&self) -> i64 {
        self.balance_cents
    }

    pub fn stats(&self, mode: Mode) -> ModeStats {
        self.modes[mode.at()]
    }

    /// This session's (revenue, costs) in cents: the statement's "Hoje".
    pub fn session_cents(&self) -> (i64, i64) {
        self.session
    }

    /// One movement: positive is revenue, negative a cost. Returns what was
    /// booked, in cents (0 for nothing).
    fn movement(&mut self, reais: f64, mode: Mode) -> i64 {
        let value = cents(reais);
        if value == 0 {
            return 0;
        }
        self.balance_cents += value;
        let s = &mut self.modes[mode.at()];
        if value > 0 {
            s.revenue_cents += value;
            self.session.0 += value;
            self.trip.0 += value;
        } else {
            s.costs_cents -= value;
            self.session.1 -= value;
            self.trip.1 -= value;
        }
        self.dirty = true;
        value
    }

    /// Passengers boarded: each pays the mode's fare (the average fare, pass and
    /// subsidy already counted, as the plugin had it).
    pub fn boarded(&mut self, mode: Mode, passengers: u64) -> i64 {
        if passengers == 0 {
            return 0;
        }
        self.modes[mode.at()].passengers += passengers;
        self.trip.2 += passengers;
        self.dirty = true;
        self.movement(passengers as f64 * self.rates.fare(mode), mode)
    }

    /// A ticket sold at the cash desk: counted only, never charged again — the
    /// fare already is the average of who boards (the plugin's rule).
    pub fn ticket_sold(&mut self, mode: Mode) {
        self.modes[mode.at()].tickets += 1;
        self.dirty = true;
    }

    pub fn trip_started(&mut self) {
        self.trip = (0, 0, 0, 0.0);
    }

    /// A trip ended: the bonus when it arrived (driving and comfort, each
    /// 0..100, share the maximum). Returns (bonus, trip net, passengers, km)
    /// in cents/cents/count/km, for the notice.
    pub fn trip_done(
        &mut self,
        mode: Mode,
        arrived: bool,
        driving: f64,
        comfort: f64,
    ) -> (i64, i64, u64, f64) {
        self.modes[mode.at()].trips += 1;
        self.dirty = true;
        let bonus = if arrived {
            self.movement(
                self.rates.trip_bonus * (driving.max(0.0) + comfort.max(0.0)) / 200.0,
                mode,
            )
        } else {
            0
        };
        let out = (bonus, self.trip.0 - self.trip.1, self.trip.2, self.trip.3);
        self.trip = (0, 0, 0, 0.0);
        out
    }

    /// Leaving a stop late: beyond three minutes of tolerance the operator
    /// fines per minute, capped (the plugin's rule). Returns the fine in cents.
    pub fn stop_departed(&mut self, mode: Mode, delay_s: f64) -> i64 {
        if delay_s <= 180.0 || self.rates.late_fine_min <= 0.0 {
            return 0;
        }
        let fine = ((delay_s - 180.0) / 60.0 * self.rates.late_fine_min).min(50.0);
        -self.movement(-fine, mode)
    }

    /// Distance driven since the last sample. A jump of 500 m or more in one
    /// sample is a teleport or a vehicle change, not driving: not charged
    /// (the plugin sampled the position once a second with the same guard).
    /// Returns the cost in cents.
    pub fn drove(&mut self, mode: Mode, metres: f64) -> i64 {
        if !(metres > 0.0 && metres < 500.0) {
            return 0;
        }
        let km = metres / 1000.0;
        self.modes[mode.at()].km += km;
        self.trip.3 += km;
        self.dirty = true;
        -self.movement(-km * self.rates.cost_km(mode), mode)
    }

    /// A depot service: refuelling by the litre, repair by the minute. Other
    /// services are free here, as in the plugin. Returns the cost in cents.
    pub fn service(&mut self, mode: Mode, kind: &str, quantity: f64) -> i64 {
        if quantity <= 0.0 {
            return 0;
        }
        let cost = match kind {
            "refuel" => quantity * self.rates.fuel_litre,
            "repair" => quantity * self.rates.repair_min,
            _ => return 0,
        };
        -self.movement(-cost, mode)
    }

    /// A crash of `kj` kilojoules: a tenth of it in reais, capped (the plugin).
    pub fn crashed(&mut self, mode: Mode, kj: f64) -> i64 {
        -self.movement(-(kj.max(0.0) / 10.0).min(50.0), mode)
    }

    /// A movement `modos_de_jogo` already charged in its own wallet (Uber or
    /// truck), broadcast as `economia_movimento`: booked here once, in the same
    /// wallet, never charged again.
    pub fn external(&mut self, mode: Mode, reais: f64) -> i64 {
        if !matches!(mode, Mode::Uber | Mode::Truck) {
            return 0;
        }
        self.movement(reais, mode)
    }

    /// The statement, line by line (pt-BR): the balance, the mode now, today,
    /// and each mode with movement. The game's panel draws these as they are.
    pub fn statement_lines(&self, now: Option<Mode>) -> Vec<String> {
        let mut lines = vec![format!("Economia — saldo {}", reais(self.balance_cents))];
        lines.push(match now {
            Some(mode) if self.rates.fare(mode) > 0.0 => format!(
                "Agora: {} · tarifa {} · custo {}/km",
                mode.name(),
                reais(cents(self.rates.fare(mode))),
                reais(cents(self.rates.cost_km(mode)))
            ),
            Some(mode) => format!("Agora: {}", mode.name()),
            None => "Sem veículo: entre num ônibus, bonde, trem ou metrô.".into(),
        });
        let (revenue, costs) = self.session;
        lines.push(format!(
            "Hoje: receita {} · custos {} · líquido {}",
            reais(revenue),
            reais(costs),
            reais(revenue - costs)
        ));
        let mut any = false;
        for mode in Mode::ALL {
            let s = self.stats(mode);
            if s.any() {
                any = true;
                lines.push(format!(
                    "{}: líquido {} · {} passageiros · {} viagens · {:.0} km",
                    mode.name(),
                    reais(s.net_cents()),
                    s.passengers,
                    s.trips,
                    s.km
                ));
            }
        }
        if !any {
            lines.push(
                "Nenhum movimento ainda. Leve passageiros, cumpra uma viagem, ou jogue de app/caminhoneiro com o modos_de_jogo."
                    .into(),
            );
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reais_formats_brazilian() {
        assert_eq!(reais(0), "R$ 0,00");
        assert_eq!(reais(123450), "R$ 1.234,50");
        assert_eq!(reais(-500), "-R$ 5,00");
        assert_eq!(reais(100000000), "R$ 1.000.000,00");
    }

    #[test]
    fn boarding_pays_the_fare_and_tickets_are_only_counted() {
        let mut e = Economy::new();
        assert_eq!(e.boarded(Mode::Bus, 3), 1500);
        assert_eq!(e.balance_cents(), 1500);
        e.ticket_sold(Mode::Bus);
        assert_eq!(e.balance_cents(), 1500, "no double charge for the ticket");
        assert_eq!(e.stats(Mode::Bus).tickets, 1);
        assert_eq!(e.boarded(Mode::Metro, 2), 1200);
        assert_eq!(e.stats(Mode::Metro).passengers, 2);
    }

    #[test]
    fn driving_costs_per_km_and_teleports_are_free() {
        let mut e = Economy::new();
        e.boarded(Mode::Bus, 10);
        assert_eq!(e.drove(Mode::Bus, 400.0), 48); // 0.4 km x R$ 1,20
        assert_eq!(e.drove(Mode::Bus, 5000.0), 0, "a jump is not driving");
        assert_eq!(e.drove(Mode::Bus, 0.0), 0);
        assert!((e.stats(Mode::Bus).km - 0.4).abs() < 1e-9);
    }

    #[test]
    fn trip_bonus_and_late_fine_follow_the_plugin() {
        let mut e = Economy::new();
        e.trip_started();
        e.boarded(Mode::Tram, 5);
        let (bonus, net, pax, _) = e.trip_done(Mode::Tram, true, 80.0, 60.0);
        assert_eq!(bonus, 1400); // R$ 20 x 140/200
        assert_eq!(net, 3000 + 1400);
        assert_eq!(pax, 5);
        let (bonus, ..) = e.trip_done(Mode::Tram, false, 100.0, 100.0);
        assert_eq!(bonus, 0, "not arrived, no bonus");
        assert_eq!(e.stop_departed(Mode::Tram, 180.0), 0, "tolerance");
        assert_eq!(e.stop_departed(Mode::Tram, 300.0), 400); // 2 min x R$ 2
        assert_eq!(e.stop_departed(Mode::Tram, 100000.0), 5000, "capped");
    }

    #[test]
    fn service_crash_and_external_movements() {
        let mut e = Economy::new();
        assert_eq!(e.service(Mode::Train, "refuel", 10.0), 6000);
        assert_eq!(e.service(Mode::Train, "repair", 4.0), 2000);
        assert_eq!(e.service(Mode::Train, "wash", 4.0), 0);
        assert_eq!(e.crashed(Mode::Train, 100.0), 1000);
        assert_eq!(e.crashed(Mode::Train, 100000.0), 5000, "capped");
        assert_eq!(e.external(Mode::Uber, 25.5), 2550);
        assert_eq!(
            e.external(Mode::Bus, 25.5),
            0,
            "only app/truck come from outside"
        );
        assert_eq!(e.stats(Mode::Uber).revenue_cents, 2550);
    }

    #[test]
    fn the_book_survives_a_save_and_load() {
        let dir = std::env::temp_dir().join(format!("omsi-economy-{}", std::process::id()));
        let path = dir.join("economy.json");
        let mut e = Economy::load(path.clone());
        e.boarded(Mode::Bus, 4);
        e.drove(Mode::Bus, 250.0);
        e.external(Mode::Truck, -12.0);
        e.save();
        let back = Economy::load(path);
        assert_eq!(back.balance_cents(), e.balance_cents());
        assert_eq!(back.stats(Mode::Bus), e.stats(Mode::Bus));
        assert_eq!(back.stats(Mode::Truck).costs_cents, 1200);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_plugins_book_is_read_as_it_is() {
        // the shape docs/examples/plugins/economia saves in its storage
        let mut e = Economy::new();
        e.read(&serde_json::json!({
            "saldo": 154.52,
            "modos": { "onibus": { "receita": 200.0, "custos": 45.48, "passageiros": 40,
                                   "bilhetes": 12, "viagens": 3, "km": 31.5 } }
        }));
        assert_eq!(e.balance_cents(), 15452);
        assert_eq!(e.stats(Mode::Bus).passengers, 40);
        assert_eq!(e.stats(Mode::Bus).net_cents(), 15452);
    }

    #[test]
    fn the_mode_of_a_vehicle_is_its_most_specific() {
        assert_eq!(
            Mode::from_transport(&["bus", "trolleybus"]),
            Some(Mode::Trolleybus)
        );
        assert_eq!(Mode::from_transport(&["tram", "bus"]), Some(Mode::Tram));
        assert_eq!(Mode::from_transport(&["railway"]), Some(Mode::Train));
        assert_eq!(
            Mode::from_transport(&["metro", "railway"]),
            Some(Mode::Metro)
        );
        assert_eq!(Mode::from_transport(&[]), None);
    }

    #[test]
    fn the_statement_names_the_balance_and_the_modes() {
        let mut e = Economy::new();
        e.boarded(Mode::Bus, 2);
        let lines = e.statement_lines(Some(Mode::Bus));
        assert!(lines[0].contains("R$ 10,00"), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Ônibus:")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("Hoje:")), "{lines:?}");
    }
}
