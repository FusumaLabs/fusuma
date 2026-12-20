//! Bounded retries for a picture that the window surface could not accept.

use std::time::{Duration, Instant};

const RETRIES: u8 = 5;
const RETRY_DELAY: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PresentResult {
    Presented,
    Occluded,
    Timeout,
}

#[derive(Default)]
pub(crate) struct PresentRetry {
    due: Option<Instant>,
    pending: bool,
    hidden: bool,
    remaining: u8,
}

impl PresentRetry {
    /// A retry consumes the same bounded budget; a new frame or expose starts a new budget.
    pub(crate) fn record(
        &mut self,
        result: PresentResult,
        now: Instant,
        retry: bool,
        redrawn: bool,
    ) {
        if result == PresentResult::Presented {
            self.pending = false;
            self.remaining = 0;
            self.due = None;
            return;
        }
        if !retry || redrawn || !self.pending {
            self.pending = true;
            self.remaining = RETRIES;
        }
        self.due = if self.hidden || self.remaining == 0 {
            None
        } else {
            self.remaining -= 1;
            Some(now + RETRY_DELAY)
        };
    }

    /// The window no longer uses the GPU surface, so it must not keep a retry deadline.
    pub(crate) fn cancel(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn due(&self) -> Option<Instant> {
        self.due
    }

    /// Stop timers when hidden. When visible again, ask the OS for one redraw if a picture is pending.
    pub(crate) fn occluded(&mut self, hidden: bool) -> bool {
        self.hidden = hidden;
        if hidden {
            self.due = None;
        }
        !hidden && self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipped_first_frame_is_retried_without_an_app_wake() {
        for skipped in [PresentResult::Occluded, PresentResult::Timeout] {
            let start = Instant::now();
            let mut retry = PresentRetry::default();
            retry.record(skipped, start, false, false);
            let due = retry
                .due()
                .expect("skipped first picture needs a timed retry");
            assert_eq!(due, start + RETRY_DELAY);
            retry.record(PresentResult::Presented, due, true, false);
            assert_eq!(retry.due(), None);
            assert!(!retry.pending);
        }
    }

    #[test]
    fn repeated_skips_exhaust_retry_budget_and_wait_for_external_event() {
        for skipped in [PresentResult::Occluded, PresentResult::Timeout] {
            let mut now = Instant::now();
            let mut retry = PresentRetry::default();
            retry.record(skipped, now, false, false);
            for _ in 0..RETRIES {
                let due = retry.due().expect("bounded retry remains");
                assert_eq!(due, now + RETRY_DELAY);
                now = due;
                retry.record(skipped, now, true, false);
            }
            assert!(retry.pending);
            assert_eq!(retry.due(), None, "no permanent occluded wake loop");
            assert!(
                retry.occluded(false),
                "a visible event re-exposes a pending picture even without a prior hidden event"
            );
            retry.record(PresentResult::Presented, now, false, false);
            assert_eq!(retry.due(), None);
            assert!(!retry.pending);
        }
    }

    #[test]
    fn a_new_picture_gets_a_fresh_retry_budget() {
        let mut now = Instant::now();
        let mut retry = PresentRetry::default();
        retry.record(PresentResult::Timeout, now, false, false);
        for _ in 0..RETRIES {
            now = retry.due().unwrap();
            retry.record(PresentResult::Timeout, now, true, false);
        }
        assert_eq!(retry.due(), None);
        // A newly drawn picture is a new presentation, not an old retry.
        retry.record(PresentResult::Occluded, now, true, true);
        assert_eq!(retry.due(), Some(now + RETRY_DELAY));
        assert_eq!(retry.remaining, RETRIES - 1);
    }

    #[test]
    fn fallback_cancels_the_pending_gpu_retry() {
        let mut retry = PresentRetry::default();
        retry.record(PresentResult::Timeout, Instant::now(), false, false);
        assert!(retry.due().is_some());
        retry.cancel();
        assert_eq!(retry.due(), None);
        assert!(!retry.pending);
    }

    #[test]
    fn hiding_cancels_timer_and_showing_requests_one_redraw() {
        let now = Instant::now();
        let mut retry = PresentRetry::default();
        retry.record(PresentResult::Timeout, now, false, false);
        assert!(retry.due().is_some());
        assert!(!retry.occluded(true));
        assert_eq!(retry.due(), None);
        retry.record(PresentResult::Occluded, now, false, false);
        assert_eq!(retry.due(), None, "hidden windows do not poll");
        assert!(retry.occluded(false));
        retry.record(PresentResult::Presented, now, false, false);
        assert!(!retry.occluded(true));
        assert!(!retry.occluded(false), "no picture pending");
    }
}
