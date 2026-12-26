//! Work that takes time: a request to a server, a file read, a long sum. `update` cannot wait for it (the screen would
//! stand still), so it returns [`Task::perform`](super::Task::perform) with a number, the program's
//! [`perform`](super::Program::perform) makes the future for that number, and the runner keeps it and sends the message
//! it ends with. No async runtime is linked: the runner looks at a future again when the future's waker says so, on the
//! app's own clock, so a future from the browser (a `JsFuture`), one over a thread ([`blocking`]) or one a runtime of
//! the app's own fills all work.
//!
//! A message is small and `Copy`, so an answer that is neither (the text of a page, a list of rows) does not ride in
//! it: the future puts it in an [`Inbox`] the state holds and ends with a message that says "it is there".

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::future::Future;
use core::pin::Pin;
use core::sync::atomic::Ordering;
use core::task::{Context, Poll, Waker};

use super::work_sync::{AtomicBool, Mutex, MutexGuard};

/// How many pieces of work can be going on at once.
pub const JOBS: usize = 4;

/// How often, in milliseconds, a runner with work going on asks to be woken to look whether any of it is done, on a host
/// that gave it no way to wake its loop (`App::waker`).
pub const JOB_POLL_MS: u32 = 16;

/// A piece of work: a future that ends with a message.
pub type Work<M> = Pin<Box<dyn Future<Output = M>>>;

/// `future` as a piece of work (see [`Program::perform`](super::Program::perform)).
///
/// A [`Program`](crate::Program) hands it to `Program::perform`; the runner polls it on the app's clock and sends its answer to `update`.
///
/// # Example
///
/// ```
/// use fusuma::work;
/// // Work is any future that ends with a message.
/// let _job = work(async { "done" });
/// ```
pub fn work<M>(future: impl Future<Output = M> + 'static) -> Work<M> {
    Box::pin(future)
}

/// A place for one answer that is too big for a message. The state holds it, the future gets a clone
/// ([`Clone`] is the same place, not a copy), puts the answer in and ends with a small message; `update` takes it out.
///
/// The log holds messages, not what was in an inbox when one of them was handled, so a session that loaded things does
/// not replay from its log alone. An inbox made with [`recording`](Self::recording) keeps every take
/// ([`takes`](Self::takes)), and one made with [`replaying`](Self::replaying) from those gives them back in order, whatever
/// is put in it: the same messages through `update` then lead to the same state, with no work done.
#[derive(Debug)]
pub struct Inbox<T>(Arc<Mutex<Place<T>>>);

#[derive(Debug)]
struct Place<T> {
    value: Option<T>,
    mode: Mode<T>,
}

#[derive(Debug)]
enum Mode<T> {
    Live,
    /// Keeps what each take gave (a take that found nothing too: `update` may take whenever it likes), copied by `copy`.
    Record {
        takes: Vec<Option<T>>,
        copy: fn(&T) -> T,
    },
    /// Gives these back, one for each take.
    Replay(VecDeque<Option<T>>),
}

impl<T> Inbox<T> {
    /// An empty place.
    #[must_use]
    pub fn new() -> Self {
        Self::of(Mode::Live)
    }

    fn of(mode: Mode<T>) -> Self {
        Self(Arc::new(Mutex::new(Place { value: None, mode })))
    }

    /// An empty place that keeps every take, for a session that is to be replayed (see [`takes`](Self::takes)). The
    /// answers are kept as long as the inbox lives: for a test, a bug report or a short session, not for ever.
    #[must_use]
    pub fn recording() -> Self
    where
        T: Clone,
    {
        Self::of(Mode::Record {
            takes: Vec::new(),
            copy: T::clone,
        })
    }

    /// A place that gives back `takes` (what [`takes`](Self::takes) returned), one for each [`take`](Self::take), and
    /// leaves out what is put in it.
    #[must_use]
    pub fn replaying(takes: impl IntoIterator<Item = Option<T>>) -> Self {
        Self::of(Mode::Replay(takes.into_iter().collect()))
    }

    /// Every take so far, in order, with what it gave (`None` for a take that found nothing); empty unless the inbox
    /// was made by [`recording`](Self::recording).
    #[must_use]
    pub fn takes(&self) -> Vec<Option<T>> {
        match &self.lock().mode {
            Mode::Record { takes, copy } => takes.iter().map(|t| t.as_ref().map(copy)).collect(),
            _ => Vec::new(),
        }
    }

    /// Puts `value` in, over what was there.
    pub fn put(&self, value: T) {
        self.lock().value = Some(value);
    }

