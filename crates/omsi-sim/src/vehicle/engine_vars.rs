//! The variables the engine writes into every vehicle every frame (the weather and the road,
//! the odometer, the cabin air, an AI vehicle's lamps and stop), looked up once per vehicle.
//! By name each one was a hash look-up of a lower-cased copy, some 25 a vehicle a frame.
//! Made again when the vehicle gains a variable (`set_engine_var`), so what they read and
//! write is what the names would.

use super::*;
use omsi_script::VarId;

/// One of the engine's variables (see the module); the names are [`NAMES`]'s.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Ev {
    DirtNorm,
    DirtRate,
    PrecipRate,
    StreetCond,
    TrainFrontCoupling,
    TrainBackCoupling,
    TrainMeReverse,
    KmCounterKm,
    KmCounterM,
    HumansCount,
    ScheduleActive,
    PrecipType,
    CabinTemp,
    CabinAbsHum,
    CabinRelHum,
    Ai,
    AiBlinkerL,
    AiBlinkerR,
    AiBrakelight,
    AiLight,
    AiInteriorlight,
    AiEngine,
    AiAtStation,
    AiAtStationSide,
    PriorityWarning,
    /// Read every frame by the game around the vehicle (the traffic's priority, the
    /// high beam, the outside sound, the force feedback), not written by the engine:
    /// the same once-per-vehicle look-up, so the frame does not hash the name again.
    TrafficPriority,
    LightsFern,
    SndOutsideVol,
    FfVibAmp,
    FfVibPeriod,
}

const COUNT: usize = Ev::FfVibPeriod as usize + 1;

/// The variables' names, in the order of [`Ev`].
pub(super) const NAMES: [&str; COUNT] = [
    "Dirt_Norm",
    "DirtRate",
    "PrecipRate",
    "StreetCond",
    "train_frontcoupling",
    "train_backcoupling",
    "train_me_reverse",
    "kmcounter_km",
    "kmcounter_m",
    "humans_count",
    "schedule_active",
    "precipType",
    "Cabinair_Temp",
    "Cabinair_absHum",
    "Cabinair_relHum",
    "AI",
    "AI_Blinker_L",
    "AI_Blinker_R",
    "AI_Brakelight",
    "AI_Light",
    "AI_Interiorlight",
    "AI_Engine",
    "AI_Scheduled_AtStation",
    "AI_Scheduled_AtStation_Side",
    "TrafficPriorityWarningNeeded",
    "TrafficPriority",
    "lights_fern",
    "Snd_OutsideVol",
    "FF_Vib_Amp",
    "FF_Vib_Period",
];

/// The ids of [`NAMES`] in a vehicle's variables (None: it has none of that name).
pub(crate) type EngineVarIds = [Option<VarId>; COUNT];

impl VehicleInstance {
    fn ev_id(&self, ev: Ev) -> Option<VarId> {
        self.engine_ids.get_or_init(|| {
            NAMES.map(|n| omsi_script::compile::with_lower(n, |k| self.var_index.get(k).copied()))
        })[ev as usize]
    }

    /// The engine variable `ev`, as [`VehicleInstance::var`] its name.
    pub(crate) fn ev(&self, ev: Ev) -> Option<f32> {
        self.ev_id(ev).map(|i| self.state.vars[i as usize])
    }

    /// Set the engine variable `ev` when the vehicle has it, as [`VehicleInstance::set_var`].
    pub(crate) fn set_ev(&mut self, ev: Ev, v: f32) -> bool {
        match self.ev_id(ev) {
            Some(i) => {
                self.state.vars[i as usize] = v;
                true
            }
            None => false,
        }
    }

    /// Set the engine variable `ev`, adding it when the vehicle has none of the name, as
    /// [`VehicleInstance::set_engine_var`].
    pub(crate) fn set_engine_ev(&mut self, ev: Ev, v: f32) {
        if !self.set_ev(ev, v) {
            self.set_engine_var(NAMES[ev as usize], v);
        }
    }

