//! What the enhanced (procedural) pose of a person reads of the simulation's state: whether
//! they sit, walk, pay or stand, where the seat and the hand reaching out are, how far the
//! seat lifts the model, whether they are steadied against the sway. Taken with the person
//! into the view's snapshot (`crate::view_events::PersonFrame`), so that the posing never
//! reads the simulation itself.

use super::*;
use crate::human::Activity;
use crate::people::pax::Task;

/// See the module.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseFacts {
    pub activity: Activity,
    /// The pelvis on the seat, in the person's frame (sitting).
    pub seat: Option<Vec3>,
    /// Where the hand reaches (paying in a bus), in the person's frame.
    pub reach: Option<Vec3>,
    /// The model's `[seatheight]` over the physical seat height (sitting), m.
    pub floor_lift: f32,
    /// 1 for a standing rider, steadied against the sway.
    pub hold: f32,
    /// A seated person's anchor over the floor their feet are sought at: `[seatheight]`
    /// minus the seat's height (m); None: the feet are at the anchor.
    pub seated_level: Option<f64>,
}

/// Only riders standing still at their standing place are steadied against the sway: queued,
/// walking and paying passengers are not.
pub fn grip_for_standing_rider(inside: bool, assigned_standing: bool, walking: bool, reaching: bool) -> f32 {
    if inside && assigned_standing && !walking && !reaching { 1.0 } else { 0.0 }
}

/// A passenger is anchored at a model's [seatheight] below the seat's hip point.
/// Its actual floor is at the cabin [passpos] height below that point, which may differ.
/// Re-anchor the procedural floor and keep the pelvis on the seat's [passpos], not below it.
///
/// Both heights come from mod files, so both are made sane first (see
/// `omsi_content::human::sane_model_seat_height`): a `[seatheight]` of 0, 82 or NaN, or
/// a `[passpos]` height of 0.02 or 45, otherwise puts the pose's floor metres from the
/// seat and the leg IK stretches or folds the passenger at it - the seated distortion.
/// The rig's own measurements are bounded the same way, so the result is always finite
/// and within a body's reach of the seat, whatever the files said.
pub fn seated_pose(model_height: f32, place_height: f32, seat_front: f32, seat_lift: f32, hip_z: f32) -> (Vec3, f32) {
    let model = omsi_content::human::sane_model_seat_height(model_height, hip_z);
    let place = omsi_content::human::sane_place_seat_height(place_height);
    let front = if seat_front.is_finite() { seat_front.clamp(0.25, 0.40) } else { 0.34 };
    let lift = if seat_lift.is_finite() { seat_lift.clamp(0.03, 0.20) } else { 0.10 };
    (Vec3::new(0.0, front - 0.03, place - lift), model - place)
}

