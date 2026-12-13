//! Anti-tunnelling wrapper and coupled-section collision, beside [`RigidBody::collide`]
//! rather than inside it: the impulse model itself is unchanged.
//!
//! `collide` is discrete: it only sees where the body stands at the frame's end, and a
//! contact deeper than a frame of motion could explain is discarded (the spawned-inside
//! guard). At speed against a thin obstacle (a post, a low wall, a parked car's corner)
//! one long frame can therefore jump clean over the contact band and the vehicle passes
//! through. [`RigidBody::collide_swept`] replays the frame's translation in substeps of
//! at most [`SWEEP_STEP`] metres and stops at the first contact, so the same `collide`
//! answers the hit it would have seen at a higher frame rate. Slow frames (the common
//! case) take the single call they always did.
//!
//! [`RigidBody::collide_section`] gives a coupled part (an articulated rear section, a
//! trailer) the collision its box never had: the impulse is applied to the leading body
//! at the contact point, as the joint would transmit it.

use super::*;

/// Frames moving less than this (m) collide exactly as before, in one call.
const SWEEP_MIN: f64 = 0.3;
/// Longest translation one substep replays (m): thinner than a post's contact band, so a
/// substep cannot jump over an obstacle the body would have touched between frames.
const SWEEP_STEP: f64 = 0.25;
/// Substep ceiling: a phone pays for fewer replays than a computer. At the cap the
/// substeps are longer, never absent, so the worst case is today's behaviour.
#[cfg(any(target_os = "android", target_os = "ios"))]
const SWEEP_MAX: usize = 4;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SWEEP_MAX: usize = 8;

/// How many collision substeps a frame that moved `displacement` metres is replayed in:
/// one (today's call) up to [`SWEEP_MIN`], then enough that no substep moves more than
/// [`SWEEP_STEP`], capped at [`SWEEP_MAX`].
pub(crate) fn sweep_steps(displacement: f64) -> usize {
    if !displacement.is_finite() || displacement <= SWEEP_MIN {
        return 1;
    }
    ((displacement / SWEEP_STEP).ceil() as usize).clamp(2, SWEEP_MAX)
}

impl RigidBody {
    /// [`RigidBody::collide`] with the frame's translation replayed in substeps from
    /// `from` (where the body stood before the step) to where it stands now, stopping at
    /// the first substep that answers a contact. The orientation is the frame's end one
    /// throughout: rotation over one frame is small beside the translation that tunnels.
    pub fn collide_swept(
        &mut self,
        bb: [f32; 6],
        obstacles: &[Obb],
        skip: &dyn Fn(usize) -> bool,
        dt: f32,
        from: DVec3,
    ) -> Vec<Impact> {
        let end = self.position;
        let steps = sweep_steps((end - from).truncate().length());
        if steps <= 1 || obstacles.is_empty() || !from.is_finite() {
            return self.collide(bb, obstacles, skip, dt);
        }
        for k in 1..=steps {
            self.position = from + (end - from) * (k as f64 / steps as f64);
            // the last substep is the frame itself, with the frame's own dt: a contact
            // only the end pose makes answers exactly as it did before the sweep
            let sub_dt = if k == steps { dt } else { dt / steps as f32 };
            let impacts = self.collide(bb, obstacles, skip, sub_dt);
            if !impacts.is_empty() {
                return impacts;
            }
            // a contact that only pushed the body out (no closing speed) still ends the
            // replay: the body stands clear of it, and the rest of the frame's travel
            // is given up rather than spent sliding through the obstacle
            if self.position != from + (end - from) * (k as f64 / steps as f64) {
                return impacts;
            }
        }
        Vec::new()
    }

