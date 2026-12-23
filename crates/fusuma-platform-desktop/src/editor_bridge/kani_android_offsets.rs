//! Bounded checks of the production Android UTF-8/UTF-16 offset translators.

use super::{to_byte, to_utf16};

#[kani::proof]
#[kani::unwind(24)]
fn android_utf8_utf16_boundaries_round_trip() {
    // One fixed text covers ASCII, a two-byte UTF-8 scalar and a surrogate
    // pair. Symbolic offsets cover every legal boundary, each invalid byte
    // boundary, the split surrogate, and one out-of-range value in each unit.
    let text = "aé😀b";
    let byte: usize = kani::any();
    let units: usize = kani::any();
    kani::assume(byte <= 9 && units <= 6);

    let valid_byte = matches!(byte, 0 | 1 | 3 | 7 | 8);
    let valid_units = matches!(units, 0 | 1 | 2 | 4 | 5);
    assert_eq!(to_utf16(text, byte).is_some(), valid_byte);
    assert_eq!(to_byte(text, units).is_some(), valid_units);
    if let Some(converted) = to_utf16(text, byte) {
        assert_eq!(to_byte(text, converted), Some(byte));
    }
    if let Some(converted) = to_byte(text, units) {
        assert_eq!(to_utf16(text, converted), Some(units));
    }
}
