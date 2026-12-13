//! Soft AI↔AI separation near the player: two AI bodies that have got into each other
//! (a deadlock, a jam creeping together - the planner only avoids, it never pushes) are
//! eased apart instead of interpenetrating and slowly driving through each other.
//!
//! The push is positional, split between the two by inverse mass (a car gives way to a
//! bus, as in `AiBody::collision_impulse`), capped at a walking pace per car, with a
//! damping share on top of the depth alone: a pair still closing on each other
//! along the way out is pushed further apart in proportion to that closing speed, so
//! the overlap stops deepening instead of being undone only after the fact. The
//! damping spends the same per-car budget as the depth push, never more. It rides
//! on the body's `impact_offset` (`AiBody::separation_nudge`): nobody is knocked loose,
//! nothing takes damage, the planner's state (lane, `s`, speed) is untouched, and the
//! spring that already returns a struck car to its way draws a separated car back once
//! the way is clear. Only road vehicles within [`RADIUS`] of the player's vehicle take
//! part - what nobody can see keeps the planner's word alone - so the cost is the pairs
//! among the handful of cars around the player (the ~50-car target bounds it at ~1.2k
//! separating-axis tests a step, no grid needed), on top of the footprints a tick
//! already builds for the planner.

use super::*;

/// How near the player's vehicle (m, to a footprint's nearest end) a car must be for
/// the separation to hold it out of its neighbours.
const RADIUS: f64 = 80.0;
/// The fastest the separation moves one car (m/s): a deep overlap eases out over a
/// fraction of a second instead of popping apart in one step.
const MAX_SPEED: f64 = 1.2;
/// The gap (m) a separated pair is left with, so it rests clear instead of exactly
/// touching and being pushed again every step.
const SLOP: f64 = 0.02;
/// Passes over the pairs a step: the second lets a chain in a jam (A into B into C)
/// pass the push along within the same step. Each car's total push stays capped.
const PASSES: usize = 2;
/// The share of a closing pair's approach over one step that the damping push takes
/// back out: half, so the closing speed is halved step by step (within the budget)
/// instead of cancelled in one shove the spring then has to absorb.
const DAMPING: f64 = 0.5;

/// The least translation that takes footprint `a` out of `b`: the axis (unit, pointing
/// from `a` towards `b`) and the depth (m) along it, or None when they do not overlap.
/// The separating axes of the two boxes, as `Footprint::overlaps` tests them.
fn penetration(a: &Footprint, b: &Footprint) -> Option<(DVec2, f64)> {
    let d = b.center - a.center;
    let mut best: Option<(DVec2, f64)> = None;
    for axis in [a.fwd, a.right, b.fwd, b.right] {
        let extent =
            |f: &Footprint| f.fwd.dot(axis).abs() * f.half_len + f.right.dot(axis).abs() * f.half_w;
        let along = d.dot(axis);
        let depth = extent(a) + extent(b) - along.abs();
        if depth <= 0.0 {
            return None;
        }
        if best.is_none_or(|(_, bd)| depth < bd) {
            // (centres exactly together: either way out is as good, but it must be one)
            let sign = if along < 0.0 { -1.0 } else { 1.0 };
            best = Some((axis * sign, depth));
        }
    }
    best
}

/// One overlapping pair's damping pushes: `a` and `b` further apart along `axis`
/// (unit, from `a` towards `b`, the least translation out) in proportion to how fast
/// they are still closing along it - each car's planner speed along its own heading,
/// the only speeds a footprint carries - split by inverse mass and each side held to
/// its remaining budget (m) for this step. Zero when they are not closing: a pair
/// already coming apart needs no damping, and a standing pair (the deadlock this
/// separation exists for) is the depth push's alone. The planner's speeds are not
/// touched; the push rides on `impact_offset` like the depth's, so what it cancels
/// is the approach of the bodies, step by step, while the overlap lasts.
fn pair_damping(
    a: &Footprint,
    b: &Footprint,
    axis: DVec2,
    mass_a: f64,
    mass_b: f64,
    budget_a: f64,
    budget_b: f64,
    dt: f64,
) -> (DVec2, DVec2) {
    if !(dt > 0.0) {
        return (DVec2::ZERO, DVec2::ZERO);
    }
    let closing = (a.fwd * a.speed as f64 - b.fwd * b.speed as f64).dot(axis);
    if !(closing > 0.0) {
        return (DVec2::ZERO, DVec2::ZERO);
    }
    let (ma, mb) = (mass_a.max(1.0), mass_b.max(1.0));
    let total = DAMPING * closing * dt;
    let push_a = (total * mb / (ma + mb)).min(budget_a.max(0.0));
    let push_b = (total * ma / (ma + mb)).min(budget_b.max(0.0));
    (-axis * push_a, axis * push_b)
}

