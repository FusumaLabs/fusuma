//! Experimental compositional checks of production `Pieces::add`.
//! They are additive and do not replace the ordinary three-input proof.

use super::{MAX_PIECES, Pieces, Rect};

// A fresh input has precisely the domain of the ordinary three-input proof.
fn input() -> Rect {
    let x: u8 = kani::any();
    let y: u8 = kani::any();
    let w: u8 = kani::any();
    let h: u8 = kani::any();
    kani::assume(x <= 15 && y <= 15);
    kani::assume((1..=4).contains(&w) && (1..=4).contains(&h));
    Rect::new(i32::from(x), i32::from(y), u32::from(w), u32::from(h))
}

// Every union of fresh inputs stays in this bounding box. The broad domain
// below deliberately includes states not reachable from the original proof.
fn bounded_piece() -> Rect {
    let x: u8 = kani::any();
    let y: u8 = kani::any();
    let w: u8 = kani::any();
    let h: u8 = kani::any();
    kani::assume(x <= 15 && y <= 15);
    kani::assume((1..=19).contains(&w) && (1..=19).contains(&h));
    kani::assume(u16::from(x) + u16::from(w) <= 19);
    kani::assume(u16::from(y) + u16::from(h) <= 19);
    Rect::new(i32::from(x), i32::from(y), u32::from(w), u32::from(h))
}

fn assert_output(pieces: &Pieces, added: Rect, max_len: usize) {
    assert!(pieces.as_slice().len() <= MAX_PIECES);
    assert!(pieces.as_slice().len() <= max_len);
    assert!(pieces.covers(&added));
    for r in pieces.as_slice() {
        assert!((0..=15).contains(&r.x) && (0..=15).contains(&r.y));
        assert!((1..=19).contains(&r.w) && (1..=19).contains(&r.h));
        assert!(r.right() <= 19 && r.bottom() <= 19);
    }
    let bounds = pieces.bounds().expect("nonempty added rectangle");
    assert!(bounds.x <= added.x && bounds.y <= added.y);
    assert!(bounds.right() >= added.right() && bounds.bottom() >= added.bottom());
}

fn check_base() {
    let added = input();
    let mut pieces = Pieces::new();
    pieces.add(added);
    assert_output(&pieces, added, 1);
}

// The arbitrary witness represents *any* original input already covered.
// Universal quantification covers all earlier inputs, without index splitting.
// The two active pieces are independent bounded rectangles; no reachability or
// non-overlap assumptions are made. Inactive storage is irrelevant to `add`.
fn check_transition(len: usize) {
    let first = bounded_piece();
    let second = bounded_piece();
    let added = input();
    let witness = input();
    let mut pieces = Pieces {
        list: [first, second, Rect::new(0, 0, 0, 0), Rect::new(0, 0, 0, 0)],
        len,
    };
    kani::assume(pieces.covers(&witness));
    pieces.add(added);
    assert_output(&pieces, added, len + 1);
    assert!(pieces.covers(&witness));
    let bounds = pieces.bounds().expect("nonempty added rectangle");
    assert!(bounds.x <= witness.x && bounds.y <= witness.y);
    assert!(bounds.right() >= witness.right() && bounds.bottom() >= witness.bottom());
}

#[kani::proof]
#[kani::unwind(6)]
fn damage_induction_base() {
    check_base();
}

#[kani::proof]
#[kani::unwind(6)]
fn damage_induction_transition() {
    check_transition(if kani::any() { 1 } else { 2 });
}

#[kani::proof]
#[kani::unwind(6)]
fn damage_reach_base() {
    check_base();
    assert!(false, "damage induction base reachable");
}

#[kani::proof]
#[kani::unwind(6)]
fn damage_reach_one() {
    check_transition(1);
    assert!(false, "damage induction one-piece transition reachable");
}

#[kani::proof]
#[kani::unwind(6)]
fn damage_reach_two() {
    check_transition(2);
    assert!(false, "damage induction two-piece transition reachable");
}
