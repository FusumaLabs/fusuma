//! Android JNI endpoint. Java calls snapshot/edit on its dedicated IME worker,
//! never the Android UI thread. The UI may call handle/close without waiting.
//! This is opt-in transport: it does not install a view or claim IME acceptance.

use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::Duration;

use arc_swap::ArcSwapOption;
use fusuma_platform_desktop::editor_bridge::{
    Admission, CancelOutcome, Client, Request, Response, Snapshot, Ticket, android::Document,
};
use jni::{
    Env, EnvUnowned, JValue, jni_sig, jni_str,
    objects::{JClass, JObject, JString},
    refs::Reference,
    sys::{jint, jlong},
};

const WAIT: Duration = Duration::from_secs(2);
static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);
static ACTIVE_HANDLE: AtomicU64 = AtomicU64::new(0);
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);
static REGISTRY: OnceLock<Mutex<Option<Endpoint>>> = OnceLock::new();
fn registry() -> &'static Mutex<Option<Endpoint>> {
    REGISTRY.get_or_init(|| Mutex::new(None))
}

struct Endpoint {
    handle: u64,
    client: Client,
    last_session: u64,
}
struct Session {
    handle: u64,
    id: u64,
    admission: Arc<Admission>,
    busy: AtomicBool,
    snapshot: Mutex<Option<Snapshot>>,
}
static SESSION: OnceLock<ArcSwapOption<Session>> = OnceLock::new();
fn session_slot() -> &'static ArcSwapOption<Session> {
    SESSION.get_or_init(ArcSwapOption::empty)
}
struct Busy(Arc<Session>);
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}

/// A callback pair belongs to one AndroidApp. An old activity's late suspend
/// must never retire a newer activity's endpoint.
pub(crate) fn callbacks(
    app: winit::platform::android::activity::AndroidApp,
) -> (impl FnMut(Option<Client>), impl FnMut(Option<(u32, u64)>)) {
    let handle = Arc::new(AtomicU64::new(0));
    let publish_handle = handle.clone();
    let publish = move |client| publish(&publish_handle, client);
    (publish, focus_callback(app, handle))
}

/// Called by winit on resume/suspend. Each resume invalidates old handles.
fn publish(owner: &AtomicU64, client: Option<Client>) {
    let Ok(mut slot) = registry().lock() else {
        return;
    };
    if client.is_none() {
        let old = owner.swap(0, Ordering::AcqRel);
        if slot.as_ref().is_none_or(|endpoint| endpoint.handle != old) {
            return;
        }
    } else {
        owner.store(0, Ordering::Release);
    }
    ACTIVE_HANDLE.store(0, Ordering::Release);
    if let Some(session) = session_slot().load_full() {
        session.admission.close();
    }
    *slot = None;
    if let Some(client) = client {
        let Ok(handle) = NEXT_HANDLE.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            (n < i64::MAX as u64).then_some(n + 1)
        }) else {
            return;
        };
        if handle > 0 {
            *slot = Some(Endpoint {
                handle,
                client,
                last_session: 0,
            });
            owner.store(handle, Ordering::Release);
            ACTIVE_HANDLE.store(handle, Ordering::Release);
        }
    }
}

fn current_handle() -> i64 {
    i64::try_from(ACTIVE_HANDLE.load(Ordering::Acquire)).unwrap_or(0)
}

fn next_positive(counter: &AtomicU64) -> Option<i64> {
    let value = counter
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            (n < i64::MAX as u64).then_some(n + 1)
        })
        .ok()?;
    i64::try_from(value).ok().filter(|n| *n > 0)
}

/// The app thread closes the old admission *before* posting the new UI request.
/// AndroidApp owns the borrowed global Activity reference for this closure's life.
fn focus_callback(
    app: winit::platform::android::activity::AndroidApp,
    owner: Arc<AtomicU64>,
) -> impl FnMut(Option<(u32, u64)>) {
    let mut active: Option<(i64, i64)> = None;
    move |focused| {
        if let Some((handle, session)) = active.take() {
            close(handle, session);
            notify_activity(&app, handle, session, false);
        }
        if focused.is_some() {
            let handle = i64::try_from(owner.load(Ordering::Acquire)).unwrap_or(0);
            if handle != 0
                && current_handle() == handle
                && let Some(session) = next_positive(&NEXT_SESSION)
            {
                if register_session(handle, session) {
                    active = Some((handle, session));
                    notify_activity(&app, handle, session, true);
                }
            }
        }
    }
}

