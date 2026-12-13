//! People on foot: passengers and pedestrians as agents with a goal.
//!
//! The simulation is omsi-sim's `people` (`PeopleSim`, which knows nothing of the GPU);
//! here it gets the loaded world, the traffic and the player's duty, and the people's
//! pictures (`crate::view_sync::people`): their meshes, posing and skinning, and the coins
//! on the cash desk.

use crate::ambience;
use crate::scene::World;
use crate::traffic::Traffic;
use glam::DVec3;
use omsi_render::Camera;
use omsi_sim::VehicleInstance;
use omsi_sim::human::HumanType;
use omsi_sim::people::pax::{StopPlan, TripPlan};
use omsi_sim::people::{DutyTrip, PeopleSim};
use std::path::Path;
use std::sync::Arc;

// The renderer's side of the people.
use crate::view_sync::people::PeopleView;

// The module's API, at the paths it always had (some only returned, never named outside).
#[allow(unused_imports)]
pub use omsi_sim::people::Person;
#[allow(unused_imports)]
pub use omsi_sim::people::VoiceLine;
#[allow(unused_imports)]
pub use omsi_sim::people::{AvatarCmd, SeatSpot};
pub use omsi_sim::people::{BusId, DoorWants};
#[allow(unused_imports)]
pub use omsi_sim::people::{
    LanPerson, MirrorPose, placed_bus_id, remote_bus_id, remote_bus_player,
};

/// The map's traffic keeps left (its stops are on the left): see the doors of `Cabin`.

/// The people as the game drives them. Everything of the simulation reads through it
/// (`Deref` to `PeopleSim`). Their pictures are the view sync's (`PeopleView`, in
/// `view_sync::SimView`): the calls that make or remove people write down what the
/// pictures have to follow (`PeopleSim::bodies`), and the caller shows it right after the
/// call with `view_sync::apply_people`.
pub struct Humans {
    pub sim: PeopleSim,
}

impl std::ops::Deref for Humans {
    type Target = PeopleSim;
    fn deref(&self) -> &PeopleSim {
        &self.sim
    }
}

impl std::ops::DerefMut for Humans {
    fn deref_mut(&mut self) -> &mut PeopleSim {
        &mut self.sim
    }
}

impl Humans {
    /// The passenger settings, handed over the same way wherever the people are made (single
    /// player, LAN, online room, offscreen) and when the options change in the game.
    /// `transfers` says whether connections are allowed in this session at all. `map` lets a
    /// map override the passenger settings it owns (`global.cfg`, #2718).
    pub(crate) fn apply_settings(
        &mut self,
        s: &crate::settings::Settings,
        transfers: bool,
        map: Option<&omsi_map::GlobalCfg>,
    ) {
        use omsi_sim::people::{entry_doors::EntryDoors, free_drive::FreeDriveFill};
        let enhanced = s.passenger_animation == "enhanced";
        self.exact_fare = s.exact_fare;
        self.transfer_percent = if transfers && s.passenger_connections {
            s.passenger_transfer_percent
        } else {
            0.0
        };
        self.visual_hailing = s.passenger_hailing && enhanced;
        self.visual_full_bus_reaction = s.passenger_full_bus_reaction && enhanced;
        self.bad_driving = s.pax_bad_driving;
        self.entry_doors = EntryDoors::from_setting(&s.pax_entry_doors);
        self.no_ticket = s.pax_no_ticket;
        let late_min = map.map_or(s.pax_late_tolerance_min, |g| {
            g.late_tolerance_min(s.pax_late_tolerance_min)
        });
        self.late_tolerance = (late_min.max(0.0) as f64 * 60.0).max(0.0);
        self.free_drive_fill = FreeDriveFill::from_setting(&s.pax_free_drive);
        self.board_when_stopped = s.pax_board_when_stopped;
        self.boarding = s.boarding.clone();
        self.rear_door_boarding = s.rear_door_boarding;
        self.wheelchair_share = s.pax_wheelchair_percent.clamp(0.0, 100.0) / 100.0;
        self.reduced_mobility_share = s.pax_reduced_mobility_percent.clamp(0.0, 100.0) / 100.0;
        self.lift_on = s.pax_wheelchair_lift;
        self.stand_chance = s.standing_chance;
        self.short_rides_stand = s.pax_short_rides_stand;
        self.voices = match s.pax_voices.as_str() {
            "off" => 2,
            "tickets" => 1,
            _ => 0,
        };
    }
}

