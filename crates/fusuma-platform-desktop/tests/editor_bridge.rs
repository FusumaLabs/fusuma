//! Integration tests for the hosted editor request and cancellation bridge.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::task::{Wake, Waker};

use fusuma::{
    App, EditorGuard, EditorState, Key, NodeId, Pointer, Shell,
    render::{Rect, Renderer},
};
use fusuma_platform_desktop::editor_bridge::{self, Request, Response, SubmitError};

#[derive(Default)]
struct WakeCounter(AtomicUsize);
impl Wake for WakeCounter {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

struct Editor {
    text: String,
    preedit: String,
    preedit_selection: (usize, usize),
    owner: NodeId,
    epoch: u64,
    generation: u64,
    selection: (usize, usize),
    // Deliberately disable the app's own guard in the bridge-isolation test.
    check_guard: bool,
}
impl Editor {
    fn matches(&self, guard: EditorGuard<'_>) -> bool {
        !self.check_guard
            || (guard.owner == self.owner
                && guard.epoch == self.epoch
                && guard.generation == self.generation
                && guard.text == self.text
                && guard.preedit == self.preedit
                && guard.preedit_selection == self.preedit_selection
                && guard.selection == self.selection)
    }
}
impl App for Editor {
    fn pointer(&mut self, _: Pointer) {}
    fn key(&mut self, _: Key) {}
    fn tick(&mut self, _: u32) -> bool {
        false
    }
    fn frame<R: Renderer>(&mut self, _: &mut R) -> Result<Option<Rect>, R::Error> {
        Ok(None)
    }
    fn editor_state(&self) -> Option<EditorState<'_>> {
        Some(EditorState {
            owner: self.owner,
            epoch: self.epoch,
            generation: self.generation,
            text: &self.text,
            cursor: self.selection.0,
            anchor: self.selection.1,
            preedit: &self.preedit,
            preedit_selection: self.preedit_selection,
            preedit_rects: None,
            caret: None,
        })
    }
    fn editor_replace(
        &mut self,
        guard: EditorGuard<'_>,
        range: std::ops::Range<usize>,
        text: &str,
    ) -> bool {
        if !self.matches(guard)
            || range.start > range.end
            || range.end > self.text.len()
            || !self.text.is_char_boundary(range.start)
            || !self.text.is_char_boundary(range.end)
        {
            return false;
        }
        self.generation += 1;
        self.text.replace_range(range.clone(), text);
        self.selection = (range.start + text.len(), range.start + text.len());
        self.preedit.clear();
        self.preedit_selection = (0, 0);
        true
    }
    fn editor_preedit(
        &mut self,
        guard: EditorGuard<'_>,
        text: &str,
        selection: (usize, usize),
    ) -> bool {
        if !self.matches(guard)
            || !text.is_char_boundary(selection.0)
            || !text.is_char_boundary(selection.1)
        {
            return false;
        }
        self.generation += 1;
        self.preedit = text.to_owned();
        self.preedit_selection = selection;
        true
    }
}

fn setup() -> (
    editor_bridge::Client,
    editor_bridge::Host,
    Shell<Editor>,
    Arc<WakeCounter>,
) {
    let wake = Arc::new(WakeCounter::default());
    let (client, host) = editor_bridge::channel(Waker::from(wake.clone()));
    let editor = Editor {
        text: "aé".into(),
        preedit: String::new(),
        preedit_selection: (0, 0),
        owner: NodeId::from_raw(1),
        epoch: 1,
        generation: 1,
        selection: (3, 3),
        check_guard: true,
    };
    (client, host, Shell::new(editor), wake)
}
fn snapshot(
    client: &editor_bridge::Client,
    host: &editor_bridge::Host,
    shell: &mut Shell<Editor>,
) -> editor_bridge::Snapshot {
    let reply = client
        .submit(Request::Snapshot)
        .expect("snapshot request should fit in the empty queue");
    assert!(host.service(shell));
    match reply
        .try_recv()
        .expect("host should reply to snapshot request")
    {
        Response::Snapshot(Some(state)) => state,
        _ => panic!("expected editor"),
    }
}

