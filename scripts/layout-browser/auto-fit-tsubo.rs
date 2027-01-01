//! Emit actual Tsubo helper counts for the separately specified browser fixture.
fn main() {
    let fit = |n| tsubo::areas::auto_fit(320, 100, 10, 8, n);
    println!(
        "{{\"empty\":{},\"one\":{},\"two\":{},\"four\":{},\"fill\":{}}}",
        fit(0),
        fit(1),
        fit(2),
        fit(4),
        tsubo::areas::auto_fill(320, 100, 10, 8)
    );
}
