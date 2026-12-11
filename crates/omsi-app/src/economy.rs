//! RotaSim: the native economy in the game — the official economy plugin
//! (`docs/examples/plugins/economia`) without the plugin. The book itself is
//! `omsi_career::economy`; here the game feeds it the same events the plugin
//! heard (boarding, tickets, trips, services, crashes, the `modos_de_jogo`
//! broadcast) and the distance driven, and shows the balance and the statement.
//!
//! No double counting: while a plugin named `economia` is loaded, the native
//! economy stands aside entirely (the plugin keeps its own book and panel, as
//! before); the statement says so. `modos_de_jogo` is untouched either way —
//! its wallet movements reach the native book through the same
//! `economia_movimento` broadcast it already sends, heard here under the name
//! `economia-nativa` in the plugins' hub.

use omsi_career::economy::{Economy, Mode, reais};
use omsi_plugin::{GameEvent, InfoValue};

/// The name the native economy hears plugin broadcasts under.
pub(crate) const HUB_NAME: &str = "economia-nativa";

pub(crate) struct NativeEconomy {
    book: Economy,
    loaded: bool,
    /// The statement is on the screen (the pause menu's "Economia" line).
    pub(crate) panel: bool,
    /// A plugin named `economia` is loaded: the native book stands aside.
    pub(crate) plugin_active: bool,
    last_pos: Option<(f64, f64)>,
    sample_t: f32,
    save_t: f32,
    was_at_stop: bool,
    /// What to tell the player once (a trip's result, a fine, a service).
    notice: Option<String>,
}

impl Default for NativeEconomy {
    fn default() -> Self {
        NativeEconomy {
            book: Economy::new(),
            loaded: false,
            panel: false,
            plugin_active: false,
            last_pos: None,
            sample_t: 0.0,
            save_t: 0.0,
            was_at_stop: false,
            notice: None,
        }
    }
}

impl NativeEconomy {
    fn ensure_loaded(&mut self) {
        if !self.loaded {
            self.loaded = true;
            self.book = Economy::load(omsi_launcher_lib::data_dir().join("economy.json"));
            log::info!(
                "economy: native book at {} (saldo {})",
                self.book
                    .path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                reais(self.book.balance_cents())
            );
        }
    }
}

fn num(v: Option<&InfoValue>) -> f64 {
    match v {
        Some(InfoValue::Num(n)) => *n,
        _ => 0.0,
    }
}

fn text(v: Option<&InfoValue>) -> &str {
    match v {
        Some(InfoValue::Text(t)) => t,
        _ => "",
    }
}

impl crate::App {
    /// The native economy is booking: switched on, and no `economia` plugin
    /// doing the same job (that would count every fare twice).
    pub(crate) fn economy_on(&self) -> bool {
        self.settings.economy && !self.integrations.economy.plugin_active
    }

