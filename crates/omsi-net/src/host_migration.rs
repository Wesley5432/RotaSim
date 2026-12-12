//! Host migration, opt-in: the session owner may switch it on before the session, so
//! that if their machine drops out while others are still playing, the steadiest of
//! the remaining players takes over hosting and the session carries on instead of
//! ending for everybody.
//!
//! This module is the decision core only - who succeeds, and the state a participant
//! walks through while the host is gone. It is deliberately transport-free: the star
//! topology (`LanSession`) means a client only ever talks to the host, so a real
//! takeover still needs the host to tell everybody, while it is alive, who the
//! designated successor is and at which address they can be reached, and the clients
//! to re-hello that address with the session's proof once the host has been silent
//! past [`HOST_SILENT`]. Until that wiring lands, nothing here changes a live session:
//! [`Migration::enabled`] defaults to off and no message is sent or accepted.
//!
//! Split-brain guard: a successor may only claim the session for a strictly higher
//! `epoch` than the one it last saw, and only the participant the (previous) host
//! designated - never a client declaring itself. A participant that hears a claim for
//! an epoch it has already passed ignores it, so two would-be hosts cannot both win
//! the same epoch; the lower player id wins a tie deterministically.

/// Seconds of silence from the host before a designated successor may claim the
/// session (the host relays state at least once a second, `CLOCK` every five).
pub const HOST_SILENT: f64 = 10.0;

/// What is known about one participant when a successor is chosen. Only players
/// already in the session are candidates; the host itself never is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    /// The player id the host gave them in the session.
    pub id: u32,
    /// Seconds they have been connected to this session.
    pub connected_s: f64,
    /// Round-trip time to the host, milliseconds (None: not measured).
    pub ping_ms: Option<f64>,
    /// Jitter of that round trip, milliseconds (None: not measured).
    pub jitter_ms: Option<f64>,
    /// Share of datagrams lost, 0..1 (None: not measured).
    pub loss: Option<f64>,
    /// They can accept incoming connections (a reachable address was seen for them);
    /// a player nobody can reach cannot host the others.
    pub reachable: bool,
}

impl Candidate {
    /// Steadiness score, higher is steadier. Time in the session counts, but a bad
    /// connection outweighs seniority: an hour on a lossy link is a worse host than
    /// ten steady minutes. Unmeasured values count as mediocre, never as perfect, so
    /// a player the host could not measure does not beat one it measured well.
    pub fn score(&self) -> f64 {
        if !self.reachable || !self.connected_s.is_finite() || self.connected_s < 0.0 {
            return f64::NEG_INFINITY;
        }
        let seniority = (self.connected_s / 60.0).min(30.0); // up to half an hour counts
        let ping = self.ping_ms.filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(150.0);
        let jitter = self.jitter_ms.filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(50.0);
        let loss = self.loss.filter(|v| v.is_finite()).unwrap_or(0.05).clamp(0.0, 1.0);
        seniority - ping / 25.0 - jitter / 10.0 - loss * 200.0
    }
}

/// The steadiest candidate, or None when nobody can take over. Ties break to the
/// lower player id, so every participant who runs the election on the same roster
/// names the same successor.
pub fn elect(candidates: &[Candidate]) -> Option<u32> {
    candidates
        .iter()
        .filter(|c| c.score().is_finite())
        .max_by(|a, b| {
            a.score()
                .total_cmp(&b.score())
                .then_with(|| b.id.cmp(&a.id))
        })
        .map(|c| c.id)
}

/// Where a participant stands with host migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    /// Migration is off (the default), or this participant is the host.
    #[default]
    Off,
    /// On, and the host is alive: `successor` is who the host designated (None: the
    /// host has not named one yet, or nobody is fit).
    Watching { successor: Option<u32> },
    /// The host has been silent past [`HOST_SILENT`] and I am the designated
    /// successor: I may claim epoch `epoch + 1`.
    MayClaim { epoch: u64 },
    /// Somebody else was designated: wait for their claim of epoch `epoch + 1`, and
    /// re-hello them when it comes.
    AwaitingClaim { successor: u32, epoch: u64 },
    /// A claim for `epoch` was accepted: that player hosts now.
    Migrated { host: u32, epoch: u64 },
}

/// One participant's migration state. The owner opts in before the session
/// ([`Migration::enable`]); everybody else only ever follows the host's designation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Migration {
    pub phase: Phase,
    /// The session epoch last seen (0: the original host).
    pub epoch: u64,
    /// My own player id in the session.
    pub me: u32,
}

impl Migration {
    pub fn new(me: u32) -> Migration {
        Migration { phase: Phase::Off, epoch: 0, me }
    }

    /// The owner switched migration on and designated `successor` (from [`elect`]).
    pub fn enable(&mut self, successor: Option<u32>) {
        self.phase = Phase::Watching { successor };
    }

