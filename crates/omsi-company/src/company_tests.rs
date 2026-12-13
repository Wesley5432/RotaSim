use super::*;
use crate::staff::candidates;

fn profile() -> Profile {
    Profile {
        owner: "Wesley".into(),
        company: "Viação Rota".into(),
        logo: Some("logo.png".into()),
        font: Some("Segoe UI".into()),
    }
}

fn citaro() -> VehicleOffer {
    VehicleOffer {
        model: "Vehicles/Citaro/Citaro.bus".into(),
        name: "Citaro".into(),
        price: 350_000_00,
        km: 0.0,
        condition: 1.0,
    }
}

fn good_trip() -> Evaluation {
    Evaluation {
        punctuality: 0.95,
        smoothness: 0.9,
        vehicle_condition: 0.95,
        crashes: 0,
    }
}

/// The career's start, as on the office computer: a name, a company, a loan, the first bus
/// bought with it, the first line, a shift - and the first trips paying for themselves.
#[test]
fn a_company_starts_with_a_loan_a_bus_and_a_line() {
    assert_eq!(
        Company::found(
            Profile {
                owner: " ".into(),
                ..profile()
            },
            CareerKind::Bus,
            400_000_00,
            150,
            60
        ),
        Err(CompanyError::EmptyName)
    );
    let mut c = Company::found(profile(), CareerKind::Bus, 400_000_00, 150, 60).unwrap();
    assert_eq!(c.cash, 400_000_00);
    assert!(c.debt() > 0);
    let bus = c.buy_vehicle(&citaro(), citaro().price).unwrap();
    assert_eq!(c.cash, 50_000_00);
    let line = c
        .buy_concession(Concession::offer("Grundorf", "1", 8.0, 0.4, 12))
        .err();
    assert!(
        matches!(line, Some(CompanyError::NotEnoughMoney { .. })),
        "R$ 50.000 does not buy a line: {line:?}"
    );
    // (the founding loan and this one: R$ 450.000, the whole credit of a new company)
    c.take_loan(50_000_00, 150, 36).unwrap();
    let line = c
        .buy_concession(Concession::offer("Grundorf", "1", 8.0, 0.4, 12))
        .unwrap();
    c.assign(Shift {
        employee: None,
        vehicle: bus,
        line,
        start_minute: 6 * 60 + 30,
        trips: 8,
    })
    .unwrap();
    assert_eq!(c.next_player_shift(6 * 60).map(|s| s.vehicle), Some(bus));
    assert!(c.next_player_shift(7 * 60).is_none());
    let before = c.cash;
    for _ in 0..8 {
        assert!(c.trip_done(line, bus, None, &good_trip()).unwrap() > 0);
    }
    assert!(c.cash > before);
    assert!(c.reputation.value > 50.0);
    assert!(c.fleet[0].km > 60.0);
}

/// Busbetrieb-Simulator's levels: a second new vehicle and staff wait for level 2.
#[test]
fn new_vehicles_and_drivers_wait_for_their_level() {
    let mut c = Company::found(profile(), CareerKind::Bus, 450_000_00, 150, 60).unwrap();
    c.buy_vehicle(&citaro(), citaro().price).unwrap();
    assert_eq!(
        c.buy_vehicle(&citaro(), citaro().price),
        Err(CompanyError::Locked(Unlock::NewVehicles))
    );
    let used = VehicleOffer::used(&citaro(), 400_000.0, 0.6);
    assert!(
        c.buy_vehicle(&used, citaro().price).is_ok(),
        "a used one is open from the start"
    );
    let e = candidates(1, 1, &c.conditions, 0).remove(0);
    assert_eq!(
        c.hire(e.clone()),
        Err(CompanyError::Locked(Unlock::HireDrivers))
    );
    c.progress.add(1_000);
    assert!(c.hire(e).is_ok());
}

