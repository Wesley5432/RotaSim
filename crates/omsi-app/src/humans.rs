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
pub use omsi_sim::people::BusId;
#[allow(unused_imports)]
pub use omsi_sim::people::Person;
#[allow(unused_imports)]
pub use omsi_sim::people::VoiceLine;
#[allow(unused_imports)]
pub use omsi_sim::people::{AvatarCmd, SeatSpot};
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
    /// Apply the session's outside weather and season to pedestrian clothing.
    pub fn set_clothing_conditions(&mut self, conditions: omsi_sim::human::ClothingConditions) {
        self.sim.set_clothing_conditions(conditions);
    }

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
        self.hail_requests_only = s.passenger_hailing_requests;
        self.visual_full_bus_reaction = s.passenger_full_bus_reaction && enhanced;
        self.bad_driving = s.pax_bad_driving;
        self.varied_days = s.ai_varied_days;
        self.sign_only = s.pax_need_sign;
        self.stand_near_stop = s.pax_stand_near_stop;
        self.aisle_room = s.pax_make_way;
        self.entry_doors = EntryDoors::from_setting(&s.pax_entry_doors);
        self.no_ticket = s.pax_no_ticket;
        let late_min = map.map_or(s.pax_late_tolerance_min, |g| {
            g.late_tolerance_min(s.pax_late_tolerance_min)
        });
        self.late_tolerance = (late_min.max(0.0) as f64 * 60.0).max(0.0);
        self.stamp_reject = (s.pax_stamp_reject_percent / 100.0).clamp(0.0, 0.1);
        self.free_drive_fill = FreeDriveFill::from_setting(&s.pax_free_drive);
        self.board_when_stopped = s.pax_board_when_stopped;
        self.board_at_standstill = s.pax_board_at_standstill;
        self.boarding = s.boarding.clone();
        self.rear_door_boarding = s.rear_door_boarding;
        self.wheelchair_share = s.pax_wheelchair_percent.clamp(0.0, 100.0) / 100.0;
        self.reduced_mobility_share = s.pax_reduced_mobility_percent.clamp(0.0, 100.0) / 100.0;
        self.lift_on = s.pax_wheelchair_lift;
        self.stand_chance = s.standing_chance;
        self.short_rides_stand = s.pax_short_rides_stand;
        self.belongings = s.pax_belongings;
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
    pub fn mirror_add(
        &mut self,
        world: &World,
        id: u32,
        ty: usize,
        looks: Option<omsi_sim::people::Looks>,
        pose: &MirrorPose,
    ) -> bool {
        self.sim.mirror_add(&*world.data(), id, ty, looks, pose)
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
    pub fn set_player_next_stop(&mut self, duty: Option<&crate::schedule::PlayerDuty>) {
        use omsi_sim::timetable_run::{next_calling_stop, passes_before_calling};
        let at = duty.map(|d| (&d.trip().stops, d.next_stop));
        self.sim.player_passes_first = at.is_some_and(|(s, next)| passes_before_calling(s, next));
        let stop = at.and_then(|(s, next)| s.get(next_calling_stop(s, next)));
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
        if self.sim.end_duty_trip_unseen(&t.name, t.departure) {
            return;
        }
        let done = std::ptr::eq(t, d.trip()) && d.trip_done();
        let trip = match self.sim.duty.take() {
            Some((trip, ..)) if trip.name == t.name && trip.departure == t.departure => trip,
            _ => {
                let mut trip = DutyTrip::of(&trip_plan(t), self.sim.stop_names.as_ref());
                // (what the display shows at the terminus until it is set for this trip: the
                // terminus of the trip with a line before it, #4407)
                let at = if std::ptr::eq(t, d.trip()) {
                    d.trip_index
                } else {
                    d.trips
                        .iter()
                        .position(|x| std::ptr::eq(x, t))
                        .unwrap_or(d.trip_index)
                };
                let last = d.trips[..at]
                    .iter()
                    .rev()
                    .find(|x| !x.line.trim().is_empty());
                trip.previous_terminus = last.map(|x| x.terminus.trim().to_string());
                // (and where it ended: the arrival stand, named as this trip's stops are)
                trip.previous_end = last.and_then(|x| {
                    let plan = DutyTrip::of(&trip_plan(x), self.sim.stop_names.as_ref());
                    plan.stops
                        .into_iter()
                        .rev()
                        .find(|(_, _, stops)| *stops)
                        .map(|(id, name, _)| (id, name))
                });
                Arc::new(trip)
            }
        };
        self.sim.duty = Some((trip, next, done));
    }

    /// Where the player's trip stops whoever wants it or not (`PeopleSim::hail_requests_only`),
    /// looked up once per trip.
    pub fn note_duty_stops(&mut self, schedule: Option<&omsi_sim::timetable_run::ScheduleSim>) {
        let trip = (self.sim.duty.as_ref()).filter(|_| self.sim.hail_requests_only);
        let (Some((trip, ..)), Some(schedule)) = (trip, schedule) else {
            return;
        };
        let known = self.sim.duty_stops_anyway.as_ref();
        if known.is_none_or(|k| k.0 != trip.name || k.1 != trip.departure) {
            let stops = schedule.stops_anyway(&trip.name, trip.departure);
            self.sim.duty_stops_anyway = Some((trip.name.clone(), trip.departure, stops));
        }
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
    let text = work_lift(app);
    app.service_msg = Some((text, 3.0));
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

/// RotaSim: work our bus's wheelchair lift - for our own key, or for our conductor
/// (`crew-lift`). What it does now, for the screen.
pub(crate) fn work_lift(app: &mut crate::App) -> String {
    use omsi_sim::people::lift::LiftGoal;
    use omsi_ui::i18n::{tr, tr_fill};
    let goal = app.session.humans.as_mut().and_then(|h| h.lift_command());
    let ramp = app
        .session
        .humans
        .as_ref()
        .and_then(|h| h.lift_now())
        .is_some_and(|l| l.ramp);
    let text = match goal {
        Some(LiftGoal::Ground) if ramp => tr("Ramp: out to the kerb"),
        Some(LiftGoal::Stowed) if ramp => tr("Ramp: folded away"),
        None if app.session.humans.is_none() => tr("There are no passengers in this game"),
        None if !app.settings.pax_wheelchair_lift => {
            tr("The wheelchair lift is off in the passenger settings")
        }
        None => tr("This bus has no door for a wheelchair lift"),
        Some(LiftGoal::Ground) => tr("Wheelchair lift: out and down to the kerb"),
        Some(LiftGoal::Level) => tr("Wheelchair lift: up to the floor"),
        Some(LiftGoal::Stowed) => tr("Wheelchair lift: stowed away"),
    };
    let mut text = text.into_owned();
    // (it moves only with the bus stopped and its door open)
    if let Some(l) = app.session.humans.as_ref().and_then(|h| h.lift_now()) {
        if l.rolling {
            text = format!("{text} - {}", tr("stop the bus first"));
        } else if l.door_shut {
            let n = l.door + 1;
            text = format!("{text} - {}", tr_fill("open door {n}", &[("{n}", &n)]));
        }
    }
    text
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
