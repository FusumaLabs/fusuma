#![cfg(all(
    feature = "std",
    feature = "sumie",
    feature = "text",
    feature = "fonts-fusuma"
))]
//! CPU retained-label workload; see `scripts/bench/retained_ink.md` for the execution contract.

use fusuma_render::{Point, Probe, Rect};
use fusuma_ui::{CrossAlign, Length, NodeId, RoleMetrics, Style, TextRole, Theme, Tree};
use std::{hint::black_box, time::Instant};
use sumie::Rgba;

const NODES: usize = 128;
const PLAIN: &str = "Elevation I";
const ACCENTED: &str = "ÎÉlévation Î";

fn surface(screen: Rect) -> Rgba {
    let mut surface = sumie::new(screen.w, screen.h).expect("surface dimensions");
    surface.set_fonts(fusuma::fonts::FontSet::choose(Some("fusuma"), None, None).expect("fonts"));
    surface.set_run_time_text(true);
    surface
}

struct Case {
    tree: Tree<NODES>,
    actual: Rgba,
    theme: Theme,
    screen: Rect,
    counter: NodeId,
    counter_rect: Rect,
    title_rects: Vec<Rect>,
    overhang_pixels: usize,
}

fn setup(count: usize, title: &str) -> Case {
    let screen = Rect::new(0, 0, 800, 160 + u32::try_from(count).expect("count") * 96);
    let mut theme = Theme::FUSUMA.scaled(150);
    // Deliberately retain the known hosted-overhang fixture rather than depending on a
    // role's default size; the pixel witness below proves it actually overhangs.
    theme.text.title = RoleMetrics::new(53, 64, 0);
    let mut tree = Tree::<NODES>::new();
    let root = tree
        .column(None, Style::new().padding(24).align(CrossAlign::Start))
        .expect("root");
    tree.set_gap(root, 24);
    let mut titles = Vec::with_capacity(count);
    for _ in 0..count {
        titles.push(
            tree.label(Some(root), title, TextRole::Title)
                .expect("title"),
        );
    }
    let counter = tree
        .label(Some(root), "12", TextRole::Body)
        .expect("counter");
    let mut actual = surface(screen);
    tree.update(&actual, &theme, screen);
    let measured = tree.rect(counter).expect("counter layout");
    tree.set_style(counter, Style::new().width(Length::Fixed(measured.w)));
    tree.update(&actual, &theme, screen);
    let counter_rect = tree.rect(counter).expect("fixed counter layout");
    assert!(
        !counter_rect.is_empty(),
        "the changing counter has visible allocation"
    );
    let title_rects = titles
        .into_iter()
        .map(|id| tree.rect(id).expect("title layout"))
        .collect::<Vec<_>>();
    assert!(
        title_rects
            .iter()
            .all(|rect| rect.bottom() < counter_rect.y)
    );
    assert_eq!(
        tree.paint_frame(&mut actual, &theme, screen)
            .expect("initial paint"),
        Some(screen)
    );
    // Examine the first title alone. A visible pixel in its surrounding gap, outside all
    // allocations, witnesses real hosted ink rather than an unrelated counter glyph.
    let first = title_rects[0];
    let mut overhang_pixels = 0;
    for y in (first.y - 20).max(0)..(first.bottom() + 20).min(screen.bottom()) {
        for x in (first.x - 20).max(0)..(first.right() + 20).min(screen.right()) {
            let p = Point::new(x, y);
            if !counter_rect.contains(p)
                && !title_rects.iter().any(|rect| rect.contains(p))
                && actual.pixel(x, y).expect("surface pixel") != theme.colors.background
            {
                overhang_pixels += 1;
            }
        }
    }
    if title == ACCENTED {
        assert!(
            overhang_pixels > 0,
            "accented titles must actually paint outside their allocations"
        );
    }
    let case = Case {
        tree,
        actual,
        theme,
        screen,
        counter,
        counter_rect,
        title_rects,
        overhang_pixels,
    };
    assert_full_pixels(&case);
    case
}

fn assert_full_pixels(case: &Case) {
    let mut copy = case.tree.clone();
    let mut fresh = surface(case.screen);
    copy.invalidate();
    copy.update(&fresh, &case.theme, case.screen);
    copy.paint_frame(&mut fresh, &case.theme, case.screen)
        .expect("fresh paint");
    for y in 0..case.screen.h as i32 {
        for x in 0..case.screen.w as i32 {
            assert_eq!(
                case.actual.pixel(x, y),
                fresh.pixel(x, y),
                "retained/full mismatch at {x},{y}"
            );
        }
    }
}