fn notify_activity(
    app: &winit::platform::android::activity::AndroidApp,
    handle: i64,
    session: i64,
    focused: bool,
) {
    let Some(serial) = next_positive(&NEXT_SERIAL) else {
        return;
    };
    // SAFETY: AndroidApp owns this VM and activity global reference for its lifetime;
    // the closure retains an AndroidApp clone and neither JNI reference is deleted here.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let result = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let raw: jni::sys::jobject = app.activity_as_ptr().cast();
        let activity = unsafe { env.as_cast_raw::<jni::refs::Global<JObject>>(&raw)? };
        env.call_method(
            activity.as_ref(),
            jni_str!("requestEditorFocus"),
            jni_sig!("(JJJZ)V"),
            &[
                JValue::Long(handle),
                JValue::Long(session),
                JValue::Long(serial),
                JValue::Bool(focused),
            ],
        )?;
        Ok(())
    });
    if let Err(error) = result {
        log::error!("Android editor focus callback failed: {error:?}");
    }
}

// App-thread only, before posting the UI focus request. Replacing the slot is
// safe while the old worker is resolving: Busy and the request retain the old
// Session/Admission Arcs, and focus_callback closed that admission first.
fn register_session(handle: i64, session: i64) -> bool {
    let (Ok(handle), Ok(session)) = (u64::try_from(handle), u64::try_from(session)) else {
        return false;
    };
    if handle == 0 || session == 0 {
        return false;
    }
    let Ok(mut slot) = registry().lock() else {
        return false;
    };
    let Some(endpoint) = slot.as_mut().filter(|v| v.handle == handle) else {
        return false;
    };
    if session <= endpoint.last_session {
        return false;
    }
    endpoint.last_session = session;
    session_slot().store(Some(Arc::new(Session {
        handle,
        id: session,
        admission: Arc::new(Admission::new()),
        busy: AtomicBool::new(false),
        snapshot: Mutex::new(None),
    })));
    true
}

// Java only validates the already-published session. It must never create a
// session, since a queued UI focus request may arrive after the app blurred.
fn open(handle: i64, session: i64) -> bool {
    current_handle() == handle
        && session_slot().load_full().is_some_and(|s| {
            i64::try_from(s.handle).ok() == Some(handle)
                && i64::try_from(s.id).ok() == Some(session)
                && s.admission.is_open()
        })
}

fn begin(handle: i64, session: i64) -> Option<(Client, Busy)> {
    let state = session_slot().load_full()?;
    if i64::try_from(state.handle).ok() != Some(handle)
        || i64::try_from(state.id).ok() != Some(session)
        || !state.admission.is_open()
    {
        return None;
    }
    let client = registry()
        .lock()
        .ok()?
        .as_ref()
        .filter(|v| i64::try_from(v.handle).ok() == Some(handle))?
        .client
        .clone();
    if state
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return None;
    }
    Some((client, Busy(state)))
}

fn close(handle: i64, session: i64) {
    // ArcSwap returns an owned immutable identity with no mutex: a concurrent
    // replacement cannot make this close target the next session (ABA).
    if let Some(state) = session_slot().load_full()
        && i64::try_from(state.handle).ok() == Some(handle)
        && i64::try_from(state.id).ok() == Some(session)
    {
        state.admission.close();
    }
}

#[derive(Debug)]
enum Fault {
    Uncertain,
}
fn await_reply(ticket: &Ticket) -> Result<Option<Response>, Fault> {
    match ticket.recv_timeout(WAIT) {
        Ok(reply) => Ok(Some(reply)),
        Err(_) => match ticket.cancel() {
            CancelOutcome::Cancelled => Ok(None),
            // Once running, never turn a timeout into a false result. Disconnection
            // is indeterminate (e.g. panic during mutation) and becomes exception.
            CancelOutcome::AlreadyRunning => loop {
                match ticket.recv_timeout(WAIT) {
                    Ok(reply) => break Ok(Some(reply)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        break Err(Fault::Uncertain);
                    }
                }
            },
        },
    }
}
fn dispatch(client: &Client, state: &Session, request: Request) -> Result<Option<Response>, Fault> {
    let ticket = match client.submit_admitted(request, state.admission.clone()) {
        Ok(t) => t,
        Err(_) => return Ok(None),
    };
    await_reply(&ticket)
}

