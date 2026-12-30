//! Bounded scheduling of the production editor transport's atomic state.

#[cfg(test)]
#[path = "../../../../crates/fusuma-platform-desktop/src/editor_bridge/atomic_state.rs"]
mod atomic_state;

// Compile the actual asynchronous job implementation with modeled atomics,
// mutexes and thread scheduling. `Wake` requires std's Arc, which remains a
// real ref-counted container; Shuttle schedules the synchronization inside it.
#[cfg(test)]
extern crate alloc;

#[cfg(test)]
mod work_sync {
    pub(super) use shuttle::sync::atomic::AtomicBool;
    pub(super) use shuttle::sync::{Mutex, MutexGuard};
    pub(super) use shuttle::thread::spawn;
}

#[cfg(test)]
#[allow(
    dead_code,
    reason = "the production module also exposes unrelated APIs"
)]
#[path = "../../../../crates/fusuma/src/reactive/work.rs"]
mod work;

#[cfg(test)]
mod work_tests;

#[cfg(test)]
mod tests {
    use super::atomic_state::{self as state, AtomicState};
    use core::sync::atomic::Ordering;
    use shuttle::sync::Arc;
    use shuttle::sync::atomic::AtomicU8;
    use shuttle::thread;

    impl AtomicState for AtomicU8 {
        fn load(&self, order: Ordering) -> u8 {
            self.load(order)
        }
        fn cas(
            &self,
            current: u8,
            next: u8,
            success: Ordering,
            failure: Ordering,
        ) -> Result<u8, u8> {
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

    #[test]
    fn close_races_queued_start_and_finish() {
        shuttle::check_random(
            || {
                let admission = Arc::new(AtomicU8::new(state::SESSION_IDLE));
                assert!(state::queue(&*admission));
                let worker = admission.clone();
                let started = thread::spawn(move || {
                    let started = state::start(&*worker);
                    if started {
                        state::finish(&*worker);
                    }
                    started
                });
                state::close(&*admission);
                let _ = started.join().unwrap();
                assert!(state::settled(&*admission));
                assert!(!state::is_open(&*admission));
                assert!(!state::queue(&*admission));
                assert!(!state::start(&*admission));
            },
            1000,
        );
    }

    #[test]
    fn cancel_and_start_have_exactly_one_winner() {
        shuttle::check_random(
            || {
                let request = Arc::new(AtomicU8::new(state::QUEUED));
                let worker = request.clone();
                let started = thread::spawn(move || state::start_request(&*worker));
                let cancelled = state::cancel_request(&*request);
                assert_ne!(cancelled, started.join().unwrap());
                assert_eq!(state::cancel_request(&*request), cancelled);
            },
            1000,
        );
    }

    #[test]
    fn close_and_cancel_race_the_actual_two_stage_start() {
        shuttle::check_random(
            || {
                let session = Arc::new(AtomicU8::new(state::SESSION_IDLE));
                let request = Arc::new(AtomicU8::new(state::QUEUED));
                assert!(state::queue(&*session));
                let worker_session = session.clone();
                let worker_request = request.clone();
                let worker = thread::spawn(move || {
                    if !state::start(&*worker_session) {
                        return false;
                    }
                    let started = state::start_request(&*worker_request);
                    state::finish(&*worker_session);
                    started
                });
                let cancelled = state::cancel_request(&*request);
                state::close(&*session);
                let executed = worker.join().unwrap();
                assert!(!(cancelled && executed));
                assert!(state::settled(&*session));
                assert!(!state::queue(&*session));
            },
            1000,
        );
    }

    #[test]
    fn old_cancel_races_replacement_session_start() {
        shuttle::check_random_with_seed(
            || {
                // The old request was queued when its session closed. The new
                // request has a distinct state, as a fresh Envelope does.
                let old_session = Arc::new(AtomicU8::new(state::SESSION_IDLE));
                let old_request = Arc::new(AtomicU8::new(state::QUEUED));
                assert!(state::queue(&*old_session));
                state::close(&*old_session);
                assert!(state::settled(&*old_session));
                assert!(!state::start(&*old_session));

                let new_session = Arc::new(AtomicU8::new(state::SESSION_IDLE));
                let new_request = Arc::new(AtomicU8::new(state::QUEUED));
                assert!(state::queue(&*new_session));
                let worker_session = new_session.clone();
                let worker_request = new_request.clone();
                let worker = thread::spawn(move || {
                    assert!(state::start(&*worker_session));
                    let started = state::start_request(&*worker_request);
                    state::finish(&*worker_session);
                    started
                });
                assert!(state::cancel_request(&*old_request));
                assert!(worker.join().unwrap());
                assert!(!state::start_request(&*old_request));
                assert!(!state::cancel_request(&*new_request));
                assert!(state::is_open(&*new_session));
                assert!(state::queue(&*new_session));
                state::unqueue(&*new_session);
                assert!(state::settled(&*old_session));
            },
            7,
            1000,
        );
    }

    #[test]
    fn close_races_failed_enqueue_rollback() {
        shuttle::check_random(
            || {
                let admission = Arc::new(AtomicU8::new(state::SESSION_IDLE));
                assert!(state::queue(&*admission));
                let sender = admission.clone();
                let rollback = thread::spawn(move || state::unqueue(&*sender));
                state::close(&*admission);
                rollback.join().unwrap();
                assert!(state::settled(&*admission));
                assert!(!state::queue(&*admission));
            },
            1000,
        );
    }
}
