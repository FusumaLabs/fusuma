//! Work that takes time (`Task::perform`): the runner keeps the future, looks at it when its waker says so, and sends
//! the message it ends with. No runtime: every future here is made by hand or runs on a thread.
#![cfg(feature = "async")]
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Poll, Wake, Waker};

use fusuma::{
    App, Children, Env, Inbox, JOB_POLL_MS, JOBS, Program, Runner, Task, Work, blocking, text, work,
};

/// What a test holds of a piece of work: how often it was looked at, its waker, and the answer once there is one.
#[derive(Default)]
struct Remote {
    polls: u32,
    waker: Option<Waker>,
    answer: Option<u32>,
}

type Handle = Rc<RefCell<Remote>>;

/// Ends the work with `n` and wakes whoever waits for it.
fn answer(h: &Handle, n: u32) {
    let waker = {
        let mut r = h.borrow_mut();
        r.answer = Some(n);
        r.waker.clone()
    };
    waker.unwrap().wake();
}

/// The same, by a waker that is kept (as a future that is woken more than once does).
fn answer_and_keep_the_waker(h: &Handle, n: u32) {
    h.borrow_mut().answer = Some(n);
    h.borrow().waker.as_ref().unwrap().wake_by_ref();
}

struct Waiting(Handle);

impl Future for Waiting {
    type Output = Msg;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Msg> {
        let mut r = self.0.borrow_mut();
        r.polls += 1;
        r.waker = Some(cx.waker().clone());
        r.answer.map_or(Poll::Pending, |n| Poll::Ready(Msg::Got(n)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    /// Start the work called this.
    Load(u16),
    Got(u32),
    /// Work on a thread put its answer in the inbox.
    Read,
    /// Start the work called this in so many milliseconds.
    Later(u32, u16),
    Drop(u16),
    /// Drop it and start it again.
    Again(u16),
}

#[derive(Default)]
struct State {
    /// One for each number a test may ask for.
    remotes: Vec<Handle>,
    got: Vec<u32>,
    inbox: Inbox<String>,
    read: Option<String>,
    /// A test can hold a thread until the runner has polled its future.
    thread_gate: Option<Arc<Mutex<mpsc::Receiver<()>>>>,
}

struct Loader;

impl Program for Loader {
    type State = State;
    type Msg = Msg;

    fn init() -> State {
        State {
            remotes: (0..=JOBS).map(|_| Handle::default()).collect(),
            ..State::default()
        }
    }

    fn update(s: &mut State, m: Msg) -> Task<Msg> {
        match m {
            Msg::Load(id) => return Task::perform(id),
            Msg::Later(ms, id) => return Task::after(ms, Msg::Load(id)),
            Msg::Drop(id) => return Task::cancel(id),
            Msg::Again(id) => return Task::cancel(id).and(Task::perform(id)),
            Msg::Got(n) => s.got.push(n),
            Msg::Read => s.read = s.inbox.take(),
        }
        Task::none()
    }

    fn view<'a>(_: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        (text("loading"),)
    }

    fn perform(s: &State, id: u16) -> Work<Msg> {
        if id == 101 {
            // Asks to be looked at again while it is looked at, then ends.
            let mut first = true;
            return work(std::future::poll_fn(move |cx| {
                if std::mem::take(&mut first) {
                    cx.waker().wake_by_ref();
                    return Poll::Pending;
                }
                Poll::Ready(Msg::Got(101))
            }));
        }
        if id == 100 {
            let inbox = s.inbox.clone();
            let gate = s.thread_gate.clone();
            return work(async move {
                inbox.put(
                    blocking(move || {
                        if let Some(gate) = gate {
                            gate.lock().unwrap().recv().unwrap();
                        }
                        String::from("a page")
                    })
                    .await,
                );
                Msg::Read
            });
        }
        work(Waiting(Rc::clone(&s.remotes[usize::from(id)])))
    }
}

type App1 = Runner<Loader, 8, 4, 8>;

#[test]
fn work_is_started_by_a_task_and_its_message_comes_when_it_ends() {
    let mut app = App1::new(100, 100);
    assert_eq!(app.working(), 0);
    assert_eq!(app.deadline(), None, "nothing to wait for");
    app.send(Msg::Load(0));
    assert_eq!(app.working(), 1);
    let remote = Rc::clone(&app.state().remotes[0]);
    assert_eq!(
        remote.borrow().polls,
        0,
        "it is looked at on the clock, not in the message"
    );
    assert_eq!(
        app.deadline(),
        Some(JOB_POLL_MS),
        "a host is asked to come back while work goes on"
    );

    app.tick(JOB_POLL_MS);
    assert_eq!(remote.borrow().polls, 1);
    assert!(app.state().got.is_empty());
    // Not woken: not looked at again, however much time passes.
    for _ in 0..5 {
        app.tick(JOB_POLL_MS);
    }
    assert_eq!(
        remote.borrow().polls,
        1,
        "a future is polled only when its waker asked"
    );
    assert_eq!(app.working(), 1);

    answer(&remote, 42);
    assert!(app.state().got.is_empty(), "the answer waits for the clock");
    assert!(
        app.tick(JOB_POLL_MS),
        "a message was handled: a frame is wanted"
    );
    assert_eq!(app.state().got, [42]);
    assert_eq!(remote.borrow().polls, 2);
    assert_eq!(app.working(), 0);
    assert_eq!(app.deadline(), None, "and the host may sleep again");
    assert!(!app.lost().any());

    // The answer is a message like any other: the log has it, so a replay needs no work done.
    let log: Vec<Msg> = app.log().map(|(_, m)| m).collect();
    assert_eq!(log, [Msg::Load(0), Msg::Got(42)]);
}

#[test]
fn several_pieces_of_work_end_in_any_order_and_a_place_is_used_again() {
    let mut app = App1::new(100, 100);
    for id in 0..JOBS as u16 {
        app.send(Msg::Load(id));
    }
    assert_eq!(app.working(), JOBS);
    app.tick(1);
    let remotes = app.state().remotes.clone();
    answer_and_keep_the_waker(&remotes[2], 2);
    answer(&remotes[0], 0);
    app.tick(1);
    assert_eq!(app.state().got, [0, 2]);
    assert_eq!(app.working(), JOBS - 2);
    assert_eq!(remotes[1].borrow().polls, 1, "the others were left alone");
    // Room again for the one that did not fit before.
    app.send(Msg::Load(JOBS as u16));
    assert_eq!(app.working(), JOBS - 1);
    app.tick(1);
    answer(&remotes[JOBS], 9);
    answer(&remotes[1], 1);
    answer(&remotes[3], 3);
    app.tick(1);
    // Those that end in the same tick come in the order of their places: the new one has the first place.
    assert_eq!(app.state().got, [0, 2, 9, 1, 3]);
    assert_eq!(app.working(), 0);
    assert!(!app.lost().any());
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "work was not started")]
fn work_past_the_places_there_are_is_loud_in_a_debug_build() {
    let mut app = App1::new(100, 100);
    for id in 0..=JOBS as u16 {
        app.send(Msg::Load(id));
    }
}

#[cfg(not(debug_assertions))]
#[test]
fn work_past_the_places_there_are_is_counted_in_a_release_build() {
    let mut app = App1::new(100, 100);
    for id in 0..=JOBS as u16 {
        app.send(Msg::Load(id));
    }
    assert_eq!(app.working(), JOBS);
    assert_eq!(app.lost().jobs, 1);
    assert!(app.lost().any());
}

#[test]
fn work_on_a_thread_leaves_a_big_answer_in_an_inbox_and_says_so() {
    let mut app = App1::new(100, 100);
    app.send(Msg::Load(100));
    let mut ticks = 0;
    while app.state().read.is_none() {
        assert!(ticks < 5000, "the thread's answer never came");
        assert_eq!(app.deadline(), Some(JOB_POLL_MS));
        std::thread::sleep(std::time::Duration::from_millis(1));
        app.tick(1);
        ticks += 1;
    }
    assert_eq!(app.state().read.as_deref(), Some("a page"));
    assert_eq!(app.state().inbox.take(), None, "taken out, not copied");
    assert_eq!(app.working(), 0);
}

#[test]
fn an_inbox_is_one_place_however_many_hold_it() {
    let a = Inbox::new();
    let b = a.clone();
    assert_eq!(a.take(), None::<u8>);
    b.put(1);
    b.put(2);
    assert_eq!(a.take(), Some(2), "the last one put");
    assert_eq!(b.take(), None);
}

#[test]
fn a_component_s_work_is_asked_of_the_program_that_holds_it() {
    struct Up;
    impl fusuma::Lift<u8, Msg> for Up {
        fn lift(_: u8) -> Msg {
            Msg::Read
        }
    }
    let lifted: Task<Msg> = Task::<u8>::perform(7)
        .and(Task::cancel(8))
        .lift::<Up, Msg>();
    assert_eq!(lifted, Task::perform(7).and(Task::cancel(8)));
}

/// A host that counts how often it was woken.
#[derive(Default)]
struct Bell(AtomicU32);

impl Wake for Bell {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl Bell {
    fn rung(&self) -> u32 {
        self.0.swap(0, Ordering::SeqCst)
    }
}

#[test]
fn a_host_that_can_be_woken_is_and_is_not_asked_back_on_the_clock() {
    let (release, gate) = mpsc::channel();
    let mut initial = Loader::init();
    initial.thread_gate = Some(Arc::new(Mutex::new(gate)));
    let mut app = App1::with_state(initial, 100, 100);
    let bell = Arc::new(Bell::default());
    app.waker(Waker::from(Arc::clone(&bell)));
    assert_eq!(bell.rung(), 0);
    app.send(Msg::Load(0));
    assert_eq!(
        bell.rung(),
        1,
        "work was started outside a frame: the host comes to look"
    );
    assert_eq!(
        app.deadline(),
        None,
        "the waker reaches the host, so the clock is not needed"
    );
    app.tick(1);
    let remote = Rc::clone(&app.state().remotes[0]);
    assert_eq!(remote.borrow().polls, 1);
    assert_eq!(bell.rung(), 0);
    answer(&remote, 5);
    assert_eq!(bell.rung(), 1, "the answer wakes the host");
    app.tick(1);
    assert_eq!(app.state().got, [5]);

    // From a thread too.
    app.send(Msg::Load(100));
    bell.rung();
    app.tick(1);
    assert_eq!(app.working(), 1, "the blocked future has been polled");
    assert_eq!(bell.rung(), 0, "the worker has not been released");
    release.send(()).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while bell.rung() == 0 {
        assert!(
            std::time::Instant::now() < until,
            "the thread never woke the host"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    app.tick(1);
    assert_eq!(app.state().read.as_deref(), Some("a page"));
}

#[test]
fn work_started_before_the_host_gave_its_waker_is_still_looked_at_on_the_clock() {
    let mut app = App1::new(100, 100);
    app.send(Msg::Load(0));
    app.waker(Waker::from(Arc::new(Bell::default())));
    assert_eq!(app.deadline(), Some(JOB_POLL_MS));
    app.send(Msg::Load(1));
    assert_eq!(
        app.deadline(),
        Some(JOB_POLL_MS),
        "the first still cannot reach the host"
    );
    app.tick(1);
    answer(&Rc::clone(&app.state().remotes[0]), 1);
    app.tick(1);
    assert_eq!(app.deadline(), None);
}

#[test]
fn work_a_message_of_this_tick_started_is_looked_at_in_this_tick() {
    // With a host that sleeps until it is woken there may be no next tick.
    let mut app = App1::new(100, 100);
    app.waker(Waker::from(Arc::new(Bell::default())));
    app.send(Msg::Later(10, 0));
    app.tick(10);
    assert_eq!(app.working(), 1);
    assert_eq!(app.state().remotes[0].borrow().polls, 1);
}

#[test]
fn work_that_asks_to_be_looked_at_again_while_it_is_looked_at_keeps_frames_coming() {
    // Settled: the view was made, so only the work can ask for a frame.
    let mut app = App1::new(100, 100);
    let mut r = sumie::Embedded::new(sumie::Frame::new(100, 100, vec![0u16; 10_000]).unwrap());
    app.tick(1);
    app.frame(&mut r).unwrap();
    assert!(!app.tick(1));
    app.send(Msg::Load(101));
    app.frame(&mut r).unwrap();
    assert!(app.tick(1), "it woke itself: the next tick has to come");
    assert!(app.state().got.is_empty());
    app.tick(1);
    assert_eq!(app.state().got, [101]);
}

#[test]
fn work_that_is_cancelled_is_dropped_and_its_message_never_comes() {
    let mut app = App1::new(100, 100);
    app.send(Msg::Load(0));
    app.send(Msg::Load(1));
    app.tick(1);
    let remotes = app.state().remotes.clone();
    assert_eq!(
        Rc::strong_count(&remotes[0]),
        3,
        "the state, the future and this test hold it"
    );
    app.send(Msg::Drop(0));
    assert_eq!(app.working(), 1, "only the one called 0 went");
    assert_eq!(Rc::strong_count(&remotes[0]), 2, "the future was dropped");
    // Its waker is still good to call, and does nothing.
    answer(&remotes[0], 7);
    answer(&remotes[1], 8);
    app.tick(1);
    assert_eq!(app.state().got, [8]);
    // Nothing called that: nothing happens.
    app.send(Msg::Drop(3));
    assert!(!app.lost().any());

    // Dropped and started again: one piece of work, looked at from the start.
    app.send(Msg::Load(2));
    app.tick(1);
    app.send(Msg::Again(2));
    assert_eq!(app.working(), 1);
    app.tick(1);
    assert_eq!(remotes[2].borrow().polls, 2);
    answer(&remotes[2], 9);
    app.tick(1);
    assert_eq!(app.state().got, [8, 9]);
}

/// The session of a log, to the end: the same messages through `update`, the answers the inbox gave back.
#[test]
fn a_session_with_loads_replays_from_its_log_and_its_takes() {
    let mut app = Runner::<Loader, 8, 4, 16>::with_state(
        State {
            inbox: Inbox::recording(),
            ..Loader::init()
        },
        100,
        100,
    );
    app.send(Msg::Load(100));
    let mut ticks = 0;
    while app.state().read.is_none() {
        assert!(ticks < 5000, "the thread's answer never came");
        std::thread::sleep(std::time::Duration::from_millis(1));
        app.tick(1);
        ticks += 1;
    }
    // A take that finds nothing is part of the session too.
    app.send(Msg::Read);
    assert_eq!(app.state().read, None);
    app.send(Msg::Got(7));
    let log: Vec<Msg> = app.log().map(|(_, m)| m).collect();
    assert_eq!(log, [Msg::Load(100), Msg::Read, Msg::Read, Msg::Got(7)]);
    let takes = app.state().inbox.takes();
    assert_eq!(takes, [Some(String::from("a page")), None]);

    // No work is done on the way: a fresh state, an inbox that gives the takes back, and nothing is put in it.
    let fresh = State {
        inbox: Inbox::replaying(takes),
        ..Loader::init()
    };
    fresh.inbox.put(String::from("not this"));
    let replayed = Runner::<Loader, 8, 4, 16>::replay(fresh, log.clone());
    assert_eq!(replayed.got, [7]);
    assert_eq!(
        replayed.read, None,
        "the last Read found nothing, as it did"
    );
    let mid = Runner::<Loader, 8, 4, 16>::replay(
        State {
            inbox: Inbox::replaying([Some(String::from("a page"))]),
            ..Loader::init()
        },
        log[..2].iter().copied(),
    );
    assert_eq!(mid.read.as_deref(), Some("a page"));
    // Without the takes, the replay is not the session.
    let bare = Runner::<Loader, 8, 4, 16>::replay(Loader::init(), log);
    assert_eq!(bare.read, None);
}

#[test]
fn an_inbox_is_live_unless_it_records_or_replays() {
    let live = Inbox::new();
    live.put(1);
    assert_eq!(live.take(), Some(1));
    assert!(live.takes().is_empty(), "a live inbox keeps nothing");
    let rec = Inbox::recording();
    rec.put(1);
    rec.put(2);
    assert_eq!((rec.take(), rec.take()), (Some(2), None));
    assert_eq!(rec.takes(), [Some(2), None]);
    let rep = Inbox::replaying([Some(5), None, Some(6)]);
    rep.put(9);
    assert_eq!(
        (rep.take(), rep.take(), rep.take(), rep.take()),
        (Some(5), None, Some(6), None)
    );
    assert!(rep.takes().is_empty());
}