/// The Bus's staff, with the working conditions: a hired driver runs their shifts by
/// themselves, the day pays their salary, and poor pay with long hours loses them.
#[test]
fn hired_drivers_run_their_shifts_and_leave_over_poor_conditions() {
    let mut c = Company::found(profile(), CareerKind::Bus, 450_000_00, 150, 60).unwrap();
    c.progress.add(3_000);
    let bus = c.buy_vehicle(&citaro(), citaro().price).unwrap();
    let line = c
        .buy_concession(Concession::offer("Grundorf", "1", 8.0, 0.4, 12))
        .unwrap();
    let mut e = candidates(7, 1, &c.conditions, 0).remove(0);
    e.skill = 0.8;
    let driver = c.hire(e).unwrap();
    c.assign(Shift {
        employee: Some(driver),
        vehicle: bus,
        line,
        start_minute: 5 * 60,
        trips: 20,
    })
    .unwrap();
    let km = c.fleet[0].km;
    c.end_day();
    assert!(c.fleet[0].km > km, "the shift was driven");
    assert_eq!(c.staff[0].trips, 20);
    assert!(c.book.iter().any(|b| b.text == "Salários do dia"));
    // a minimum wage and 20 trips of 0.4 h a day (56 hours a week): notice within weeks
    c.set_salary(driver, 0).unwrap();
    let mut gone = false;
    for _ in 0..70 {
        gone |= c.end_day().iter().any(|n| n.contains("pediu demissão"));
    }
    assert!(gone && c.staff.is_empty() && c.shifts.is_empty());
}

/// Maintenance (both games): a worn vehicle is due, the workshop puts it right, and one
/// left unfit stays in the depot instead of running its shift.
#[test]
fn a_worn_vehicle_is_due_and_an_unfit_one_stays_in() {
    let mut c = Company::found(profile(), CareerKind::Bus, 450_000_00, 150, 60).unwrap();
    c.progress.add(3_000);
    let bus = c.buy_vehicle(&citaro(), citaro().price).unwrap();
    let line = c
        .buy_concession(Concession::offer("Grundorf", "1", 8.0, 0.4, 12))
        .unwrap();
    let driver = c
        .hire(candidates(3, 1, &c.conditions, 0).remove(0))
        .unwrap();
    c.assign(Shift {
        employee: Some(driver),
        vehicle: bus,
        line,
        start_minute: 5 * 60,
        trips: 4,
    })
    .unwrap();
    c.fleet[0].damage(1.0);
    c.fleet[0].damage(1.0);
    assert!(!c.fleet[0].fit_for_service());
    let news = c.end_day();
    assert!(news.iter().any(|n| n.contains("precisa de manutenção")));
    assert_eq!(c.staff[0].trips, 0, "an unfit bus does not leave");
    c.take_loan(100_000_00, 150, 12).unwrap();
    let cost = c.service_vehicle(bus).unwrap();
    assert!(cost > 0 && c.fleet[0].fit_for_service());
}

/// The month's end pays the loan's installment and the line's fee; the save keeps it all.
#[test]
fn the_month_pays_the_bank_and_the_city_and_the_save_keeps_it() {
    let mut c = Company::found(profile(), CareerKind::Trucker, 300_000_00, 150, 24).unwrap();
    c.buy_concession(Concession::offer("Grundorf", "1", 8.0, 0.4, 12))
        .unwrap();
    let debt = c.debt();
    for _ in 0..30 {
        c.end_day();
    }
    assert!(c.debt() < debt, "an installment was paid");
    assert!(c.book.iter().any(|b| b.text == "Parcelas do empréstimo"));
    assert!(c.book.iter().any(|b| b.text == "Taxas de concessão"));
    let saved = c.to_json();
    assert_eq!(Company::from_json(&saved), Some(c.clone()));
    assert_eq!(Company::from_json("{ broken"), None);
    assert!(
        c.net_worth() < c.cash + 1,
        "no fleet: worth is cash less debt"
    );
}

#[test]
fn credit_and_the_depot_have_limits() {
    let mut c = Company::found(profile(), CareerKind::AppDriver, 400_000_00, 150, 60).unwrap();
    assert!(matches!(
        c.take_loan(10_000_000_00, 150, 60),
        Err(CompanyError::OverCreditLimit { .. })
    ));
    let cheap = VehicleOffer::used(&citaro(), 900_000.0, 0.5);
    for _ in 0..3 {
        c.buy_vehicle(&cheap, citaro().price).unwrap();
    }
    assert_eq!(
        c.buy_vehicle(&cheap, citaro().price),
        Err(CompanyError::DepotFull)
    );
    let sold = c.sell_vehicle(c.fleet[0].id).unwrap();
    assert!(sold > 0 && c.fleet.len() == 2);
}
