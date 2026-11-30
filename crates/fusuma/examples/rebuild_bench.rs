#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::cast_possible_truncation
)]
//! How long one `view` + `rebuild` costs as the page grows, with nothing changed and with one row changed.
//! Run: `cargo run --release -p fusuma --example rebuild_bench`.

use std::time::Instant;

use fusuma::{Host, button, column, each, row, text_fmt, virtual_list};
use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, NodeId, Style, Theme, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Pick(u32),
    Row(usize),
}

const THEME: Theme = Theme::DARK;

fn view(data: &[u32], hot: u32) -> impl fusuma::View<Msg> + '_ {
    column((each(
        data,
        |i| *i,
        move |i| {
            row((
                text_fmt(format_args!("row {i}{}", if *i == hot { "!" } else { "" })),
                button("pick").on_press(Msg::Pick(*i)),
            ))
            .gap(4)
        },
    ),))
}

fn run<const N: usize, const K: usize>(rows: usize) {
    let mut tree: Box<Tree<N>> = Box::new(Tree::new());
    let root: NodeId = tree
        .column(
            None,
            Style::new().gap(2).padding(4).align(CrossAlign::Start),
        )
        .unwrap();
    let mut host: Box<Host<Msg, K>> = Box::new(Host::new());
    let measure = fusuma_render_vello_cpu::new(8, 8).unwrap();
    let data: Vec<u32> = (0..rows as u32).collect();

    let t = Instant::now();
    host.sync_children(&mut tree, root, &(view(&data, u32::MAX),))
        .unwrap();
    let first = t.elapsed();
    tree.update(&measure, &THEME, Rect::new(0, 0, 400, 800));

    let reps = 50u32;
    let mut sync_same = 0u128;
    let mut sync_one = 0u128;
    let mut layout_one = 0u128;
    for k in 0..reps {
        let t = Instant::now();
        host.sync_children(&mut tree, root, &(view(&data, u32::MAX),))
            .unwrap();
        sync_same += t.elapsed().as_micros();

        let t = Instant::now();
        host.sync_children(&mut tree, root, &(view(&data, k % rows as u32),))
            .unwrap();
        sync_one += t.elapsed().as_micros();

        let t = Instant::now();
        tree.update(&measure, &THEME, Rect::new(0, 0, 400, 800));
        layout_one += t.elapsed().as_micros();
    }
    println!(
        "{rows:>5} rows ({:>5} nodes): first build {:>7} us | rebuild unchanged {:>6} us | rebuild 1 text {:>6} us | layout after 1 text {:>6} us",
        rows * 3 + 1,
        first.as_micros(),
        sync_same / u128::from(reps),
        sync_one / u128::from(reps),
        layout_one / u128::from(reps),
    );
}

/// The same rows as a virtual list: the tree holds a pool of rows, however long the list is.
fn run_virtual(rows: usize) {
    let mut tree: Box<Tree<64>> = Box::new(Tree::new());
    let root: NodeId = tree.column(None, Style::new().padding(4)).unwrap();
    let mut host: Box<Host<Msg, 8>> = Box::new(Host::new());
    let measure = fusuma_render_vello_cpu::new(8, 8).unwrap();
    let names: Vec<String> = (0..rows).map(|i| format!("row {i}")).collect();
    let view = || (virtual_list(names.len(), 24, 30, |i| names[i].as_str()).on_pick(Msg::Row),);
    let t = Instant::now();
    host.sync_children(&mut tree, root, &view()).unwrap();
    let first = t.elapsed();
    tree.update(&measure, &THEME, Rect::new(0, 0, 400, 600));
    let reps = 50u32;
    let t = Instant::now();
    for _ in 0..reps {
        host.sync_children(&mut tree, root, &view()).unwrap();
    }
    println!(
        "{rows:>5} rows as a virtual list (pool of 30, tree of 64): first build {:>5} us | rebuild {:>4} us",
        first.as_micros(),
        t.elapsed().as_micros() / u128::from(reps)
    );
}

fn main() {
    run::<1024, 512>(100);
    run::<4096, 1536>(400);
    run::<16384, 6144>(1600);
    run_virtual(1600);
    run_virtual(100_000);
}
