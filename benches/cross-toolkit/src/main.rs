//! The same dashboard laid out by Fusuma and by iced (its `Null` renderer, so no text and no drawing: layout only), on the same
//! screen: 36 cards in a grid of 4 columns, each a header row and 5 rows of three filling cells (about 900 widgets).
//!
//! Three numbers for each: a layout from scratch (the page gets another width), what a frame costs when one cell changed (iced builds
//! its whole view again and lays it out; Fusuma builds nothing and lays out the cell), and the allocations of the from-scratch pass.
//!
//! Run: `cargo run --release` in this directory.
#![allow(clippy::cast_precision_loss)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use fusuma_render::Rect;
use fusuma_ui::{CrossAlign, Length, NodeId, Style, Theme, Tree};
use iced_core::layout::Limits;
use iced_core::widget::Tree as IcedTree;
use iced_core::{Element, Length as L, Size, Theme as IcedTheme};
use iced_widget::{column, grid, row, space};

const CARDS: usize = 36;
const ROWS: usize = 5;
/// What a card comes to: 16 padding, a 20 header, five rows of 18, and 5 gaps of 4.
const CARD_H: f32 = 146.0;
const WIDE: u32 = 1280;
const NARROW: u32 = 1000;

/// Counts allocations, for the last number.
struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
// SAFETY: forwards to the system allocator and only counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static A: Counting = Counting;

fn allocations(f: impl FnOnce()) -> usize {
    let before = ALLOCS.load(Ordering::Relaxed);
    f();
    ALLOCS.load(Ordering::Relaxed) - before
}

fn nanos(runs: u32, mut f: impl FnMut(u32)) -> f64 {
    for k in 0..runs / 10 {
        f(k);
    }
    let at = Instant::now();
    for k in 0..runs {
        f(k);
    }
    at.elapsed().as_nanos() as f64 / f64::from(runs)
}

// ---- Fusuma ----

struct Ours {
    tree: Tree<1200>,
    cell: NodeId,
}

fn ours() -> Ours {
    let mut tree = Tree::<1200>::new();
    let root = tree
        .column(None, Style::new().padding(8).width(Length::Fill(1)))
        .unwrap();
    let grid = tree
        .grid(
            Some(root),
            4,
            Style::new()
                .gap(8)
                .row_gap(8)
                .width(Length::Fill(1))
                .align(CrossAlign::Stretch),
        )
        .unwrap();
    let mut cell = root;
    for _ in 0..CARDS {
        let card = tree
            .column(
                Some(grid),
                Style::new().padding(8).gap(4).align(CrossAlign::Stretch),
            )
            .unwrap();
        let head = tree.row(Some(card), Style::new().gap(4)).unwrap();
        for w in [Length::Fixed(20), Length::Fill(1), Length::Fixed(20)] {
            tree.spacer(Some(head), Style::new().width(w).height(Length::Fixed(20)))
                .unwrap();
        }
        for _ in 0..ROWS {
            let r = tree.row(Some(card), Style::new().gap(4)).unwrap();
            for _ in 0..3 {
                cell = tree
                    .spacer(
                        Some(r),
                        Style::new()
                            .width(Length::Fill(1))
                            .height(Length::Fixed(18)),
                    )
                    .unwrap();
            }
        }
    }
    Ours { tree, cell }
}

// ---- iced ----

/// A renderer that draws nothing: iced's own is compiled in debug builds only.
struct Null;

impl iced_core::Renderer for Null {
    fn start_layer(&mut self, _: iced_core::Rectangle) {}
    fn end_layer(&mut self) {}
    fn start_transformation(&mut self, _: iced_core::Transformation) {}
    fn end_transformation(&mut self) {}
    fn fill_quad(&mut self, _: iced_core::renderer::Quad, _: impl Into<iced_core::Background>) {}
    fn reset(&mut self, _: iced_core::Rectangle) {}
    fn allocate_image(
        &mut self,
        _: &iced_core::image::Handle,
        _: impl FnOnce(Result<iced_core::image::Allocation, iced_core::image::Error>) + Send + 'static,
    ) {
    }
}

type El = Element<'static, (), IcedTheme, Null>;

/// The page as iced would build it in `view`. `tall` is the height of the changing cell.
fn iced_view(tall: f32) -> El {
    let cells = move |last: bool| -> El {
        let h = if last { tall } else { 18.0 };
        row([
            space().width(L::Fill).height(h).into(),
            space().width(L::Fill).height(18.0).into(),
            space().width(L::Fill).height(18.0).into(),
        ])
        .spacing(4.0)
        .into()
    };
    let cards: Vec<El> = (0..CARDS)
        .map(|c| {
            let head: El = row([
                space().width(20.0).height(20.0).into(),
                space().width(L::Fill).height(20.0).into(),
                space().width(20.0).height(20.0).into(),
            ])
            .spacing(4.0)
            .into();
            let mut kids = vec![head];
            for r in 0..ROWS {
                kids.push(cells(c == CARDS - 1 && r == ROWS - 1));
            }
            column(kids).spacing(4.0).padding(8.0).into()
        })
        .collect();
    column([
        // iced's grid gives every cell the same height (it cannot ask the cells); the cards are 146 tall, which is what ours come to.
        grid(cards)
            .columns(4)
            .spacing(8.0)
            .height(L::Fixed(CARD_H * 9.0 + 8.0 * 8.0))
            .into(),
    ])
    .padding(8.0)
    .width(L::Fill)
    .into()
}

