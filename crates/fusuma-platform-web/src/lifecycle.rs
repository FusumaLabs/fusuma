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

/// Whether a canvas listener still belongs to the canvas in use.
pub(crate) const fn live_canvas(installed: u32, current: u32) -> bool {
    installed == current
}

#[cfg(test)]
mod tests {
    use super::*;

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
