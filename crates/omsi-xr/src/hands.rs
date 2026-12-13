//! The VR controllers as the player's hands, apart from OpenXR (and so testable on every
//! platform): where a hand points in the world, which hand is the pointer, the trigger as
//! the mouse's left button, the hand's turn while it is held as the mouse's movement (a
//! knob or a lever dragged), and the thumbstick as the walking keys.
//!
//! Made for driving with a wheel and pedals in the headset: the hands are free for the
//! cab, so a controller picked up points at a switch and its trigger presses it.

use glam::{DVec3, Quat, Vec2, Vec3};
use omsi_render::Camera;

/// The two hands, left then right.
pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;

/// How far a thumbstick has to be pushed before it moves the walker (its rest wobbles).
pub const STICK_DEADZONE: f32 = 0.2;
/// The mouse's pixels a degree of the hand's turn counts as, while the trigger holds a
/// switch: a lever or knob turns with the wrist as it would with the mouse.
pub const PIXELS_PER_DEGREE: f32 = 12.0;

/// A hand's pose in the headset's tracking space (metres; OpenXR's axes: x right, y up,
/// z back) and whether its trigger is pulled. None: the controller is not tracked (put down,
/// out of sight of the headset, switched off).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct HandPose {
    pub position: Vec3,
    pub rotation: Quat,
}

/// One frame of a hand's controller.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct HandFrame {
    pub pose: Option<HandPose>,
    pub trigger: bool,
    pub stick: Vec2,
}

/// What the hands did since the last frame, for the game.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct HandInput {
    /// The pointing hand's ray in the world: origin and unit direction. None while no
    /// controller is tracked or none has been used yet: the mouse points then, as before.
    pub ray: Option<(DVec3, Vec3)>,
    /// The trigger of the pointing hand pressed (true) or let go (false), in order.
    pub clicks: Vec<bool>,
    /// While the trigger is held: the hand's turn this frame as mouse pixels (x right,
    /// y down), for the switch it holds.
    pub drag: (f32, f32),
    /// The walking stick (the left hand's; the right one's when only it is tracked), past
    /// its dead zone and rescaled to 0..1: x right, y forward.
    pub walk: Vec2,
}

/// The hands from frame to frame.
#[derive(Default)]
pub struct Hands {
    /// The hand that points: the last whose trigger was pulled (the right one at first).
    pointer: Option<usize>,
    held: [bool; 2],
    /// The pointing hand's direction in the tracking space last frame, while it holds.
    last_dir: Option<Vec3>,
    /// A hold broken by lost tracking: the trigger must be let go before it presses again,
    /// so a trigger still squeezed when tracking comes back does not press where the hand
    /// points now.
    wait_release: [bool; 2],
}

impl Hands {
    /// Takes one frame of both controllers; `to_world` maps a tracking-space pose to a world
    /// ray (see [`tracked_ray`]).
    pub fn update(
        &mut self,
        frames: [HandFrame; 2],
        to_world: impl Fn(HandPose) -> (DVec3, Vec3),
    ) -> HandInput {
        let mut frames = frames;
        for hand in [LEFT, RIGHT] {
            if self.wait_release[hand] {
                if frames[hand].trigger {
                    frames[hand].trigger = false;
                } else if frames[hand].pose.is_some() {
                    // (only a tracked controller says its trigger is let go: an inactive
                    // one reads as released whatever the finger does)
                    self.wait_release[hand] = false;
                }
            }
        }
        let mut input = HandInput::default();
        // the trigger pulled on the other hand makes it the pointer (a press, not a release)
        let before = self.held;
        for hand in [LEFT, RIGHT] {
            let f = frames[hand];
            if f.trigger && !before[hand] && f.pose.is_some() && self.pointer != Some(hand) {
                if let Some(p) = self.pointer.filter(|p| self.held[*p]) {
                    // (the old one let go of what it held first)
                    input.clicks.push(false);
                    self.held[p] = false;
                }
                self.pointer = Some(hand);
                self.last_dir = None;
                break;
            }
        }
        let pointer = self.pointer.or_else(|| {
            [RIGHT, LEFT]
                .into_iter()
                .find(|h| frames[*h].pose.is_some())
        });
        if let Some(p) = pointer {
            let f = frames[p];
            if let Some(pose) = f.pose {
                input.ray = Some(to_world(pose));
            }
            // a hand that lost its tracking lets go, and must let its trigger go before it
            // presses again: an untracked or inactive trigger says nothing of the finger
            let down = f.trigger && f.pose.is_some();
            if f.pose.is_none() && self.held[p] {
                self.wait_release[p] = true;
            }
            if down != self.held[p] {
                input.clicks.push(down);
                self.held[p] = down;
                self.last_dir = None;
            }
            if down {
                let dir = f.pose.map(|pose| pose.rotation * Vec3::NEG_Z);
                if let (Some(was), Some(now)) = (self.last_dir, dir) {
                    input.drag = turn_as_pixels(was, now);
                }
                self.last_dir = dir;
            }
        }
        // the other hand's trigger only counts once it is the pointer
        for hand in [LEFT, RIGHT] {
            if Some(hand) != pointer {
                if self.held[hand] && frames[hand].pose.is_none() {
                    self.wait_release[hand] = true;
                }
                self.held[hand] = frames[hand].trigger;
            }
        }
        let walk_hand = if frames[LEFT].pose.is_some() || frames[RIGHT].pose.is_none() {
            LEFT
        } else {
            RIGHT
        };
        input.walk = stick(frames[walk_hand].stick);
        input
    }

