//! Bounded checks of the real caller-owned batch axis sizing path.
use super::{Axis, BatchError, Error, Extent, Scratch, Track, size_axes, size_axis};

// The full backing arrays are checked, not just the slices passed to the API.
fn short_batch_is_atomic(which: u8, short: u8, marker: u32, frozen: bool) {
    let a = [Track::Fixed(4), Track::Fraction { min: 3, weight: 2 }];
    let b = [Track::Fraction { min: 1, weight: 1 }];
    let axes = [
        Axis {
            tracks: &a,
            available: 20,
            gap: 1,
        },
        Axis {
            tracks: &b,
            available: 10,
            gap: 0,
        },
    ];
    let mut output = [marker; 4];
    let slot = Scratch {
        width: marker,
        frozen,
    };
    let mut scratch = [slot; 4];
    let extent = Extent {
        occupied: marker,
        unused: !marker,
    };
    let mut extents = [extent; 3];
    let short = usize::from(short % 3);
    let (out_len, scratch_len, extent_len, error) = match which % 3 {
        0 => (short, 4, 3, BatchError::OutputTooShort),
        1 => (4, short, 3, BatchError::ScratchTooShort),
        _ => (4, 4, short % 2, BatchError::ExtentsTooShort),
    };
    assert_eq!(
        size_axes(
            &axes,
            &mut output[..out_len],
            &mut scratch[..scratch_len],
            &mut extents[..extent_len]
        ),
        Err(error)
    );
    assert_eq!(output, [marker; 4]);
    assert_eq!(scratch, [slot; 4]);
    assert_eq!(extents, [extent; 3]);
}

fn late_invalid_batch_is_atomic(overflow: bool, marker: u32, frozen: bool) {
    let good = [Track::Fixed(4)];
    let invalid = if overflow {
        [Track::Fixed(u32::MAX), Track::Fixed(1)]
    } else {
        [Track::Fraction { min: 0, weight: 0 }, Track::Fixed(1)]
    };
    let axes = [
        Axis {
            tracks: &good,
            available: 20,
            gap: 0,
        },
        Axis {
            tracks: &invalid,
            available: 20,
            gap: 0,
        },
    ];
    let mut output = [marker; 4];
    let slot = Scratch {
        width: marker,
        frozen,
    };
    let mut scratch = [slot; 4];
    let extent = Extent {
        occupied: marker,
        unused: !marker,
    };
    let mut extents = [extent; 3];
    let error = if overflow {
        Error::Overflow
    } else {
        Error::ZeroWeight
    };
    assert_eq!(
        size_axes(&axes, &mut output, &mut scratch, &mut extents),
        Err(BatchError::InvalidAxis { index: 1, error })
    );
    assert_eq!(output, [marker; 4]);
    assert_eq!(scratch, [slot; 4]);
    assert_eq!(extents, [extent; 3]);
}

// Four tracks on two axes; a fixed and a positive-weight fraction each.
// Masks give small solver domains without assumptions that could hide a path.
fn successful_batch_contract(input: [u8; 10], marker: u32, frozen: bool) {
    let min0 = u32::from(input[0] & 15);
    let fixed0 = u32::from(input[1] & 15);
    let min1 = u32::from(input[2] & 15);
    let fixed1 = u32::from(input[3] & 15);
    let first = [
        Track::Fixed(fixed0),
        Track::Fraction {
            min: min0,
            weight: u32::from((input[4] & 3) + 1),
        },
    ];
    let second = [
        Track::Fraction {
            min: min1,
            weight: u32::from((input[5] & 3) + 1),
        },
        Track::Fixed(fixed1),
    ];
    let available0 = u32::from(input[6] & 63);
    let available1 = u32::from(input[7] & 63);
    let gap0 = u32::from(input[8] & 3);
    let gap1 = u32::from(input[9] & 3);
    let axes = [
        Axis {
            tracks: &first,
            available: available0,
            gap: gap0,
        },
        Axis {
            tracks: &second,
            available: available1,
            gap: gap1,
        },
    ];
    let mut out = [marker; 5];
    let slot = Scratch {
        width: marker,
        frozen,
    };
    let mut scratch = [slot; 5];
    let sentinel = Extent {
        occupied: marker,
        unused: !marker,
    };
    let mut extents = [sentinel; 3];
    assert_eq!(
        size_axes(&axes, &mut out, &mut scratch, &mut extents),
        Ok(())
    );
    let mut individual = [marker; 4];
    let mut individual_scratch = [slot; 4];
    let a = size_axis(
        &first,
        available0,
        gap0,
        &mut individual[..2],
        &mut individual_scratch[..2],
    )
    .expect("valid first axis");
    let b = size_axis(
        &second,
        available1,
        gap1,
        &mut individual[2..],
        &mut individual_scratch[2..],
    )
    .expect("valid second axis");
    assert_eq!(&out[..4], &individual);
    assert_eq!(&scratch[..4], &individual_scratch);
    assert_eq!(&extents[..2], &[a, b]);
    assert_eq!((out[4], scratch[4], extents[2]), (marker, slot, sentinel));
    assert_eq!(out[0], fixed0);
    assert!(out[1] >= min0);
    assert!(out[2] >= min1);
    assert_eq!(out[3], fixed1);
    assert_eq!(a.occupied, out[0] + out[1] + gap0);
    assert_eq!(b.occupied, out[2] + out[3] + gap1);
    assert_eq!(a.unused, available0.saturating_sub(a.occupied));
    assert_eq!(b.unused, available1.saturating_sub(b.occupied));
    assert!(a.occupied <= available0.max(fixed0 + min0 + gap0));
    assert!(b.occupied <= available1.max(fixed1 + min1 + gap1));
}

// At most two axes and two tracks per axis; backing arrays are at most five
// slots. Keep unwinding assertions enabled: six must be proved sufficient, not
// assumed sufficient. A too-small bound fails the hosted verifier.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_short_atomic() {
    short_batch_is_atomic(kani::any(), kani::any(), kani::any(), kani::any());
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_late_invalid_atomic() {
    late_invalid_batch_is_atomic(kani::any(), kani::any(), kani::any());
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_success_contract() {
    successful_batch_contract(kani::any(), kani::any(), kani::any());
}

#[cfg(test)]
#[test]
fn extended_batch_contract_examples() {
    for which in 0..3 {
        for short in 0..3 {
            short_batch_is_atomic(which, short, 0xdecafbad, true);
        }
    }
    late_invalid_batch_is_atomic(false, 0x12345678, false);
    late_invalid_batch_is_atomic(true, 0xabcdef01, true);
    successful_batch_contract([0; 10], 0xdeadbeef, true);
    successful_batch_contract([255; 10], 0xfeedface, false);
    successful_batch_contract([15, 2, 8, 3, 0, 3, 9, 60, 2, 1], 42, true);
    let mut state = 0x9e37_79b9_u32;
    for _ in 0..2000 {
        let mut input = [0; 10];
        for byte in &mut input {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *byte = state as u8;
        }
        successful_batch_contract(input, state, state & 1 != 0);
    }
}
