#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
//! A trading screen: an order book (two sides of 40 levels) and a watchlist of 200 symbols, a few cells changing per tick.
//! Compares making the whole view each tick with making only the rows whose numbers changed (`lazy`).
//! Run: `cargo run --release -p fusuma --example trading_bench`.

use std::time::Instant;

use fusuma::{Host, column, each, lazy, row, text_fmt};
use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, NodeId, Style, Theme, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {}

const THEME: Theme = Theme::DARK;
const LEVELS: usize = 40;
const SYMBOLS: usize = 200;

#[derive(Clone, Copy)]
struct Level {
    price: u32,
    qty: u32,
}

struct Market {
    bids: Vec<Level>,
    asks: Vec<Level>,
    last: Vec<u32>,
    seed: u64,
}

impl Market {
    fn new() -> Self {
        Self {
            bids: (0..LEVELS)
                .map(|i| Level {
                    price: 10_000 - i as u32,
                    qty: 100,
                })
                .collect(),
            asks: (0..LEVELS)
                .map(|i| Level {
                    price: 10_001 + i as u32,
                    qty: 100,
                })
                .collect(),
            last: (0..SYMBOLS as u32).map(|i| 5_000 + i).collect(),
            seed: 1,
        }
    }

    fn rnd(&mut self, n: usize) -> usize {
        self.seed = self
            .seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.seed >> 33) as usize % n
    }

    /// One tick: three order book levels and two quotes change.
    fn tick(&mut self) {
        for _ in 0..3 {
            let i = self.rnd(LEVELS);
            if self.rnd(2) == 0 {
                self.bids[i].qty += 1;
            } else {
                self.asks[i].qty += 1;
            }
        }
        for _ in 0..2 {
            let i = self.rnd(SYMBOLS);
            self.last[i] += 1;
        }
    }
}

fn level_row(l: Level) -> impl fusuma::View<Msg> {
    row((
        text_fmt(format_args!("{}.{:02}", l.price / 100, l.price % 100)),
        text_fmt(format_args!("{}", l.qty)),
        text_fmt(format_args!(
            "{}",
            u64::from(l.price) * u64::from(l.qty) / 100
        )),
    ))
    .gap(8)
}

fn plain(m: &Market) -> impl fusuma::Children<Msg> + '_ {
    (
        column((each(&m.bids, |l| l.price, |l| level_row(*l)),)),
        column((each(&m.asks, |l| l.price, |l| level_row(*l)),)),
        column((each(
            &m.last,
            |p| *p,
            |p| row((text_fmt(format_args!("SYM")), text_fmt(format_args!("{p}")))).gap(8),
        ),)),
    )
}

fn memoised(m: &Market) -> impl fusuma::Children<Msg> + '_ {
    (
        column((each(
            &m.bids,
            |l| l.price,
            |l| {
                let l = *l;
                lazy(&(l.price, l.qty), move || level_row(l))
            },
        ),)),
        column((each(
            &m.asks,
            |l| l.price,
            |l| {
                let l = *l;
                lazy(&(l.price, l.qty), move || level_row(l))
            },
        ),)),
        column((each(
            &m.last,
            |p| *p,
            |p| {
                let p = *p;
                lazy(&p, move || {
                    row((text_fmt(format_args!("SYM")), text_fmt(format_args!("{p}")))).gap(8)
                })
            },
        ),)),
    )
}

macro_rules! run {
    ($name:expr, $view:ident) => {{
        let name: &str = $name;
        let mut tree: Box<Tree<4096>> = Box::new(Tree::new());
        let root: NodeId = tree
            .column(
                None,
                Style::new().gap(2).padding(4).align(CrossAlign::Start),
            )
            .unwrap();
        let mut host: Box<Host<Msg, 16>> = Box::new(Host::new());
        let measure = fusuma_render_vello_cpu::new(8, 8).unwrap();
        let mut m = Market::new();
        host.sync_children(&mut tree, root, &$view(&m)).unwrap();
        tree.update(&measure, &THEME, Rect::new(0, 0, 800, 4000));

        let ticks = 400u32;
        let (mut sync, mut layout) = (0u128, 0u128);
        for _ in 0..ticks {
            m.tick();
            let t = Instant::now();
            host.sync_children(&mut tree, root, &$view(&m)).unwrap();
            sync += t.elapsed().as_nanos();
            let t = Instant::now();
            tree.update(&measure, &THEME, Rect::new(0, 0, 800, 4000));
            layout += t.elapsed().as_nanos();
        }
        println!(
            "{name:>9}: view+rebuild {:>7} ns/tick | layout {:>7} ns/tick | {} nodes",
            sync / u128::from(ticks),
            layout / u128::from(ticks),
            tree.len()
        );
    }};
}

fn main() {
    println!("order book 2x{LEVELS} levels + {SYMBOLS} symbols, 5 cells change per tick");
    run!("plain", plain);
    run!("lazy", memoised);
}
