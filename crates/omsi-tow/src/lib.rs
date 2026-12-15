//! RotaSim's tow trucks (the heavy one first): what it takes to hook a broken-down or damaged
//! bus up, how the towed bus follows the truck, what the pair weighs on the truck's axles,
//! how it brakes, and - in a LAN game - which player's game simulates the towed bus.
//!
//! The heavy truck tows a bus the way a wrecker with an underlift does: the lift goes under
//! the bus's front axle and raises it, so the bus rolls on its rear axle(s) behind the truck,
//! pivoting at the lift like a semi-trailer at its kingpin. Everything here is plain
//! geometry and statics in the ground plane (metres, kilograms, seconds, radians), free of
//! the game's types, so that the simulation and the LAN code can both use it and it can be
//! tested alone.
//!
//! - [`hookup`]: whether the truck stands where it can take the bus;
//! - [`follow`]: the towed bus's heading as the lift moves (exact, whatever the frame time);
//! - [`load`]: the lift's load and what it does to the truck's axles and steering;
//! - [`limits`]: braking and speed of the pair;
//! - [`link`]: the tow between two players' vehicles, and who simulates the towed one;
//! - [`game`] and [`heavy`]: the same in the game's terms (degrees from north, axle `long`s),
//!   hooked up and stepped frame by frame.

pub mod follow;
pub mod game;
pub mod heavy;
pub mod hookup;
pub mod limits;
pub mod link;
pub mod load;

/// A point or direction in the ground plane (x east, y north, metres).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct V2 {
    pub x: f64,
    pub y: f64,
}

impl V2 {
    pub const fn new(x: f64, y: f64) -> V2 {
        V2 { x, y }
    }

    /// The unit vector of heading `h` (radians, 0 along +x, counter-clockwise).
    pub fn dir(h: f64) -> V2 {
        V2::new(h.cos(), h.sin())
    }

    pub fn add(self, o: V2) -> V2 {
        V2::new(self.x + o.x, self.y + o.y)
    }

    pub fn sub(self, o: V2) -> V2 {
        V2::new(self.x - o.x, self.y - o.y)
    }

    pub fn scale(self, k: f64) -> V2 {
        V2::new(self.x * k, self.y * k)
    }

    pub fn dot(self, o: V2) -> f64 {
        self.x * o.x + self.y * o.y
    }

    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
}

/// `a` brought into -pi..pi.
pub fn wrap(a: f64) -> f64 {
    let t = std::f64::consts::TAU;
    let r = (a + std::f64::consts::PI).rem_euclid(t) - std::f64::consts::PI;
    if r <= -std::f64::consts::PI { r + t } else { r }
}

/// Standard gravity (m/s²).
pub const G: f64 = 9.81;

/// The two kinds of tow truck. Only the heavy one is built so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TowKind {
    /// A wrecker with an underlift: the bus's front axle lifted, the bus on its rear axle(s).
    Heavy,
    /// A light truck with a tow bar, for cars and vans (to come).
    Light,
}
