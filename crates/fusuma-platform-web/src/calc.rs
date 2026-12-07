//! The host's arithmetic, apart from the browser so a test can run it anywhere: the pixel ratio the canvas is drawn at, its size,
//! and where a touch lands.

/// The pixel ratio to draw at: the screen's (at least 0.5), or what the address asks for (`?dpr=0.7`) when that is a number,
/// held between 0.5 and the screen's.
#[must_use]
pub fn pixel_ratio(screen: f64, asked: Option<&str>) -> f64 {
    let screen = if screen.is_nan() {
        1.0
    } else {
        screen.max(0.5)
    };
    asked
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .map_or(screen, |v| v.clamp(0.5, screen))
}

/// The canvas's size in device pixels for a window of `css_w` by `css_h` CSS pixels less a `bar` over it: at least 64 each way, at most 8192.
#[must_use]
pub fn canvas_size(css_w: f64, css_h: f64, bar: f64, dpr: f64) -> (u32, u32) {
    let h = css_h - bar;
    (
        ((css_w * dpr).round() as u32).clamp(64, 8192),
        ((h * dpr).round() as u32).clamp(64, 8192),
    )
}

/// Device pixels one CSS pixel is along an axis of a canvas of `canvas_px` pixels shown `shown_css` CSS pixels long. It is the
/// canvas's real shown size and not the pixel ratio: on a phone `100vh` is taller than the visible window (the address bar), so
/// the canvas is shown stretched, and a fixed ratio would land a touch off the finger. `fallback` when nothing is shown.
#[must_use]
pub fn touch_scale(canvas_px: u32, shown_css: f64, fallback: f64) -> f64 {
    if shown_css > 0.0 {
        f64::from(canvas_px) / shown_css
    } else {
        fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ratio_is_the_screens_unless_the_address_asks_for_less() {
        assert_eq!(pixel_ratio(2.0, None), 2.0);
        assert_eq!(pixel_ratio(2.0, Some("0.7")), 0.7);
        assert_eq!(
            pixel_ratio(2.0, Some("5")),
            2.0,
            "never more than the screen has"
        );
        assert_eq!(pixel_ratio(2.0, Some("0.1")), 0.5, "never under a half");
        assert_eq!(pixel_ratio(2.0, Some("abc")), 2.0);
        assert_eq!(pixel_ratio(2.0, Some("inf")), 2.0);
        assert_eq!(pixel_ratio(2.0, Some("NaN")), 2.0);
        assert_eq!(pixel_ratio(0.2, None), 0.5);
        assert_eq!(pixel_ratio(f64::NAN, None), 1.0);
    }

    #[test]
    fn the_canvas_is_the_window_less_the_bar_in_device_pixels() {
        assert_eq!(canvas_size(800.0, 600.0, 44.0, 2.0), (1600, 1112));
        assert_eq!(canvas_size(800.0, 600.0, 0.0, 1.0), (800, 600));
        assert_eq!(canvas_size(10.0, 10.0, 0.0, 1.0), (64, 64));
        assert_eq!(
            canvas_size(100.0, 70.0, 60.0, 1.0),
            (100, 64),
            "a bar cannot take the whole height"
        );
        assert_eq!(canvas_size(99_999.0, 99_999.0, 0.0, 3.0), (8192, 8192));
    }

    #[test]
    fn a_touch_is_scaled_by_what_is_shown_not_by_the_ratio() {
        // 2x screen, but the canvas is shown 10 % taller than it was made for.
        let shown = 600.0 * 1.1;
        let s = touch_scale(1200, shown, 2.0);
        assert!((s - 1200.0 / 660.0).abs() < 1e-9);
        assert!((s - 2.0).abs() > 0.1, "the fixed ratio would be off");
        assert_eq!(touch_scale(1200, 0.0, 2.0), 2.0);
        assert_eq!(touch_scale(1200, -1.0, 1.5), 1.5);
    }
}