    pub fn disable(&mut self) {
        self.phase = Phase::Off;
    }

    /// The host named (or renamed) the successor while alive.
    pub fn designated(&mut self, successor: Option<u32>) {
        if matches!(self.phase, Phase::Watching { .. }) {
            self.phase = Phase::Watching { successor };
        }
    }

    /// The host has been silent for `silent_s` seconds. Only the designated
    /// successor may claim, and only past the silence bound - a hiccup is not a
    /// dropped host.
    pub fn host_silent(&mut self, silent_s: f64) -> Phase {
        if silent_s < HOST_SILENT {
            return self.phase;
        }
        if let Phase::Watching { successor: Some(s) } = self.phase {
            self.phase = if s == self.me {
                Phase::MayClaim { epoch: self.epoch }
            } else {
                Phase::AwaitingClaim { successor: s, epoch: self.epoch }
            };
        }
        self.phase
    }

    /// A claim arrived: `host` says it hosts epoch `epoch` now. Accepted only from
    /// the designated successor, only for the next epoch, and never twice - a claim
    /// for an epoch already passed (a second would-be host, or the old host coming
    /// back late) is refused, which is what keeps two hosts from both winning.
    pub fn claim(&mut self, host: u32, epoch: u64) -> bool {
        let designated = match self.phase {
            Phase::Watching { successor } => successor,
            Phase::MayClaim { .. } => Some(self.me),
            Phase::AwaitingClaim { successor, .. } => Some(successor),
            Phase::Off | Phase::Migrated { .. } => None,
        };
        if designated != Some(host) || epoch != self.epoch + 1 {
            return false;
        }
        self.epoch = epoch;
        self.phase = Phase::Migrated { host, epoch };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(id: u32, connected_s: f64, ping: Option<f64>, loss: Option<f64>) -> Candidate {
        Candidate {
            id,
            connected_s,
            ping_ms: ping,
            jitter_ms: Some(2.0),
            loss,
            reachable: true,
        }
    }

    #[test]
    fn the_steadiest_connected_player_succeeds() {
        let roster = [
            cand(2, 3600.0, Some(180.0), Some(0.08)), // senior, but a poor link
            cand(3, 600.0, Some(25.0), Some(0.0)),    // steady
            cand(4, 60.0, Some(20.0), Some(0.0)),     // just arrived
        ];
        assert_eq!(elect(&roster), Some(3));
        // nobody reachable: nobody succeeds, the session ends as it does today
        let mut unreachable = roster;
        unreachable.iter_mut().for_each(|c| c.reachable = false);
        assert_eq!(elect(&unreachable), None);
        assert_eq!(elect(&[]), None);
        // an unmeasured player does not beat a measured steady one
        assert_eq!(
            elect(&[cand(2, 600.0, None, None), cand(3, 600.0, Some(30.0), Some(0.0))]),
            Some(3)
        );
        // ties break deterministically to the lower id
        assert_eq!(
            elect(&[cand(5, 600.0, Some(30.0), Some(0.0)), cand(3, 600.0, Some(30.0), Some(0.0))]),
            Some(3)
        );
    }

    #[test]
    fn only_the_designated_successor_claims_and_only_once() {
        let mut successor = Migration::new(3);
        successor.enable(Some(3));
        // a hiccup is not a dropped host
        assert_eq!(successor.host_silent(3.0), Phase::Watching { successor: Some(3) });
        assert_eq!(successor.host_silent(HOST_SILENT), Phase::MayClaim { epoch: 0 });

        let mut other = Migration::new(4);
        other.enable(Some(3));
        assert_eq!(
            other.host_silent(HOST_SILENT + 5.0),
            Phase::AwaitingClaim { successor: 3, epoch: 0 }
        );
        // a stranger, and the wrong epoch, are refused
        assert!(!other.claim(9, 1));
        assert!(!other.claim(3, 2));
        assert!(!other.claim(3, 0));
        // the designated successor, next epoch: accepted exactly once
        assert!(other.claim(3, 1));
        assert_eq!(other.phase, Phase::Migrated { host: 3, epoch: 1 });
        assert!(!other.claim(3, 1), "no second host for the same epoch");
        assert!(!other.claim(4, 2), "nor a self-declared one after it");
    }

    #[test]
    fn migration_is_off_until_the_owner_enables_it() {
        let mut m = Migration::new(3);
        assert_eq!(m.host_silent(600.0), Phase::Off);
        assert!(!m.claim(3, 1));
        m.enable(None);
        assert_eq!(m.host_silent(600.0), Phase::Watching { successor: None });
        m.designated(Some(3));
        assert_eq!(m.host_silent(HOST_SILENT), Phase::MayClaim { epoch: 0 });
        m.disable();
        assert_eq!(m.phase, Phase::Off);
    }
}
