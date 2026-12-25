//! Per-link connection state machine (pure: time is passed in).
//!
//! The async driver reports transport events; the vehicle registry reports
//! autopilot heartbeats heard on the link; `tick` applies timeouts.

use std::time::{Duration, Instant};

use gcs_types::LinkState;

/// Heartbeats are sent at 1 Hz; three missed ones mean the link is lost.
pub const DEFAULT_HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(3);
/// Delays before reopening a failed transport; the last one repeats.
const RECONNECT_BACKOFF: &[Duration] = &[
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(5),
];

/// Longest delay for a serial port. Trying one costs nothing, and the pilot who
/// plugged the cable in again is waiting.
const SERIAL_RECONNECT_MAX: Duration = Duration::from_secs(1);

/// What a call changed, for the caller to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    None,
    /// Heartbeats (re)started: telemetry rates must be requested again,
    /// because ArduPilot keeps them per link and forgets them on reboot.
    BecameConnected,
    /// Heartbeats stopped within an open transport.
    Lost,
    /// Time to open the transport again.
    Reopen,
}

#[derive(Debug, Clone)]
pub struct LinkStateMachine {
    state: LinkState,
    heartbeat_timeout: Duration,
    last_heartbeat: Option<Instant>,
    retry_at: Option<Instant>,
    failures: usize,
    /// Whether a failure should be retried (not for a finished replay).
    retry_failures: bool,
    longest_retry: Duration,
}

impl LinkStateMachine {
    pub fn new(heartbeat_timeout: Duration) -> Self {
        Self {
            state: LinkState::Disconnected,
            heartbeat_timeout,
            last_heartbeat: None,
            retry_at: None,
            failures: 0,
            retry_failures: true,
            longest_retry: Duration::MAX,
        }
    }

    /// For a serial port: tries again at least every second.
    pub fn retry_like_serial(&mut self) {
        self.longest_retry = SERIAL_RECONNECT_MAX;
    }

    pub fn state(&self) -> LinkState {
        self.state
    }

    /// Whether the transport is open (frames can be sent).
    pub fn is_open(&self) -> bool {
        matches!(
            self.state,
            LinkState::AwaitingHeartbeat | LinkState::Connected | LinkState::LinkLost
        )
    }

    /// Milliseconds until the next reconnect attempt, while reconnecting.
    pub fn retry_in(&self, now: Instant) -> Option<Duration> {
        (self.state == LinkState::Reconnecting)
            .then(|| self.retry_at.map(|t| t.saturating_duration_since(now)))?
    }

    /// The user (or a saved profile) asked to open the link.
    pub fn open(&mut self, retry_failures: bool) {
        self.retry_failures = retry_failures;
        self.failures = 0;
        self.state = LinkState::Connecting;
    }

    /// The transport opened.
    pub fn opened(&mut self) {
        if self.state == LinkState::Connecting {
            self.state = LinkState::AwaitingHeartbeat;
            self.last_heartbeat = None;
        }
    }

    /// Opening failed, or an open transport failed or ended.
    pub fn failed(&mut self, now: Instant) {
        if self.state == LinkState::Disconnected {
            return;
        }
        if !self.retry_failures {
            self.state = LinkState::Disconnected;
            return;
        }
        let delay = RECONNECT_BACKOFF[self.failures.min(RECONNECT_BACKOFF.len() - 1)].min(self.longest_retry);
        self.failures += 1;
        self.retry_at = Some(now + delay);
        self.state = LinkState::Reconnecting;
    }

    /// An autopilot heartbeat arrived on this link.
    pub fn heartbeat(&mut self, now: Instant) -> Transition {
        self.last_heartbeat = Some(now);
        match self.state {
            LinkState::AwaitingHeartbeat | LinkState::LinkLost => {
                self.state = LinkState::Connected;
                self.failures = 0;
                Transition::BecameConnected
            }
            _ => Transition::None,
        }
    }