#[test]
fn guarded_composition_and_commit_reject_stale_focus() {
    let (client, host, mut shell, _) = setup();
    let initial = snapshot(&client, &host, &mut shell);
    let reply = client
        .submit(Request::Preedit {
            expected: initial.clone(),
            text: "文".into(),
            selection: (3, 3),
        })
        .unwrap();
    assert!(host.service(&mut shell));
    let marked = match reply.try_recv().unwrap() {
        Response::Edit {
            accepted: true,
            snapshot: Some(s),
        } => s,
        _ => panic!("preedit refused"),
    };
    assert_eq!(marked.preedit, "文");
    shell.app.epoch += 1;
    let reply = client
        .submit(Request::Replace {
            expected: marked,
            range: 3..3,
            text: "文".into(),
        })
        .unwrap();
    assert!(host.service(&mut shell));
    assert!(matches!(
        reply.try_recv().unwrap(),
        Response::Edit {
            accepted: false,
            ..
        }
    ));
    assert_eq!(shell.app.text, "aé");
    let fresh = snapshot(&client, &host, &mut shell);
    let reply = client
        .submit(Request::Replace {
            expected: fresh,
            range: 3..3,
            text: "文".into(),
        })
        .unwrap();
    assert!(host.service(&mut shell));
    assert!(matches!(
        reply.try_recv().unwrap(),
        Response::Edit { accepted: true, .. }
    ));
    assert_eq!(shell.app.text, "aé文");
}

// The fake app deliberately trusts its caller. This isolates the bridge's own
// snapshot check; real apps must still validate guards at their mutation point.
#[test]
fn host_publishes_current_snapshot_when_generation_or_focus_epoch_is_stale() {
    for generation_change in [true, false] {
        let (client, host, mut shell, _) = setup();
        shell.app.check_guard = false;
        let old = snapshot(&client, &host, &mut shell);
        let ticket = client
            .submit_admitted(
                Request::Replace {
                    expected: old.clone(),
                    range: 3..3,
                    text: "文".into(),
                },
                Arc::new(editor_bridge::Admission::new()),
            )
            .unwrap();
        // Same-value mutation/restore or a focus-away/focus-back occurs after
        // enqueue but before the app thread starts the request.
        if generation_change {
            shell.app.text.push('x');
            shell.app.generation += 1;
            assert_eq!(shell.app.text.pop(), Some('x'));
            shell.app.generation += 1;
        } else {
            shell.app.epoch += 1;
        }
        assert!(host.service(&mut shell));
        let current = match ticket.try_recv().unwrap() {
            Response::Edit {
                accepted: false,
                snapshot: Some(current),
            } => current,
            _ => panic!("stale request must publish a rejected current snapshot"),
        };
        assert_eq!(current.text, old.text);
        assert_eq!(current.selection, old.selection);
        assert_eq!(current.preedit, old.preedit);
        assert_eq!(current.preedit_selection, old.preedit_selection);
        assert_eq!(current.owner, old.owner);
        assert_eq!(
            current.generation,
            old.generation + 2 * u64::from(generation_change)
        );
        assert_eq!(current.epoch, old.epoch + u64::from(!generation_change));
        assert_eq!(shell.app.text, "aé");

        let fresh = client
            .submit_admitted(
                Request::Replace {
                    expected: current,
                    range: 3..3,
                    text: "文".into(),
                },
                Arc::new(editor_bridge::Admission::new()),
            )
            .unwrap();
        assert!(host.service(&mut shell));
        assert!(matches!(
            fresh.try_recv().unwrap(),
            Response::Edit { accepted: true, snapshot: Some(ref s) }
                if s.text == "aé文" && s.generation == shell.app.generation
        ));
        assert_eq!(shell.app.text, "aé文");
    }
}