struct Measurement {
    set_ns: u128,
    update_ns: u128,
    paint_ns: u128,
    damage: Vec<Rect>,
    presentation: Rect,
}

fn step(case: &mut Case, value: &str) -> Measurement {
    let start = Instant::now();
    case.tree.set_text(case.counter, value);
    let set_ns = start.elapsed().as_nanos();
    let start = Instant::now();
    case.tree.update(&case.actual, &case.theme, case.screen);
    let update_ns = start.elapsed().as_nanos();
    assert_eq!(
        case.tree.rect(case.counter),
        Some(case.counter_rect),
        "fixed counter footprint"
    );
    let start = Instant::now();
    let presentation = case
        .tree
        .paint_frame(&mut case.actual, &case.theme, case.screen)
        .expect("retained paint")
        .expect("counter change must damage");
    let paint_ns = start.elapsed().as_nanos();
    let damage = case.tree.frame_rects().to_vec();
    assert!(!damage.is_empty(), "dirty frame must report regions");
    // Correctness and collection are deliberately outside the intervals above.
    assert_full_pixels(case);
    Measurement {
        set_ns,
        update_ns,
        paint_ns,
        damage,
        presentation,
    }
}

#[test]
fn retained_ink_workload_checks_real_overhang_and_fresh_pixels() {
    let mut case = setup(1, ACCENTED);
    let first = step(&mut case, "21");
    let second = step(&mut case, "12");
    assert!(
        first
            .presentation
            .contains(Point::new(case.counter_rect.x, case.counter_rect.y))
    );
    assert!(
        second
            .presentation
            .contains(Point::new(case.counter_rect.x, case.counter_rect.y))
    );
}

#[test]
#[ignore = "controlled release-only CPU benchmark; see scripts/bench/retained_ink.md"]
fn dense_retained_ink_update_probe() {
    #[allow(
        clippy::assertions_on_constants,
        reason = "debug test builds may compile but must not report timings"
    )]
    assert!(!cfg!(debug_assertions), "run the release executable");
    let samples: usize = std::env::var("Q24_SAMPLES")
        .unwrap_or_else(|_| "30".into())
        .parse()
        .expect("Q24_SAMPLES must be an integer");
    assert!((1..=100).contains(&samples), "Q24_SAMPLES must be 1..=100");
    println!(
        "Q24_META executable={:?} samples={samples} renderer=Sumie-RGBA8-cpu timing=wall_ns",
        std::env::current_exe().expect("executable")
    );
    for count in [1, 8, 32, 96] {
        // Forward/reverse by sample makes position in each pair explicit; each workload
        // keeps its own warmed renderer and alternating counter state.
        let mut plain = setup(count, PLAIN);
        let mut accented = setup(count, ACCENTED);
        for (name, c) in [("plain", &plain), ("accented", &accented)] {
            println!(
                "Q24_CASE case={name} titles={count} screen={}x{} counter={}x{} nodes={} actual_overhang_pixels={}",
                c.screen.w,
                c.screen.h,
                c.counter_rect.w,
                c.counter_rect.h,
                c.tree.len(),
                c.overhang_pixels
            );
            assert_eq!(c.title_rects.len(), count);
        }
        for sample in 0..samples {
            let value = if sample % 2 == 0 { "21" } else { "12" };
            let order = if sample % 2 == 0 { [0, 1] } else { [1, 0] };
            for (position, which) in order.into_iter().enumerate() {
                let (name, c) = if which == 0 {
                    ("plain", &mut plain)
                } else {
                    ("accented", &mut accented)
                };
                let m = step(c, value);
                let sum: u64 = m
                    .damage
                    .iter()
                    .map(|r| u64::from(r.w) * u64::from(r.h))
                    .sum();
                println!(
                    "Q24_SAMPLE case={name} titles={count} sample={sample} order={position} set_ns={} update_ns={} paint_ns={} rect_count={} rect_area_sum={} presentation={},{},{},{} pixel_equal=true",
                    m.set_ns,
                    m.update_ns,
                    m.paint_ns,
                    m.damage.len(),
                    sum,
                    m.presentation.x,
                    m.presentation.y,
                    m.presentation.w,
                    m.presentation.h
                );
                for (index, rect) in m.damage.iter().enumerate() {
                    println!(
                        "Q24_RECT case={name} titles={count} sample={sample} index={index} x={} y={} w={} h={}",
                        rect.x, rect.y, rect.w, rect.h
                    );
                }
                black_box(m);
            }
        }
    }
}