/// Where the player looks from (`omsi_sim::people::Eye`), made from the camera.
pub struct Eye;

impl Eye {
    pub fn of(cam: &Camera, aspect: f32) -> omsi_sim::people::Eye {
        omsi_sim::people::Eye::looking(
            cam.position,
            cam.forward().as_dvec3(),
            cam.fov_deg as f64,
            aspect,
        )
    }
}

impl Humans {
    /// The people, with `view` started afresh for them.
    pub fn new(root: &Path, view: &mut PeopleView) -> Humans {
        let configured_people = crate::settings::Settings::load().ai_max_humans as usize;
        let sim = PeopleSim::new(root, configured_people);
        *view = PeopleView::new();
        Humans { sim }
    }

    /// Advance everybody (see `PeopleSim::tick_inner`). `bus`: the player's bus as read this frame;
    /// `traffic`: the timetable buses, the traffic lights and the cars pedestrians wait for.
    /// Returns true when a passenger took the printed ticket (the caller resets
    /// `GivenTicket`). What the step did is shown and the step closed by
    /// `steps::tick_humans` (`view_sync::apply_people`, then [`Humans::tick_done`]).
    pub fn tick(
        &mut self,
        dt: f32,
        world: &World,
        bus: Option<&omsi_sim::people::PlayerBusView>,
        traffic: Option<&Traffic>,
    ) -> bool {
        self.sim.tick_stages.clear();
        self.sim
            .tick_inner(dt, &*world.data(), bus, traffic.map(|t| &t.sim))
    }

    /// The end of a step begun `started` with [`Humans::tick`], whose people who came and
    /// went were shown in `bodies_ms` (see `PeopleSim::tick_done`).
    pub fn tick_done(
        &mut self,
        dt: f32,
        world: &World,
        started: std::time::Instant,
        bodies_ms: f64,
    ) {
        self.sim.tick_stages.push(("bodies", bodies_ms));
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        self.sim.tick_done(dt, &*world.data(), ms);
    }

    /// Put people at the bus stops near `center` (see `PeopleSim::populate`).
    pub fn populate(&mut self, world: &World, center: DVec3) {
        self.sim.populate(&*world.data(), center);
    }

    /// Put avatar `key` where `cmd` says (see `PeopleSim::avatar`).
    pub fn avatar(&mut self, key: u32, world: &World, cmd: AvatarCmd, kind: u64) {
        self.sim.avatar(key, &*world.data(), cmd, kind);
    }

    /// One of the host's people appears here (client; see `PeopleSim::mirror_add`).
    pub fn mirror_add(&mut self, world: &World, id: u32, ty: usize, pose: &MirrorPose) -> bool {
        self.sim.mirror_add(&*world.data(), id, ty, pose)
    }

    /// `--riders n` (see `PeopleSim::seed_riders`).
    pub fn seed_riders(&mut self, n: usize, bus: &VehicleInstance, world: &World) {
        self.sim.seed_riders(n, bus, &*world.data());
    }

    /// OMSI's `change_take`: the driver takes back the coins lying on the change tray.
    pub fn take_change_tray(&mut self) {
        if let Some(m) = self.sim.money.as_mut() {
            // Collect the driver's change.
            m.clear(true);
            // Collect the passenger's payment.
            m.clear(false);
        }
    }

    /// Bus `bus` is gone (the player removed it; see `PeopleSim::evict`).
    pub fn evict(&mut self, bus: BusId, world: &World) {
        self.sim.evict(bus, &*world.data());
    }

    /// The stop the player's duty is due at next (see `PeopleSim::set_player_next_stop`).
    pub fn set_player_next_stop(&mut self, stop: Option<&crate::schedule::PlannedStop>) {
        self.sim
            .set_player_next_stop(stop.map(|s| (s.object_id, s.name.as_str(), s.position)));
    }