    /// No sample at all this frame: what the pointing hand held is let go, and a trigger
    /// still squeezed must be let go before it presses again.
    pub fn lose(&mut self) -> HandInput {
        let mut input = HandInput::default();
        if let Some(p) = self.pointer.filter(|p| self.held[*p]) {
            input.clicks.push(false);
            self.wait_release[p] = true;
        }
        for hand in [LEFT, RIGHT] {
            self.wait_release[hand] |= self.held[hand];
        }
        self.held = [false; 2];
        self.last_dir = None;
        input
    }
}

/// A stick's push past [`STICK_DEADZONE`], rescaled so that the edge of the dead zone is 0
/// and the rim 1 (a slow walk is possible), never longer than 1.
pub fn stick(raw: Vec2) -> Vec2 {
    let len = raw.length();
    if len <= STICK_DEADZONE || !len.is_finite() {
        return Vec2::ZERO;
    }
    raw / len * ((len.min(1.0) - STICK_DEADZONE) / (1.0 - STICK_DEADZONE))
}

/// The turn from `was` to `now` (unit directions in the tracking space: x right, y up,
/// z back) as mouse pixels: right and down positive.
fn turn_as_pixels(was: Vec3, now: Vec3) -> (f32, f32) {
    let yaw = |d: Vec3| d.x.atan2(-d.z);
    let pitch = |d: Vec3| d.y.clamp(-1.0, 1.0).asin();
    let mut dyaw = yaw(now) - yaw(was);
    if dyaw > std::f32::consts::PI {
        dyaw -= std::f32::consts::TAU;
    } else if dyaw < -std::f32::consts::PI {
        dyaw += std::f32::consts::TAU;
    }
    let dpitch = pitch(now) - pitch(was);
    (
        dyaw.to_degrees() * PIXELS_PER_DEGREE,
        -dpitch.to_degrees() * PIXELS_PER_DEGREE,
    )
}