    /// `TrafficPriority`: the script claims priority (an emergency drive), as
    /// `var("TrafficPriority")` without the name look-up every frame.
    pub fn traffic_priority(&self) -> Option<f32> {
        self.ev(Ev::TrafficPriority)
    }

    /// `lights_fern`: the high beam is on, as `var("lights_fern")`.
    pub fn high_beam(&self) -> Option<f32> {
        self.ev(Ev::LightsFern)
    }

    /// `Snd_OutsideVol`: how much of the outside sound the cabin lets in, as
    /// `var("Snd_OutsideVol")`.
    pub fn outside_volume(&self) -> Option<f32> {
        self.ev(Ev::SndOutsideVol)
    }

    /// `FF_Vib_Amp` and `FF_Vib_Period`: the force feedback's vibration, as the two
    /// `var(..)` reads.
    pub fn ff_vibration(&self) -> (Option<f32>, Option<f32>) {
        (self.ev(Ev::FfVibAmp), self.ev(Ev::FfVibPeriod))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names are in the order of the variants.
    #[test]
    fn names_follow_the_variants() {
        assert_eq!(NAMES[Ev::DirtNorm as usize], "Dirt_Norm");
        assert_eq!(NAMES[Ev::CabinRelHum as usize], "Cabinair_relHum");
        assert_eq!(NAMES[Ev::Ai as usize], "AI");
        assert_eq!(
            NAMES[Ev::AiAtStationSide as usize],
            "AI_Scheduled_AtStation_Side"
        );
        assert_eq!(
            NAMES[Ev::PriorityWarning as usize],
            "TrafficPriorityWarningNeeded"
        );
        assert_eq!(NAMES[Ev::TrafficPriority as usize], "TrafficPriority");
        assert_eq!(NAMES[Ev::FfVibPeriod as usize], "FF_Vib_Period");
    }

    /// The frame's cached reads answer exactly what the name look-ups did, also for a
    /// variable the vehicle only gains later (`set_engine_var` remakes the ids).
    #[test]
    fn cached_frame_reads_match_the_name_look_ups() {
        let mut v = crate::timetable_run::tests::script_test_vehicle(
            "",
            "TrafficPriority\nlights_fern\nSnd_OutsideVol\nFF_Vib_Amp\nFF_Vib_Period\n",
            "",
        );
        assert_eq!(v.traffic_priority(), v.var("TrafficPriority"));
        v.set_var("TrafficPriority", 1.0);
        v.set_var("lights_fern", 1.0);
        v.set_var("Snd_OutsideVol", 0.25);
        v.set_var("FF_Vib_Amp", 0.5);
        v.set_var("FF_Vib_Period", 0.1);
        assert_eq!(v.traffic_priority(), Some(1.0));
        assert_eq!(v.high_beam(), v.var("lights_fern"));
        assert_eq!(v.outside_volume(), Some(0.25));
        assert_eq!(v.ff_vibration(), (Some(0.5), Some(0.1)));
        // a vehicle without the variables reads none, as `var` did
        let bare = crate::timetable_run::tests::script_test_vehicle("", "", "");
        assert_eq!(bare.traffic_priority(), None);
        assert_eq!(bare.ff_vibration(), (None, None));
    }

    /// The id cache is remade when the vehicle gains a variable, and a reloaded
    /// vehicle (a fresh instance of another mod) starts with its own: no stale slot
    /// is ever read.
    #[test]
    fn cached_ids_are_remade_when_the_vehicle_gains_a_variable_or_is_reloaded() {
        let mut v = crate::timetable_run::tests::script_test_vehicle("", "", "");
        assert_eq!(v.traffic_priority(), None);
        // the engine adds the variable later: the cached None must not stick
        v.set_engine_var("TrafficPriority", 1.0);
        assert_eq!(v.traffic_priority(), Some(1.0));
        assert_eq!(v.traffic_priority(), v.var("TrafficPriority"));
        // a reload is a new instance: its cache is its own, not the old vehicle's
        let reloaded =
            crate::timetable_run::tests::script_test_vehicle("", "TrafficPriority\n", "");
        assert_eq!(reloaded.traffic_priority(), Some(0.0));
        let other_mod = crate::timetable_run::tests::script_test_vehicle("", "", "");
        assert_eq!(other_mod.traffic_priority(), None);
    }

    /// Deterministic equivalence: a scripted run read through the cache leaves the
    /// very same state (hash of every script variable) as the same run read by name.
    /// The optimisation changes how a value is looked up, never what the simulation
    /// computes.
    #[test]
    fn a_scripted_run_hashes_the_same_read_cached_or_by_name() {
        let osc = "{trigger:frame}\n(L.L.TrafficPriority) 1 + (S.L.TrafficPriority) \
                   (L.L.lights_fern) 0.5 + (S.L.lights_fern) {end}\n";
        let vars = "TrafficPriority\nlights_fern\nSnd_OutsideVol\nFF_Vib_Amp\nFF_Vib_Period\n";
        let hash = |v: &VehicleInstance| {
            let mut h = 0xcbf29ce484222325u64;
            for name in ["TrafficPriority", "lights_fern", "Snd_OutsideVol"] {
                for b in v.var(name).unwrap_or(0.0).to_bits().to_le_bytes() {
                    h = (h ^ b as u64).wrapping_mul(0x100000001b3);
                }
            }
            h
        };
        let mut by_name = crate::timetable_run::tests::script_test_vehicle(osc, vars, "");
        let mut cached = crate::timetable_run::tests::script_test_vehicle(osc, vars, "");
        for _ in 0..600 {
            by_name.trigger("frame");
            let _ = by_name.var("TrafficPriority");
            let _ = by_name.var("lights_fern");
            cached.trigger("frame");
            let _ = cached.traffic_priority();
            let _ = cached.high_beam();
            assert_eq!(hash(&by_name), hash(&cached));
        }
        assert_eq!(cached.traffic_priority(), Some(600.0));
    }

    /// What the cache saves, measured: `cargo test -p omsi-sim --lib
    /// cached_frame_reads_bench -- --ignored --nocapture` (release for real numbers).
    #[test]
    #[ignore]
    fn cached_frame_reads_bench() {
        let v = crate::timetable_run::tests::script_test_vehicle(
            "",
            "TrafficPriority\nlights_fern\nSnd_OutsideVol\nFF_Vib_Amp\nFF_Vib_Period\n",
            "",
        );
        // batches of reads, timed one by one: median and p95/p99 of ns per read,
        // the frame-time shape a single mean would hide
        let (batches, per) = (200usize, 20_000usize);
        let mut sum = 0.0f32;
        let mut measure = |read: &dyn Fn() -> f32| {
            let mut ns: Vec<f64> = (0..batches)
                .map(|_| {
                    let t = std::time::Instant::now();
                    for _ in 0..per {
                        sum += read();
                    }
                    t.elapsed().as_nanos() as f64 / (2 * per) as f64
                })
                .collect();
            ns.sort_by(f64::total_cmp);
            let at = |q: f64| ns[((q * ns.len() as f64).ceil() as usize).saturating_sub(1)];
            (at(0.5), at(0.95), at(0.99))
        };
        let by_name = measure(&|| {
            v.var("TrafficPriority").unwrap_or(0.0) + v.var("lights_fern").unwrap_or(0.0)
        });
        let cached =
            measure(&|| v.traffic_priority().unwrap_or(0.0) + v.high_beam().unwrap_or(0.0));
        println!(
            "ns/read median/p95/p99 over {batches} batches of {} reads: by name {:.1}/{:.1}/{:.1}, cached {:.1}/{:.1}/{:.1}, sum {sum}",
            2 * per,
            by_name.0,
            by_name.1,
            by_name.2,
            cached.0,
            cached.1,
            cached.2,
        );
    }

    #[test]
    fn cabin_temperature_initialization_preserves_humidity_and_then_evolves() {
        let mut v = VehicleInstance::new(
            crate::vehicle::tests::coupling_test_type(None),
            VehicleHost::new(Default::default()),
        );
        v.host.temperature = -10.0;
        v.update_engine_vars(1.0);
        v.set_engine_ev(Ev::CabinAbsHum, 4.0);
        v.set_cabin_temperature(22.0);
        assert_eq!(v.ev(Ev::CabinTemp), Some(22.0));
        assert_eq!(v.ev(Ev::CabinAbsHum), Some(4.0));
        assert_eq!(v.ev(Ev::CabinRelHum), Some(relative_humidity(22.0, 4.0)));
        v.update_engine_vars(1.0);
        let t = v.ev(Ev::CabinTemp).unwrap();
        assert!(
            t < 22.0 && t > 21.0,
            "normal heat loss resumes from the chosen temperature: {t}"
        );
    }

    #[test]
    fn scripted_cabin_temperature_starts_once_and_keeps_simulating() {
        let mut v = crate::timetable_run::tests::script_test_vehicle(
            "{init}\n-5 (S.L.Cabinair_Temp)\n4 (S.L.Cabinair_absHum)\n{end}\n{frame}\n(L.L.Cabinair_Temp) (L.S.Timegap) - (S.L.Cabinair_Temp)\n{end}\n",
            "Cabinair_Temp\nCabinair_absHum\nCabinair_relHum\n",
            "",
        );
        v.set_cabin_temperature(22.0);
        assert_eq!(v.var("Cabinair_Temp"), Some(22.0));
        v.update(0.5);
        assert_eq!(v.var("Cabinair_Temp"), Some(21.5));
        assert_eq!(v.var("Cabinair_absHum"), Some(4.0));
    }

    #[test]
    fn cabin_temperature_updates_independently_scripted_sections() {
        let mut v = VehicleInstance::new(
            crate::vehicle::tests::coupling_test_type(None),
            VehicleHost::new(Default::default()),
        );
        let part = crate::timetable_run::tests::script_test_vehicle(
            "{init}\n-5 (S.L.Cabinair_Temp)\n6 (S.L.Cabinair_absHum)\n{end}\n{frame}\n(L.L.Cabinair_Temp) (L.S.Timegap) - (S.L.Cabinair_Temp)\n{end}\n",
            "Cabinair_Temp\nCabinair_absHum\nCabinair_relHum\n",
            "",
        );
        v.attach_trailer(part.ty.clone());
        let run = crate::vehicle::car_run::CarRun::start(
            &part.ty,
            &mut v,
            [1.0, 0.0, 0.0],
            &mut Vec::new(),
        );
        v.trailers[0].run = Some(Box::new(run));
        v.set_cabin_temperature(22.0);
        let run = v.trailers[0].run.as_ref().unwrap();
        let at = |name: &str| run.state.vars[run.names[name] as usize];
        assert_eq!(at("cabinair_temp"), 22.0);
        assert_eq!(at("cabinair_abshum"), 6.0);
        assert_eq!(at("cabinair_relhum"), relative_humidity(22.0, 6.0));
    }

    /// Read and written by id as by name, also for a variable the vehicle gains on the way.
    #[test]
    fn engine_vars_answer_as_by_name() {
        let ty = crate::vehicle::tests::coupling_test_type(None);
        let mut v = VehicleInstance::new(ty, VehicleHost::new(Default::default()));
        let all = [
            Ev::DirtNorm,
            Ev::StreetCond,
            Ev::CabinTemp,
            Ev::Ai,
            Ev::AiAtStation,
            Ev::PriorityWarning,
        ];
        for ev in all {
            assert_eq!(v.ev(ev), v.var(NAMES[ev as usize]));
        }
        // (the vehicle starts with the road's and the dirt's, not with the cabin air)
        assert!(!v.set_ev(Ev::CabinTemp, 2.0));
        v.set_engine_ev(Ev::CabinTemp, 2.0);
        v.set_engine_ev(Ev::DirtNorm, 0.25);
        assert_eq!(v.var("Cabinair_Temp"), Some(2.0));
        assert!(v.set_ev(Ev::DirtNorm, 0.5));
        for ev in all {
            assert_eq!(v.ev(ev), v.var(NAMES[ev as usize]), "{ev:?}");
        }
        assert_eq!(v.ev(Ev::DirtNorm), Some(0.5));
    }
}