impl Person {
    /// What the enhanced pose reads of this person's state (see [`PoseFacts`]).
    pub fn pose_facts(&self) -> PoseFacts {
        // (RotaSim: a wheelchair user sits in the chair wherever they are)
        if self.wheelchair {
            let h = super::wheelchair::WHEELCHAIR_SEAT;
            let (seat, floor_lift) = seated_pose(self.ty.def.seat_height, h, self.ty.rig.seat_front(), self.ty.rig.seat_lift, self.ty.rig.hip[1].z);
            return PoseFacts { activity: Activity::Sit, seat: Some(seat), reach: None, floor_lift, hold: 0.0, seated_level: Some(floor_lift as f64) };
        }
        let (activity, seat, reach, floor_lift, hold) = match &self.state {
            State::Pax(x) => {
                let kind = x.pax_state.round().clamp(0.0, 2.0) as u8;
                let activity = match kind {
                    2 => Activity::Sit,
                    1 => Activity::Walk,
                    _ if x.reach => Activity::Pay,
                    _ => Activity::Stand,
                };
                let (seat, floor_lift) = if kind == 2 {
                    let (seat, lift) = seated_pose(self.ty.def.seat_height, x.seat_h, self.ty.rig.seat_front(), self.ty.rig.seat_lift, self.ty.rig.hip[1].z);
                    (Some(seat), lift)
                } else {
                    (None, 0.0)
                };
                let reach = (x.reach && x.inside.is_some()).then(|| {
                    let d = x.reach_at.as_dvec3() - x.pos;
                    let (s, c) = x.yaw.sin_cos();
                    Vec3::new((d.x * c - d.y * s) as f32, (d.x * s + d.y * c) as f32, d.z as f32)
                });
                let hold = grip_for_standing_rider(
                    x.inside.is_some(),
                    x.task == Task::SittingInBus && kind == 0,
                    kind == 1,
                    x.reach,
                );
                (activity, seat, reach, floor_lift, hold)
            }
            _ => (self.activity, None, None, 0.0, 0.0),
        };
        // A seated renderer anchor is [passpos] - human [seatheight], not the floor.
        // The same sanitised lift as the pose's floor: taken raw here, an absurd height
        // in either file sampled the feet's floor metres from the seat the pose used.
        let seated_level = match &self.state {
            State::Pax(x) if x.pax_state.round() >= 1.5 => Some(floor_lift as f64),
            _ => None,
        };
        PoseFacts { activity, seat, reach, floor_lift, hold, seated_level }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seated_floor_and_pelvis_use_different_seat_heights() {
        // Test the geometry used by the renderer: an OMSI model with [seatheight]
        // 0.82 m placed at a 0.45 m physical seat height.
        let model = 0.82;
        let physical = 0.45;
        let seat_front = 0.34;
        let seat_lift = 0.10;
        // The same calculation as seated_pose, with rig measurements supplied.
        let (seat, floor_lift) = seated_pose(model, physical, seat_front, seat_lift, 0.92);
        // The pelvis is still precisely at [passpos] (the simulation origin + 0.82).
        assert!((floor_lift + seat.z + seat_lift - model).abs() < 1e-5);
        // The hip aligns with [passpos] instead of being behind the seat.
        assert!((seat.y - seat_front + 0.03).abs() < 1e-5);
        // The soles follow the real floor of the seat, not model [seatheight].
        assert!((floor_lift - (model - physical)).abs() < 1e-5);
    }

    #[test]
    fn absurd_seat_heights_still_give_a_sane_seated_pose() {
        // Every pairing of a bad [seatheight] with a bad [passpos] height - missing,
        // negative, centimetres, the seat surface written for an adult, non-finite -
        // and a rig measured from absurd joints: the seat point and the floor lift
        // stay finite and within a body's reach, so no leg is stretched or folded
        // at a floor metres away.
        for model in [0.0, -0.83, 0.45, 82.0, f32::NAN, f32::INFINITY] {
            for place in [0.0, -0.45, 0.02, 45.0, 9.0, f32::NAN, f32::INFINITY] {
                for (front, lift, hip) in [(0.34, 0.10, 0.92), (9.0, -9.0, 0.92), (f32::NAN, f32::INFINITY, f32::NAN)] {
                    let (seat, floor_lift) = seated_pose(model, place, front, lift, hip);
                    assert!(seat.is_finite() && floor_lift.is_finite(), "{model} {place}");
                    assert!((0.22..=0.37).contains(&seat.y), "{model} {place}: {seat:?}");
                    assert!((0.15..=1.07).contains(&seat.z), "{model} {place}: {seat:?}");
                    assert!((-0.75..=0.85).contains(&floor_lift), "{model} {place}: {floor_lift}");
                }
            }
        }
        // centimetres in both files are the ordinary seat they meant
        let (seat, floor_lift) = seated_pose(83.0, 45.0, 0.34, 0.10, 0.92);
        assert!((floor_lift - 0.38).abs() < 1e-5 && (seat.z - 0.35).abs() < 1e-5);
        // a low seat and a high seat keep their own heights
        assert!((seated_pose(0.83, 0.35, 0.34, 0.10, 0.92).1 - 0.48).abs() < 1e-5);
        assert!((seated_pose(0.83, 0.85, 0.34, 0.10, 0.92).1 + 0.02).abs() < 1e-5);
    }

    #[test]
    fn only_stationary_standing_riders_are_steadied() {
        assert_eq!(grip_for_standing_rider(true, true, false, false), 1.0);
        assert_eq!(grip_for_standing_rider(true, false, false, false), 0.0);
        assert_eq!(grip_for_standing_rider(true, true, true, false), 0.0);
        assert_eq!(grip_for_standing_rider(true, true, false, true), 0.0);
        assert_eq!(grip_for_standing_rider(false, true, false, false), 0.0);
    }
}
