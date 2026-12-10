//! The example plugins of docs/examples/plugins run against the fake game: they load, show
//! their panels, answer the player and the game's events, and say nothing went wrong.
mod common;

use common::{Game, dir};
use omsi_plugin::{HostConfig, Light, Plugins};
use std::path::Path;

fn examples() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/examples/plugins"
    ))
}

/// A plugins folder holding one example (a file or a folder).
fn load(tag: &str, example: &str) -> Plugins {
    let d = dir(tag);
    let from = examples().join(example);
    if from.is_dir() {
        std::fs::create_dir_all(d.join(example)).unwrap();
        for f in std::fs::read_dir(&from).unwrap().flatten() {
            std::fs::copy(f.path(), d.join(example).join(f.file_name())).unwrap();
        }
    } else {
        std::fs::copy(&from, d.join(example)).unwrap();
    }
    let p = Plugins::load(&[d], &HostConfig::default());
    assert_eq!(p.lua.len(), 1, "{example} did not load");
    p
}

fn no_errors(g: &Game) {
    let errors: Vec<&String> = g
        .messages
        .iter()
        .filter(|m| m.starts_with("Lua plugin"))
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

fn panel_ids(p: &Plugins) -> Vec<String> {
    p.ui.borrow()
        .panels()
        .iter()
        .map(|e| e.id.clone())
        .collect()
}

#[test]
fn the_dispatcher_runs_a_career() {
    let mut p = load("ex-dispatcher", "dispatcher");
    let mut g = Game::new();
    for _ in 0..3 {
        p.frame(&mut g);
    }
    no_errors(&g);
    assert_eq!(panel_ids(&p), ["main"]);
    let owner = p.ui.borrow().panels()[0].owner;
    // a stop served late, a trip done, a crash
    g.events_ex = vec![];
    g.duty.as_mut().unwrap().at_stop = true;
    p.frame(&mut g);
    g.duty.as_mut().unwrap().at_stop = false;
    g.duty.as_mut().unwrap().delay = 200.0;
    g.events = vec![omsi_plugin::GameEvent {
        name: "trip_done",
        args: vec![
            omsi_plugin::InfoValue::Num(1.0),
            omsi_plugin::InfoValue::Text("arrived".into()),
            omsi_plugin::InfoValue::Num(90.0),
            omsi_plugin::InfoValue::Num(100.0),
            omsi_plugin::InfoValue::Num(80.0),
        ],
    }];
    p.frame(&mut g);
    g.events.clear();
    // the Career tab, then the Offer tab and a duty taken
    p.ui.borrow_mut().set_control(owner, "main", "tab", 0.5);
    p.frame(&mut g);
    p.ui.borrow_mut().set_control(owner, "main", "tab", 0.9);
    p.frame(&mut g);
    p.ui.borrow_mut().click(owner, "main", Some("take1"));
    p.frame(&mut g);
    no_errors(&g);
    assert!(
        g.log.borrow().iter().any(|l| l == "duty 136/3 0 0"),
        "{:?}",
        g.log.borrow()
    );
    assert!(
        p.ui.borrow()
            .toasts()
            .iter()
            .any(|t| t.text.contains("Trip 1 arrived"))
    );
    // Ctrl+D hides it
    g.held = vec!["ControlLeft".into()];
    g.keys = vec![("KeyD".into(), true)];
    p.frame(&mut g);
    assert!(panel_ids(&p).is_empty());
    p.finalize();
    let saved =
        std::fs::read_to_string(dir_of(&p, "ex-dispatcher").join("dispatcher/data/storage.json"))
            .unwrap();
    assert!(saved.contains("\"stops\": 1"), "{saved}");
}

fn dir_of(_: &Plugins, tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("omsi-api-test-{tag}-{}", std::process::id()))
}