#[test]
fn split_utf8_preedit_refused_without_losing_previous_state() {
    let (client, host, mut shell, _) = setup();
    let state = snapshot(&client, &host, &mut shell);
    let reply = client
        .submit(Request::Preedit {
            expected: state,
            text: "文".into(),
            selection: (1, 0),
        })
        .unwrap();
    assert!(host.service(&mut shell));
    assert!(matches!(
        reply.try_recv().unwrap(),
        Response::Edit {
            accepted: false,
            ..
        }
    ));
    assert_eq!(shell.app.preedit, "");
}

#[test]
fn queue_is_bounded_and_closed_host_refuses() {
    let (client, host, mut shell, wake) = setup();
    let pending = client.submit(Request::Snapshot).unwrap();
    assert_eq!(
        client.submit(Request::Snapshot).unwrap_err(),
        SubmitError::Busy
    );
    assert_eq!(wake.0.load(Ordering::SeqCst), 1);
    assert!(host.service(&mut shell));
    assert!(matches!(
        pending.try_recv().unwrap(),
        Response::Snapshot(Some(_))
    ));
    assert!(!host.service(&mut shell));
    let pending = client.submit(Request::Snapshot).unwrap();
    drop(host);
    assert!(pending.try_recv().is_err());
    assert_eq!(
        client.submit(Request::Snapshot).unwrap_err(),
        SubmitError::Closed
    );
}

#[test]
fn cancelled_native_request_cannot_modify_the_editor() {
    let (client, host, mut shell, _) = setup();
    let initial = snapshot(&client, &host, &mut shell);
    let ticket = client
        .submit_cancellable(Request::Replace {
            expected: initial,
            range: 3..3,
            text: "文".into(),
        })
        .unwrap();
    assert_eq!(ticket.cancel(), editor_bridge::CancelOutcome::Cancelled);
    assert_eq!(ticket.cancel(), editor_bridge::CancelOutcome::Cancelled);
    assert!(host.service(&mut shell));
    assert_eq!(shell.app.text, "aé");
    assert!(ticket.try_recv().is_err());
}

#[test]
fn native_request_already_started_must_report_the_real_result() {
    let (client, host, mut shell, _) = setup();
    let initial = snapshot(&client, &host, &mut shell);
    let ticket = client
        .submit_cancellable(Request::Replace {
            expected: initial,
            range: 3..3,
            text: "文".into(),
        })
        .unwrap();
    assert!(host.service(&mut shell));
    assert_eq!(
        ticket.cancel(),
        editor_bridge::CancelOutcome::AlreadyRunning
    );
    assert!(matches!(
        ticket.try_recv().unwrap(),
        Response::Edit { accepted: true, .. }
    ));
    assert_eq!(shell.app.text, "aé文");
}

#[test]
fn dropped_native_ticket_cancels_before_app_thread_dispatch() {
    let (client, host, mut shell, _) = setup();
    let initial = snapshot(&client, &host, &mut shell);
    let ticket = client
        .submit_cancellable(Request::Replace {
            expected: initial,
            range: 3..3,
            text: "文".into(),
        })
        .unwrap();
    drop(ticket);
    assert!(host.service(&mut shell));
    assert_eq!(shell.app.text, "aé");
}