fn read_snapshot(handle: i64, session: i64) -> Result<Option<Snapshot>, Fault> {
    let Some((client, guard)) = begin(handle, session) else {
        return Ok(None);
    };
    let response = dispatch(&client, &guard.0, Request::Snapshot)?;
    let Some(Response::Snapshot(Some(snapshot))) = response else {
        return Ok(None);
    };
    if !guard.0.admission.is_open() {
        return Ok(None);
    }
    if let Ok(mut saved) = guard.0.snapshot.lock() {
        *saved = Some(snapshot.clone());
    } else {
        return Ok(None);
    }
    Ok(Some(snapshot))
}
fn edit(
    handle: i64,
    session: i64,
    revision: i64,
    op: i32,
    text: &str,
    a: i32,
    b: i32,
) -> Result<Option<(bool, Option<Snapshot>)>, Fault> {
    let Some((client, guard)) = begin(handle, session) else {
        return Ok(None);
    };
    let Some(snapshot) = guard.0.snapshot.lock().ok().and_then(|s| s.clone()) else {
        return Ok(None);
    };
    if i64::try_from(snapshot.generation).ok() != Some(revision) {
        return Ok(None);
    }
    let Some(document) = Document::new(snapshot) else {
        return Ok(None);
    };
    let request = match op {
        1 => usize::try_from(a)
            .ok()
            .zip(usize::try_from(b).ok())
            .and_then(|(a, b)| document.select(a, b)),
        2 => document.compose(text, a),
        3 => document.commit(text, a),
        4 => document.finish(),
        5 | 6 => usize::try_from(a)
            .ok()
            .zip(usize::try_from(b).ok())
            .and_then(|(before, after)| {
                if op == 5 {
                    document.delete_surrounding(before, after)
                } else {
                    document.delete_surrounding_codepoints(before, after)
                }
            }),
        _ => None,
    };
    let Some(request) = request else {
        return Ok(Some((
            false,
            guard.0.snapshot.lock().ok().and_then(|s| s.clone()),
        )));
    };
    match dispatch(&client, &guard.0, request)? {
        Some(Response::Edit { accepted, snapshot }) => {
            if let Ok(mut saved) = guard.0.snapshot.lock() {
                *saved = snapshot.clone();
            }
            Ok(Some((accepted, snapshot)))
        }
        _ => Ok(None),
    }
}