#[test]
fn the_telemetry_hud_shows_and_sends() {
    let listener = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    listener
        .set_read_timeout(Some(std::time::Duration::from_secs(2)))
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut p = load("ex-hud", "telemetry_hud.lua");
    let mut g = Game::new();
    // (a running engine: its rpm is no whole number)
    g.engine = true;
    g.vars.insert("Velocity".into(), 42.0);
    p.frame(&mut g);
    // (a light comes into reach, showing red)
    g.light = Some(Light {
        aspect: "red",
        change_in: 5.0,
        distance: 40.0,
    });
    let owner = p.ui.borrow().panels().first().map(|e| e.owner);
    for _ in 0..3 {
        p.frame(&mut g);
    }
    no_errors(&g);
    assert_eq!(panel_ids(&p), ["hud"]);
    assert!(
        p.ui.borrow()
            .toasts()
            .iter()
            .any(|t| t.text == "Red light ahead")
    );
    // the feed switched on in its settings (Ctrl+T shows them)
    let o = owner.unwrap();
    g.held = vec!["ControlLeft".into()];
    g.keys = vec![("KeyT".into(), true)];
    p.frame(&mut g);
    g.keys.clear();
    g.held.clear();
    assert!(panel_ids(&p).contains(&"__settings".to_string()));
    p.ui.borrow_mut().click(o, "__settings", Some("send"));
    // the port: a slider of 1024..65535, set to the listener's
    p.ui.borrow_mut().set_control(
        o,
        "__settings",
        "port",
        (port as f32 - 1024.0) / (65535.0 - 1024.0),
    );
    p.frame(&mut g);
    for _ in 0..2 {
        p.frame(&mut g);
    }
    no_errors(&g);
    let mut buf = [0u8; 2048];
    let n = listener.recv(&mut buf).expect("a datagram");
    let text = std::str::from_utf8(&buf[..n]).unwrap();
    assert!(
        text.contains("\"speed\":42") && text.contains("\"line\":\"136\""),
        "{text}"
    );
}

#[test]
fn the_weather_controller_changes_the_weather_and_the_clock() {
    let mut p = load("ex-weather", "weather_controller.lua");
    let mut g = Game::new();
    p.frame(&mut g);
    g.held = vec!["ControlLeft".into()];
    g.keys = vec![("KeyW".into(), true)];
    p.frame(&mut g);
    g.keys.clear();
    g.held.clear();
    assert_eq!(panel_ids(&p), ["weather"]);
    let owner = p.ui.borrow().panels()[0].owner;
    {
        let mut ui = p.ui.borrow_mut();
        ui.set_control(owner, "weather", "temperature", 0.0);
        ui.set_control(owner, "weather", "precipitation", 0.9);
        ui.click(owner, "weather", Some("morning"));
        ui.click(owner, "weather", Some("cycle"));
    }
    p.frame(&mut g);
    no_errors(&g);
    assert_eq!(g.weather.temperature, -20.0);
    assert_eq!(g.weather.precip_kind, 2);
    assert_eq!(g.clock.time, 7.0 * 3600.0);
    // the day cycle: at five the fog comes
    g.clock.time = 5.0 * 3600.0;
    p.frame(&mut g);
    p.frame(&mut g);
    no_errors(&g);
    assert_eq!(g.weather.precip_kind, 0);
    p.ui.borrow_mut().click(owner, "weather", Some("close"));
    p.frame(&mut g);
    assert!(panel_ids(&p).is_empty());
}

#[test]
fn the_trip_panel_runs_too() {
    let mut p = load("ex-trip", "trip_panel.lua");
    let mut g = Game::new();
    for _ in 0..3 {
        p.frame(&mut g);
    }
    no_errors(&g);
    assert_eq!(panel_ids(&p), ["trip"]);
}

#[test]
fn the_navigator_map_lays_three_cards_over_the_map() {
    let mut p = load("ex-navmap", "navigator_map.lua");
    let mut g = Game::new();
    for _ in 0..3 {
        p.frame(&mut g);
    }
    no_errors(&g);
    let ui = p.ui.borrow();
    let panel = &ui
        .panels()
        .iter()
        .find(|e| e.id == "map")
        .expect("the panel")
        .panel;
    assert!(panel.frame);
    let omsi_plugin::ui::Kind::Map { cards, overlay, .. } = &panel.children[0].kind else {
        panic!("{:?}", panel.children[0])
    };
    assert!(!cards);
    assert_eq!(overlay.len(), 3);
}

#[test]
fn reduced_tickets_change_the_full_fare() {
    let mut p = load("ex-reduced", "reduced_tickets.lua");
    let mut g = Game::new();
    let ask = |kind: omsi_plugin::TicketKind, ticket: u8| omsi_plugin::TicketAsk {
        person: 1,
        age: 40.0,
        kind,
        ticket,
        ..Default::default()
    };
    // a full-rate buyer, a day ticket and a pass holder: only the first is changed
    g.ticket_asks = vec![
        ask(omsi_plugin::TicketKind::Buy, 1),
        ask(omsi_plugin::TicketKind::Buy, 3),
        ask(omsi_plugin::TicketKind::None, 1),
    ];
    p.frame(&mut g);
    no_errors(&g);
    assert_eq!(
        *g.log.borrow(),
        ["ticket 1 None Some(4) None None None Some(\"reduced\") by reduced_tickets"]
    );
}

