use std::time::Duration;

use fenceline_core::game::Rejection;

use crate::protocol::{Refusal, Snapshot, Stage, ToGuest};

pub const RECONNECT_BASE: Duration = Duration::from_secs(1);
pub const RECONNECT_MAX: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Connecting,
    Connected,
    HostAway { attempt: u32 },
    Refused(Refusal),
    Closed,
}

/// A guest's view of the table: the newest snapshot and the state of the link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuestState {
    link: Link,
    snapshot: Option<Snapshot>,
    rejection: Option<Rejection>,
    /// The next snapshot is the first on a new connection. A resumed host's seq can trail
    /// what this guest last saw (its save fell behind), and its state is the real one.
    fresh: bool,
}

impl Default for GuestState {
    fn default() -> Self {
        GuestState {
            link: Link::Connecting,
            snapshot: None,
            rejection: None,
            fresh: true,
        }
    }
}

impl GuestState {
    pub fn link(&self) -> Link {
        self.link
    }

    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.snapshot.as_ref()
    }

    pub fn rejection(&self) -> Option<Rejection> {
        self.rejection
    }

    /// The host is away during a game, so nobody can move.
    pub fn is_paused(&self) -> bool {
        matches!(self.link, Link::HostAway { .. })
            && matches!(
                self.snapshot.as_ref().map(|s| &s.stage),
                Some(Stage::Playing { .. })
            )
    }

    pub fn should_reconnect(&self) -> bool {
        !matches!(self.link, Link::Refused(_) | Link::Closed)
    }

    pub fn connected(&mut self) {
        if self.should_reconnect() {
            self.link = Link::Connected;
            self.fresh = true;
        }
    }

    /// Records a lost connection and returns how long to wait before retrying; None when
    /// the guest should not retry (refused or closed).
    pub fn connection_lost(&mut self, jitter: f64) -> Option<Duration> {
        if !self.should_reconnect() {
            return None;
        }
        let attempt = match self.link {
            Link::HostAway { attempt } => attempt + 1,
            _ => 1,
        };
        self.link = Link::HostAway { attempt };
        Some(reconnect_delay(attempt, jitter))
    }

    pub fn receive(&mut self, message: ToGuest) {
        match message {
            ToGuest::Snapshot(snapshot) => {
                // Within one connection snapshots only move forward.
                if self.fresh || self.snapshot.as_ref().is_none_or(|s| snapshot.seq > s.seq) {
                    self.snapshot = Some(snapshot);
                    self.rejection = None;
                    self.fresh = false;
                }
                self.link = Link::Connected;
            }
            ToGuest::Rejected(rejection) => self.rejection = Some(rejection),
            ToGuest::Refused(refusal) => self.link = Link::Refused(refusal),
            ToGuest::Closed => self.link = Link::Closed,
        }
    }
}

/// Exponential backoff from 1 s to 30 s; `jitter` in 0..=1 scales the wait to 75-100%.
pub fn reconnect_delay(attempt: u32, jitter: f64) -> Duration {
    if attempt == 0 {
        return Duration::ZERO;
    }
    let exponential = RECONNECT_BASE.saturating_mul(1 << (attempt - 1).min(16));
    exponential
        .min(RECONNECT_MAX)
        .mul_f64(0.75 + 0.25 * jitter.clamp(0.0, 1.0))
}
