//! Independently specified opaque-black / half-opacity-white clipped scene.

pub const WIDTH: u32 = 64;
pub const HEIGHT: u32 = 48;
pub const CLIP: (i32, i32, u32, u32) = (18, 12, 27, 21);
pub const INK: (i32, i32, u32, u32) = (10, 17, 26, 13);

fn contains((x, y, w, h): (i32, i32, u32, u32), px: i32, py: i32) -> bool {
    px >= x
        && py >= y
        && i64::from(px) < i64::from(x) + i64::from(w)
        && i64::from(py) < i64::from(y) + i64::from(h)
}

/// Opacity(500) rounds to alpha 128; opaque white over opaque black is gray 128.
pub fn expected(x: i32, y: i32) -> [u8; 4] {
    if contains(CLIP, x, y) && contains(INK, x, y) {
        [128, 128, 128, 255]
    } else {
        [0, 0, 0, 255]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_half_open_intersection_and_opacity_controls() {
        let mut gray = 0;
        for y in 0..HEIGHT as i32 {
            for x in 0..WIDTH as i32 {
                let expected = if (18..36).contains(&x) && (17..30).contains(&y) {
                    gray += 1;
                    [128, 128, 128, 255]
                } else {
                    [0, 0, 0, 255]
                };
                assert_eq!(super::expected(x, y), expected, "{x},{y}");
            }
        }
        assert_eq!(gray, 18 * 13);
        assert_eq!(super::expected(17, 17), [0, 0, 0, 255]); // clip matters
        assert_eq!(super::expected(18, 16), [0, 0, 0, 255]); // ink matters
        assert_eq!(super::expected(18, 17), [128, 128, 128, 255]);
        assert_eq!(super::expected(36, 17), [0, 0, 0, 255]); // exclusive edge
    }
}
