//! Steady-state allocations of transformed draws and isolated layers.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use allocation_counter::measure;
use fusuma_render::{Affine, Color, Compose, Filter, Gradient, Rect, Renderer};

#[test]
fn regression_renderer_preserves_auto_traits() {
    fn send<T: Send>() {}
    send::<sumie::Rgba>();
    // Run-time text's pre-existing RefCell is not Sync.
    #[cfg(not(feature = "text"))]
    {
        fn sync<T: Sync>() {}
        sync::<sumie::Rgba>();
    }
}

#[test]
fn regression_reused_layer_buffers_match_fresh_after_size_and_content_changes() {
    fn draw(r: &mut sumie::Rgba, size: u32, shift: (i32, i32)) {
        r.clear(Color::rgb(20, 40, 60)).unwrap();
        let rect = Rect::new(8, 8, size, size);
        assert!(
            r.push_filter_layer(
                rect,
                Filter::DropShadow {
                    offset: shift,
                    sigma: 2,
                    color: Color::rgba(220, 30, 50, 180),
                }
            )
            .unwrap()
        );
        assert!(r.push_compose_layer(rect, Compose::Copy).unwrap());
        r.fill_rect(
            Rect::new(10, 10, size / 2, size / 2),
            0,
            Color::rgba(10, 230, 20, 120),
        )
        .unwrap();
        r.pop_layer().unwrap();
        r.pop_layer().unwrap();
    }
    let mut reused = sumie::new(64, 64).unwrap();
    for (size, shift) in [(32, (3, 2)), (12, (-3, -2)), (32, (-2, 1))] {
        let mut fresh = sumie::new(64, 64).unwrap();
        draw(&mut reused, size, shift);
        draw(&mut fresh, size, shift);
        assert_eq!(sumie::rgba8(&reused), sumie::rgba8(&fresh));
    }
}

#[test]
fn regression_mask_and_shadow_layers_reuse_buffers_after_warmup() {
    let mut r = sumie::new(64, 64).unwrap();
    let mask = [128u8; 16 * 16];
    let draw = |r: &mut sumie::Rgba| {
        assert!(r.push_mask_layer(Rect::new(4, 4, 16, 16), &mask).unwrap());
        r.fill_rect(Rect::new(4, 4, 16, 16), 0, Color::WHITE)
            .unwrap();
        r.pop_layer().unwrap();
        assert!(
            r.push_filter_layer(
                Rect::new(4, 4, 16, 16),
                Filter::DropShadow {
                    offset: (1, 2),
                    sigma: 1,
                    color: Color::BLACK,
                }
            )
            .unwrap()
        );
        r.fill_rect(Rect::new(4, 4, 16, 16), 0, Color::WHITE)
            .unwrap();
        r.pop_layer().unwrap();
    };
    draw(&mut r);
    let info = measure(|| draw(&mut r));
    assert_eq!(info.count_total, 0, "{info:?}");
}

#[test]
fn regression_transformed_draw_reuses_scratch_after_warmup() {
    let mut r = sumie::new(64, 64).unwrap();
    r.transform(Affine::translate(0.5, 0.5)).unwrap();
    let draw = |r: &mut sumie::Rgba| {
        r.fill_gradient(
            Rect::new(3, 3, 30, 30),
            0,
            Gradient::vertical(Color::BLACK, Color::WHITE),
        )
        .unwrap();
    };
    draw(&mut r);
    let info = measure(|| draw(&mut r));
    assert_eq!(info.count_total, 0, "{info:?}");
}

#[test]
fn regression_isolated_layers_reuse_buffers_after_warmup() {
    let mut r = sumie::new(64, 64).unwrap();
    let draw = |r: &mut sumie::Rgba| {
        assert!(
            r.push_compose_layer(Rect::new(4, 4, 24, 24), Compose::Copy)
                .unwrap()
        );
        r.fill_rect(Rect::new(5, 5, 10, 10), 0, Color::WHITE)
            .unwrap();
        r.pop_layer().unwrap();
        assert!(
            r.push_filter_layer(Rect::new(4, 4, 24, 24), Filter::Blur(1))
                .unwrap()
        );
        r.fill_rect(Rect::new(5, 5, 10, 10), 0, Color::WHITE)
            .unwrap();
        r.pop_layer().unwrap();
    };
    draw(&mut r);
    let info = measure(|| draw(&mut r));
    assert_eq!(info.count_total, 0, "{info:?}");
}
