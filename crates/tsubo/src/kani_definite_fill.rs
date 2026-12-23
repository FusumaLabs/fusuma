//! Bounded Kani proof of the actual definite-fill distributor in `wrap`.

#[kani::proof]
#[kani::unwind(16)]
fn tsubo_definite_fill_conservation() {
    // These are deliberate model bounds, not bounds on the production API.
    let room: u32 = kani::any();
    let weights: [u8; 3] = kani::any();
    kani::assume(room <= 255);
    kani::assume(weights[0] <= 7 && weights[1] <= 7 && weights[2] <= 7);
    let total = u32::from(weights[0]) + u32::from(weights[1]) + u32::from(weights[2]);
    // Wrap::widths calls the distributor only when the total weight is nonzero.
    kani::assume(total > 0);
    let mut widths = [u32::MAX; 3];
    let remaining = super::distribute_definite_fill(
        room,
        total,
        weights.into_iter().map(u32::from).zip(&mut widths),
    );
    assert!(widths[0] <= room && widths[1] <= room && widths[2] <= room);
    assert!(remaining <= room);
    assert_eq!(
        u64::from(widths[0]) + u64::from(widths[1]) + u64::from(widths[2]) + u64::from(remaining),
        u64::from(room)
    );
}