fn iced_layout(el: &mut El, tree: &mut IcedTree, width: u32) -> iced_core::layout::Node {
    let limits = Limits::new(Size::ZERO, Size::new(width as f32, 20_000.0));
    el.as_widget_mut().layout(tree, &Null, &limits)
}

fn main() {
    let screen = fusuma_render_vello_cpu::new(8, 8).unwrap();
    let theme = Theme::CYBERDECK;
    let bounds = |w: u32| Rect::new(0, 0, w, 20_000);

    let mut a = ours();
    a.tree.update(&screen, &theme, bounds(WIDE));
    println!("widgets: ours {}", a.tree.len());

    let mut el = iced_view(18.0);
    let mut tree = IcedTree::new(el.as_widget());
    let node = iced_layout(&mut el, &mut tree, WIDE);
    // The same page: the same height, and the last card at the same place.
    let (mine, root) = (a.tree.rect(a.cell).unwrap(), a.tree.root_id().unwrap());
    let g = a.tree.first_child(root).unwrap();
    let c0 = a.tree.first_child(g).unwrap();
    let g_h = a.tree.rect(g).unwrap().h + 16;
    let lc = a.tree.parent_of(a.cell).unwrap();
    println!(
        "last row {:?} cell {:?}",
        a.tree.rect(lc),
        a.tree.rect(a.cell)
    );
    println!("grid {:?} first card {:?}", a.tree.rect(g), a.tree.rect(c0));
    println!("page height: fusuma {} iced {}", g_h, node.size().height);
    let grid = &node.children()[0];
    let last = grid
        .children()
        .last()
        .unwrap()
        .children()
        .last()
        .unwrap()
        .children()
        .last()
        .unwrap();
    println!(
        "last cell: fusuma {}x{} iced {}x{}",
        mine.w,
        mine.h,
        last.size().width,
        last.size().height
    );

    if std::env::var_os("PROFILE_OURS").is_some() {
        // For a profiler: only our from-scratch layout, for a while.
        let until = Instant::now() + std::time::Duration::from_secs(8);
        let mut k = 0u32;
        while Instant::now() < until {
            a.tree.update(
                &screen,
                &theme,
                bounds(if k.is_multiple_of(2) { NARROW } else { WIDE }),
            );
            k += 1;
        }
        return;
    }

    // From scratch: the page gets another width, so every card is laid out again.
    let full_ours = nanos(2000, |k| {
        a.tree.update(
            &screen,
            &theme,
            bounds(if k.is_multiple_of(2) { NARROW } else { WIDE }),
        );
    });
    let full_iced = nanos(2000, |k| {
        iced_layout(&mut el, &mut tree, if k.is_multiple_of(2) { NARROW } else { WIDE });
    });

    // A frame after one cell changed: iced builds the whole view again (the cost of its model) and lays it out; Fusuma lays out
    // what changed.
    a.tree.update(&screen, &theme, bounds(WIDE));
    let frame_ours = nanos(5000, |k| {
        let h = if k.is_multiple_of(2) { 30 } else { 18 };
        a.tree.set_style(
            a.cell,
            Style::new().width(Length::Fill(1)).height(Length::Fixed(h)),
        );
        a.tree.update(&screen, &theme, bounds(WIDE));
    });
    let frame_iced = nanos(500, |k| {
        let mut view = iced_view(if k.is_multiple_of(2) { 30.0 } else { 18.0 });
        let mut t = IcedTree::new(view.as_widget());
        iced_layout(&mut view, &mut t, WIDE);
    });
    // The same for iced without building: the layout of a view that is already there.
    let layout_iced = nanos(2000, |_| {
        iced_layout(&mut el, &mut tree, WIDE);
    });

    let al_ours = allocations(|| a.tree.update(&screen, &theme, bounds(NARROW)));
    let al_iced = allocations(|| {
        iced_layout(&mut el, &mut tree, WIDE);
    });

    println!("                                      fusuma         iced    ratio");
    println!(
        "from scratch (another width)     {:>9.1} µs {:>9.1} µs   {:.1}x",
        full_ours / 1e3,
        full_iced / 1e3,
        full_iced / full_ours
    );
    println!(
        "a cell changed, a whole frame    {:>9.1} µs {:>9.1} µs   {:.1}x",
        frame_ours / 1e3,
        frame_iced / 1e3,
        frame_iced / frame_ours
    );
    println!(
        "(iced's layout alone, no view)                {:>9.1} µs",
        layout_iced / 1e3
    );
    println!("allocations of one layout        {al_ours:>12} {al_iced:>12}");
}
