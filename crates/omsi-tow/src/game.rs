//! The game's way of saying where a vehicle is, turned into this crate's.
//!
//! The game keeps a vehicle's heading in degrees, clockwise from north (its front points to
//! `(sin h, cos h)`), and its axles as distances along the body from the vehicle's origin
//! (`[axis]`'s `long`, forwards positive). This crate works with radians counter-clockwise
//! from east and with axle points in the ground plane.

use crate::V2;

/// The game's heading (degrees clockwise from north) as radians counter-clockwise from east.
pub fn math_heading(game_deg: f64) -> f64 {
    crate::wrap(std::f64::consts::FRAC_PI_2 - game_deg.to_radians())
}

/// Back: radians counter-clockwise from east as the game's degrees clockwise from north,
/// 0..360.
pub fn game_heading(math: f64) -> f64 {
    (90.0 - math.to_degrees()).rem_euclid(360.0)
}

/// A vehicle's axle line: the front axle and the rear axle (or the middle of the rear axles)
/// along the body from its origin (m, forwards positive).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxleLine {
    pub front: f64,
    pub rear: f64,
}

impl AxleLine {
    /// From the `long` of each axle: the front one is the foremost, the rear the middle of all
    /// the others (a three-axle bus's two rear axles). `None` with fewer than two axles.
    pub fn of(longs: &[f64]) -> Option<AxleLine> {
        if longs.len() < 2 || longs.iter().any(|l| !l.is_finite()) {
            return None;
        }
        let (fi, front) = longs
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        let rest: Vec<f64> = longs
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != fi)
            .map(|(_, l)| *l)
            .collect();
        let rear = rest.iter().sum::<f64>() / rest.len() as f64;
        (front > rear).then_some(AxleLine { front, rear })
    }

    pub fn wheelbase(&self) -> f64 {
        self.front - self.rear
    }
}

/// Where along-the-body distance `long` of a vehicle at `origin` (ground plane) heading
/// `game_deg` lies.
pub fn body_point(origin: V2, game_deg: f64, long: f64) -> V2 {
    origin.add(V2::dir(math_heading(game_deg)).scale(long))
}

/// The origin a vehicle heading `game_deg` must have for its along-the-body distance `long`
/// to lie at `point`.
pub fn origin_for(point: V2, game_deg: f64, long: f64) -> V2 {
    point.sub(V2::dir(math_heading(game_deg)).scale(long))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_turn_both_ways() {
        // north is +y: 90 degrees counter-clockwise from east
        assert!((math_heading(0.0) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        // east is 90 in the game, 0 here
        assert!(math_heading(90.0).abs() < 1e-12);
        for h in [0.0, 45.0, 90.0, 180.0, 271.5, 359.0] {
            assert!((game_heading(math_heading(h)) - h).abs() < 1e-9, "{h}");
        }
        // the game's forward direction is (sin h, cos h)
        let d = V2::dir(math_heading(30.0));
        let h = 30f64.to_radians();
        assert!((d.x - h.sin()).abs() < 1e-12 && (d.y - h.cos()).abs() < 1e-12);
    }

    #[test]
    fn the_axle_line_of_two_and_three_axles() {
        let two = AxleLine::of(&[3.1, -2.9]).unwrap();
        assert_eq!((two.front, two.rear), (3.1, -2.9));
        assert!((two.wheelbase() - 6.0).abs() < 1e-12);
        // a three-axle bus: the rear point in the middle of the two rear axles
        let three = AxleLine::of(&[-3.0, 4.0, -4.4]).unwrap();
        assert_eq!(three.front, 4.0);
        assert!((three.rear + 3.7).abs() < 1e-12);
        assert_eq!(AxleLine::of(&[1.0]), None);
        assert_eq!(AxleLine::of(&[1.0, 1.0]), None);
    }

    #[test]
    fn a_body_point_and_its_origin_agree() {
        let o = V2::new(10.0, -4.0);
        let p = body_point(o, 123.0, 3.5);
        let back = origin_for(p, 123.0, 3.5);
        assert!((back.x - o.x).abs() < 1e-12 && (back.y - o.y).abs() < 1e-12);
        // heading north, 2 m forwards is 2 m up the y axis
        let n = body_point(V2::new(0.0, 0.0), 0.0, 2.0);
        assert!(n.x.abs() < 1e-12 && (n.y - 2.0).abs() < 1e-12);
    }
}