#[test]
fn the_passenger_log_runs() {
    let mut p = load("ex-paxlog", "passenger_log.lua");
    let mut g = Game::new();
    // one the game knows (people.get finds them), one it does not, one with a full ride
    let ask = |person: u32| omsi_plugin::TicketAsk {
        person,
        age: 40.0,
        kind: omsi_plugin::TicketKind::Buy,
        ticket: 1,
        ..Default::default()
    };
    let mut ride = ask(1);
    (
        ride.stop_name,
        ride.destination,
        ride.stop_index,
        ride.destination_index,
    ) = (Some("Zoo".into()), Some("Rathaus".into()), Some(0), Some(2));
    g.ticket_asks = vec![ask(1), ask(9), ride];
    p.frame(&mut g);
    no_errors(&g);
    assert!(g.log.borrow().is_empty(), "it only reads");
}

/// The game modes' example in a fresh plugins folder, with places it knows already (kept per
/// map) so that offers have somewhere to go; its data folder.
fn load_modes(tag: &str) -> (Plugins, std::path::PathBuf) {
    load_modes_as(tag, "uber")
}

/// [`load_modes`] with `mode` the mode chosen last time.
fn load_modes_as(tag: &str, mode: &str) -> (Plugins, std::path::PathBuf) {
    let d = dir(tag);
    let data = d.join("modos_de_jogo/data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("storage.json"),
        r#"{"modo": "MODE", "lugares:Spandau": [
            {"nome": "Praça", "x": 400, "y": 50, "z": 0, "heading": 0},
            {"nome": "Shopping", "x": 1400, "y": 50, "z": 0, "heading": 0},
            {"nome": "Porto", "x": 2400, "y": 50, "z": 0, "heading": 0}
        ]}"#
        .replace("MODE", mode),
    )
    .unwrap();
    for f in std::fs::read_dir(examples().join("modos_de_jogo"))
        .unwrap()
        .flatten()
    {
        if f.path().is_file() {
            std::fs::copy(f.path(), d.join("modos_de_jogo").join(f.file_name())).unwrap();
        }
    }
    let p = Plugins::load(&[d], &HostConfig::default());
    assert_eq!(p.lua.len(), 1, "modos_de_jogo did not load");
    (p, data)
}

