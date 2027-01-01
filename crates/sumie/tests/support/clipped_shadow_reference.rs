//! Independent integer rectangle oracle for an opaque, zero-blur drop shadow.

#[derive(Clone, Copy, Debug)]
pub struct Box2 {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Box2 {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w as i32 && y < self.y + self.h as i32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub ink: Box2,
    pub clip: Box2,
    pub offset: (i32, i32),
}

pub const CASES: [Case; 4] = [
    Case {
        ink: Box2 {
            x: 14,
            y: 13,
            w: 14,
            h: 12,
        },
        clip: Box2 {
            x: 20,
            y: 16,
            w: 22,
            h: 17,
        },
        offset: (8, 4),
    },
    Case {
        ink: Box2 {
            x: 28,
            y: 20,
            w: 14,
            h: 12,
        },
        clip: Box2 {
            x: 18,
            y: 14,
            w: 19,
            h: 17,
        },
        offset: (-8, -4),
    },
    Case {
        ink: Box2 {
            x: 16,
            y: 23,
            w: 13,
            h: 10,
        },
        clip: Box2 {
            x: 20,
            y: 14,
            w: 21,
            h: 16,
        },
        offset: (7, -5),
    },
    Case {
        ink: Box2 {
            x: 29,
            y: 12,
            w: 12,
            h: 14,
        },
        clip: Box2 {
            x: 17,
            y: 17,
            w: 21,
            h: 16,
        },
        offset: (-7, 5),
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pixel {
    Background,
    Foreground,
    Shadow,
}

/// The clip restricts final output; the opaque foreground is painted over its offset shadow.
pub fn expected(case: Case, x: i32, y: i32) -> Pixel {
    if !case.clip.contains(x, y) {
        Pixel::Background
    } else if case.ink.contains(x, y) {
        Pixel::Foreground
    } else if case.ink.contains(x - case.offset.0, y - case.offset.1) {
        Pixel::Shadow
    } else {
        Pixel::Background
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_case_witnesses_foreground_shadow_and_clipped_ink() {
        for case in CASES {
            let mut counts = [0; 5];
            for y in 0..48 {
                for x in 0..64 {
                    match expected(case, x, y) {
                        Pixel::Foreground => counts[0] += 1,
                        Pixel::Shadow => {
                            counts[1] += 1;
                            if !case.clip.contains(x - case.offset.0, y - case.offset.1) {
                                counts[4] += 1;
                            }
                        }
                        Pixel::Background if case.ink.contains(x, y) => counts[2] += 1,
                        Pixel::Background => counts[3] += 1,
                    }
                }
            }
            assert!(counts.into_iter().all(|n| n > 0), "{case:?}: {counts:?}");
        }
    }

    #[test]
    fn painter_order_clip_and_offset_are_independent_controls() {
        let c = CASES[0];
        assert_eq!(expected(c, 24, 19), Pixel::Foreground); // overlap: ink above shadow
        assert_eq!(expected(c, 32, 25), Pixel::Shadow); // shift is positive
        assert_eq!(expected(c, 16, 15), Pixel::Background); // clip outside ink
        assert_eq!(expected(c, 41, 32), Pixel::Background);
    }
}
