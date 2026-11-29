#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A widget written outside the toolkit, in a program: the view gives it props, the widget draws and takes presses in its own
//! way, what it reports is a message, the state the message makes is its props on the next rebuild, and a test finds and
//! clicks it through the same screen a user sees.

use fusuma::{
    Canvas, Children, Description, EventCx, Length, MeasureCx, PaintCx, PointerEvent, Program,
    Role, Screen, Task, Widget, text_fmt, widget,
};
use fusuma_render::{Rect, Size};
use fusuma_test::Sim;

/// A bar of ten steps: a press sets it to the step under the finger.
struct Steps;
static STEPS: Steps = Steps;

impl Widget for Steps {
    type Props = u16;
    type State = ();
    const INTERACTIVE: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, _: &u16, (): &()) -> Size {
        Size::new(100, 20)
    }

    fn paint(&self, cx: &PaintCx<'_, u16, ()>, canvas: &mut dyn Canvas) {
        let size = canvas.size();
        canvas.fill_rect(Rect::new(0, 0, size.w, size.h), 3, cx.theme.colors.surface);
        let filled = size.w * u32::from(*cx.props) / 10;
        canvas.fill_rect(Rect::new(0, 0, filled, size.h), 3, cx.theme.colors.primary);
    }

    fn pointer(&self, cx: &mut EventCx<'_, u16, ()>, event: PointerEvent) {
        if let PointerEvent::Up { at, inside: true } = event {
            let step = i64::from(at.x) * 10 / i64::from(cx.size.w.max(1));
            cx.changed(u16::try_from(step.clamp(0, 10)).unwrap_or(0));
        }
    }

    fn describe(&self, props: &u16, (): &()) -> Description {
        Description::new(Role::Slider)
            .label("steps")
            .value(i32::from(*props))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Set(u16),
}

struct Demo;

impl Program for Demo {
    type State = u16;
    type Msg = Msg;

    fn init() -> u16 {
        2
    }

    fn update(s: &mut u16, m: Msg) -> Task<Msg> {
        let Msg::Set(v) = m;
        *s = v;
        Task::none()
    }

    fn view<'a>(s: &'a u16, _: &Screen) -> impl Children<Msg> + 'a {
        (
            widget(&STEPS, *s)
                .on_change(Msg::Set)
                .width(Length::Fixed(200)),
            text_fmt(format_args!("steps {s}")),
        )
    }
}

type S = Sim<Demo, 16, 8, 16>;

#[test]
fn a_widget_of_your_own_is_found_pressed_and_follows_the_state_it_makes() {
    let mut s: S = Sim::new(260, 120);
    assert!(s.shows("steps 2"));
    let found = s.find(Role::Slider).unwrap();
    assert_eq!(
        s.runner()
            .tree()
            .semantic(found.node)
            .map(|d| (d.name, d.value)),
        Some(("steps", Some(2))),
        "it is described to a screen reader and by the test selector alike"
    );

    // The click is in the middle of a 200 px wide widget: step 5.
    s.click(Role::Slider).unwrap();
    assert_eq!(*s.state(), 5);
    assert!(s.shows("steps 5"));
    assert_eq!(
        s.runner().tree().semantic(found.node).map(|d| d.value),
        Some(Some(5)),
        "the state came back as its props"
    );
    assert_eq!(
        s.messages().iter().map(|m| m.1).collect::<Vec<_>>(),
        [Msg::Set(5)]
    );
}

#[test]
fn a_widget_can_be_activated_from_the_keyboard_like_any_other() {
    let mut s: S = Sim::new(260, 120);
    // Enter is offered to the widget, which does not use it: nothing is sent.
    s.activate(Role::Slider).unwrap();
    assert_eq!(*s.state(), 2);
    assert!(s.messages().is_empty());
}