/// The game modes' example (`modos_de_jogo/`): a ride as an app driver, then a freight
/// job as a trucker, each from the offer to the payment, against the stand-in game.
#[test]
fn the_game_modes_run_a_ride_and_a_freight_job() {
    use std::collections::{BTreeSet, HashMap};
    let (mut p, data) = load_modes("ex-modos");
    let places: HashMap<&str, [f64; 2]> = [
        ("Zoo", [0.0, 0.0]),
        ("Depot", [5.0, 5.0]),
        ("Praça", [400.0, 50.0]),
        ("Shopping", [1400.0, 50.0]),
        ("Porto", [2400.0, 50.0]),
    ]
    .into_iter()
    .collect();
    let mut g = Game::new();
    g.vars.insert("Velocity".into(), 0.0);
    let mut seen = BTreeSet::new();
    let mut toasts: Vec<String> = Vec::new();
    let mut step = |p: &mut Plugins, g: &mut Game, n: usize, toasts: &mut Vec<String>| {
        for _ in 0..n {
            p.frame(g);
            for t in p.ui.borrow().toasts() {
                if seen.insert(t.serial) {
                    toasts.push(t.text.clone());
                }
            }
        }
    };
    let owner = |p: &Plugins| p.ui.borrow().panels()[0].owner;
    let at = |g: &mut Game, name: &str| {
        let [x, y] = places[name];
        g.pos = [x, y, 0.0, 90.0];
    };
    // the mode chosen last time comes back by itself
    step(&mut p, &mut g, 2, &mut toasts);
    no_errors(&g);
    // the mode's panel, and the phone in the navigator
    assert_eq!(panel_ids(&p), ["uber", "celular"]);
    assert_eq!(g.nav, None);
    let o = owner(&p);

    // --- App driver: online, an offer, accepted, picked up, dropped off
    p.ui.borrow_mut().click(o, "uber", Some("online"));
    step(&mut p, &mut g, 25, &mut toasts);
    no_errors(&g);
    assert!(
        toasts.iter().any(|t| t.starts_with("Nova corrida")),
        "{toasts:?}"
    );
    // accepted on the phone: the navigator leads to the pick-up
    p.ui.borrow_mut().click(o, "celular", Some("aceitar"));
    step(&mut p, &mut g, 1, &mut toasts);
    let pickup = toasts
        .iter()
        .find_map(|t| {
            t.split_once(" em ")
                .filter(|_| t.starts_with("Busque"))
                .map(|(_, b)| b.to_string())
        })
        .expect("no pickup");
    let (x, y, name) = g.nav.clone().expect("the navigator leads nowhere");
    assert_eq!([x, y], places[pickup.as_str()]);
    assert!(
        name.starts_with("Buscar ") && name.ends_with(&pickup),
        "{name}"
    );
    {
        use omsi_plugin::ui::{Anchor, Kind};
        let ui = p.ui.borrow();
        let phone = &ui
            .panels()
            .iter()
            .find(|e| e.id == "celular")
            .unwrap()
            .panel;
        assert!(phone.anchor == Anchor::Navigator && phone.frame);
        let cards = phone
            .children
            .iter()
            .find_map(|e| match &e.kind {
                Kind::Map { overlay, .. } => Some(overlay.len()),
                _ => None,
            })
            .expect("no map on the phone");
        // the way to go, the speed and where to
        assert_eq!(cards, 3);
    }
    at(&mut g, &pickup);
    g.doors = vec![1.0, 0.0];
    step(&mut p, &mut g, 30, &mut toasts);
    no_errors(&g);
    let dest = toasts
        .iter()
        .find_map(|t| t.split_once("Destino: ").map(|(_, b)| b.to_string()))
        .unwrap_or_else(|| panic!("nobody boarded: {toasts:?}"));
    let (x, y, _) = g.nav.clone().expect("no way to the destination");
    assert_eq!([x, y], places[dest.as_str()]);
    at(&mut g, &dest);
    step(&mut p, &mut g, 10, &mut toasts);
    no_errors(&g);
    // the ride paid: nowhere to go until the next one
    assert_eq!(g.nav, None);
    assert!(
        toasts.iter().any(|t| t.contains("avaliou ★★★★★")),
        "{toasts:?}"
    );

    // --- Trucker: the mode menu (Ctrl+Shift+J), a freight job, loaded, delivered
    g.doors = vec![0.0, 0.0];
    g.held = vec!["ControlLeft".into(), "ShiftLeft".into()];
    g.keys = vec![("KeyJ".into(), true)];
    step(&mut p, &mut g, 1, &mut toasts);
    g.keys.clear();
    g.held.clear();
    assert!(
        panel_ids(&p).contains(&"seletor".to_string()),
        "{:?}",
        panel_ids(&p)
    );
    p.ui.borrow_mut().click(o, "seletor", Some("modo_caminhao"));
    step(&mut p, &mut g, 1, &mut toasts);
    no_errors(&g);
    assert_eq!(panel_ids(&p), ["caminhao", "celular"]);
    p.ui.borrow_mut().click(o, "caminhao", Some("frete1"));
    step(&mut p, &mut g, 1, &mut toasts);
    let load_at = toasts
        .iter()
        .find_map(|t| t.split_once("Coleta em ").map(|(_, b)| b.to_string()))
        .unwrap_or_else(|| panic!("no freight job: {toasts:?}"));
    let (x, y, name) = g.nav.clone().expect("no way to the load");
    assert_eq!([x, y], places[load_at.as_str()]);
    assert!(name.starts_with("Coleta: "), "{name}");
    at(&mut g, &load_at);
    step(&mut p, &mut g, 200, &mut toasts);
    no_errors(&g);
    let unload_at = toasts
        .iter()
        .find_map(|t| {
            t.strip_prefix("Carregado. Entrega em ")
                .and_then(|r| r.split_once(", prazo"))
                .map(|(a, _)| a.to_string())
        })
        .unwrap_or_else(|| panic!("never loaded: {toasts:?}"));
    at(&mut g, &unload_at);
    step(&mut p, &mut g, 200, &mut toasts);
    no_errors(&g);
    assert!(
        toasts.iter().any(|t| t.contains("entregue em")),
        "{toasts:?}"
    );
    p.finalize();
    let saved = std::fs::read_to_string(data.join("storage.json")).unwrap();
    assert!(saved.contains("\"corridas\": 1"), "{saved}");
    assert!(saved.contains("\"fretes\": 1"), "{saved}");
    // the delivery gave the trucker experience
    assert!(toasts.iter().any(|t| t.contains(" XP")), "{toasts:?}");
    let json: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert!(json["caminhao"]["xp"].as_f64().unwrap() > 0.0, "{saved}");
    assert!(
        json["economia"]["totais"]["fretes"].as_f64().unwrap() > 0.0,
        "{saved}"
    );
    assert!(
        json["economia"]["totais"]["corridas"].as_f64().unwrap() > 0.0,
        "{saved}"
    );
    assert!(saved.contains("\"modo\": \"caminhao\""), "{saved}");
}

