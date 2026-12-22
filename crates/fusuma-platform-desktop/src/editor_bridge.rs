//! Opt-in, non-blocking handoff between a native input adapter and the app thread.
//!
//! This is transport, not an Android `InputConnection` or a default host path.
//! All offsets are UTF-8 bytes. The adapter must translate the OS's ranges,
//! serialize requests, and resynchronize after rejection or unrelated input.
//! A guard checks the focused owner, epoch and editor values. It cannot detect
//! a same-value edit-and-restore in the same focus session.

/// Android UTF-16 operation translation; no native view or JNI is installed.
pub mod android;

use std::ops::Range;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::task::Waker;

use fusuma::{App, EditorGuard, EditorState, NodeId, Shell, render::Rect};

/// An owned snapshot, excluding no text needed to validate a later edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// Currently focused editor.
    pub owner: NodeId,
    /// Focus session, changed by the app when focus leaves and returns.
    pub epoch: u64,
    /// Committed UTF-8 document, excluding marked text.
    pub text: String,
    /// Active and fixed selection ends, in UTF-8 bytes.
    pub selection: (usize, usize),
    /// Current marked text.
    pub preedit: String,
    /// Active and fixed marked-text offsets, in UTF-8 bytes.
    pub preedit_selection: (usize, usize),
    /// Caret from the last layout; may not reflect a just-applied edit.
    pub caret: Option<Rect>,
}

impl Snapshot {
    fn from_state(state: EditorState<'_>) -> Self {
        Self {
            owner: state.owner,
            epoch: state.epoch,
            text: state.text.to_owned(),
            selection: (state.cursor, state.anchor),
            preedit: state.preedit.to_owned(),
            preedit_selection: state.preedit_selection,
            caret: state.caret,
        }
    }

    fn matches(&self, state: EditorState<'_>) -> bool {
        self.owner == state.owner
            && self.epoch == state.epoch
            && self.text == state.text
            && self.selection == (state.cursor, state.anchor)
            && self.preedit == state.preedit
            && self.preedit_selection == state.preedit_selection
    }

    fn guard(&self) -> EditorGuard<'_> {
        EditorGuard {
            owner: self.owner,
            epoch: self.epoch,
            text: &self.text,
            selection: self.selection,
            preedit: &self.preedit,
            preedit_selection: self.preedit_selection,
        }
    }
}

/// A single request. Edits carry the snapshot observed by their caller.
#[derive(Debug)]
pub enum Request {
    /// Read the focused editor on its owning thread.
    Snapshot,
    /// Change the committed selection.
    Select {
        /// Editor state observed before constructing the request.
        expected: Snapshot,
        /// Active and fixed UTF-8 byte offsets.
        selection: (usize, usize),
    },
    /// Replace a committed range.
    Replace {
        /// Editor state observed before constructing the request.
        expected: Snapshot,
        /// Committed UTF-8 byte range to replace.
        range: Range<usize>,
        /// Replacement text.
        text: String,
    },
    /// Set marked text and its selection, as UTF-8 byte offsets into `text`.
    Preedit {
        /// Editor state observed before constructing the request.
        expected: Snapshot,
        /// Marked text.
        text: String,
        /// Active and fixed byte offsets into the marked text.
        selection: (usize, usize),
    },
}

/// A response sent only after the request ran on the app thread.
#[derive(Debug)]
pub enum Response {
    /// The current focused editor, or none if no editor is exposed.
    Snapshot(Option<Snapshot>),
    /// An edit was accepted or refused; snapshot is the state after the attempt.
    Edit {
        /// Whether the app accepted the operation.
        accepted: bool,
        /// Current state after the attempt, if an editor remains focused.
        snapshot: Option<Snapshot>,
    },
}

/// A request could not be enqueued. The app was not changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitError {
    /// Another request is already waiting for the host.
    Busy,
    /// The host has shut down.
    Closed,
}

struct Envelope {
    request: Request,
    reply: mpsc::Sender<Response>,
}

/// Native-side sender. Clone only when the adapter defines ordering across senders.
#[derive(Clone)]
pub struct Client {
    tx: SyncSender<Envelope>,
    wake: Waker,
}

impl core::fmt::Debug for Client {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

impl Client {
    /// Enqueue without waiting for the app. A successful enqueue is not an edit
    /// acknowledgement: the returned receiver must report an accepted response.
    /// The native adapter must not block its UI thread awaiting that response.
    pub fn submit(&self, request: Request) -> Result<Receiver<Response>, SubmitError> {
        let (reply, result) = mpsc::channel();
        match self.tx.try_send(Envelope { request, reply }) {
            Ok(()) => {
                self.wake.wake_by_ref();
                Ok(result)
            }
            Err(TrySendError::Full(_)) => Err(SubmitError::Busy),
            Err(TrySendError::Disconnected(_)) => Err(SubmitError::Closed),
        }
    }
}

/// App-thread receiver. Dropping it disconnects pending and future requests.
pub struct Host {
    rx: Receiver<Envelope>,
}

impl core::fmt::Debug for Host {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Host").finish_non_exhaustive()
    }
}

/// Construct a one-pending-request bridge with the host event-loop waker.
#[must_use]
pub fn channel(wake: Waker) -> (Client, Host) {
    let (tx, rx) = mpsc::sync_channel(1);
    (Client { tx, wake }, Host { rx })
}

impl Host {
    /// Process one pending request on the app thread. Accepted edits mark the
    /// shell pending so its next frame is drawn. False means no request was ready.
    /// An adapter must also arrange updates when ordinary input changes focus or
    /// text. Destroy this host on lifecycle teardown to reject queued work.
    pub fn service<A: App>(&self, shell: &mut Shell<A>) -> bool {
        let Ok(envelope) = self.rx.try_recv() else {
            return false;
        };
        let response = match envelope.request {
            Request::Snapshot => {
                Response::Snapshot(shell.app.editor_state().map(Snapshot::from_state))
            }
            request => {
                let accepted = match request {
                    Request::Select {
                        expected,
                        selection,
                    } => {
                        shell
                            .app
                            .editor_state()
                            .is_some_and(|s| expected.matches(s))
                            && shell.app.editor_select(expected.guard(), selection)
                    }
                    Request::Replace {
                        expected,
                        range,
                        text,
                    } => {
                        shell
                            .app
                            .editor_state()
                            .is_some_and(|s| expected.matches(s))
                            && shell.app.editor_replace(expected.guard(), range, &text)
                    }
                    Request::Preedit {
                        expected,
                        text,
                        selection,
                    } => {
                        shell
                            .app
                            .editor_state()
                            .is_some_and(|s| expected.matches(s))
                            && shell.app.editor_preedit(expected.guard(), &text, selection)
                    }
                    Request::Snapshot => unreachable!(),
                };
                if accepted {
                    shell.woken();
                }
                Response::Edit {
                    accepted,
                    snapshot: shell.app.editor_state().map(Snapshot::from_state),
                }
            }
        };
        // A dropped reply is not proof the request was cancelled; the host has
        // already run it. Do not retry an uncertain edit without resynchronizing.
        let _ = envelope.reply.send(response);
        true
    }
}