    /// The player's duty this frame; None in free drive, where the bus takes whom its terminus
    /// shown takes, as a timetable bus. (Set after `stop_names`: the trip's stops are named by it.)
    pub fn set_duty(&mut self, duty: Option<&crate::schedule::PlayerDuty>) {
        let Some(d) = duty else {
            self.sim.duty = None;
            return;
        };
        // the trip the IBIS is given: on a works trip from the depot the next one with a line
        let (t, next) = d.trip_for_ibis();
        let done = std::ptr::eq(t, d.trip()) && d.trip_done();
        let trip = match self.sim.duty.take() {
            Some((trip, ..)) if trip.name == t.name && trip.departure == t.departure => trip,
            _ => Arc::new(DutyTrip::of(&trip_plan(t), self.sim.stop_names.as_ref())),
        };
        self.sim.duty = Some((trip, next, done));
    }

    /// The footsteps taken since the last call, for the environment sounds (see
    /// `PeopleSim::take_footfalls`).
    pub fn take_footfalls(&mut self) -> Vec<ambience::Footfall> {
        self.sim
            .take_footfalls()
            .into_iter()
            .map(|f| ambience::Footfall {
                position: f.position,
                inside: f.inside,
                own_bus: f.own_bus,
                pack: f.pack,
            })
            .collect()
    }

    /// Count of people per state, for logs, and the time posing them took (`view`).
    pub fn summary(&self, view: &PeopleView) -> String {
        let mut out = self.sim.summary();
        let (frames, posed, ms, up) = view.pose_stats;
        if frames > 0 {
            out.push_str(&format!(
                "; posing {:.2} ms a frame ({:.1} people, {:.2} ms of it uploading and placing)",
                ms / frames as f64,
                posed as f64 / frames as f64,
                up / frames as f64
            ));
        }
        out
    }

    /// The file of a human type relative to its content root (`Humans/…/x.hum`).
    pub fn type_file(ty: &HumanType) -> String {
        PeopleSim::type_file(ty)
    }

    /// Hand a bus's scripts what the passengers want of its doors and places (see
    /// `PeopleSim::write_door_requests`).
    pub(crate) fn write_door_requests(b: &mut VehicleInstance, doors: &DoorWants) {
        PeopleSim::write_door_requests(b, doors)
    }
}

/// A trip of the timetable as the passengers need it.
fn trip_plan(trip: &crate::schedule::PlannedTrip) -> TripPlan {
    TripPlan {
        name: trip.name.clone(),
        line: trip.line.clone(),
        terminus: trip.terminus.clone(),
        departure: trip.departure,
        stops: trip
            .stops
            .iter()
            .map(|s| StopPlan {
                object_id: s.object_id,
                name: s.name.clone(),
                stops: s.stops,
            })
            .collect(),
    }
}

/// RotaSim: the in-game menu's share of wheelchair passengers (%), for the next people who
/// come to wait at a stop.
pub(crate) fn set_wheelchair_percent(
    app: &mut crate::App,
    value: f32,
) -> Option<(&'static str, String)> {
    if !value.is_finite() {
        return None;
    }
    app.settings.pax_wheelchair_percent = value.round().clamp(0.0, 100.0);
    if let Some(h) = app.session.humans.as_mut() {
        h.wheelchair_share = app.settings.pax_wheelchair_percent / 100.0;
    }
    Some((
        "pax_wheelchair_percent",
        app.settings.pax_wheelchair_percent.to_string(),
    ))
}

/// RotaSim: the in-game menu's share of passengers with reduced mobility (%).
pub(crate) fn set_reduced_mobility_percent(
    app: &mut crate::App,
    value: f32,
) -> Option<(&'static str, String)> {
    if !value.is_finite() {
        return None;
    }
    app.settings.pax_reduced_mobility_percent = value.round().clamp(0.0, 100.0);
    if let Some(h) = app.session.humans.as_mut() {
        h.reduced_mobility_share = app.settings.pax_reduced_mobility_percent / 100.0;
    }
    Some((
        "pax_reduced_mobility_percent",
        app.settings.pax_reduced_mobility_percent.to_string(),
    ))
}

/// RotaSim: the in-game menu's switch for the player's bus's wheelchair lift.
pub(crate) fn set_wheelchair_lift(
    app: &mut crate::App,
    on: bool,
) -> Option<(&'static str, String)> {
    app.settings.pax_wheelchair_lift = on;
    if let Some(h) = app.session.humans.as_mut() {
        h.lift_on = on;
    }
    Some(("pax_wheelchair_lift", (on as u8).to_string()))
}

