//! The VR controllers through OpenXR's actions: each hand's aim pose, its trigger and its
//! thumbstick (a Vive wand's trackpad), with suggested bindings for the common controllers.
//! What the hands do with them is `crate::hands`.

use anyhow::Result;
use openxr as xr;

use crate::hands::{HandFrame, HandPose, LEFT, RIGHT};

pub(super) struct Controllers {
    set: xr::ActionSet,
    aim: xr::Action<xr::Posef>,
    trigger: xr::Action<f32>,
    stick: xr::Action<xr::Vector2f>,
    hands: [xr::Path; 2],
    spaces: [xr::Space; 2],
}

/// How far the trigger is pulled for a press, and let back for a release (a trigger resting
/// half way does not flicker).
const PRESS: f32 = 0.55;
const RELEASE: f32 = 0.35;

impl Controllers {
    /// The actions and their bindings, attached to the session (before it starts: OpenXR
    /// takes action sets only once). An error leaves the game without controllers, as
    /// before, never without the headset.
    pub(super) fn new(instance: &xr::Instance, session: &xr::Session<xr::D3D12>) -> Result<Self> {
        let hands = [
            instance.string_to_path("/user/hand/left")?,
            instance.string_to_path("/user/hand/right")?,
        ];
        let set = instance.create_action_set("cab", "Cab", 0)?;
        let aim = set.create_action::<xr::Posef>("aim", "Point", &hands)?;
        let trigger = set.create_action::<f32>("press", "Press a switch", &hands)?;
        let stick = set.create_action::<xr::Vector2f>("walk", "Walk", &hands)?;
        let path = |p: &str| instance.string_to_path(p);
        // (profile, trigger, stick) for both hands each
        let profiles: [(&str, &str, Option<&str>); 6] = [
            (
                "/interaction_profiles/oculus/touch_controller",
                "trigger/value",
                Some("thumbstick"),
            ),
            (
                "/interaction_profiles/valve/index_controller",
                "trigger/value",
                Some("thumbstick"),
            ),
            (
                "/interaction_profiles/microsoft/motion_controller",
                "trigger/value",
                Some("thumbstick"),
            ),
            (
                "/interaction_profiles/hp/mixed_reality_controller",
                "trigger/value",
                Some("thumbstick"),
            ),
            (
                "/interaction_profiles/htc/vive_controller",
                "trigger/value",
                Some("trackpad"),
            ),
            (
                "/interaction_profiles/khr/simple_controller",
                "select/click",
                None,
            ),
        ];
        let mut bound = 0;
        for (profile, press, walk) in profiles {
            let mut bindings = Vec::new();
            for side in ["left", "right"] {
                bindings.push(xr::Binding::new(
                    &aim,
                    path(&format!("/user/hand/{side}/input/aim/pose"))?,
                ));
                bindings.push(xr::Binding::new(
                    &trigger,
                    path(&format!("/user/hand/{side}/input/{press}"))?,
                ));
                if let Some(walk) = walk {
                    bindings.push(xr::Binding::new(
                        &stick,
                        path(&format!("/user/hand/{side}/input/{walk}"))?,
                    ));
                }
            }
            // (a runtime that does not know a profile refuses it: the others still count)
            match instance.suggest_interaction_profile_bindings(path(profile)?, &bindings) {
                Ok(()) => bound += 1,
                Err(e) => log::info!("OpenXR controllers: {profile} not offered ({e})"),
            }
        }
        if bound == 0 {
            anyhow::bail!("the OpenXR runtime took no controller bindings");
        }
        session.attach_action_sets(&[&set])?;
        let spaces = [
            aim.create_space(session, hands[LEFT], xr::Posef::IDENTITY)?,
            aim.create_space(session, hands[RIGHT], xr::Posef::IDENTITY)?,
        ];
        log::info!("OpenXR controllers: point and press with the trigger ({bound} profiles)");
        Ok(Self {
            set,
            aim,
            trigger,
            stick,
            hands,
            spaces,
        })
    }

    /// Both hands at `time`, in `space` (the seated tracking space). `held` is last frame's
    /// press of each hand (for the trigger's two thresholds).
    pub(super) fn frame(
        &self,
        session: &xr::Session<xr::D3D12>,
        space: &xr::Space,
        time: xr::Time,
        held: [bool; 2],
    ) -> Result<[HandFrame; 2]> {
        session.sync_actions(&[xr::ActiveActionSet::new(&self.set)])?;
        let mut frames = [HandFrame::default(); 2];
        for hand in [LEFT, RIGHT] {
            let path = self.hands[hand];
            let active = self.aim.is_active(session, path)?;
            let location = self.spaces[hand].locate(space, time)?;
            let valid =
                xr::SpaceLocationFlags::POSITION_VALID | xr::SpaceLocationFlags::ORIENTATION_VALID;
            if active && location.location_flags.contains(valid) {
                let p = location.pose;
                frames[hand].pose = Some(HandPose {
                    position: glam::Vec3::new(p.position.x, p.position.y, p.position.z),
                    rotation: glam::Quat::from_xyzw(
                        p.orientation.x,
                        p.orientation.y,
                        p.orientation.z,
                        p.orientation.w,
                    )
                    .normalize(),
                });
            }
            let pull = self.trigger.state(session, path)?;
            frames[hand].trigger = if pull.is_active {
                pull.current_state >= if held[hand] { RELEASE } else { PRESS }
            } else {
                // (a trigger that reports nothing says nothing of the finger: the hand counts
                // as untracked and the trigger as it was, so a trigger held through it is
                // neither taken as let go nor loses its release threshold)
                frames[hand].pose = None;
                held[hand]
            };
            let stick = self.stick.state(session, path)?;
            if stick.is_active {
                frames[hand].stick = glam::Vec2::new(stick.current_state.x, stick.current_state.y);
            }
        }
        Ok(frames)
    }
}
