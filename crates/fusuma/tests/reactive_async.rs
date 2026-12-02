//! Work that takes time (`Task::perform`): the runner keeps the future, looks at it when its waker says so, and sends
//! the message it ends with. No runtime: every future here is made by hand or runs on a thread.
#![cfg(feature = "async")]
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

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
}

#[derive(Default)]
struct State {
    /// One for each number a test may ask for.
    remotes: Vec<Handle>,
    got: Vec<u32>,
    inbox: Inbox<String>,
    read: Option<String>,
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
            Msg::Got(n) => s.got.push(n),
            Msg::Read => s.read = s.inbox.take(),
        }
        Task::none()
    }

    fn view<'a>(_: &'a State, _: &Env) -> impl Children<Msg> + 'a {
        (text("loading"),)
    }

    fn perform(s: &State, id: u16) -> Work<Msg> {
        if id == 100 {
            let inbox = s.inbox.clone();
            return work(async move {
                inbox.put(blocking(|| String::from("a page")).await);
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
    let lifted: Task<Msg> = Task::<u8>::perform(7).lift::<Up, Msg>();
    assert_eq!(lifted, Task::perform(7));
}
