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

#[kani::proof]
#[kani::unwind(32)]
fn tsubo_definite_fill_eight_tracks() {
    let room: u16 = kani::any();
    let weights: [u8; 8] = kani::any();
    let mut total = 0u32;
    for &weight in &weights {
        kani::assume(weight <= 7);
        total += u32::from(weight);
    }
    kani::assume(total > 0);
    let mut widths = [u32::MAX; 8];
    let remainder = super::distribute_definite_fill(
        u32::from(room),
        total,
        weights.into_iter().map(u32::from).zip(&mut widths),
    );
    let mut sum = u64::from(remainder);
    for &width in &widths {
        assert!(width <= u32::from(room));
        sum += u64::from(width);
    }
    assert_eq!(sum, u64::from(room));
    assert_eq!(remainder, 0);
}
