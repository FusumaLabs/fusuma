//! Bounded checks of the real caller-owned batch axis sizing path.
use super::{Axis, BatchError, Error, Extent, Scratch, Track, size_axes, size_axis};

// Compare each scalar field instead of relying on aggregate equality. Kani may
// lower array equality to bytewise memcmp, whose own loop needs an unwind bound
// proportional to the byte size rather than the number of logical elements.
fn same_scratch(actual: Scratch, expected: Scratch) {
    assert_eq!(actual.width, expected.width);
    assert_eq!(actual.frozen, expected.frozen);
}

fn same_extent(actual: Extent, expected: Extent) {
    assert_eq!(actual.occupied, expected.occupied);
    assert_eq!(actual.unused, expected.unused);
}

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
    assert_eq!(output[0], marker);
    assert_eq!(output[1], marker);
    assert_eq!(output[2], marker);
    assert_eq!(output[3], marker);
    same_scratch(scratch[0], slot);
    same_scratch(scratch[1], slot);
    same_scratch(scratch[2], slot);
    same_scratch(scratch[3], slot);
    same_extent(extents[0], extent);
    same_extent(extents[1], extent);
    same_extent(extents[2], extent);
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
    assert_eq!(output[0], marker);
    assert_eq!(output[1], marker);
    assert_eq!(output[2], marker);
    assert_eq!(output[3], marker);
    same_scratch(scratch[0], slot);
    same_scratch(scratch[1], slot);
    same_scratch(scratch[2], slot);
    same_scratch(scratch[3], slot);
    same_extent(extents[0], extent);
    same_extent(extents[1], extent);
    same_extent(extents[2], extent);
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
    assert_eq!(out[0], individual[0]);
    assert_eq!(out[1], individual[1]);
    assert_eq!(out[2], individual[2]);
    assert_eq!(out[3], individual[3]);
    same_scratch(scratch[0], individual_scratch[0]);
    same_scratch(scratch[1], individual_scratch[1]);
    same_scratch(scratch[2], individual_scratch[2]);
    same_scratch(scratch[3], individual_scratch[3]);
    same_extent(extents[0], a);
    same_extent(extents[1], b);
    assert_eq!(out[4], marker);
    same_scratch(scratch[4], slot);
    same_extent(extents[2], sentinel);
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

// These partitions specialize `which % 3`; `short`, marker and frozen retain
// their original symbolic domains. The extents case below further partitions
// short by its two possible slice lengths. The unpartitioned harness above
// remains available for direct comparison.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_short_output_atomic() {
    short_batch_is_atomic(0, kani::any(), kani::any(), kani::any());
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_short_scratch_atomic() {
    short_batch_is_atomic(1, kani::any(), kani::any(), kani::any());
}

// In the extents branch `(short % 3) % 2` is either zero or one.
// Specializing the two lengths avoids a symbolic slice boundary while keeping
// both arbitrary initial values and every assertion in the shared helper.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_short_extents_zero_atomic() {
    short_batch_is_atomic(2, 0, kani::any(), kani::any());
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_short_extents_one_atomic() {
    short_batch_is_atomic(2, 1, kani::any(), kani::any());
}

// Run these separately from required proofs. Both must fail at the final
// assertion, showing the corresponding helper invocation can reach it.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_extents_zero_nonvacuity() {
    let marker: u32 = kani::any();
    short_batch_is_atomic(2, 0, marker, kani::any());
    assert!(marker != marker, "reachable extents zero control");
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn tsubo_extended_batch_extents_one_nonvacuity() {
    let marker: u32 = kani::any();
    short_batch_is_atomic(2, 1, marker, kani::any());
    assert!(marker != marker, "reachable extents one control");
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

// Exercise every selector and short byte (including residue aliases) in the
// ordinary test runner. This checks mapping behavior, not a Kani proof.
#[cfg(test)]
#[test]
fn short_partition_selector_and_length_cover_all_bytes() {
    for which in u8::MIN..=u8::MAX {
        for short in u8::MIN..=u8::MAX {
            short_batch_is_atomic(which, short, u32::from(which), short & 1 != 0);
            // Every original extents slice length is one of the two concrete
            // helper arguments used by the required Kani harnesses.
            let canonical = (short % 3) % 2;
            assert!(canonical == 0 || canonical == 1);
            assert_eq!(usize::from(short % 3) % 2, usize::from(canonical));
        }
    }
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
