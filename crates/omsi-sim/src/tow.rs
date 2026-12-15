//! RotaSim: a bus on the lift of a heavy tow truck (the geometry and statics are
//! `omsi_tow`'s; this puts them on the game's vehicles).
//!
//! While a bus is on the lift its own driving does not run: each frame, after the truck has
//! moved, [`OnLift::carry`] puts the bus where the lift has pulled it - its front axle at the
//! hitch and up by the lift, its rear axle on the ground - and its speed with the truck's.

use crate::VehicleInstance;
use omsi_tow::V2;
use omsi_tow::game::AxleLine;
use omsi_tow::heavy::{BusPose, HeavyTow, Vehicle};

pub use omsi_tow::hookup::NotYet;

/// Why a bus cannot go on the lift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HookError {
    /// The truck or the bus has fewer than two axles (or none the tow can tell apart).
    NoAxleLine,
    /// Not in place yet: what is wrong, for the driver's hint.
    NotYet(NotYet),
}

/// A vehicle as the tow sees it: its origin, heading, speed and axle line.
pub fn tow_view(v: &VehicleInstance) -> Option<Vehicle> {
    let longs: Vec<f64> = v.ty.def.axles.iter().map(|a| a.long as f64).collect();
    Some(Vehicle {
        origin: V2::new(v.position.x, v.position.y),
        heading_deg: v.heading,
        speed: v.physics.speed as f64,
        axles: AxleLine::of(&longs)?,
    })
}

/// A bus on a truck's lift.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnLift {
    tow: HeavyTow,
    /// The lift's height over the road (m).
    lift: f64,
    /// The bus's axle line (for its rear axle on the ground and its front axle on the lift).
    axles: AxleLine,
}

impl OnLift {
    /// Put `bus` on the lift of `truck`, which reaches `reach` metres behind the truck's rear
    /// axle and raises the bus's front axle `lift` metres.
    pub fn hook(
        truck: &VehicleInstance,
        reach: f64,
        bus: &VehicleInstance,
        lift: f64,
    ) -> Result<OnLift, HookError> {
        let (t, b) = match (tow_view(truck), tow_view(bus)) {
            (Some(t), Some(b)) => (t, b),
            _ => return Err(HookError::NoAxleLine),
        };
        let tow = HeavyTow::hook(&t, reach, &b, lift).map_err(HookError::NotYet)?;
        Ok(OnLift {
            tow,
            lift,
            axles: b.axles,
        })
    }

    /// The truck has moved: put `bus` where the lift has pulled it. The pose it was given.
    pub fn carry(&mut self, truck: &VehicleInstance, bus: &mut VehicleInstance) -> Option<BusPose> {
        let p = self.tow.step(&tow_view(truck)?);
        place(bus, &p, self.lift, &self.axles);
        // (rolling along with the truck, slower by the bend: the bus's sounds and wheels)
        bus.physics.speed = truck.physics.speed * p.bend.cos() as f32;
        Some(p)
    }

    /// Let the bus go: back on its front wheels where it stands, still.
    pub fn release(self, bus: &mut VehicleInstance) {
        let p = self.tow.release();
        place(bus, &p, 0.0, &self.axles);
        bus.physics.speed = 0.0;
    }
}

/// `bus` at `p`, its rear axle on the ground and its front axle `lift` metres above it.
fn place(bus: &mut VehicleInstance, p: &BusPose, lift: f64, axles: &AxleLine) {
    bus.position.x = p.origin.x;
    bus.position.y = p.origin.y;
    bus.heading = p.heading_deg;
    let at = |long: f64| omsi_tow::game::body_point(p.origin, p.heading_deg, long);
    if let Some(ground) = bus.ground.clone() {
        let (rear, front) = (at(axles.rear), at(axles.front));
        if let (Some(zr), Some(zf)) = (ground(rear.x, rear.y), ground(front.x, front.y)) {
            let zf = zf + lift;
            let wb = axles.wheelbase().max(1e-6);
            // the origin's height on the line from the rear axle to the lifted front axle
            bus.position.z = zr + (zf - zr) * (-axles.rear / wb);
            bus.pitch = ((zf - zr).atan2(wb).to_degrees() as f32).clamp(-20.0, 20.0);
            return;
        }
    }
    bus.pitch = (p.pitch.to_degrees() as f32).clamp(-20.0, 20.0);
}