    /// Takes out what is there, if anything.
    #[must_use]
    pub fn take(&self) -> Option<T> {
        let mut place = self.lock();
        let place = &mut *place;
        match &mut place.mode {
            Mode::Live => place.value.take(),
            Mode::Record { takes, copy } => {
                let got = place.value.take();
                takes.push(got.as_ref().map(*copy));
                got
            }
            Mode::Replay(left) => left.pop_front().flatten(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Place<T>> {
        // Whoever panicked with the lock held left a whole value or none: both are fine to read.
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl<T> Clone for Inbox<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Default for Inbox<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// What a thread and the future that waits for it share.
#[cfg(not(target_arch = "wasm32"))]
struct Shared<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// The future of [`blocking`].
#[cfg(not(target_arch = "wasm32"))]
struct Blocking<T>(Arc<Mutex<Shared<T>>>);

#[cfg(not(target_arch = "wasm32"))]
impl<T> Future for Blocking<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut shared = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match shared.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                shared.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// Runs `f` on a thread of its own and is done when `f` is: for work that blocks (a request with a blocking client, a
/// file) in an app with no async runtime. If `f` panics the future never ends. Not in a browser, which has no threads
/// to give.
///
/// The thread starts at once; the future is ready when it is done, and wakes the app's runner from the thread.
///
/// # Example
///
/// ```
/// use fusuma::blocking;
/// use std::future::Future;
/// use std::pin::pin;
/// use std::sync::Arc;
/// use std::task::{Context, Poll, Wake, Waker};
///
/// struct Nobody;
/// impl Wake for Nobody {
///     fn wake(self: Arc<Self>) {}
/// }
///
/// let waker = Waker::from(Arc::new(Nobody));
/// let mut cx = Context::from_waker(&waker);
/// let mut future = pin!(blocking(|| 6 * 7));
/// let answer = loop {
///     if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
///         break value;
///     }
///     std::thread::yield_now();
/// };
/// assert_eq!(answer, 42);
/// ```
#[cfg(not(target_arch = "wasm32"))]
pub fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = T> + 'static {
    let shared = Arc::new(Mutex::new(Shared {
        value: None,
        waker: None,
    }));
    let theirs = Arc::clone(&shared);
    super::work_sync::spawn(move || {
        let value = f();
        let waker = {
            let mut shared = theirs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            shared.value = Some(value);
            shared.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    });
    Blocking(shared)
}

/// Says "look at me again": set by the future's waker, from any thread.
struct Flag {
    woken: AtomicBool,
    /// Wakes the host's loop, where the host gave a way to (see `App::waker`).
    host: Option<Waker>,
}

impl alloc::task::Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.woken.store(true, Ordering::Release);
        if let Some(host) = &self.host {
            host.wake_by_ref();
        }
    }
}

struct Job<M> {
    /// The number the program calls it.
    id: u16,
    work: Work<M>,
    woken: Arc<Flag>,
}

/// The work a runner has going on.
pub(crate) struct Jobs<M> {
    list: [Option<Job<M>>; JOBS],
    host: Option<Waker>,
}

impl<M> core::fmt::Debug for Jobs<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Jobs({} going on)", self.len())
    }
}

impl<M> Jobs<M> {
    pub(crate) const fn new() -> Self {
        Self {
            list: [const { None }; JOBS],
            host: None,
        }
    }

    /// How many are going on.
    pub(crate) fn len(&self) -> usize {
        self.list.iter().flatten().count()
    }

    /// The host can be woken by `waker`: work started from now on wakes it, so nothing has to look on the clock.
    pub(crate) fn set_host(&mut self, waker: Waker) {
        self.host = Some(waker);
    }

    /// Whether the clock has to be asked to come back: there is work whose waker cannot reach the host.
    pub(crate) fn needs_clock(&self) -> bool {
        self.list.iter().flatten().any(|j| j.woken.host.is_none())
    }

    /// Whether any work asked to be looked at and was not yet.
    pub(crate) fn any_woken(&self) -> bool {
        self.list
            .iter()
            .flatten()
            .any(|j| j.woken.woken.load(Ordering::Acquire))
    }

    /// Takes `work` on under the number `id`; false when there is no room, and the work is dropped.
    pub(crate) fn start(&mut self, id: u16, work: Work<M>) -> bool {
        let Some(slot) = self.list.iter_mut().find(|j| j.is_none()) else {
            return false;
        };
        *slot = Some(Job {
            id,
            work,
            // Looked at once to start it.
            woken: Arc::new(Flag {
                woken: AtomicBool::new(true),
                host: self.host.clone(),
            }),
        });
        // Whoever started it may not be in a frame (a message sent from outside): the host comes to look.
        if let Some(host) = &self.host {
            host.wake_by_ref();
        }
        true
    }

    /// Drops the work called `id` where it stands: its message never comes.
    pub(crate) fn cancel(&mut self, id: u16) {
        for slot in &mut self.list {
            if slot.as_ref().is_some_and(|j| j.id == id) {
                *slot = None;
            }
        }
    }

    /// Looks at each piece of work that asked for it, and gives `done` the message of each that ended.
    pub(crate) fn poll(&mut self, mut done: impl FnMut(M)) {
        for slot in &mut self.list {
            let Some(job) = slot else { continue };
            if !job.woken.woken.swap(false, Ordering::AcqRel) {
                continue;
            }
            let waker = Waker::from(Arc::clone(&job.woken));
            if let Poll::Ready(m) = job.work.as_mut().poll(&mut Context::from_waker(&waker)) {
                *slot = None;
                done(m);
            }
        }
    }
}
