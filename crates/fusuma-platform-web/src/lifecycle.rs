//! Small host-independent scheduling and page-lifetime decisions.

use core::cell::Cell;

/// Coalesce wakes and clear the reservation if the browser refuses the registration.
pub(crate) fn request<E>(
    pending: &Cell<bool>,
    register: impl FnOnce() -> Result<(), E>,
) -> Result<bool, E> {
    if pending.replace(true) {
        return Ok(false);
    }
    if let Err(error) = register() {
        pending.set(false);
        return Err(error);
    }
    Ok(true)
}

/// Register a one-shot callback and dispose of it if registration fails.
pub(crate) fn register_once<C, E>(
    make: impl FnOnce() -> C,
    register: impl FnOnce(&C) -> Result<(), E>,
    reject: impl FnOnce(C),
) -> Result<(), E> {
    let callback = make();
    match register(&callback) {
        Ok(()) => Ok(()),
        Err(error) => {
            reject(callback);
            Err(error)
        }
    }
}

/// Register a deadline once. On failure, retire the callback without running its wake action.
pub(crate) fn register_deadline<C, E>(
    make: impl FnOnce(std::rc::Rc<Cell<bool>>) -> C,
    register: impl FnOnce(&C) -> Result<(), E>,
    reject: impl FnOnce(C),
) -> Result<(), E> {
    let cancelled = std::rc::Rc::new(Cell::new(false));
    let callback_cancelled = cancelled.clone();
    register_once(
        || make(callback_cancelled),
        register,
        |callback| {
            cancelled.set(true);
            reject(callback);
        },
    )
}

/// Whether a page may start another app.
pub(crate) fn claim(started: &Cell<bool>) -> bool {
    !started.replace(true)
}

/// Reserve the shared page marker after checking this instance's reservation.
pub(crate) fn claim_shared<E>(
    local: &Cell<bool>,
    exists: impl FnOnce() -> Result<bool, E>,
    reserve: impl FnOnce() -> Result<(), E>,
) -> Result<bool, E> {
    if !claim(local) || exists()? {
        return Ok(false);
    }
    reserve()?;
    Ok(true)
}

/// Whether the event belongs to this host, not another control on its page.
pub(crate) const fn owns_keyboard(canvas: bool, textarea: bool, semantic_copy: bool) -> bool {
    canvas || textarea || semantic_copy
}

/// The text area may follow the canvas, but must not take another page control's focus.
pub(crate) const fn take_text_focus(wants_text: bool, canvas_focused: bool) -> bool {
    wants_text && canvas_focused
}

/// Only return focus to the canvas when the text area itself had it.
pub(crate) const fn return_canvas_focus(
    was_typing: bool,
    wants_text: bool,
    textarea_focused: bool,
) -> bool {
    was_typing && !wants_text && textarea_focused
}