    /// Applies timeouts.
    pub fn tick(&mut self, now: Instant) -> Transition {
        match self.state {
            LinkState::Connected => {
                let silent = self
                    .last_heartbeat
                    .is_none_or(|t| now.duration_since(t) >= self.heartbeat_timeout);
                if silent {
                    self.state = LinkState::LinkLost;
                    Transition::Lost
                } else {
                    Transition::None
                }
            }
            LinkState::Reconnecting if self.retry_at.is_some_and(|t| now >= t) => {
                self.state = LinkState::Connecting;
                Transition::Reopen
            }
            _ => Transition::None,
        }
    }

    /// The user closed the link.
    pub fn close(&mut self) {
        self.state = LinkState::Disconnected;
        self.retry_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn walks_the_happy_path_and_detects_loss() {
        let t0 = Instant::now();
        let mut sm = LinkStateMachine::new(DEFAULT_HEARTBEAT_TIMEOUT);
        sm.open(true);
        assert_eq!(sm.state(), LinkState::Connecting);
        sm.opened();
        assert_eq!(sm.state(), LinkState::AwaitingHeartbeat);
        // No heartbeat yet: waiting is not "lost".
        assert_eq!(sm.tick(t0 + ms(10_000)), Transition::None);
        assert_eq!(sm.heartbeat(t0), Transition::BecameConnected);
        assert_eq!(sm.heartbeat(t0 + ms(1000)), Transition::None);
        assert_eq!(sm.tick(t0 + ms(3999)), Transition::None);
        assert_eq!(sm.tick(t0 + ms(4000)), Transition::Lost);
        assert_eq!(sm.state(), LinkState::LinkLost);
        assert_eq!(sm.heartbeat(t0 + ms(6000)), Transition::BecameConnected);
    }

    #[test]
    fn reconnects_with_backoff() {
        let t0 = Instant::now();
        let mut sm = LinkStateMachine::new(DEFAULT_HEARTBEAT_TIMEOUT);
        sm.open(true);
        sm.failed(t0);
        assert_eq!(sm.state(), LinkState::Reconnecting);
        assert_eq!(sm.retry_in(t0), Some(ms(500)));
        assert_eq!(sm.tick(t0 + ms(499)), Transition::None);
        assert_eq!(sm.tick(t0 + ms(500)), Transition::Reopen);
        assert_eq!(sm.state(), LinkState::Connecting);
        sm.failed(t0 + ms(600));
        assert_eq!(sm.retry_in(t0 + ms(600)), Some(ms(1000)));
        // Backoff caps at 5 s.
        for _ in 0..10 {
            sm.tick(t0 + ms(1_000_000));
            sm.failed(t0);
        }
        assert_eq!(sm.retry_in(t0), Some(ms(5000)));
        // A heartbeat after reopening resets the backoff.
        sm.tick(t0 + ms(1_000_000));
        sm.opened();
        sm.heartbeat(t0);
        sm.failed(t0);
        assert_eq!(sm.retry_in(t0), Some(ms(500)));
    }

    #[test]
    fn a_serial_port_is_tried_every_second() {
        let t0 = Instant::now();
        let mut sm = LinkStateMachine::new(DEFAULT_HEARTBEAT_TIMEOUT);
        sm.retry_like_serial();
        sm.open(true);
        sm.failed(t0);
        assert_eq!(sm.retry_in(t0), Some(ms(500)));
        for _ in 0..10 {
            sm.tick(t0 + ms(1_000_000));
            sm.failed(t0);
            assert_eq!(sm.retry_in(t0), Some(ms(1000)));
        }
    }

    #[test]
    fn a_finished_replay_does_not_reconnect() {
        let mut sm = LinkStateMachine::new(DEFAULT_HEARTBEAT_TIMEOUT);
        sm.open(false);
        sm.opened();
        sm.failed(Instant::now());
        assert_eq!(sm.state(), LinkState::Disconnected);
    }

    #[test]
    fn close_wins_over_late_events() {
        let t0 = Instant::now();
        let mut sm = LinkStateMachine::new(DEFAULT_HEARTBEAT_TIMEOUT);
        sm.open(true);
        sm.close();
        sm.failed(t0);
        sm.opened();
        assert_eq!(sm.state(), LinkState::Disconnected);
        assert_eq!(sm.tick(t0 + ms(10_000)), Transition::None);
    }
}