fn snapshot_object<'a>(
    env: &mut Env<'a>,
    snap: Option<Snapshot>,
) -> jni::errors::Result<JObject<'a>> {
    let Some(snap) = snap else {
        return Ok(JObject::null());
    };
    let revision = i64::try_from(snap.generation).unwrap_or(-1);
    let Some(doc) = Document::new(snap) else {
        return Ok(JObject::null());
    };
    let Some((start, end)) = doc.selection() else {
        return Ok(JObject::null());
    };
    let Ok(start) = i32::try_from(start) else {
        return Ok(JObject::null());
    };
    let Ok(end) = i32::try_from(end) else {
        return Ok(JObject::null());
    };
    let (cs, ce) = match doc.composing_range() {
        Some(r) => match (i32::try_from(r.start), i32::try_from(r.end)) {
            (Ok(a), Ok(b)) => (a, b),
            _ => return Ok(JObject::null()),
        },
        None => (-1, -1),
    };
    let text = env.new_string(doc.text())?;
    env.new_object(
        jni_str!("dev/dodaitech/fusuma/showcase/FusumaInputView$Snapshot"),
        jni_sig!("(JLjava/lang/String;IIII)V"),
        &[
            JValue::Long(revision),
            JValue::Object(&text),
            JValue::Int(start),
            JValue::Int(end),
            JValue::Int(cs),
            JValue::Int(ce),
        ],
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_dodaitech_fusuma_showcase_NativeEditorTransport_nativeHandle<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
) -> jlong {
    env.with_env(|_| -> jni::errors::Result<jlong> { Ok(current_handle()) })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_dodaitech_fusuma_showcase_NativeEditorTransport_nativeOpen<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    session: jlong,
) -> jni::sys::jboolean {
    env.with_env(|_| -> jni::errors::Result<jni::sys::jboolean> { Ok(open(handle, session)) })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_dodaitech_fusuma_showcase_NativeEditorTransport_nativeSnapshot<
    'a,
>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    session: jlong,
) -> JObject<'a> {
    env.with_env(|env| -> jni::errors::Result<JObject<'a>> {
        match read_snapshot(handle, session) {
            Ok(s) => snapshot_object(env, s),
            Err(_) => {
                env.throw_new(
                    jni_str!("java/lang/IllegalStateException"),
                    jni_str!("editor result uncertain"),
                )?;
                Ok(JObject::null())
            }
        }
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_dodaitech_fusuma_showcase_NativeEditorTransport_nativeEdit<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    session: jlong,
    revision: jlong,
    op: jint,
    text: JString<'a>,
    a: jint,
    b: jint,
) -> JObject<'a> {
    env.with_env(|env| -> jni::errors::Result<JObject<'a>> {
        if text.is_null() {
            return Ok(JObject::null());
        }
        let text = env.get_string(&text)?.to_str().into_owned();
        // jni-rs decodes malformed modified UTF-8 lossily. Conservatively
        // refuse U+FFFD (even a genuine one) rather than mutate the document
        // with replacement characters from an unpaired Java surrogate.
        if text.contains('\u{fffd}') {
            return Ok(JObject::null());
        }
        let result = match edit(handle, session, revision, op, &text, a, b) {
            Ok(r) => r,
            Err(_) => {
                env.throw_new(
                    jni_str!("java/lang/IllegalStateException"),
                    jni_str!("editor result uncertain"),
                )?;
                return Ok(JObject::null());
            }
        };
        let Some((accepted, snap)) = result else {
            return Ok(JObject::null());
        };
        let snap = snapshot_object(env, snap)?;
        env.new_object(
            jni_str!("dev/dodaitech/fusuma/showcase/FusumaInputView$EditResult"),
            jni_sig!("(ZLdev/dodaitech/fusuma/showcase/FusumaInputView$Snapshot;)V"),
            &[JValue::Bool(accepted), JValue::Object(&snap)],
        )
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_dodaitech_fusuma_showcase_NativeEditorTransport_nativeClose<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    session: jlong,
) {
    env.with_env(|_| -> jni::errors::Result<()> {
        close(handle, session);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::{Wake, Waker};

    struct WakeNothing;
    impl Wake for WakeNothing {
        fn wake(self: Arc<Self>) {}
    }

    #[test]
    fn preregistered_sessions_refuse_late_open_and_old_activity_suspend() {
        let owner1 = AtomicU64::new(0);
        let owner2 = AtomicU64::new(0);
        let waker = Waker::from(Arc::new(WakeNothing));
        let (client1, _host1) = fusuma_platform_desktop::editor_bridge::channel(waker.clone());
        publish(&owner1, Some(client1));
        let h1 = i64::try_from(owner1.load(Ordering::Acquire)).expect("handle");
        assert!(register_session(h1, 1));
        assert!(open(h1, 1));
        let old = session_slot().load_full().expect("session");
        close(h1, 1);
        assert!(!open(h1, 1));
        assert!(register_session(h1, 2));
        assert!(!old.admission.is_open());
        assert!(!open(h1, 1));
        assert!(open(h1, 2));
        let (client2, _host2) = fusuma_platform_desktop::editor_bridge::channel(waker);
        publish(&owner2, Some(client2));
        let h2 = i64::try_from(owner2.load(Ordering::Acquire)).expect("handle");
        assert_ne!(h1, h2);
        publish(&owner1, None);
        assert_eq!(current_handle(), h2);
        assert!(register_session(h2, 3));
        assert!(open(h2, 3));
        publish(&owner2, None);
        assert!(!open(h2, 3));
    }
}
