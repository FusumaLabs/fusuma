#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A virtual list whose rows are of different heights: a tall one every fifth row.

use fusuma::{App, Children, Env, Program, Runner, Task, text, text_fmt, virtual_rows};
use fusuma_render::Point;
use fusuma_render_vello_cpu::VelloCpu;
use fusuma_ui::{Length, Pointer};

const ROWS: usize = 3000;

fn tall(i: usize) -> u32 {
    if i.is_multiple_of(5) { 90 } else { 30 }
}

struct Book;

impl Program for Book {
    type State = ();
    type Msg = ();

    fn init() {}

    fn update(_: &mut (), (): ()) -> Task<()> {
        Task::none()
    }

    fn view<'a>(_: &'a (), _: &Env) -> impl Children<()> + 'a {
        (
            text("book"),
            virtual_rows(ROWS, 30, 10, |i| text_fmt(format_args!("SYM{i}")))
                .heights(tall)
                .height(Length::Fixed(200)),
        )
    }
}

type Run = Runner<Book, 128, 32, 0>;

fn syms(run: &Run) -> Vec<(usize, i32)> {
    run.tree()
        .semantics()
        .filter_map(|s| {
            let i: usize = s.name.strip_prefix("SYM")?.parse().ok()?;
            Some((i, run.tree().rect(s.id)?.y))
        })
        .collect()
}

#[test]
fn rows_of_different_heights_follow_the_scroll_and_each_row_shows_its_own_text() {
    let mut run = Run::new(320, 320);
    let mut r: VelloCpu = fusuma_render_vello_cpu::new(320, 320).unwrap();
    run.frame(&mut r).unwrap();
    let first = syms(&run);
    assert_eq!(first[0].0, 0);
    let before = run.tree().len();
    run.pointer(Pointer::Wheel(Point::new(10, first[0].1 + 5), 5000));
    for _ in 0..200 {
        let more = run.tick(16);
        run.frame(&mut r).unwrap();
        if !more {
            break;
        }
    }
    let now = syms(&run);
    assert!(now[0].0 > 50, "{now:?}");
    assert!(now.windows(2).all(|w| w[1].0 == w[0].0 + 1), "{now:?}");
    assert_eq!(run.tree().len(), before);
    // The text of a row sits at the top of its own box, and the boxes follow each other by their heights.
    let tall_ones: Vec<_> = now.windows(2).map(|w| w[1].1 - w[0].1).collect();
    for (k, d) in tall_ones.iter().enumerate() {
        assert_eq!(*d as u32, tall(now[k].0), "row {}", now[k].0);
    }
}