/// One pair's pushes: `a` and `b` apart along the least translation, the depth (plus
/// [`SLOP`]) split by inverse mass, then the damping of their closing speed
/// ([`pair_damping`]) on what budget that leaves, each side held to its remaining
/// budget (m) for this step in all. Zero when the footprints do not overlap.
fn pair_push(
    a: &Footprint,
    b: &Footprint,
    mass_a: f64,
    mass_b: f64,
    budget_a: f64,
    budget_b: f64,
    dt: f64,
) -> (DVec2, DVec2) {
    let Some((axis, depth)) = penetration(a, b) else {
        return (DVec2::ZERO, DVec2::ZERO);
    };
    let (ma, mb) = (mass_a.max(1.0), mass_b.max(1.0));
    let total = depth + SLOP;
    let push_a = (total * mb / (ma + mb)).min(budget_a.max(0.0));
    let push_b = (total * ma / (ma + mb)).min(budget_b.max(0.0));
    let (damp_a, damp_b) = pair_damping(
        a,
        b,
        axis,
        mass_a,
        mass_b,
        budget_a - push_a,
        budget_b - push_b,
        dt,
    );
    (-axis * push_a + damp_a, axis * push_b + damp_b)
}

impl TrafficSim {
    /// Ease apart the AI bodies near the player that stand inside each other, after the
    /// bodies have moved this step (`tick`): the pose the game draws and the statistics
    /// sample is already the separated one. Rail and air vehicles keep their path, a
    /// loose car its accident, a fixed vehicle its place; trailers and rear sections
    /// count as their car's footprint and are dragged along by the articulation on the
    /// next step.
    pub(super) fn separate_ai(&mut self, dt: f32, player: Option<PlayerBox>) {
        let Some((centre, ..)) = player else { return };
        if !(dt > 0.0) || !centre.is_finite() || self.cars.len() < 2 {
            return;
        }
        let near = centre.truncate();
        let feet: Vec<Footprint> = self
            .footprints()
            .into_iter()
            .filter(|f| {
                let c = &self.cars[f.car];
                c.body.kind == MotionKind::Road
                    && !c.body.is_loose()
                    && !c.vehicle.ty.def.fixed
                    && (f.z - centre.z).abs() <= 3.0
                    && (f.center - near).length() <= RADIUS + f.half_len
            })
            .collect();
        if feet.len() < 2 {
            return;
        }
        let budget = MAX_SPEED * dt as f64;
        // each car's push so far this step, and what of its budget is spent: a car's
        // footprints (its trailer's too) move together as the pairs are walked, so a
        // chain resolves in place instead of from last step's poses
        let mut delta = vec![DVec2::ZERO; self.cars.len()];
        let mut spent = vec![0.0f64; self.cars.len()];
        for _ in 0..PASSES {
            let mut moved = false;
            for (i, fa) in feet.iter().enumerate() {
                for fb in &feet[i + 1..] {
                    if fa.car == fb.car {
                        continue;
                    }
                    let a = Footprint {
                        center: fa.center + delta[fa.car],
                        ..*fa
                    };
                    let b = Footprint {
                        center: fb.center + delta[fb.car],
                        ..*fb
                    };
                    let (pa, pb) = pair_push(
                        &a,
                        &b,
                        self.cars[fa.car].vehicle.physics.mass_kg as f64,
                        self.cars[fb.car].vehicle.physics.mass_kg as f64,
                        budget - spent[fa.car],
                        budget - spent[fb.car],
                        dt as f64,
                    );
                    if pa != DVec2::ZERO || pb != DVec2::ZERO {
                        moved = true;
                        delta[fa.car] += pa;
                        spent[fa.car] += pa.length();
                        delta[fb.car] += pb;
                        spent[fb.car] += pb.length();
                    }
                }
            }
            if !moved {
                break;
            }
        }
        for (c, d) in self.cars.iter_mut().zip(delta) {
            if d == DVec2::ZERO {
                continue;
            }
            let applied = c.body.separation_nudge(d);
            c.vehicle.position.x += applied.x;
            c.vehicle.position.y += applied.y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::scenario_tests::{Fixture, add_car, street, traffic};
    use super::*;
    use crate::traffic::Network;

    fn foot(center: DVec2, heading_deg: f64) -> Footprint {
        let h = heading_deg.to_radians();
        Footprint {
            car: 0,
            center,
            fwd: DVec2::new(h.sin(), h.cos()),
            right: DVec2::new(h.cos(), -h.sin()),
            half_len: 2.25,
            half_w: 0.9,
            speed: 0.0,
            z: 0.0,
        }
    }

    #[test]
    fn the_least_translation_out_of_an_overlap() {
        let a = foot(DVec2::ZERO, 0.0);
        // nose to tail, centres 3.8 m apart: 0.7 m of overlap along the road
        let b = foot(DVec2::new(0.0, 3.8), 0.0);
        let (axis, depth) = penetration(&a, &b).expect("overlapping");
        assert!((axis - DVec2::Y).length() < 1e-9, "axis {axis:?}");
        assert!((depth - 0.7).abs() < 1e-9, "depth {depth}");
        // side by side, centres 1.5 m apart: 0.3 m across is the shorter way out
        let b = foot(DVec2::new(1.5, 0.0), 0.0);
        let (axis, depth) = penetration(&a, &b).expect("overlapping");
        assert!((axis - DVec2::X).length() < 1e-9, "axis {axis:?}");
        assert!((depth - 0.3).abs() < 1e-9, "depth {depth}");
        // clear of each other, and exactly touching, is no overlap to resolve
        assert!(penetration(&a, &foot(DVec2::new(0.0, 4.6), 0.0)).is_none());
        assert!(penetration(&a, &foot(DVec2::new(0.0, 4.5), 0.0)).is_none());
        // crossing at a junction: the way out is along the other car's road
        let b = foot(DVec2::new(2.0, 0.0), 90.0);
        let (axis, depth) = penetration(&a, &b).expect("overlapping");
        assert!(
            axis.x.abs() > 0.99 && depth > 0.0,
            "axis {axis:?} depth {depth}"
        );
    }

    #[test]
    fn the_lighter_car_gives_way_and_the_push_is_capped() {
        let a = foot(DVec2::ZERO, 0.0);
        let b = foot(DVec2::new(0.0, 4.24), 0.0); // 0.26 m in, 0.28 with the slop
        // a 1 t car against a 12 t bus: the car takes 12/13 of the way out
        let (pa, pb) = pair_push(&a, &b, 1_000.0, 12_000.0, 1.0, 1.0, 0.02);
        assert!((pa.length() - 0.28 * 12.0 / 13.0).abs() < 1e-9, "{pa:?}");
        assert!((pb.length() - 0.28 / 13.0).abs() < 1e-9, "{pb:?}");
        assert!(
            pa.y < 0.0 && pb.y > 0.0,
            "apart, not together: {pa:?} {pb:?}"
        );
        // one 20 ms step's budget at walking pace holds a deep overlap to a nudge
        let deep = foot(DVec2::new(0.0, 3.0), 0.0);
        let (pa, pb) = pair_push(&a, &deep, 1_000.0, 1_000.0, 0.024, 0.024, 0.02);
        assert!((pa.length() - 0.024).abs() < 1e-9 && (pb.length() - 0.024).abs() < 1e-9);
    }

    #[test]
    fn a_closing_pair_is_damped_apart_within_the_same_budget() {
        // nose to tail heading north, the one behind closing at 2 m/s on the
        // standing one ahead: half the approach over a 20 ms step is 0.02 m of
        // extra separation, split by inverse mass
        let mut a = foot(DVec2::ZERO, 0.0);
        a.speed = 2.0;
        let b = foot(DVec2::new(0.0, 4.24), 0.0);
        let (da, db) = pair_damping(&a, &b, DVec2::Y, 1_000.0, 1_000.0, 1.0, 1.0, 0.02);
        assert!(
            (da.y + 0.01).abs() < 1e-9 && (db.y - 0.01).abs() < 1e-9,
            "apart in proportion to the closing: {da:?} {db:?}"
        );
        // a car closing on a bus: the car takes 12/13 of the damping too
        let (da, db) = pair_damping(&a, &b, DVec2::Y, 1_000.0, 12_000.0, 1.0, 1.0, 0.02);
        assert!((da.length() - 0.02 * 12.0 / 13.0).abs() < 1e-9, "{da:?}");
        assert!((db.length() - 0.02 / 13.0).abs() < 1e-9, "{db:?}");
        // the remaining budget caps it, as it caps the depth push
        let (da, db) = pair_damping(&a, &b, DVec2::Y, 1_000.0, 1_000.0, 0.004, 0.004, 0.02);
        assert!((da.length() - 0.004).abs() < 1e-9 && (db.length() - 0.004).abs() < 1e-9);
        // not closing - pulling away, or rolling together at one speed - no damping
        let mut away = b;
        away.speed = 3.0;
        let still = foot(DVec2::ZERO, 0.0);
        assert_eq!(
            pair_damping(&still, &away, DVec2::Y, 1_000.0, 1_000.0, 1.0, 1.0, 0.02),
            (DVec2::ZERO, DVec2::ZERO)
        );
        let mut together = b;
        together.speed = 2.0;
        assert_eq!(
            pair_damping(&a, &together, DVec2::Y, 1_000.0, 1_000.0, 1.0, 1.0, 0.02),
            (DVec2::ZERO, DVec2::ZERO)
        );
        // on top of the depth push where budget is left (0.14 m of depth each,
        // 0.01 m of damping each), and never past the budget where it is not
        let (pa, pb) = pair_push(&a, &b, 1_000.0, 1_000.0, 1.0, 1.0, 0.02);
        assert!(
            (pa.length() - 0.15).abs() < 1e-9 && (pb.length() - 0.15).abs() < 1e-9,
            "depth plus damping: {pa:?} {pb:?}"
        );
        let deep = foot(DVec2::new(0.0, 3.0), 0.0);
        let (pa, pb) = pair_push(&a, &deep, 1_000.0, 1_000.0, 0.024, 0.024, 0.02);
        assert!(
            (pa.length() - 0.024).abs() < 1e-9 && (pb.length() - 0.024).abs() < 1e-9,
            "the damping spends the same budget, not a second one: {pa:?} {pb:?}"
        );
    }

    /// Two cars standing nose-to-tail inside each other on one lane (the deadlock the
    /// planner cannot undo), run for `secs` with the player's vehicle at `player`:
    /// the pair's penetration afterwards (m, by the statistics' own footprint test at
    /// growing margins) and what `stats::overlaps` counted over the run.
    fn standing_overlap(player: DVec3, secs: f32) -> (f64, u64, TrafficSim) {
        let f = Fixture::new();
        let mut net = Network {
            lanes: vec![street(DVec3::ZERO, 0.0, 300.0)],
            ..Default::default()
        };
        net.link(1.5);
        let mut t = traffic(&f, net);
        t.stats = Some(Box::new(super::super::stats::TrafficStats::new(None)));
        // 4.5 m cars, centres 3.8 m apart: 0.7 m inside each other
        add_car(&mut t, &f, 0, 50.0, 0x11, Some(0.0));
        add_car(&mut t, &f, 0, 53.8, 0x22, Some(0.0));
        let player: PlayerBox = (player, 0.0, 6.0, 1.25, 0.0);
        for _ in 0..(secs / 0.02) as usize {
            // the queue that never moves on: neither planner drives out of the overlap
            for c in &mut t.cars {
                c.state.speed = 0.0;
                c.state.max_speed_kmh = 0.0;
            }
            t.tick(0.02, Some(player));
        }
        let feet = t.footprints();
        let (fa, fb) = (&feet[0], &feet[1]);
        // the penetration, bracketed by the margin at which they stop overlapping
        let mut pen = 0.0;
        for cm in 0..=100 {
            if fa.overlaps(fb, -(cm as f64) / 100.0) {
                pen = cm as f64 / 100.0;
            }
        }
        let overlaps = t
            .stats
            .as_ref()
            .map(|s| s.total.overlaps + s.window.overlaps)
            .unwrap_or(0);
        (pen, overlaps, t)
    }

    #[test]
    fn cars_inside_each_other_near_the_player_are_eased_apart() {
        // the player 25 m to the side: inside the separation's reach
        let (pen, overlaps, t) = standing_overlap(DVec3::new(25.0, 52.0, 0.0), 3.0);
        assert!(pen <= 0.05, "still {pen:.2} m inside each other after 3 s");
        assert_eq!(
            overlaps, 0,
            "stats counted an overlap the separation let stand"
        );
        assert!(
            t.cars.iter().all(|c| !c.body.is_loose()),
            "separation knocked a car loose"
        );
        // and neither was shoved off its road to do it: the push is along the lane,
        // about half the overlap each
        for c in &t.cars {
            assert!(
                c.vehicle.position.x.abs() < 0.05,
                "car {} pushed sideways to x {:.2}",
                c.id,
                c.vehicle.position.x
            );
        }
    }

    #[test]
    fn cars_inside_each_other_far_from_the_player_are_left_to_the_planner() {
        // the same pair, the player 200 m away: no separation, the overlap stands
        // (this is the before picture the near case is measured against)
        let (pen, overlaps, _t) = standing_overlap(DVec3::new(200.0, 52.0, 0.0), 3.0);
        assert!(pen > 0.2, "the far pair came apart on its own ({pen:.2} m)");
        assert!(overlaps >= 1, "stats never counted the standing overlap");
    }
}