/// RotaSim: the driver works the wheelchair lift (the `wheelchair_lift` shortcut, Alt+L, or
/// the touch button): what it does now, for the screen.
pub(crate) fn lift_key(app: &mut crate::App) {
    // (on foot, the conductor of another player's bus: its driver's game works its lift)
    if let Some(owner) = conducted_bus(app) {
        if let Some(l) = app.net.lan.as_mut() {
            l.command(owner, "crew-lift");
            app.service_msg = Some((
                omsi_ui::tr("Wheelchair lift: asked of the bus you are the conductor of")
                    .into_owned(),
                3.0,
            ));
            return;
        }
    }
    let feedback = work_lift(app);
    app.service_msg = Some((feedback.text, 3.0));
}

/// RotaSim: the driver of the bus whose conductor we are, while we are on foot (in their bus,
/// or beside it: their game says whether we may).
pub(crate) fn conducted_bus(app: &crate::App) -> Option<u32> {
    let me = app.net.lan.as_ref()?.my_id;
    if app.session.on_foot.is_none() {
        return None;
    }
    let mut owners: Vec<u32> = app
        .net
        .conductors
        .iter()
        .filter(|(_, c)| **c == me)
        .map(|(o, _)| *o)
        .collect();
    owners.sort_unstable();
    owners.first().copied()
}

/// The localised lift feedback and its English multiplayer message.
pub(crate) struct LiftFeedback {
    pub(crate) text: String,
    /// Canonical English message sent to the other player in a multiplayer crew.
    pub(crate) wire: String,
}

/// Translate the English lift message in the receiving player's language.
/// The wire text remains readable by older clients that do not know this translation path.
pub(crate) fn translate_lift_feedback(message: &str) -> String {
    use omsi_ui::i18n::{tr, tr_fill};
    let (key, condition) = if let Some(key) = message.strip_suffix(" - stop the bus first") {
        (key, Some("stop"))
    } else if let Some((key, door)) = message.rsplit_once(" - open door ") {
        if let Ok(door) = door.parse::<u32>() {
            let text = tr(key).into_owned();
            return format!("{text} - {}", tr_fill("open door {n}", &[("{n}", &door)]));
        }
        return tr(message).into_owned();
    } else {
        (message, None)
    };
    let known = matches!(
        key,
        "Ramp: out to the kerb"
            | "Ramp: folded away"
            | "There are no passengers in this game"
            | "The wheelchair lift is off in the passenger settings"
            | "This bus has no door for a wheelchair lift"
            | "Wheelchair lift: out and down to the kerb"
            | "Wheelchair lift: up to the floor"
            | "Wheelchair lift: stowed away"
            | "Get into the bus to work its lift"
    );
    if !known {
        return tr(message).into_owned();
    }
    let text = tr(key).into_owned();
    match condition {
        Some("stop") => format!("{text} - {}", tr("stop the bus first")),
        _ => text,
    }
}

#[cfg(test)]
mod lift_feedback_tests {
    use super::translate_lift_feedback;

    #[test]
    fn multiplayer_lift_feedback_translates_actions_and_conditions() {
        crate::with_test_language("ENG", || {
            omsi_ui::i18n::set_language("en");
            assert_eq!(
                translate_lift_feedback("Wheelchair lift: up to the floor"),
                "Wheelchair lift: up to the floor"
            );
            assert_eq!(
                translate_lift_feedback(
                    "Wheelchair lift: out and down to the kerb - stop the bus first"
                ),
                "Wheelchair lift: out and down to the kerb - stop the bus first"
            );
            assert_eq!(
                translate_lift_feedback("Wheelchair lift: out and down to the kerb - open door 3"),
                "Wheelchair lift: out and down to the kerb - open door 3"
            );
            assert_eq!(
                translate_lift_feedback("Get into the bus to work its lift"),
                "Get into the bus to work its lift"
            );
            assert_eq!(
                translate_lift_feedback("unknown message"),
                "unknown message"
            );
        });

        crate::with_test_language("ENG", || {
            omsi_ui::i18n::set_language("pt");
            assert_eq!(
                translate_lift_feedback("Wheelchair lift: out and down to the kerb - open door 3"),
                "Elevador PCD: abrindo e descendo até a calçada - abra a porta 3"
            );
        });
    }
}