/// A pose in the headset's tracking space as a ray in the world, as the eyes are placed:
/// `base` is the level camera the headset is put on (its position the seated head),
/// `origin` and `origin_rotation` the tracking space's seated reference (its position and
/// its yaw), as the eyes' cameras take them.
pub fn tracked_ray(
    base: &Camera,
    origin: Vec3,
    origin_rotation: Quat,
    pose: HandPose,
) -> (DVec3, Vec3) {
    let right = base.right().normalize_or(Vec3::X);
    let up = right.cross(base.forward()).normalize_or(Vec3::Y);
    let back = -base.forward();
    let to_world = |v: Vec3| right * v.x + up * v.y + back * v.z;
    let local = origin_rotation.inverse() * (pose.position - origin);
    let dir = origin_rotation.inverse() * (pose.rotation * Vec3::NEG_Z);
    (
        base.position + to_world(local).as_dvec3(),
        to_world(dir).normalize_or(base.forward()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> Camera {
        Camera {
            position: DVec3::new(100.0, 200.0, 1.7),
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            fov_deg: 90.0,
            near: 0.05,
            far: 1000.0,
        }
    }

    fn pose(x: f32, y: f32, z: f32, rot: Quat) -> Option<HandPose> {
        Some(HandPose {
            position: Vec3::new(x, y, z),
            rotation: rot,
        })
    }

    fn world(p: HandPose) -> (DVec3, Vec3) {
        tracked_ray(&cam(), Vec3::ZERO, Quat::IDENTITY, p)
    }

    #[test]
    fn a_hand_points_where_it_is_held_in_the_cab() {
        // straight ahead from the seat (yaw 0 looks along +y in the game's world), a hand
        // 0.3 m right of and 0.4 m below the head and half a metre in front of it
        let c = cam();
        assert!((c.forward() - Vec3::Y).length() < 1e-5, "{:?}", c.forward());
        let (o, d) = world(pose(0.3, -0.4, -0.5, Quat::IDENTITY).unwrap());
        assert!((o - DVec3::new(100.3, 200.5, 1.3)).length() < 1e-4, "{o:?}");
        assert!((d - Vec3::Y).length() < 1e-5, "{d:?}");
        // turned 90° to the left (about the tracking space's up): it points left (-x)
        let left = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let (_, d) = world(pose(0.0, 0.0, 0.0, left).unwrap());
        assert!((d - Vec3::NEG_X).length() < 1e-5, "{d:?}");
        // a reference taken with the head turned right: that is ahead for the hands too
        let r = Quat::from_rotation_y(-0.5);
        let (_, d) = tracked_ray(
            &c,
            Vec3::ZERO,
            r,
            HandPose {
                position: Vec3::ZERO,
                rotation: r,
            },
        );
        assert!((d - Vec3::Y).length() < 1e-5, "{d:?}");
    }

    #[test]
    fn the_trigger_clicks_and_the_wrist_drags() {
        let mut h = Hands::default();
        let idle = HandFrame {
            pose: pose(0.2, -0.3, -0.4, Quat::IDENTITY),
            ..Default::default()
        };
        // the right hand points from the first frame, nothing pressed
        let i = h.update([HandFrame::default(), idle], world);
        assert!(i.ray.is_some() && i.clicks.is_empty());
        // pulled, held still, turned 2° to the right, let go
        let pulled = HandFrame {
            trigger: true,
            ..idle
        };
        assert_eq!(
            h.update([HandFrame::default(), pulled], world).clicks,
            [true]
        );
        assert_eq!(
            h.update([HandFrame::default(), pulled], world).drag,
            (0.0, 0.0)
        );
        let turned = HandFrame {
            pose: pose(
                0.2,
                -0.3,
                -0.4,
                Quat::from_rotation_y((-2.0f32).to_radians()),
            ),
            ..pulled
        };
        let i = h.update([HandFrame::default(), turned], world);
        assert!(i.clicks.is_empty());
        assert!(
            (i.drag.0 - 2.0 * PIXELS_PER_DEGREE).abs() < 0.1 && i.drag.1.abs() < 0.1,
            "{:?}",
            i.drag
        );
        assert_eq!(
            h.update([HandFrame::default(), idle], world).clicks,
            [false]
        );
        // a held trigger losing its tracking lets go
        h.update([HandFrame::default(), pulled], world);
        let lost = HandFrame {
            pose: None,
            trigger: true,
            ..Default::default()
        };
        assert_eq!(
            h.update([HandFrame::default(), lost], world).clicks,
            [false]
        );
        // tracked again with the trigger still squeezed: no press until it is let go
        assert!(
            h.update([HandFrame::default(), pulled], world)
                .clicks
                .is_empty()
        );
        assert!(
            h.update([HandFrame::default(), idle], world)
                .clicks
                .is_empty()
        );
        assert_eq!(
            h.update([HandFrame::default(), pulled], world).clicks,
            [true]
        );
        // no sample at all: let go, and again no press until the trigger is let go
        assert_eq!(h.lose().clicks, [false]);
        // (an inactive trigger reads as an untracked hand: it says nothing of the finger)
        let inactive = HandFrame::default();
        assert!(
            h.update([HandFrame::default(), inactive], world)
                .clicks
                .is_empty()
        );
        assert!(
            h.update([HandFrame::default(), pulled], world)
                .clicks
                .is_empty()
        );
        h.update([HandFrame::default(), idle], world);
        assert_eq!(
            h.update([HandFrame::default(), pulled], world).clicks,
            [true]
        );
        assert_eq!(h.lose().clicks, [false]);
        assert!(
            h.update([HandFrame::default(), pulled], world)
                .clicks
                .is_empty()
        );
        h.update([HandFrame::default(), idle], world);
        assert_eq!(
            h.update([HandFrame::default(), pulled], world).clicks,
            [true]
        );
        // held, then the trigger action goes inactive (no pose, read as released): let go,
        // and a trigger still squeezed when it comes back does not press again
        assert_eq!(
            h.update([HandFrame::default(), inactive], world).clicks,
            [false]
        );
        assert!(
            h.update([HandFrame::default(), pulled], world)
                .clicks
                .is_empty()
        );
        h.update([HandFrame::default(), idle], world);
        assert_eq!(
            h.update([HandFrame::default(), pulled], world).clicks,
            [true]
        );
    }

    #[test]
    fn the_other_hand_takes_over_when_its_trigger_is_pulled() {
        let mut h = Hands::default();
        let left = HandFrame {
            pose: pose(-0.3, -0.3, -0.4, Quat::IDENTITY),
            ..Default::default()
        };
        let right = HandFrame {
            pose: pose(0.3, -0.3, -0.4, Quat::IDENTITY),
            ..Default::default()
        };
        let i = h.update([left, right], world);
        assert!(i.ray.unwrap().0.x > 100.0, "the right hand points first");
        // the right one holds a switch; the left trigger takes over and the switch is let go
        h.update(
            [
                left,
                HandFrame {
                    trigger: true,
                    ..right
                },
            ],
            world,
        );
        let i = h.update(
            [
                HandFrame {
                    trigger: true,
                    ..left
                },
                HandFrame {
                    trigger: true,
                    ..right
                },
            ],
            world,
        );
        assert_eq!(i.clicks, [false, true]);
        assert!(i.ray.unwrap().0.x < 100.0, "the left hand points now");
        // the right trigger, still held, does nothing until it is pulled again
        let i = h.update(
            [
                left,
                HandFrame {
                    trigger: true,
                    ..right
                },
            ],
            world,
        );
        assert_eq!(i.clicks, [false]);
        assert!(i.ray.unwrap().0.x < 100.0);
    }

    #[test]
    fn the_left_stick_walks_past_its_dead_zone() {
        assert_eq!(stick(Vec2::new(0.1, 0.15)), Vec2::ZERO);
        assert_eq!(stick(Vec2::new(0.0, 1.0)), Vec2::new(0.0, 1.0));
        let half = stick(Vec2::new(0.0, 0.6));
        assert!((half.y - 0.5).abs() < 1e-5, "{half:?}");
        assert!(stick(Vec2::new(1.0, 1.0)).length() <= 1.0 + 1e-6);
        assert_eq!(stick(Vec2::new(f32::NAN, 0.0)), Vec2::ZERO);
        let mut h = Hands::default();
        let mut left = HandFrame {
            pose: pose(-0.3, -0.3, -0.4, Quat::IDENTITY),
            ..Default::default()
        };
        left.stick = Vec2::new(0.0, 1.0);
        let right = HandFrame {
            stick: Vec2::new(1.0, 0.0),
            ..Default::default()
        };
        assert_eq!(h.update([left, right], world).walk, Vec2::new(0.0, 1.0));
        // only the right controller in hand: its stick walks
        let right = HandFrame {
            pose: pose(0.3, -0.3, -0.4, Quat::IDENTITY),
            stick: Vec2::new(1.0, 0.0),
            ..Default::default()
        };
        assert_eq!(
            h.update([HandFrame::default(), right], world).walk,
            Vec2::new(1.0, 0.0)
        );
    }
}