/// Whether a canvas listener still belongs to the canvas in use.
pub(crate) const fn live_canvas(installed: u32, current: u32) -> bool {
    installed == current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_keyboard_and_textarea_do_not_take_outside_focus() {
        // Canvas, hidden textarea, semantic copy and an unrelated page control.
        for (canvas, textarea, copy, owns_keys, takes_text, returns_canvas) in [
            (true, false, false, true, true, false),
            (false, true, false, true, false, true),
            (false, false, true, true, false, false),
            (false, false, false, false, false, false),
        ] {
            assert_eq!(owns_keyboard(canvas, textarea, copy), owns_keys);
            assert_eq!(take_text_focus(true, canvas), takes_text);
            assert_eq!(return_canvas_focus(true, false, textarea), returns_canvas);
            assert!(!take_text_focus(false, canvas));
            assert!(!return_canvas_focus(false, false, textarea));
            assert!(!return_canvas_focus(true, true, textarea));
        }
    }

    #[test]
    fn regression_failed_frame_registration_allows_a_later_wake() {
        let pending = Cell::new(false);
        assert_eq!(
            request(&pending, || Err::<(), _>("raf failed")),
            Err("raf failed")
        );
        assert!(
            !pending.get(),
            "registration failure must not block later wakes"
        );
        assert_eq!(request(&pending, || Ok::<(), &str>(())), Ok(true));
        assert_eq!(
            request(&pending, || panic!("a queued frame coalesces wakes")),
            Ok::<_, &str>(false)
        );
        pending.set(false);
        assert_eq!(request(&pending, || Ok::<(), &str>(())), Ok(true));
    }

    #[test]
    fn regression_failed_registration_releases_resources_and_two_wakes_draw_once() {
        use std::rc::Rc;
        struct Guard(Rc<Cell<u32>>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        let pending = Rc::new(Cell::new(false));
        let drops = Rc::new(Cell::new(0));
        let guard = Guard(drops.clone());
        assert_eq!(
            request(&pending, move || {
                drop(guard);
                Err::<(), _>(())
            }),
            Err(())
        );
        assert_eq!(drops.get(), 1);
        let registrations = Cell::new(0);
        let draws = Rc::new(Cell::new(0));
        let queued = std::cell::RefCell::new(None::<Box<dyn FnOnce()>>);
        for _ in 0..2 {
            request(&pending, || {
                registrations.set(registrations.get() + 1);
                let pending = pending.clone();
                let draws = draws.clone();
                *queued.borrow_mut() = Some(Box::new(move || {
                    pending.set(false);
                    draws.set(draws.get() + 1);
                }));
                Ok::<(), ()>(())
            })
            .unwrap();
        }
        assert_eq!(registrations.get(), 1);
        queued.borrow_mut().take().unwrap()();
        assert_eq!(draws.get(), 1);
        assert!(!pending.get());
    }

    #[test]
    fn regression_failed_registration_disposes_the_unfired_callback() {
        let cancelled = Cell::new(0);
        let r = register_once(|| 7, |_| Err::<(), _>("raf"), |v| cancelled.set(v));
        assert_eq!(r, Err("raf"));
        assert_eq!(cancelled.get(), 7);
        let r = register_once(
            || 8,
            |_| Ok::<(), &str>(()),
            |_| panic!("a queued callback must not be cancelled"),
        );
        assert_eq!(r, Ok(()));
    }

    #[test]
    fn regression_deadline_failure_drops_callback_and_later_wake_fires_once() {
        use std::{cell::RefCell, rc::Rc};

        struct Guard(Rc<Cell<u32>>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.set(self.0.get() + 1);
            }
        }
        type Callback = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;
        let drops = Rc::new(Cell::new(0));
        let wakes = Rc::new(Cell::new(0));
        let registrations = Cell::new(0);
        let make = || {
            let guard = Guard(drops.clone());
            let wakes = wakes.clone();
            move |cancelled: Rc<Cell<bool>>| -> Callback {
                Rc::new(RefCell::new(Some(Box::new(move || {
                    let _keep_alive = guard;
                    if !cancelled.get() {
                        wakes.set(wakes.get() + 1);
                    }
                }))))
            }
        };
        let rejected = Cell::new(0);
        let fire = |callback: Callback| {
            rejected.set(rejected.get() + 1);
            (callback.borrow_mut().take().unwrap())();
        };
        let failed = register_deadline(
            make(),
            |_| {
                registrations.set(registrations.get() + 1);
                Err::<(), _>("setTimeout failed")
            },
            fire,
        );
        assert_eq!(failed, Err("setTimeout failed"));
        assert_eq!((drops.get(), wakes.get(), registrations.get()), (1, 0, 1));
        assert_eq!(rejected.get(), 1, "rejected once callback must be invoked");

        // A later independent wake schedules again; the browser owns the callback until it fires.
        let queued = RefCell::new(None::<Callback>);
        let later = register_deadline(
            make(),
            |callback| {
                registrations.set(registrations.get() + 1);
                *queued.borrow_mut() = Some(callback.clone());
                Ok::<(), &str>(())
            },
            |_| panic!("a registered callback must not be rejected"),
        );
        assert_eq!(later, Ok(()));
        assert_eq!((drops.get(), wakes.get(), registrations.get()), (1, 0, 2));
        let callback = queued.borrow_mut().take().unwrap();
        (callback.borrow_mut().take().unwrap())();
        assert!(callback.borrow().is_none(), "one-shot callback retired");
        assert_eq!((drops.get(), wakes.get(), registrations.get()), (2, 1, 2));
    }

    #[test]
    fn regression_retired_canvas_listeners_are_inert() {
        assert!(live_canvas(0, 0));
        assert!(!live_canvas(0, 1));
        assert!(live_canvas(1, 1));
    }

    #[test]
    fn regression_page_rejects_two_separate_wasm_instances() {
        let first = Cell::new(false);
        let second = Cell::new(false);
        let shared = Cell::new(false);
        let reserve = || {
            shared.set(true);
            Ok::<(), ()>(())
        };
        assert_eq!(claim_shared(&first, || Ok(shared.get()), reserve), Ok(true));
        let reserve = || panic!("a duplicate must not modify the page");
        assert_eq!(
            claim_shared(&second, || Ok(shared.get()), reserve),
            Ok::<_, ()>(false)
        );
    }

    #[test]
    fn regression_startup_marker_errors_keep_the_instance_reserved() {
        let local = Cell::new(false);
        assert_eq!(
            claim_shared(
                &local,
                || Err::<bool, _>("read"),
                || panic!("no reservation")
            ),
            Err("read")
        );
        assert_eq!(
            claim_shared(
                &local,
                || panic!("already reserved"),
                || panic!("already reserved")
            ),
            Ok::<_, &str>(false)
        );
        let other = Cell::new(false);
        assert_eq!(
            claim_shared(&other, || Ok(false), || Err("write")),
            Err("write")
        );
        assert!(other.get());
    }

    #[test]
    fn regression_page_rejects_a_second_start_before_side_effects() {
        let started = Cell::new(false);
        assert!(claim(&started));
        assert!(!claim(&started));
    }
}