/// Work our bus's wheelchair lift - for our own key or for our conductor.
/// The network payload is English so every client can translate it locally.
pub(crate) fn work_lift(app: &mut crate::App) -> LiftFeedback {
    use omsi_sim::people::lift::LiftGoal;
    let goal = app.session.humans.as_mut().and_then(|h| h.lift_command());
    let lift = app.session.humans.as_ref().and_then(|h| h.lift_now());
    let ramp = lift.as_ref().is_some_and(|l| l.ramp);
    let key = match goal {
        Some(LiftGoal::Ground) if ramp => "Ramp: out to the kerb",
        Some(LiftGoal::Stowed) if ramp => "Ramp: folded away",
        None if app.session.humans.is_none() => "There are no passengers in this game",
        None if !app.settings.pax_wheelchair_lift => {
            "The wheelchair lift is off in the passenger settings"
        }
        None => "This bus has no door for a wheelchair lift",
        Some(LiftGoal::Ground) => "Wheelchair lift: out and down to the kerb",
        Some(LiftGoal::Level) => "Wheelchair lift: up to the floor",
        Some(LiftGoal::Stowed) => "Wheelchair lift: stowed away",
    };
    let wire = match lift {
        Some(l) if l.rolling => format!("{key} - stop the bus first"),
        Some(l) if l.door_shut => format!("{key} - open door {}", l.door + 1),
        _ => key.to_string(),
    };
    let text = translate_lift_feedback(&wire);
    LiftFeedback { text, wire }
}

impl crate::App {
    /// RotaSim: a key on the loading screen: ← back a tip, → or Space on. True when taken.
    pub(crate) fn loading_key(&mut self, key: winit::keyboard::PhysicalKey) -> bool {
        use winit::keyboard::{KeyCode, PhysicalKey};
        if self.cam.starting.is_none() || !self.menus.loading.up() {
            return false;
        }
        let way = match key {
            PhysicalKey::Code(KeyCode::ArrowLeft) => -1,
            PhysicalKey::Code(KeyCode::ArrowRight | KeyCode::Space) => 1,
            _ => return false,
        };
        self.menus.loading.turn_tip(way);
        true
    }

    /// RotaSim: a click or a tap at `(x, y)` on the loading screen's tip card. True when taken.
    pub(crate) fn loading_tap(&mut self, x: f32, y: f32) -> bool {
        if self.cam.starting.is_none() || !self.menus.loading.up() {
            return false;
        }
        let Some(way) = self.ui.as_ref().and_then(|u| u.loading_click(x, y)) else {
            return false;
        };
        self.menus.loading.turn_tip(way);
        true
    }
}

impl crate::App {
    /// RotaSim: in bus `bus`, the bus of the player whose conductor we are, the free seat
    /// nearest its cash desk (the meshes its ticket switches are on): the conductor's seat.
    pub(crate) fn conductor_seat(&self, bus: BusId) -> Option<usize> {
        let owner = conducted_bus(self)?;
        if bus != BusId::Ai(omsi_sim::people::remote_bus_id(owner)) {
            return None;
        }
        let v = self.net.remotes.remotes.get(&owner)?.vehicle();
        // (where the bus's accessibility file seats the conductor, else by the cash desk)
        let named = omsi_sim::people::access_cfg::AccessCfg::for_bus(v.ty.def.dir())
            .and_then(|a| a.conductor);
        let desk = named.or_else(|| cash_desk(v))?;
        let k = self
            .session
            .humans
            .as_ref()?
            .seat_nearest_local(bus, desk)?;
        log::info!("LAN: the conductor's seat of player {owner}'s bus: seat {k}");
        Some(k)
    }
}

/// RotaSim: where a bus's cash desk is (vehicle frame): the middle of the meshes its ticket
/// sale switches are clicked on.
pub(crate) fn cash_desk(v: &omsi_sim::VehicleInstance) -> Option<glam::Vec3> {
    let points: Vec<glam::Vec3> =
        v.ty.meshes
            .iter()
            .enumerate()
            .filter(|(_, vm)| {
                v.ty.model.meshes[vm.def_index]
                    .mouse_event
                    .as_deref()
                    .is_some_and(omsi_lan::crew::sale_trigger)
            })
            .filter_map(|(i, _)| v.ty.mesh_bounds.get(i).map(|b| b.0))
            .filter(|p| p.is_finite() && *p != glam::Vec3::ZERO)
            .collect();
    (!points.is_empty()).then(|| points.iter().copied().sum::<glam::Vec3>() / points.len() as f32)
}
