//! The tow between two players' vehicles in a LAN game, and who simulates the towed bus.
//!
//! Two games must never both move the same bus. So while a bus is on the lift it is
//! simulated by one game only - the tow truck driver's - as a part following the truck
//! (see [`crate::follow`]), and its owner's game draws it where the truck's game says, as it
//! draws any other player's vehicle. When the tow ends the bus goes back to its owner,
//! standing, its parking brake on.
//!
//! The steps, each one a message of the session:
//! 1. the truck driver asks to tow (`request`) - only with the truck in place (`hookup`);
//! 2. the bus's owner says yes (`accept`) - or nobody has to, when the bus is nobody's
//!    (left by its driver, or an AI bus that broke down);
//! 3. hooked: the truck's game simulates the bus (`simulated_by`);
//! 4. either player lets go (`release`); the bus goes back, standing.

/// A player in the session (the session's own number for them).
pub type Player = u32;

/// Where the tow stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The truck driver has asked; the bus's owner has not said yes yet.
    Asked,
    /// The bus is on the lift.
    Hooked,
    /// Let go: the bus is its owner's again.
    Released,
}

/// One tow: whose truck, whose bus (nobody's: `None`), and where it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub truck: Player,
    pub bus_owner: Option<Player>,
    pub phase: Phase,
}

/// Why a step of the tow was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// A player cannot tow their own bus with their own truck: one player drives one vehicle.
    OwnBus,
    /// Only the bus's owner says yes or no.
    NotTheOwner,
    /// Not at this step (already hooked, already released, nothing asked).
    WrongStep,
}

impl Link {
    /// The truck driver `truck` asks to tow the bus of `bus_owner` (`None`: nobody's bus,
    /// hooked at once).
    pub fn request(truck: Player, bus_owner: Option<Player>) -> Result<Link, Refused> {
        if bus_owner == Some(truck) {
            return Err(Refused::OwnBus);
        }
        Ok(Link {
            truck,
            bus_owner,
            phase: if bus_owner.is_none() {
                Phase::Hooked
            } else {
                Phase::Asked
            },
        })
    }

    /// Player `who` says yes to the tow (`yes`) or no.
    pub fn answer(&mut self, who: Player, yes: bool) -> Result<(), Refused> {
        if self.bus_owner != Some(who) {
            return Err(Refused::NotTheOwner);
        }
        if self.phase != Phase::Asked {
            return Err(Refused::WrongStep);
        }
        self.phase = if yes { Phase::Hooked } else { Phase::Released };
        Ok(())
    }

    /// Player `who` lets go: the truck driver or the bus's owner, at any step but the last.
    pub fn release(&mut self, who: Player) -> Result<(), Refused> {
        if who != self.truck && self.bus_owner != Some(who) {
            return Err(Refused::NotTheOwner);
        }
        if self.phase == Phase::Released {
            return Err(Refused::WrongStep);
        }
        self.phase = Phase::Released;
        Ok(())
    }

    /// The player whose game moves the bus now: the truck driver's while it is hooked, its
    /// owner's otherwise (`None`: nobody's bus, simulated by whoever hosts it).
    pub fn simulated_by(&self) -> Option<Player> {
        match self.phase {
            Phase::Hooked => Some(self.truck),
            Phase::Asked | Phase::Released => self.bus_owner,
        }
    }

    /// May player `who` drive the bus (its pedals and wheel)? Never while it is on the lift:
    /// its owner rides along or watches, and only lets go.
    pub fn may_drive_bus(&self, who: Player) -> bool {
        self.phase != Phase::Hooked && self.bus_owner == Some(who)
    }

    /// One line for the session's messages, read back by [`Link::parse`]:
    /// `tow <truck> <bus owner or -> <asked|hooked|released>`.
    pub fn announce(&self) -> String {
        let owner = self
            .bus_owner
            .map_or_else(|| "-".to_string(), |o| o.to_string());
        let phase = match self.phase {
            Phase::Asked => "asked",
            Phase::Hooked => "hooked",
            Phase::Released => "released",
        };
        format!("tow {} {owner} {phase}", self.truck)
    }

    /// A line of [`Link::announce`]; `None` for anything else.
    pub fn parse(line: &str) -> Option<Link> {
        let mut w = line.split_whitespace();
        if w.next()? != "tow" {
            return None;
        }
        let truck = w.next()?.parse().ok()?;
        let bus_owner = match w.next()? {
            "-" => None,
            o => Some(o.parse().ok()?),
        };
        let phase = match w.next()? {
            "asked" => Phase::Asked,
            "hooked" => Phase::Hooked,
            "released" => Phase::Released,
            _ => return None,
        };
        if w.next().is_some() || bus_owner == Some(truck) {
            return None;
        }
        Some(Link {
            truck,
            bus_owner,
            phase,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole tow: asked, the owner says yes, the truck's game moves the bus, let go, the
    /// bus is its owner's again.
    #[test]
    fn the_bus_is_simulated_by_one_game_at_a_time() {
        let mut l = Link::request(2, Some(5)).unwrap();
        assert_eq!(l.simulated_by(), Some(5));
        assert!(l.may_drive_bus(5));
        assert_eq!(l.answer(2, true), Err(Refused::NotTheOwner));
        l.answer(5, true).unwrap();
        assert_eq!(l.phase, Phase::Hooked);
        assert_eq!(l.simulated_by(), Some(2));
        assert!(!l.may_drive_bus(5), "on the lift nobody drives the bus");
        assert_eq!(l.answer(5, true), Err(Refused::WrongStep));
        l.release(5).unwrap();
        assert_eq!(l.simulated_by(), Some(5));
        assert!(l.may_drive_bus(5));
        assert_eq!(l.release(2), Err(Refused::WrongStep));
    }

    #[test]
    fn the_owner_can_say_no() {
        let mut l = Link::request(2, Some(5)).unwrap();
        l.answer(5, false).unwrap();
        assert_eq!(l.phase, Phase::Released);
        assert_eq!(l.simulated_by(), Some(5));
    }

    #[test]
    fn nobodys_bus_is_hooked_at_once_and_a_third_player_cannot_let_go() {
        let mut l = Link::request(2, None).unwrap();
        assert_eq!(l.phase, Phase::Hooked);
        assert_eq!(l.simulated_by(), Some(2));
        assert_eq!(l.release(7), Err(Refused::NotTheOwner));
        l.release(2).unwrap();
        assert_eq!(l.simulated_by(), None);
    }

    #[test]
    fn nobody_tows_their_own_bus() {
        assert_eq!(Link::request(3, Some(3)), Err(Refused::OwnBus));
    }

    #[test]
    fn the_session_line_reads_back() {
        for l in [
            Link::request(2, Some(5)).unwrap(),
            Link::request(2, None).unwrap(),
            Link {
                truck: 9,
                bus_owner: Some(1),
                phase: Phase::Released,
            },
        ] {
            assert_eq!(Link::parse(&l.announce()), Some(l), "{}", l.announce());
        }
        for bad in [
            "",
            "tow",
            "tow 2 5",
            "tow 2 5 maybe",
            "tow 3 3 hooked",
            "crew 2 5 hooked",
            "tow 2 5 hooked x",
        ] {
            assert_eq!(Link::parse(bad), None, "{bad}");
        }
    }
}
