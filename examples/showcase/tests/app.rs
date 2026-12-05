#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The showcase, driven the way a user would: pages, a moving market, a form from data.

use allocation_counter::measure;
use fusuma::App;
use fusuma::render::Point;
use fusuma_render_integer::{Embedded, Frame};
use fusuma_showcase::{Msg, SYMBOLS};
use fusuma_ui::{Pointer, Role};

type Run = fusuma_showcase::App;
type Target = Embedded<Frame<Vec<u16>>>;

fn start() -> (Run, Target) {
    let mut run = Run::new(480, 640);
    let mut r = Embedded::new(Frame::new(480, 640, vec![0u16; 480 * 640]).unwrap());
    run.frame(&mut r).unwrap();
    (run, r)
}

fn tap(run: &mut Run, r: &mut Target, name: &str) {
    let id = run
        .tree()
        .semantics()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id;
    let rect = run.tree().rect(id).unwrap();
    let p = Point::new(rect.x + 4, rect.y + 4);
    for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
        run.pointer(e);
    }
    run.frame(r).unwrap();
}

#[test]
fn the_market_is_a_small_tree_however_many_symbols() {
    let (run, _) = start();
    const { assert!(SYMBOLS >= 2000) };
    assert!(run.tree().len() < 320, "{}", run.tree().len());
}

#[test]
fn a_buy_button_sends_its_own_row() {
    let (mut run, mut r) = start();
    tap(&mut run, &mut r, "Buy");
    assert_eq!(run.state().bought, Some(0));
}

#[test]
fn the_market_moves_with_ticks() {
    let (mut run, mut r) = start();
    let before = run.state().prices.clone();
    for _ in 0..50 {
        run.send(Msg::Tick);
    }
    run.frame(&mut r).unwrap();
    assert!(run.state().prices != before);
}

#[test]
fn pages_swap_and_the_form_answers() {
    let (mut run, mut r) = start();
    tap(&mut run, &mut r, "Form");
    assert_eq!(run.state().page(), 1);
    assert!(run.tree().semantics().any(|s| s.role == Role::Slider));
    tap(&mut run, &mut r, "Notify me");
    tap(&mut run, &mut r, "Send");
    assert_eq!(run.state().sent, 1);
    tap(&mut run, &mut r, "About");
    assert!(
        run.tree()
            .semantics()
            .any(|s| s.name == "light" || s.name == "dark")
    );
    tap(&mut run, &mut r, "Market");
    assert!(run.tree().semantics().any(|s| s.name == "Buy"));
}

#[test]
#[cfg_attr(feature = "check-layout", ignore = "the layout check allocates")]
fn ticking_the_market_asks_the_allocator_for_nothing() {
    let (mut run, mut r) = start();
    for _ in 0..10 {
        run.send(Msg::Tick);
        run.frame(&mut r).unwrap();
    }
    let info = measure(|| {
        for _ in 0..50 {
            run.send(Msg::Tick);
            run.frame(&mut r).unwrap();
        }
    });
    assert_eq!(info.count_total, 0, "{info:?}");
}

#[test]
fn the_list_fills_the_window_width_and_the_buttons_line_up_at_its_edge() {
    let mut run = Run::new(900, 700);
    let mut r = Embedded::new(Frame::new(900, 700, vec![0u16; 900 * 700]).unwrap());
    run.frame(&mut r).unwrap();
    let widest = run.tree().semantics().map(|s| s.rect.w).max().unwrap();
    assert!(widest <= 900, "{widest}");
    // The buy buttons sit at the right edge, in a column.
    let xs: Vec<i32> = run
        .tree()
        .semantics()
        .filter(|s| s.name == "Buy")
        .map(|s| s.rect.x + s.rect.w as i32)
        .collect();
    assert!(
        xs.len() > 5 && xs.windows(2).all(|w| w[0] == w[1]),
        "{xs:?}"
    );
    assert!(xs[0] > 800, "{xs:?}");
}

/// Ticks until the work that is going on has ended.
fn wait(run: &mut Run, r: &mut Target) {
    let mut waited = 0;
    while run.state().loading {
        assert!(waited < 10_000, "the answer never came");
        std::thread::sleep(std::time::Duration::from_millis(1));
        run.tick(1);
        waited += 1;
    }
    run.frame(r).unwrap();
}

#[test]
fn the_load_page_reads_on_another_thread_and_shows_what_it_read() {
    let (mut run, mut r) = start();
    tap(&mut run, &mut r, "Load");
    assert_eq!(run.state().page(), 3);
    let shown = |run: &Run, what: &str| run.tree().semantics().any(|s| s.name.contains(what));
    assert!(shown(&run, "Nothing loaded yet") && !shown(&run, "Cancel"));
    // The tab is the first thing called Load; the button is the one that is pressed here.
    run.send(Msg::Load);
    run.frame(&mut r).unwrap();
    assert!(run.state().loading && run.working() == 1);
    assert!(shown(&run, "Loading") && shown(&run, "Cancel"));
    // The page is alive while it waits: another page and back.
    tap(&mut run, &mut r, "About");
    tap(&mut run, &mut r, "Load");
    wait(&mut run, &mut r);
    assert_eq!(run.working(), 0);
    let answer = run.state().loaded.clone().unwrap();
    assert!(
        answer.starts_with("Read ") && answer.ends_with("on another thread"),
        "{answer}"
    );
    assert!(shown(&run, &answer) && !shown(&run, "Cancel"));
}

#[test]
fn cancel_drops_the_work_and_load_again_asks_once() {
    let (mut run, mut r) = start();
    run.send(Msg::Page(3));
    run.send(Msg::Load);
    run.frame(&mut r).unwrap();
    tap(&mut run, &mut r, "Cancel");
    assert!(!run.state().loading);
    assert_eq!(run.working(), 0);
    // Nothing comes of it, however long it is waited for.
    std::thread::sleep(std::time::Duration::from_millis(900));
    run.tick(900);
    assert_eq!(run.state().loaded, None);

    // Twice in a row is one piece of work.
    run.send(Msg::Load);
    run.send(Msg::Load);
    assert_eq!(run.working(), 1);
    wait(&mut run, &mut r);
    assert!(run.state().loaded.is_some());
    assert!(!run.lost().any());
}

/// The Buy buttons of the rows on show, top to bottom.
fn buy_rects(run: &Run) -> Vec<fusuma::render::Rect> {
    let mut v: Vec<_> = run
        .tree()
        .semantics()
        .filter(|s| s.name == "Buy")
        .map(|s| s.rect)
        .collect();
    v.sort_by_key(|r| r.y);
    v
}

#[test]
fn the_rows_follow_the_screens_scale_and_the_text_size_and_never_overlap() {
    for (scale, text) in [(100, 100), (200, 100), (100, 200), (200, 150), (300, 100)] {
        let mut run = Run::new(1200, 900);
        let mut r = Embedded::new(Frame::new(1200, 900, vec![0u16; 1200 * 900]).unwrap());
        run.frame(&mut r).unwrap();
        run.resized(1200, 900, scale);
        run.set_text_scale(text);
        run.frame(&mut r).unwrap();
        let rects = buy_rects(&run);
        assert!(rects.len() >= 3, "{scale}/{text}: {rects:?}");
        for w in rects.windows(2) {
            let (a, b) = (w[0], w[1]);
            assert!(
                b.y >= a.bottom(),
                "scale {scale}, text {text}: a row overlaps the next: {a:?} and {b:?}"
            );
        }
    }
}