/// The bus mode's economy: on a duty the bus earns by the km, from the tickets sold, for a
/// stop on time and a trip done, and pays for its diesel (as its tank goes down), wear, the
/// workshop and a heavy crash; without the economy the plugin is quiet in the bus.
#[test]
fn the_bus_mode_earns_and_pays_its_way() {
    use omsi_plugin::api::Value;
    let (mut p, data) = load_modes_as("ex-modos-onibus", "onibus");
    let mut g = Game::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut toasts: Vec<String> = Vec::new();
    let mut step = |p: &mut Plugins, g: &mut Game, n: usize, toasts: &mut Vec<String>| {
        for _ in 0..n {
            p.frame(g);
            for t in p.ui.borrow().toasts() {
                if seen.insert(t.serial) {
                    toasts.push(t.text.clone());
                }
            }
        }
    };
    let post = |p: &Plugins, event: &'static str, args: Vec<Value>| {
        p.post("modos_de_jogo", event, args);
    };
    step(&mut p, &mut g, 2, &mut toasts);
    no_errors(&g);
    // the bus's panel; the phone stays the game's navigator
    assert_eq!(panel_ids(&p), ["onibus"]);
    // 2 km at 72 km/h (10 m a frame), the tank going down 0.4 l a km
    g.vars.insert("Velocity".into(), 72.0);
    for _ in 0..200 {
        let tank = g.vars["engine_tank_content"];
        g.vars.insert("engine_tank_content".into(), tank - 0.004);
        step(&mut p, &mut g, 1, &mut toasts);
    }
    g.vars.insert("Velocity".into(), 0.0);
    // (what is left is charged within half a minute)
    step(&mut p, &mut g, 70, &mut toasts);
    // tickets sold, a stop on time, a trip done, the workshop and a heavy crash
    g.sales = Some((6, 20.4));
    step(&mut p, &mut g, 1, &mut toasts);
    post(
        &p,
        "stop_arrive",
        vec![
            Value::Str("Markt".into()),
            Value::Int(12),
            Value::Int(2),
            Value::Num(30.0),
        ],
    );
    post(
        &p,
        "trip_done",
        vec![
            Value::Int(1),
            Value::Str("arrived".into()),
            Value::Num(90.0),
            Value::Num(80.0),
            Value::Num(100.0),
        ],
    );
    post(
        &p,
        "service",
        vec![
            Value::Str("repair".into()),
            Value::Str("player".into()),
            Value::Num(30.0),
        ],
    );
    post(&p, "crash", vec![Value::Num(120.0), Value::Num(40.0)]);
    step(&mut p, &mut g, 2, &mut toasts);
    no_errors(&g);
    for start in [
        "Viagem concluída: direção e conforto 85%",
        "Oficina: conserto por R$",
        "Batida grave: franquia do seguro de R$ 400,00",
    ] {
        assert!(
            toasts.iter().any(|t| t.starts_with(start)),
            "{start}: {toasts:?}"
        );
    }
    p.finalize();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data.join("storage.json")).unwrap()).unwrap();
    let total = |cat: &str| saved["economia"]["totais"][cat].as_f64().unwrap_or(0.0);
    // 2 km on the duty at R$ 3.50
    assert!((total("servico") - 7.0).abs() < 0.2, "{saved}");
    assert!((total("passagens") - 12.0).abs() < 1e-6, "{saved}");
    // R$ 1.50 for the stop, R$ 17 for the trip (20 at 85 %)
    assert!((total("pontualidade") - 18.5).abs() < 1e-6, "{saved}");
    // 0.8 l of diesel at R$ 6.20
    assert!((total("combustivel") + 0.8 * 6.2).abs() < 0.05, "{saved}");
    assert!(total("manutencao") < 0.0, "{saved}");
    assert!(total("oficina") < -80.0, "{saved}");
    assert!((total("seguro") + 400.0).abs() < 1e-6, "{saved}");
    assert_eq!(saved["onibus"]["viagens"], 1, "{saved}");

    // without the economy the bus mode is the game as ever: no panel, nothing paid
    let (mut p, _) = load_modes_as("ex-modos-onibus-off", "onibus");
    post(
        &p,
        "setting",
        vec![Value::Str("economia".into()), Value::Bool(false)],
    );
    let mut g = Game::new();
    step(&mut p, &mut g, 2, &mut toasts);
    no_errors(&g);
    assert!(panel_ids(&p).is_empty(), "{:?}", panel_ids(&p));
}

