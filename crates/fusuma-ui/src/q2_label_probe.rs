//! Unstable, scoped diagnostic observation of label draw attempts.
//!
//! This is not a renderer API. It is compiled only for the temporary Q2 probe.

use crate::{TextRole, Theme};
use core::cell::Cell;
use fusuma_render::{Point, Rect, Size, TextStyle};

/// The exact values passed to a label draw attempt after its label clip was set.
#[derive(Clone, Copy, Debug)]
pub struct LabelDraw<'a> {
    /// Original label, before ellipsis.
    pub original: &'a str,
    /// Text actually passed to the renderer, possibly shortened.
    pub shown: &'a str,
    /// Role selected by the label.
    pub role: TextRole,
    /// Resolved style, including any parent-surface color.
    pub style: TextStyle,
    /// The renderer's measurement of `shown` with `style`.
    pub measured: Size,
    /// Label rectangle used as an additional clip. Ancestor and damage clips may also apply.
    pub label_clip: Rect,
    /// Text origin passed to the renderer, in the current tree coordinate system.
    pub at: Point,
    /// Active theme at paint time.
    pub theme: &'a Theme,
}

/// A synchronous diagnostic callback; it must not start another paint.
pub type Observer = for<'a> fn(LabelDraw<'a>);

std::thread_local! {
    static OBSERVER: Cell<Option<Observer>> = const { Cell::new(None) };
}

/// Installs a thread-local observer only while `f` runs, including nested calls and unwinding.
/// Temporary diagnostic seam: not a stable application API. The observer must not paint recursively.
pub fn with_label_observer<T>(observer: Observer, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Observer>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OBSERVER.with(|slot| slot.set(self.0));
        }
    }
    let previous = OBSERVER.with(|slot| slot.replace(Some(observer)));
    let _restore = Restore(previous);
    f()
}

pub(crate) fn observe(draw: LabelDraw<'_>) {
    if let Some(observer) = OBSERVER.with(Cell::get) {
        observer(draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::vec::Vec;

    std::thread_local! {
        static CALLS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }
    fn first(_: LabelDraw<'_>) {
        CALLS.with(|c| c.borrow_mut().push(1));
    }
    fn second(_: LabelDraw<'_>) {
        CALLS.with(|c| c.borrow_mut().push(2));
    }
    fn fire() {
        let theme = Theme::DARK;
        observe(LabelDraw {
            original: "x",
            shown: "x",
            role: TextRole::Body,
            style: theme.text_style(TextRole::Body),
            measured: Size::new(1, 1),
            label_clip: Rect::new(0, 0, 1, 1),
            at: Point::new(0, 0),
            theme: &theme,
        });
    }
    #[test]
    fn scoped_observer_restores_after_nested_call_and_unwind() {
        CALLS.with(|c| c.borrow_mut().clear());
        fire();
        with_label_observer(first, || {
            fire();
            let result = std::panic::catch_unwind(|| {
                with_label_observer(second, || {
                    fire();
                    panic!("test unwind");
                })
            });
            assert!(result.is_err());
            fire();
        });
        fire();
        CALLS.with(|c| assert_eq!(&*c.borrow(), &[1, 2, 1]));
    }
}
