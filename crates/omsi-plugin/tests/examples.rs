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

/// The game modes' example (`modos_de_jogo/`): a ride as an app driver, then a freight
/// job as a trucker, each from the offer to the payment, against the stand-in game.
#[test]
fn the_game_modes_run_a_ride_and_a_freight_job() {
    use std::collections::{BTreeSet, HashMap};
    // places the plugin knows already (kept per map), so offers have somewhere to go
    let d = dir("ex-modos");
    let data = d.join("modos_de_jogo/data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("storage.json"),
        r#"{"modo": "uber", "lugares:Spandau": [
            {"nome": "Praça", "x": 400, "y": 50, "z": 0, "heading": 0},
            {"nome": "Shopping", "x": 1400, "y": 50, "z": 0, "heading": 0},
            {"nome": "Porto", "x": 2400, "y": 50, "z": 0, "heading": 0}
        ]}"#,
    )
    .unwrap();
    let from = examples().join("modos_de_jogo");
    for f in std::fs::read_dir(&from).unwrap().flatten() {
        if f.path().is_file() {
            std::fs::copy(f.path(), d.join("modos_de_jogo").join(f.file_name())).unwrap();
        }
    }
    let mut p = Plugins::load(&[d.clone()], &HostConfig::default());
    assert_eq!(p.lua.len(), 1, "modos_de_jogo did not load");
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
    assert_eq!(panel_ids(&p), ["uber"]);
    let o = owner(&p);

    // --- App driver: online, an offer, accepted, picked up, dropped off
    p.ui.borrow_mut().click(o, "uber", Some("online"));
    step(&mut p, &mut g, 25, &mut toasts);
    no_errors(&g);
    assert!(
        toasts.iter().any(|t| t.starts_with("Nova corrida")),
        "{toasts:?}"
    );
    p.ui.borrow_mut().click(o, "uber", Some("aceitar"));
    step(&mut p, &mut g, 1, &mut toasts);
    let pickup = toasts
        .iter()
        .find_map(|t| {
            t.split_once(" em ")
                .filter(|_| t.starts_with("Busque"))
                .map(|(_, b)| b.to_string())
        })
        .expect("no pickup");
    at(&mut g, &pickup);
    g.doors = vec![1.0, 0.0];
    step(&mut p, &mut g, 30, &mut toasts);
    no_errors(&g);
    let dest = toasts
        .iter()
        .find_map(|t| t.split_once("Destino: ").map(|(_, b)| b.to_string()))
        .unwrap_or_else(|| panic!("nobody boarded: {toasts:?}"));
    at(&mut g, &dest);
    step(&mut p, &mut g, 10, &mut toasts);
    no_errors(&g);
    assert!(
        toasts.iter().any(|t| t.contains("avaliou ★★★★★")),
        "{toasts:?}"
    );

    // --- Trucker: the mode menu (Ctrl+Shift+M), a freight job, loaded, delivered
    g.doors = vec![0.0, 0.0];
    g.held = vec!["ControlLeft".into(), "ShiftLeft".into()];
    g.keys = vec![("KeyM".into(), true)];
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
    assert_eq!(panel_ids(&p), ["caminhao"]);
    p.ui.borrow_mut().click(o, "caminhao", Some("frete1"));
    step(&mut p, &mut g, 1, &mut toasts);
    let load_at = toasts
        .iter()
        .find_map(|t| t.split_once("Coleta em ").map(|(_, b)| b.to_string()))
        .unwrap_or_else(|| panic!("no freight job: {toasts:?}"));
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
    assert!(saved.contains("\"modo\": \"caminhao\""), "{saved}");
}