/// The game modes in a multiplayer session: Anna (player 2) is an app driver too. A ride
/// she offers goes to this game and is confirmed by her; a ride this game offers goes to her
/// and is hers when she asks first. Then both drive trucks: an invitation to a convoy, and
/// the bonus when both deliver.
#[test]
fn the_game_modes_share_rides_and_convoys_in_multiplayer() {
    use omsi_plugin::api::Value;
    let (mut p, _data) = load_modes("ex-modos-lan");
    let mut g = Game::new();
    g.vars.insert("Velocity".into(), 0.0);
    let mut seen = std::collections::BTreeSet::new();
    let mut toasts: Vec<String> = Vec::new();
    let mut step = |p: &mut Plugins, g: &mut Game, n: usize, toasts: &mut Vec<String>| {
        for _ in 0..n {
            p.frame(g);
            for t in p.ui.borrow().toasts() {
                if seen.insert(t.serial) {
                    toasts.push(t.text.clone());
                }
            }
        }
    };
    let from_anna = |p: &Plugins, text: &str| {
        p.post(
            "modos_de_jogo",
            "lan_message",
            vec![Value::Int(2), Value::Str(text.into())],
        );
    };
    let sent = |g: &Game, start: &str| -> Vec<(u32, String)> {
        g.lan_sent
            .iter()
            .filter(|(_, _, t)| t.starts_with(start))
            .map(|(_, to, t)| (*to, t.clone()))
            .collect()
    };
    step(&mut p, &mut g, 2, &mut toasts);
    let o = p.ui.borrow().panels()[0].owner;
    // this game says what it plays
    assert!(!sent(&g, "MJ1;st;uber;").is_empty(), "{:?}", g.lan_sent);

    // --- a ride Anna offers: asked for, confirmed by her
    from_anna(&p, "MJ1;st;uber;esperando;480;0;0;0");
    p.ui.borrow_mut().click(o, "uber", Some("online"));
    step(&mut p, &mut g, 1, &mut toasts);
    from_anna(&p, "MJ1;of;200007;400;50;0;1400;50;0;135;1200;1;3;10;47");
    step(&mut p, &mut g, 1, &mut toasts);
    no_errors(&g);
    assert!(
        toasts
            .iter()
            .any(|t| t.contains("outros motoristas também receberam")),
        "{toasts:?}"
    );
    p.ui.borrow_mut().click(o, "uber", Some("aceitar"));
    step(&mut p, &mut g, 1, &mut toasts);
    assert_eq!(sent(&g, "MJ1;pe;"), [(2, "MJ1;pe;200007".to_string())]);
    from_anna(&p, "MJ1;tk;200007;1");
    step(&mut p, &mut g, 1, &mut toasts);
    assert!(
        toasts.iter().any(|t| t == "Busque Camila em Praça"),
        "{toasts:?}"
    );
    p.ui.borrow_mut().click(o, "uber", Some("cancelar"));
    step(&mut p, &mut g, 1, &mut toasts);

    // --- a ride this game offers: Anna asks first and gets it
    let mut offer = None;
    for _ in 0..400 {
        from_anna(&p, "MJ1;st;uber;esperando;480;0;0;0");
        step(&mut p, &mut g, 1, &mut toasts);
        offer = sent(&g, "MJ1;of;").pop();
        if offer.is_some() {
            break;
        }
    }
    let (to, text) = offer.expect("this game offered no ride to Anna");
    assert_eq!(to, 2);
    let oid = text.split(';').nth(2).unwrap().to_string();
    // player 3 was not offered the ride: asking for it gets nothing
    p.post(
        "modos_de_jogo",
        "lan_message",
        vec![Value::Int(3), Value::Str(format!("MJ1;pe;{oid}"))],
    );
    step(&mut p, &mut g, 1, &mut toasts);
    assert!(sent(&g, "MJ1;tk;").is_empty(), "{:?}", g.lan_sent);
    from_anna(&p, &format!("MJ1;pe;{oid}"));
    step(&mut p, &mut g, 1, &mut toasts);
    no_errors(&g);
    assert!(
        sent(&g, "MJ1;tk;").contains(&(2, format!("MJ1;tk;{oid};2"))),
        "{:?}",
        g.lan_sent
    );
    assert!(
        toasts.iter().any(|t| t == "A corrida ficou com Anna."),
        "{toasts:?}"
    );

    // --- trucks: the ranking in the mode menu, a convoy and its bonus
    from_anna(&p, "MJ1;st;caminhao;livre;480;35000;4;2");
    g.held = vec!["ControlLeft".into(), "ShiftLeft".into()];
    g.keys = vec![("KeyJ".into(), true)];
    step(&mut p, &mut g, 1, &mut toasts);
    g.keys.clear();
    g.held.clear();
    p.ui.borrow_mut().click(o, "seletor", Some("modo_caminhao"));
    step(&mut p, &mut g, 1, &mut toasts);
    p.ui.borrow_mut().click(o, "caminhao", Some("frete1"));
    step(&mut p, &mut g, 1, &mut toasts);
    p.ui.borrow_mut().click(o, "caminhao", Some("convidar"));
    step(&mut p, &mut g, 1, &mut toasts);
    no_errors(&g);
    let (to, cv) = sent(&g, "MJ1;cv;").pop().expect("no convoy invitation");
    assert_eq!(to, 2);
    let jid = cv.split(';').nth(2).unwrap().to_string();
    // player 3 was not invited: joining gets nothing
    p.post(
        "modos_de_jogo",
        "lan_message",
        vec![Value::Int(3), Value::Str(format!("MJ1;cj;{jid}"))],
    );
    step(&mut p, &mut g, 1, &mut toasts);
    assert!(
        !toasts.iter().any(|t| t.ends_with("entrou no seu comboio.")),
        "{toasts:?}"
    );
    // load and deliver (teleported to each place by its name in the notifications)
    let place = |name: &str| -> [f64; 2] {
        match name {
            "Zoo" => [0.0, 0.0],
            "Depot" => [5.0, 5.0],
            "Praça" => [400.0, 50.0],
            "Shopping" => [1400.0, 50.0],
            _ => [2400.0, 50.0],
        }
    };
    let load_at = toasts
        .iter()
        .find_map(|t| t.split_once("Coleta em ").map(|(_, b)| b.to_string()))
        .unwrap();
    let [x, y] = place(&load_at);
    g.pos = [x, y, 0.0, 90.0];
    step(&mut p, &mut g, 200, &mut toasts);
    let unload_at = toasts
        .iter()
        .find_map(|t| {
            t.strip_prefix("Carregado. Entrega em ")
                .and_then(|r| r.split_once(", prazo"))
                .map(|(a, _)| a.to_string())
        })
        .unwrap_or_else(|| panic!("never loaded: {toasts:?}"));
    let [x, y] = place(&unload_at);
    g.pos = [x, y, 0.0, 90.0];
    step(&mut p, &mut g, 200, &mut toasts);
    // Anna only takes the invitation after this delivery, then delivers a minute later:
    // the bonus here too
    assert!(sent(&g, "MJ1;en;").contains(&(2, format!("MJ1;en;{jid}"))));
    from_anna(&p, &format!("MJ1;cj;{jid}"));
    step(&mut p, &mut g, 1, &mut toasts);
    assert!(
        toasts.iter().any(|t| t == "Anna entrou no seu comboio."),
        "{toasts:?}"
    );
    step(&mut p, &mut g, 120, &mut toasts);
    from_anna(&p, &format!("MJ1;en;{jid}"));
    step(&mut p, &mut g, 1, &mut toasts);
    no_errors(&g);
    assert!(
        toasts
            .iter()
            .any(|t| t.starts_with("Comboio completo! Bônus de R$")),
        "{toasts:?}"
    );
    // an invitation of hers with fragile cargo: a beginner's career does not carry it
    from_anna(&p, "MJ1;cv;200031;2;35;400;50;0;2400;50;0;900;1800;34");
    step(&mut p, &mut g, 1, &mut toasts);
    p.ui.borrow_mut().click(o, "caminhao", Some("conv1"));
    step(&mut p, &mut g, 1, &mut toasts);
    no_errors(&g);
    assert!(
        sent(&g, "MJ1;cj;")
            .iter()
            .all(|(_, m)| m != "MJ1;cj;200031")
    );
    assert!(
        toasts.iter().any(|t| t.starts_with("Carga frágil")),
        "{toasts:?}"
    );
    // one the level allows, taken from the freight board
    from_anna(&p, "MJ1;cv;200033;1;95;400;50;0;2400;50;0;900;1800;34");
    step(&mut p, &mut g, 1, &mut toasts);
    p.ui.borrow_mut().click(o, "caminhao", Some("conv1"));
    step(&mut p, &mut g, 1, &mut toasts);
    no_errors(&g);
    assert!(sent(&g, "MJ1;cj;").contains(&(2, "MJ1;cj;200033".to_string())));
    assert!(
        toasts
            .iter()
            .any(|t| t.starts_with("Comboio com Anna: 9.5 t de Soja a granel")),
        "{toasts:?}"
    );
    p.finalize();
}

