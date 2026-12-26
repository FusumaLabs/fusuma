//! Schedule the real `Jobs`, `Flag`, and `blocking` implementation.

use super::work::{self, Jobs};
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use shuttle::sync::atomic::{AtomicUsize, Ordering};
use shuttle::sync::{Condvar, Mutex};
use shuttle::thread;
use std::sync::Arc;
use std::task::Wake;

#[derive(Default)]
struct Bell {
    calls: Mutex<usize>,
    changed: Condvar,
}

impl Wake for Bell {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        *self.calls.lock().unwrap() += 1;
        self.changed.notify_all();
    }
}

impl Bell {
    fn count(&self) -> usize {
        *self.calls.lock().unwrap()
    }

    fn wait(&self) {
        let mut calls = self.calls.lock().unwrap();
        while *calls == 0 {
            calls = self.changed.wait(calls).unwrap();
        }
    }
}

#[derive(Default)]
struct PendingState {
    value: Option<u32>,
    waker: Option<Waker>,
}

struct Pending(Arc<Mutex<PendingState>>);

impl Future for Pending {
    type Output = u32;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> {
        let mut shared = self.0.lock().unwrap();
        if let Some(value) = shared.value.take() {
            Poll::Ready(value)
        } else {
            shared.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[test]
fn real_jobs_wake_races_poll_without_losing_or_duplicating_completion() {
    shuttle::check_random_with_seed(
        || {
            let host = Arc::new(Bell::default());
            let state = Arc::new(Mutex::new(PendingState::default()));
            let mut jobs = Jobs::new();
            jobs.set_host(Waker::from(host.clone()));
            assert!(jobs.start(4, work::work(Pending(state.clone()))));
            assert_eq!(host.count(), 1); // start notifies host
            assert!(jobs.any_woken());
            let mut answers = Vec::new();
            jobs.poll(|value| answers.push(value));
            assert!(!jobs.any_woken());
            let producer = thread::spawn(move || {
                let waker = {
                    let mut shared = state.lock().unwrap();
                    shared.value = Some(42);
                    shared.waker.take().unwrap()
                };
                waker.wake();
            });
            // May race before the wake, after it, or during its publication.
            jobs.poll(|value| answers.push(value));
            producer.join().unwrap();
            jobs.poll(|value| answers.push(value));
            jobs.poll(|value| answers.push(value));
            assert_eq!(answers, [42]);
            assert_eq!(jobs.len(), 0);
            assert_eq!(host.count(), 2);
        },
        7,
        1000,
    );
}

#[test]
fn cancelled_real_job_ignores_late_wake_and_never_delivers() {
    shuttle::check_random_with_seed(
        || {
            let host = Arc::new(Bell::default());
            let state = Arc::new(Mutex::new(PendingState::default()));
            let mut jobs = Jobs::new();
            jobs.set_host(Waker::from(host.clone()));
            assert!(jobs.start(7, work::work(Pending(state.clone()))));
            jobs.poll(|_| panic!("pending work cannot complete"));
            let waker = state.lock().unwrap().waker.take().unwrap();
            let late = thread::spawn(move || waker.wake());
            jobs.cancel(7);
            late.join().unwrap();
            jobs.poll(|_| panic!("cancelled work cannot complete"));
            assert_eq!(jobs.len(), 0);
            assert!(!jobs.any_woken());
            assert_eq!(host.count(), 2); // late host wake is allowed
        },
        7,
        1000,
    );
}

#[test]
fn real_blocking_publication_wakes_latest_registered_waker() {
    shuttle::check_random_with_seed(
        || {
            let gate = Arc::new((Mutex::new(false), Condvar::new()));
            let worker_gate = gate.clone();
            let mut future = Box::pin(work::blocking(move || {
                let (lock, cond) = &*worker_gate;
                let mut go = lock.lock().unwrap();
                while !*go {
                    go = cond.wait(go).unwrap();
                }
                42
            }));
            let first = Arc::new(Bell::default());
            let last = Arc::new(Bell::default());
            let first_waker = Waker::from(first.clone());
            let last_waker = Waker::from(last.clone());
            assert_eq!(
                future.as_mut().poll(&mut Context::from_waker(&first_waker)),
                Poll::Pending
            );
            assert_eq!(
                future.as_mut().poll(&mut Context::from_waker(&last_waker)),
                Poll::Pending
            );
            {
                let (lock, cond) = &*gate;
                *lock.lock().unwrap() = true;
                cond.notify_one();
            }
            last.wait();
            assert_eq!(first.count(), 0);
            assert_eq!(last.count(), 1);
            assert_eq!(
                future.as_mut().poll(&mut Context::from_waker(&last_waker)),
                Poll::Ready(42)
            );
        },
        7,
        1000,
    );
}

#[test]
fn real_blocking_publication_races_initial_poll() {
    shuttle::check_random_with_seed(
        || {
            let published = Arc::new(AtomicUsize::new(0));
            let worker = published.clone();
            let mut future = Box::pin(work::blocking(move || {
                worker.store(1, Ordering::Release);
                13
            }));
            let bell = Arc::new(Bell::default());
            let waker = Waker::from(bell.clone());
            let mut cx = Context::from_waker(&waker);
            match future.as_mut().poll(&mut cx) {
                Poll::Ready(value) => assert_eq!(value, 13),
                Poll::Pending => {
                    bell.wait();
                    assert_eq!(future.as_mut().poll(&mut cx), Poll::Ready(13));
                }
            }
            assert_eq!(published.load(Ordering::Acquire), 1);
        },
        7,
        1000,
    );
}
