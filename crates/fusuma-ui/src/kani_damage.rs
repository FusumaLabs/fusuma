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

// Kani-only overapproximation: every call may make either merge decision.
// These assertions are proof obligations, not assumptions. They establish the
// preconditions of the separate real-waste bound for every intercepted call.
fn pilot_check_rect(r: &Rect) {
    assert!((0..=15).contains(&r.x) && (0..=15).contains(&r.y));
    assert!((1..=19).contains(&r.w) && (1..=19).contains(&r.h));
    assert!(r.right() <= 19 && r.bottom() <= 19);
}

fn pilot_waste(a: &Rect, b: &Rect) -> u128 {
    // Avoid re-unwinding a two-iteration loop at every stub call; check the
    // same independent preconditions on both arguments without assumptions.
    pilot_check_rect(a);
    pilot_check_rect(b);
    if kani::any() { 0 } else { 1_u128 << 32 }
}

// This body is byte-for-byte identical to the baseline. The stub replaces only
// `waste`, never the production merge loop, bounds, or coverage checks.
#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn damage_three_nondeterministic_waste() {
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

// Each cut is itself an assertion before it is assumed. The solver must
// prove it on every path reaching the cut, so no passing proof can discard an
// input merely because it violates the proposed bound. The original maximum
// length assertion remains after every addition as a separate obligation.
fn pilot_checked_len(pieces: &Pieces, bound: usize) {
    let within = pieces.as_slice().len() <= bound;
    assert!(within, "pilot checked length bound");
    kani::assume(within);
}

// Postcondition slicing: the domain, additions, length checks and bound
// existence match the original harness. The three required proof harnesses
// below cover the original final loop, one fixed index at a time.
fn pilot_target<const TARGET: usize>() {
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
    pieces.add(rects[0]);
    assert!(pieces.as_slice().len() <= MAX_PIECES);
    pilot_checked_len(&pieces, 1);
    pieces.add(rects[1]);
    assert!(pieces.as_slice().len() <= MAX_PIECES);
    pilot_checked_len(&pieces, 2);
    pieces.add(rects[2]);
    assert!(pieces.as_slice().len() <= MAX_PIECES);
    pilot_checked_len(&pieces, 3);
    let bounds = pieces.bounds().expect("three nonempty rectangles");
    let rect = rects[TARGET];
    assert!(pieces.covers(&rect));
    assert!(bounds.x <= rect.x && bounds.y <= rect.y);
    assert!(bounds.right() >= rect.right() && bounds.bottom() >= rect.bottom());
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn damage_pilot_target_zero() {
    pilot_target::<0>();
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn damage_pilot_target_one() {
    pilot_target::<1>();
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn damage_pilot_target_two() {
    pilot_target::<2>();
}

// Expected-failure controls run separately: reaching the named assertion
// verifies that the full shared target helper is not vacuous for each index.
#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn reach_target_zero() {
    pilot_target::<0>();
    assert!(false, "reachable target zero");
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn reach_target_one() {
    pilot_target::<1>();
    assert!(false, "reachable target one");
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn reach_target_two() {
    pilot_target::<2>();
    assert!(false, "reachable target two");
}

// Check Kani actually substitutes the stub and can choose either result. The
// real waste for these overlapping rectangles is zero, never 2^32.
#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn reach_stub_zero() {
    let a = Rect::new(0, 0, 1, 1);
    let b = Rect::new(0, 0, 1, 1);
    assert!(super::waste(&a, &b) != 0, "stub zero reachable");
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::stub(super::waste, pilot_waste)]
fn reach_stub_large() {
    let a = Rect::new(0, 0, 1, 1);
    let b = Rect::new(0, 0, 1, 1);
    assert!(super::waste(&a, &b) != 1_u128 << 32, "stub large reachable");
}

// The real waste implementation must be safe and at most 361 for every pair
// permitted by the assertions in pilot_waste, including intermediate unions.
fn check_bounded_real_waste() {
    let x: [u8; 2] = kani::any();
    let y: [u8; 2] = kani::any();
    let w: [u8; 2] = kani::any();
    let h: [u8; 2] = kani::any();
    for i in 0..2 {
        kani::assume(x[i] <= 15 && y[i] <= 15);
        kani::assume((1..=19).contains(&w[i]) && (1..=19).contains(&h[i]));
        kani::assume(u16::from(x[i]) + u16::from(w[i]) <= 19);
        kani::assume(u16::from(y[i]) + u16::from(h[i]) <= 19);
    }
    let a = Rect::new(
        i32::from(x[0]),
        i32::from(y[0]),
        u32::from(w[0]),
        u32::from(h[0]),
    );
    let b = Rect::new(
        i32::from(x[1]),
        i32::from(y[1]),
        u32::from(w[1]),
        u32::from(h[1]),
    );
    let waste = super::waste(&a, &b);
    assert!(waste <= 361);
    assert!(super::area(&a) + super::area(&b) <= 722);
    assert!(waste * 4 <= 1444);
}

#[kani::proof]
#[kani::unwind(6)]
fn damage_bounded_real_waste() {
    check_bounded_real_waste();
}

#[kani::proof]
#[kani::unwind(6)]
fn reach_real_waste() {
    check_bounded_real_waste();
    assert!(false, "reachable bounded real waste");
}