/// The game modes take nothing from the session on trust: malformed or out-of-range numbers,
/// a decision about a ride from somebody who did not offer it and a convoy delivery from a
/// stranger change nothing, and the plugin keeps running (nothing for the runtime to switch
/// off after its errors).
#[test]
fn the_game_modes_ignore_hostile_messages() {
    use omsi_plugin::api::Value;
    let (mut p, _data) = load_modes("ex-modos-hostile");
    let mut g = Game::new();
    g.vars.insert("Velocity".into(), 0.0);
    let mut seen = std::collections::BTreeSet::new();
    let mut toasts: Vec<String> = Vec::new();
    let mut step = |p: &mut Plugins, g: &mut Game, n: usize, toasts: &mut Vec<String>| {
        for _ in 0..n {
            p.frame(g);
            for t in p.ui.borrow().toasts() {
                if seen.insert(t.serial) {
                    toasts.push(t.text.clone());
                }
            }
        }
    };
    let from = |p: &Plugins, id: i64, text: &str| {
        p.post(
            "modos_de_jogo",
            "lan_message",
            vec![Value::Int(id), Value::Str(text.into())],
        );
    };
    step(&mut p, &mut g, 2, &mut toasts);
    let o = p.ui.borrow().panels()[0].owner;
    // statuses that would break the ranking, with the mode menu open
    g.held = vec!["ControlLeft".into(), "ShiftLeft".into()];
    g.keys = vec![("KeyJ".into(), true)];
    step(&mut p, &mut g, 1, &mut toasts);
    g.keys.clear();
    g.held.clear();
    for bad in [
        "MJ1;st;uber;esperando;480;0;0.5;0",
        "MJ1;st;uber;esperando;480;1e999;0;0",
        "MJ1;st;nada;esperando;480;0;0;0",
        "MJ1;st;uber",
    ] {
        for _ in 0..12 {
            from(&p, 2, bad);
            step(&mut p, &mut g, 1, &mut toasts);
        }
    }
    no_errors(&g);
    assert!(panel_ids(&p).contains(&"seletor".to_string()));
    p.ui.borrow_mut().click(o, "seletor", Some("fechar"));

    // offers out of range, or claimed for another player, never reach the driver
    from(&p, 2, "MJ1;st;uber;esperando;480;0;0;0");
    p.ui.borrow_mut().click(o, "uber", Some("online"));
    step(&mut p, &mut g, 1, &mut toasts);
    for bad in [
        "MJ1;of;200007;400;50;0;1400;50;0;135;1200;1;3;-1000000;47",
        "MJ1;of;200007;400;50;0;1400;50;0;135;1200;1;3;10;bad",
        "MJ1;of;200007;400;50;0;1400;50;0;0x10;1200;1;3;10;47",
        "MJ1;of;300007;400;50;0;1400;50;0;135;1200;1;3;10;47",
    ] {
        from(&p, 2, bad);
        step(&mut p, &mut g, 1, &mut toasts);
    }
    no_errors(&g);
    assert!(
        !toasts.iter().any(|t| t.starts_with("Nova corrida")),
        "{toasts:?}"
    );
    // a real offer; a third player's "taken" does not take it away
    from(&p, 2, "MJ1;of;200007;400;50;0;1400;50;0;135;1200;1;3;10;47");
    step(&mut p, &mut g, 1, &mut toasts);
    // its owner awarding it before the driver accepted sends nobody to the pickup
    from(&p, 2, "MJ1;tk;200007;1");
    step(&mut p, &mut g, 1, &mut toasts);
    assert!(
        !toasts.iter().any(|t| t.starts_with("Busque ")),
        "{toasts:?}"
    );
    // (the phone still only shows the offer's pickup)
    assert!(
        g.nav
            .as_ref()
            .is_some_and(|n| n.2.starts_with("Embarque de ")),
        "{:?}",
        g.nav
    );
    p.ui.borrow_mut().click(o, "uber", Some("aceitar"));
    step(&mut p, &mut g, 1, &mut toasts);
    from(&p, 3, "MJ1;tk;200007;0");
    step(&mut p, &mut g, 1, &mut toasts);
    assert!(
        !toasts.iter().any(|t| t.contains("não está disponível")),
        "{toasts:?}"
    );
    from(&p, 2, "MJ1;tk;200007;1");
    step(&mut p, &mut g, 1, &mut toasts);
    assert!(
        toasts.iter().any(|t| t == "Busque Camila em Praça"),
        "{toasts:?}"
    );

    // trucks: a broken invitation is dropped, a stranger's delivery pays nothing
    g.held = vec!["ControlLeft".into(), "ShiftLeft".into()];
    g.keys = vec![("KeyJ".into(), true)];
    step(&mut p, &mut g, 1, &mut toasts);
    g.keys.clear();
    g.held.clear();
    p.ui.borrow_mut().click(o, "seletor", Some("modo_caminhao"));
    step(&mut p, &mut g, 1, &mut toasts);
    for _ in 0..12 {
        from(&p, 2, "MJ1;cv;200031;2;35;400;50;0;2400;50;0;900;bad;34");
        from(&p, 2, "MJ1;cv;200032;99;35;400;50;0;2400;50;0;900;1800;34");
        from(&p, 2, "MJ1;en;200031");
        step(&mut p, &mut g, 2, &mut toasts);
    }
    no_errors(&g);
    assert_eq!(panel_ids(&p), ["caminhao", "celular"]);
    assert!(
        !toasts
            .iter()
            .any(|t| t.contains("chama para comboio") || t.starts_with("Comboio completo")),
        "{toasts:?}"
    );
    // (the plugin is still on: it still answers)
    p.ui.borrow_mut().click(o, "caminhao", Some("frete1"));
    step(&mut p, &mut g, 1, &mut toasts);
    assert!(
        toasts.iter().any(|t| t.starts_with("Frete aceito")),
        "{toasts:?}"
    );
    p.finalize();
}