    /// The mode of the player's vehicle now, as the plugin read it.
    pub(crate) fn economy_mode(&self) -> Option<Mode> {
        let v = &self.player.as_ref()?.vehicle;
        let names: Vec<String> =
            v.ty.def
                .transport_modes()
                .0
                .iter()
                .map(|m| m.name().to_string())
                .collect();
        Mode::from_transport(&names.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// The plugins loaded changed: with an `economia` plugin among them the
    /// native book stands aside (and says so once), without it it books again.
    pub(crate) fn economy_plugins_changed(&mut self, plugins: &omsi_plugin::Plugins) {
        let active = plugins.has("economia");
        if active != self.integrations.economy.plugin_active {
            self.integrations.economy.plugin_active = active;
            if active && self.settings.economy {
                self.service_msg = Some((
                    "Economia: o plugin economia está ativo, a economia nativa ficou de lado para não contar duas vezes."
                        .into(),
                    8.0,
                ));
            }
        }
        // hear the modos_de_jogo broadcast under our own name in the hub
        let mut names = plugins.hub.names.borrow_mut();
        if !names.iter().any(|n| n == HUB_NAME) {
            names.push(HUB_NAME.into());
        }
    }

    /// What `modos_de_jogo` broadcast since the last frame (`economia_movimento`:
    /// Uber and truck movements, already charged in its wallet, booked here once).
    pub(crate) fn economy_mail(&mut self, plugins: &omsi_plugin::Plugins) {
        use omsi_plugin::api::Value;
        for mail in plugins.hub.take_mail(HUB_NAME) {
            if mail.topic != "economia_movimento" || !self.economy_on() {
                continue;
            }
            let Value::Map(fields) = &mail.data else {
                continue;
            };
            let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| v);
            let mode = match get("modo") {
                Some(Value::Str(s)) => Mode::from_id(s),
                _ => None,
            };
            let value = match get("valor") {
                Some(Value::Num(n)) => *n,
                Some(Value::Int(n)) => *n as f64,
                _ => 0.0,
            };
            if let Some(mode) = mode {
                let e = &mut self.integrations.economy;
                e.ensure_loaded();
                e.book.external(mode, value);
                e.book.save();
            }
        }
    }

    /// The game's events of this frame, booked as the plugin booked them.
    /// `events_ex` carries `passenger_board` (its values are tables for the
    /// plugins); the rest ride `events`.
    pub(crate) fn economy_events(
        &mut self,
        events: &[GameEvent],
        events_ex: &[(&'static str, Vec<omsi_plugin::api::Value>)],
    ) {
        if !self.economy_on() {
            return;
        }
        let Some(mode) = self.economy_mode() else {
            return;
        };
        use omsi_plugin::api::Value;
        let e = &mut self.integrations.economy;
        e.ensure_loaded();
        for (name, args) in events_ex {
            if *name == "passenger_board" {
                let n = match args.first() {
                    Some(Value::Int(n)) => (*n).max(0) as u64,
                    Some(Value::Num(n)) => n.max(0.0) as u64,
                    _ => 0,
                };
                e.book.boarded(mode, n);
            }
        }
        for event in events {
            match event.name {
                "ticket_sold" => e.book.ticket_sold(mode),
                "trip_done" => {
                    let trip = num(event.args.first()) as i64;
                    let arrived = text(event.args.get(1)) == "arrived";
                    let (_, net, pax, km) = e.book.trip_done(
                        mode,
                        arrived,
                        num(event.args.get(2)),
                        num(event.args.get(3)),
                    );
                    e.notice = Some(format!(
                        "Economia · Viagem {trip} ({}): {} · {pax} passageiros · {km:.1} km · saldo {}",
                        mode.name(),
                        reais(net),
                        reais(e.book.balance_cents())
                    ));
                    e.book.save();
                }
                "service" => {
                    let kind = text(event.args.first()).to_string();
                    let quantity = num(event.args.get(2));
                    let cost = e.book.service(mode, &kind, quantity);
                    if cost > 0 {
                        e.notice = Some(match kind.as_str() {
                            "refuel" => format!(
                                "Economia · Abastecimento: {quantity:.0} L · {}",
                                reais(cost)
                            ),
                            _ => format!("Economia · Reparo: {quantity:.0} min · {}", reais(cost)),
                        });
                        e.book.save();
                    }
                }
                "crash" => {
                    let cost = e.book.crashed(mode, num(event.args.first()));
                    if cost > 0 {
                        e.notice = Some(format!("Economia · Batida: -{}", reais(cost)));
                        e.book.save();
                    }
                }
                _ => {}
            }
        }
    }

    /// Once a frame while driving: the distance (sampled once a second, as the
    /// plugin did), leaving a stop late, and saving the book now and then.
    pub(crate) fn economy_tick(&mut self, dt: f32) {
        if !self.economy_on() || self.paused {
            self.integrations.economy.last_pos = None;
            return;
        }
        // leaving a stop: the delay then is the fine's (the plugin's stop_depart)
        let at_stop = self.session.duty.as_ref().is_some_and(|d| d.at_stop());
        if self.integrations.economy.was_at_stop && !at_stop {
            if let (Some(mode), Some(duty)) = (self.economy_mode(), self.session.duty.as_ref()) {
                let delay = duty.delay(self.clock.time);
                let e = &mut self.integrations.economy;
                e.ensure_loaded();
                let fine = e.book.stop_departed(mode, delay);
                if fine > 0 {
                    e.notice = Some(format!(
                        "Economia · Atraso de {:.0} min: multa de {}",
                        delay / 60.0,
                        reais(fine)
                    ));
                    e.book.save();
                }
            }
        }
        self.integrations.economy.was_at_stop = at_stop;

        let e = &mut self.integrations.economy;
        e.sample_t += dt;
        e.save_t += dt;
        if e.save_t >= 10.0 {
            e.save_t = 0.0;
            e.book.save();
        }
        if e.sample_t < 1.0 {
            return;
        }
        e.sample_t = 0.0;
        let (Some(mode), Some(player)) = (self.economy_mode(), self.player.as_ref()) else {
            self.integrations.economy.last_pos = None;
            return;
        };
        let pos = (
            player.vehicle.position.x as f64,
            player.vehicle.position.y as f64,
        );
        let e = &mut self.integrations.economy;
        if let Some((x, y)) = e.last_pos {
            let metres = ((pos.0 - x).powi(2) + (pos.1 - y).powi(2)).sqrt();
            e.ensure_loaded();
            e.book.drove(mode, metres);
        }
        e.last_pos = Some(pos);
    }

    /// The balance line for the HUD, while the native economy is on.
    pub(crate) fn economy_balance_line(&mut self) -> Option<String> {
        if !self.settings.economy {
            return None;
        }
        if self.integrations.economy.plugin_active {
            return Some("Economia: plugin ativo (nativa de lado)".into());
        }
        let e = &mut self.integrations.economy;
        e.ensure_loaded();
        let (revenue, costs) = e.book.session_cents();
        Some(format!(
            "Economia: {} · hoje {}",
            reais(e.book.balance_cents()),
            reais(revenue - costs)
        ))
    }

    /// The statement's lines, while its panel is open.
    pub(crate) fn economy_statement(&mut self) -> Vec<String> {
        if !self.settings.economy || !self.integrations.economy.panel {
            return Vec::new();
        }
        if self.integrations.economy.plugin_active {
            return vec![
                "Economia — o plugin economia está ativo; a nativa está de lado para não contar duas vezes."
                    .into(),
            ];
        }
        let mode = self.economy_mode();
        let e = &mut self.integrations.economy;
        e.ensure_loaded();
        let mut lines = e.book.statement_lines(mode);
        lines.push("Esc → Economia mostra e esconde este extrato".into());
        lines
    }

    /// What the economy has to tell the player once, if anything.
    pub(crate) fn economy_take_notice(&mut self) -> Option<String> {
        self.integrations.economy.notice.take()
    }

    /// Save the book (the session is ending).
    pub(crate) fn economy_save(&mut self) {
        self.integrations.economy.book.save();
    }
}