    /// Collide one coupled section's box (`section`, in the world) against the same
    /// obstacle list the leading body was tested against, answering on this body: the
    /// positional way out moves the whole combination, and the impulse acts at the
    /// contact point, so a rear section clipping a post in a tight turn slows and turns
    /// the bus instead of passing through. The spawned-inside guard and the deep-contact
    /// discard are `collide`'s own, so a section put down inside a depot box is left
    /// alone exactly as the leader is. At most one obstacle per call (the deepest): the
    /// leader's own answer already covers the rest of the combination this frame.
    pub fn collide_section(
        &mut self,
        section: &Obb,
        obstacles: &[Obb],
        skip: &dyn Fn(usize) -> bool,
        dt: f32,
    ) -> Vec<Impact> {
        let inside = self.spawned_inside.clone().unwrap_or_default();
        let mut deepest: Option<(usize, crate::collision::Contact)> = None;
        for (i, o) in obstacles.iter().enumerate() {
            if skip(i) || (o.id >= 0 && inside.contains(&o.id)) {
                continue;
            }
            let Some(c) = section.contact(o) else {
                continue;
            };
            if !(c.depth.is_finite() && c.normal.is_finite() && c.point.is_finite()) {
                continue;
            }
            let rel = (glam::DVec2::new(self.velocity.x as f64, self.velocity.y as f64)
                - o.velocity)
                .length()
                + self.omega.z.abs() as f64 * 6.0;
            if c.depth > 0.5 + rel * dt as f64 * 2.0 {
                continue;
            }
            if deepest.map(|d| c.depth > d.1.depth).unwrap_or(true) {
                deepest = Some((i, c));
            }
        }
        let Some((i, c)) = deepest else {
            return Vec::new();
        };
        let o = &obstacles[i];
        let n = Vec3::new(c.normal.x as f32, c.normal.y as f32, 0.0);
        let z = self.position.z.clamp(c.z0, c.z1.max(c.z0));
        let r = (DVec3::new(c.point.x, c.point.y, z) - self.position).as_vec3();
        let v_other = Vec3::new(o.velocity.x as f32, o.velocity.y as f32, 0.0);
        let v_body = self.velocity + self.orientation.mul_vec3(self.omega).cross(r);
        let vn_full = (v_body - v_other).dot(n);
        let v_c = v_body - (v_other - n * v_other.dot(n).max(0.0));
        let vn = v_c.dot(n);
        let inv_other = if o.mass > 0.0 { 1.0 / o.mass } else { 0.0 };
        let k_n = self.inv_mass_at(r, n) + inv_other;
        let before = self.kinetic_energy();
        let seen = DVec3::new(
            c.point.x,
            c.point.y,
            crate::collision::impact_height(c.z0, c.z1),
        );
        let point = self
            .orientation
            .inverse()
            .mul_vec3((seen - self.position).as_vec3())
            + self.cog;
        if let Some((mass_t, load_kn)) = o.pole.filter(|_| vn < 0.0) {
            let stop = -vn / k_n / dt.max(1e-3);
            if -vn > CRASH_SPEED && stop > load_kn.max(0.1) * 1000.0 {
                let m_pole = (mass_t * 1000.0).max(5.0);
                let j = -(1.0 + RESTITUTION) * vn / (k_n + 1.0 / m_pole);
                self.apply_impulse(r, n * j);
                return vec![Impact {
                    point,
                    speed: -vn,
                    energy: (before - self.kinetic_energy()).max(0.0),
                    obstacle: i,
                    broke: true,
                    push: -n,
                }];
            }
        }
        if o.mass > 0.0 && vn_full > CRASH_SPEED {
            return Vec::new();
        }
        let approaching = o.mass > 0.0 && v_other.dot(n) > 0.0;
        let out = if approaching {
            (c.depth as f32).min((-vn).max(0.0) * dt + 0.001)
        } else {
            c.depth as f32 + 0.001
        };
        self.position += (n * out).as_dvec3();
        if vn_full >= 0.0 {
            return Vec::new();
        }
        let e = if -vn_full > 1.0 { RESTITUTION } else { 0.0 };
        let j = -(1.0 + e) * vn.min(0.0) / k_n;
        let mut p = n * j;
        let vt = v_c - n * vn;
        let vt = Vec3::new(vt.x, vt.y, 0.0);
        if vt.length() > 1e-3 {
            let t = vt.normalize();
            let jt = (vt.length() / (self.inv_mass_at(r, t) + inv_other)).min(0.4 * j);
            p -= t * jt;
        }
        self.apply_impulse(r, p);
        let energy =
            (before - self.kinetic_energy()).max(0.5 * vn_full * vn_full * (1.0 - e * e) / k_n);
        if -vn_full >= CRASH_SPEED {
            self.holding = false;
        }
        vec![Impact {
            point,
            speed: -vn_full,
            energy,
            obstacle: i,
            broke: false,
            push: -n,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::bus;
    use super::*;

    fn settled() -> (RigidBody, [f32; 6]) {
        let def = bus();
        let bb = def.bounding_box.unwrap();
        let mut rb = RigidBody::from_definition(&def, &[]);
        rb.place(DVec3::ZERO, 0.0);
        (rb, bb)
    }

    #[test]
    fn slow_frames_keep_the_single_call() {
        assert_eq!(sweep_steps(0.0), 1);
        assert_eq!(sweep_steps(0.3), 1);
        assert_eq!(sweep_steps(f64::NAN), 1);
        assert!(sweep_steps(0.31) >= 2);
        assert!(sweep_steps(100.0) <= SWEEP_MAX);
    }

    /// A thin wall the frame jumps over: at 100 km/h in one 1/20 s frame the bus moves
    /// 1.4 m, so its end pose stands past a 0.2 m wall with no contact at all - the old
    /// single call sees nothing. The sweep replays the travel and answers the hit.
    #[test]
    fn a_fast_frame_no_longer_tunnels_through_a_thin_wall() {
        let (mut rb, _bb) = settled();
        // a car's box: one long frame at 100 km/h (a hitch, a slow phone) moves it
        // 5.6 m, clean over a 0.2 m wall it stood clear of at the frame's start
        let bb = [1.8, 4.2, 1.5, 0.0, 0.0, 0.75];
        let wall = [Obb::from_box(
            [20.0, 0.2, 3.0, 0.0, 0.0, 1.5],
            DVec3::new(0.0, 3.0, 0.0),
            0.0,
        )];
        let from = rb.position;
        rb.velocity = Vec3::new(0.0, 100.0 / 3.6, 0.0);
        rb.position.y += 100.0 / 3.6 * 0.2;
        let mut blind = rb.clone();
        assert!(
            blind.collide(bb, &wall, &|_| false, 0.2).is_empty(),
            "the end pose alone sees no wall (the tunnelling this fixes)"
        );
        let impacts = rb.collide_swept(bb, &wall, &|_| false, 0.2, from);
        assert_eq!(impacts.len(), 1, "{impacts:?}");
        assert!(impacts[0].speed > 20.0, "{:?}", impacts[0]);
        assert!(
            rb.origin().y + 2.1 < 2.9 + 0.05,
            "stopped at the wall, front at {:.2}",
            rb.origin().y + 2.1
        );
        assert!(rb.forward_speed() < 0.0, "bounced off, not through");
    }

    /// The rear section's box against a post the leader clears: the hit registers on the
    /// combination. Clear of the post, nothing happens.
    #[test]
    fn a_coupled_section_clipping_a_post_registers() {
        let (mut rb, _bb) = settled();
        rb.velocity = Vec3::new(2.0, 0.0, 0.0); // the section swinging outwards
        // rear section behind the leader, swung to the right in a tight turn
        let section = Obb::from_box(
            [2.5, 6.0, 3.0, 0.0, 0.0, 1.5],
            DVec3::new(1.2, -9.0, 0.0),
            15.0,
        );
        let post = [Obb::from_box(
            [0.3, 0.3, 3.0, 0.0, 0.0, 1.5],
            DVec3::new(2.2, -10.2, 0.0),
            0.0,
        )];
        let mut clear = rb.clone();
        let far = [Obb::from_box(
            [0.3, 0.3, 3.0, 0.0, 0.0, 1.5],
            DVec3::new(8.0, -10.5, 0.0),
            0.0,
        )];
        assert!(
            clear
                .collide_section(&section, &far, &|_| false, 1.0 / 30.0)
                .is_empty()
        );
        let impacts = rb.collide_section(&section, &post, &|_| false, 1.0 / 30.0);
        assert_eq!(impacts.len(), 1, "{impacts:?}");
        assert!(impacts[0].speed > 0.0 && impacts[0].energy > 0.0);
    }
}
