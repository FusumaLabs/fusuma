//! Regression checks for the native-testable UIKit gallery host.

use fusuma_gallery_ios::Host;
use fusuma_platform_mobile::{Display, ios};

#[test]
fn regression_host_draws_gallery_and_tracks_safe_area_keyboard_and_touch() {
    let mut host = Host::new();
    let mut display = ios::display(390.0, 844.0, 1.0, 0, 0);
    display.inset_top = 44;
    display.inset_bottom = 34;
    assert!(host.set_display(display));
    assert_eq!(host.display().content().y, 44);
    assert!(host.frame(16));
    let pixels = host.pixels();
    assert_eq!(pixels.len(), 390 * 844);
    assert!(pixels.iter().any(|&p| p != 0));
    let old = pixels.to_vec();
    assert!(!host.set_display(display));
    host.touch(ios::PHASE_BEGAN, 150.0, 150.0);
    host.touch(ios::PHASE_ENDED, 150.0, 150.0);
    let _ = host.frame(16);
    display.keyboard = 300;
    assert!(host.set_display(display));
    assert_eq!(host.display().content().h, 500);
    assert!(host.frame(16));
    assert_ne!(host.pixels(), old);
    assert!(!host.set_display(Display::default()));
    let huge = Display {
        width: 5000,
        height: 5000,
        ..display
    };
    assert!(!host.set_display(huge));
    assert_eq!(host.display(), display);
}
