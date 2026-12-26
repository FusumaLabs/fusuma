//! Bounded properties of production damage accumulation. These do not assert
//! that damage is clipped to a viewport; `Pieces` intentionally does not clip.

use super::{MAX_PIECES, Pieces, Rect};

// Production scans at most four pieces. Each restart removes one piece, so
// the outer loop needs at most five visits. Unwinding checks remain enabled.
#[kani::proof]
#[kani::unwind(6)]
fn damage_three_rectangles_coverage_and_bounds() {
    // All coordinates are 0..=15 and sizes are 1..=4. This excludes empty
    // rectangles and i32 saturation; overlapping and disjoint inputs remain.
    let x: [u8; 3] = kani::any();
    let y: [u8; 3] = kani::any();
    let w: [u8; 3] = kani::any();
    let h: [u8; 3] = kani::any();
    for i in 0..3 {
        kani::assume(x[i] <= 15 && y[i] <= 15);
        kani::assume((1..=4).contains(&w[i]) && (1..=4).contains(&h[i]));
    }
    let rects = core::array::from_fn::<_, 3, _>(|i| {
        Rect::new(
            i32::from(x[i]),
            i32::from(y[i]),
            u32::from(w[i]),
            u32::from(h[i]),
        )
    });
    let mut pieces = Pieces::new();
    for rect in rects {
        pieces.add(rect);
        assert!(pieces.as_slice().len() <= MAX_PIECES);
    }
    let bounds = pieces.bounds().expect("three nonempty rectangles");
    for rect in rects {
        assert!(pieces.covers(&rect));
        assert!(bounds.x <= rect.x && bounds.y <= rect.y);
        assert!(bounds.right() >= rect.right() && bounds.bottom() >= rect.bottom());
    }
}

// Start at full capacity to prove the fifth insertion independently of the
// path that built the first four pieces. The three-input proof and concrete
// five-insertion regression still exercise accumulation from empty.
#[kani::proof]
#[kani::unwind(6)]
fn damage_fifth_disjoint_rect_preserves_coverage() {
    // Five 1x1 rectangles at least ten pixels apart. A symbolic translation
    // in 0..=7 changes every origin without introducing overflow. The fifth
    // insertion reaches the full-list cheapest-join branch.
    let shift: u8 = kani::any();
    kani::assume(shift <= 7);
    let x = i32::from(shift);
    let rects = [0, 10, 20, 30, 40].map(|delta| Rect::new(x + delta, x, 1, 1));
    let [a, b, c, d, next] = rects;
    let mut pieces = Pieces {
        list: [a, b, c, d],
        len: MAX_PIECES,
    };
    pieces.add(next);
    assert_eq!(pieces.as_slice().len(), MAX_PIECES);
    let bounds = pieces.bounds().expect("full damage list");
    for rect in rects {
        assert!(pieces.covers(&rect));
        assert!(bounds.x <= rect.x && bounds.y <= rect.y);
        assert!(bounds.right() >= rect.right() && bounds.bottom() >= rect.bottom());
    }
}

// Opt-in pilot only. Keep this body identical to the baseline harness except
// for the single partition assumption; the script test guards against drift.
fn damage_three_partition<const LOW: u8, const HIGH: u8>() {
    // All coordinates are 0..=15 and sizes are 1..=4. This excludes empty
    // rectangles and i32 saturation; overlapping and disjoint inputs remain.
    let x: [u8; 3] = kani::any();
    let y: [u8; 3] = kani::any();
    let w: [u8; 3] = kani::any();
    let h: [u8; 3] = kani::any();
    for i in 0..3 {
        kani::assume(x[i] <= 15 && y[i] <= 15);
        kani::assume((1..=4).contains(&w[i]) && (1..=4).contains(&h[i]));
    }
    kani::assume(x[0] >= LOW && x[0] <= HIGH);
    let rects = core::array::from_fn::<_, 3, _>(|i| {
        Rect::new(
            i32::from(x[i]),
            i32::from(y[i]),
            u32::from(w[i]),
            u32::from(h[i]),
        )
    });
    let mut pieces = Pieces::new();
    for rect in rects {
        pieces.add(rect);
        assert!(pieces.as_slice().len() <= MAX_PIECES);
    }
    let bounds = pieces.bounds().expect("three nonempty rectangles");
    for rect in rects {
        assert!(pieces.covers(&rect));
        assert!(bounds.x <= rect.x && bounds.y <= rect.y);
        assert!(bounds.right() >= rect.right() && bounds.bottom() >= rect.bottom());
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn damage_three_partition_00_03() {
    damage_three_partition::<0, 3>();
}
#[kani::proof]
#[kani::unwind(6)]
fn damage_three_partition_04_07() {
    damage_three_partition::<4, 7>();
}
#[kani::proof]
#[kani::unwind(6)]
fn damage_three_partition_08_11() {
    damage_three_partition::<8, 11>();
}
#[kani::proof]
#[kani::unwind(6)]
fn damage_three_partition_12_15() {
    damage_three_partition::<12, 15>();
}
