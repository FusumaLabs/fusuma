//! Shared editor transport CAS operations. The hosted Shuttle harness includes
//! this exact module and substitutes only the atomic implementation.
use core::sync::atomic::Ordering;

pub(crate) const QUEUED: u8 = 0;
pub(crate) const RUNNING: u8 = 1;
pub(crate) const CANCELLED: u8 = 2;
pub(crate) const SESSION_IDLE: u8 = 0;
const SESSION_QUEUED: u8 = 1;
const SESSION_RUNNING: u8 = 2;
const SESSION_CLOSED: u8 = 3;
const SESSION_CLOSING: u8 = 4;

pub(crate) trait AtomicState {
    fn load(&self, order: Ordering) -> u8;
    fn cas(&self, current: u8, next: u8, success: Ordering, failure: Ordering) -> Result<u8, u8>;
    fn cas_weak(
        &self,
        current: u8,
        next: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8>;
}

impl AtomicState for std::sync::atomic::AtomicU8 {
    fn load(&self, order: Ordering) -> u8 {
        self.load(order)
    }
    fn cas(&self, current: u8, next: u8, success: Ordering, failure: Ordering) -> Result<u8, u8> {
        self.compare_exchange(current, next, success, failure)
    }
    fn cas_weak(
        &self,
        current: u8,
        next: u8,
        success: Ordering,
        failure: Ordering,
    ) -> Result<u8, u8> {
        self.compare_exchange_weak(current, next, success, failure)
    }
}

pub(crate) fn close(a: &impl AtomicState) {
    let mut state = a.load(Ordering::Acquire);
    loop {
        let next = match state {
            SESSION_IDLE | SESSION_QUEUED => SESSION_CLOSED,
            SESSION_RUNNING => SESSION_CLOSING,
            _ => return,
        };
        match a.cas_weak(state, next, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return,
            Err(actual) => state = actual,
        }
    }
}
pub(crate) fn settled(a: &impl AtomicState) -> bool {
    a.load(Ordering::Acquire) == SESSION_CLOSED
}
pub(crate) fn is_open(a: &impl AtomicState) -> bool {
    matches!(
        a.load(Ordering::Acquire),
        SESSION_IDLE | SESSION_QUEUED | SESSION_RUNNING
    )
}
pub(crate) fn queue(a: &impl AtomicState) -> bool {
    a.cas(
        SESSION_IDLE,
        SESSION_QUEUED,
        Ordering::AcqRel,
        Ordering::Acquire,
    )
    .is_ok()
}
pub(crate) fn start(a: &impl AtomicState) -> bool {
    a.cas(
        SESSION_QUEUED,
        SESSION_RUNNING,
        Ordering::AcqRel,
        Ordering::Acquire,
    )
    .is_ok()
}
pub(crate) fn unqueue(a: &impl AtomicState) {
    let _ = a.cas(
        SESSION_QUEUED,
        SESSION_IDLE,
        Ordering::AcqRel,
        Ordering::Acquire,
    );
}
pub(crate) fn finish(a: &impl AtomicState) {
    if a.cas(
        SESSION_RUNNING,
        SESSION_IDLE,
        Ordering::AcqRel,
        Ordering::Acquire,
    )
    .is_err()
    {
        let _ = a.cas(
            SESSION_CLOSING,
            SESSION_CLOSED,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
}
/// True if cancelled before starting (including an already-cancelled request).
pub(crate) fn cancel_request(a: &impl AtomicState) -> bool {
    matches!(
        a.cas(QUEUED, CANCELLED, Ordering::AcqRel, Ordering::Acquire),
        Ok(_) | Err(CANCELLED)
    )
}
pub(crate) fn start_request(a: &impl AtomicState) -> bool {
    a.cas(QUEUED, RUNNING, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU8;

    #[test]
    fn std_admission_and_request_preserve_transitions() {
        let session = AtomicU8::new(SESSION_IDLE);
        assert!(is_open(&session));
        assert!(queue(&session));
        assert!(!queue(&session));
        assert!(start(&session));
        close(&session);
        assert!(!settled(&session));
        assert!(!is_open(&session));
        finish(&session);
        assert!(settled(&session));
        assert!(!queue(&session));

        let rollback = AtomicU8::new(SESSION_IDLE);
        assert!(queue(&rollback));
        unqueue(&rollback);
        assert!(queue(&rollback));
        close(&rollback);
        unqueue(&rollback);
        assert!(settled(&rollback));

        let request = AtomicU8::new(QUEUED);
        assert!(cancel_request(&request));
        assert!(cancel_request(&request));
        assert!(!start_request(&request));
        let running = AtomicU8::new(QUEUED);
        assert!(start_request(&running));
        assert!(!cancel_request(&running));
    }
}