#[test]
fn cancellation_after_execution_starts_never_claims_no_mutation() {
    use std::sync::mpsc;
    struct BlockingEditor {
        inner: Editor,
        started: mpsc::Sender<()>,
        proceed: mpsc::Receiver<()>,
    }
    impl App for BlockingEditor {
        fn pointer(&mut self, p: Pointer) {
            self.inner.pointer(p);
        }
        fn key(&mut self, k: Key) {
            self.inner.key(k);
        }
        fn tick(&mut self, dt: u32) -> bool {
            self.inner.tick(dt)
        }
        fn frame<R: Renderer>(&mut self, r: &mut R) -> Result<Option<Rect>, R::Error> {
            self.inner.frame(r)
        }
        fn editor_state(&self) -> Option<EditorState<'_>> {
            self.inner.editor_state()
        }
        fn editor_replace(
            &mut self,
            guard: EditorGuard<'_>,
            range: std::ops::Range<usize>,
            text: &str,
        ) -> bool {
            self.started.send(()).unwrap();
            self.proceed.recv().unwrap();
            self.inner.editor_replace(guard, range, text)
        }
    }
    let (wake_client, host, shell, _) = setup();
    let mut shell = shell;
    let initial = snapshot(&wake_client, &host, &mut shell);
    let (started_tx, started_rx) = mpsc::channel();
    let (go_tx, go_rx) = mpsc::channel();
    let mut shell = Shell::new(BlockingEditor {
        inner: shell.app,
        started: started_tx,
        proceed: go_rx,
    });
    let admission = Arc::new(editor_bridge::Admission::new());
    let ticket = wake_client
        .submit_admitted(
            Request::Replace {
                expected: initial,
                range: 3..3,
                text: "文".into(),
            },
            admission.clone(),
        )
        .unwrap();
    let worker = std::thread::spawn(move || {
        assert!(host.service(&mut shell));
        shell.app.inner.text
    });
    started_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();
    assert_eq!(
        ticket.cancel(),
        editor_bridge::CancelOutcome::AlreadyRunning
    );
    admission.close();
    assert!(
        !admission.settled(),
        "running operations must resolve first"
    );
    go_tx.send(()).unwrap();
    assert!(matches!(
        ticket
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap(),
        Response::Edit { accepted: true, .. }
    ));
    assert_eq!(worker.join().unwrap(), "aé文");
    assert!(admission.settled());
}

#[test]
fn suspended_host_disconnects_pending_and_old_clients_before_fresh_session() {
    let (old, host, mut shell, wake) = setup();
    let before = snapshot(&old, &host, &mut shell);
    let pending = old
        .submit_cancellable(Request::Replace {
            expected: before,
            range: 3..3,
            text: "文".into(),
        })
        .unwrap();
    drop(host);
    assert!(matches!(
        pending.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
    assert_eq!(
        old.submit_cancellable(Request::Snapshot).unwrap_err(),
        SubmitError::Closed
    );
    assert_eq!(shell.app.text, "aé");
    let (fresh, fresh_host) = editor_bridge::channel(Waker::from(wake));
    let current = snapshot(&fresh, &fresh_host, &mut shell);
    assert_eq!(current.text, "aé");
}

#[test]
fn native_close_wins_before_admission_and_old_request_cannot_mutate() {
    let (client, host, mut shell, _) = setup();
    let initial = snapshot(&client, &host, &mut shell);
    let admission = Arc::new(editor_bridge::Admission::new());
    let pending = client
        .submit_admitted(
            Request::Replace {
                expected: initial,
                range: 3..3,
                text: "文".into(),
            },
            admission.clone(),
        )
        .unwrap();
    admission.close();
    assert!(admission.settled());
    assert!(host.service(&mut shell));
    assert_eq!(shell.app.text, "aé");
    assert!(matches!(
        pending.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
    assert_eq!(
        client
            .submit_admitted(Request::Snapshot, admission)
            .unwrap_err(),
        SubmitError::Closed
    );
}

#[test]
fn cloneable_cancellation_prevents_dispatch_without_reply_ownership() {
    let (client, host, mut shell, _) = setup();
    let initial = snapshot(&client, &host, &mut shell);
    let ticket = client
        .submit_cancellable(Request::Replace {
            expected: initial,
            range: 3..3,
            text: "文".into(),
        })
        .unwrap();
    let cancel = ticket.cancellation();
    assert_eq!(cancel.cancel(), editor_bridge::CancelOutcome::Cancelled);
    assert!(host.service(&mut shell));
    assert_eq!(shell.app.text, "aé");
}
