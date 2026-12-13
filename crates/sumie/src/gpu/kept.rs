//! Paths kept from one frame to the next: a path drawn again at the same place, inside the same clip, is the same
//! coverage, so the GPU engine keeps what rasterizing it gave (its wholly covered rectangles and the bytes of its
//! edges) and uses it again instead of rasterizing.

use alloc::vec::Vec;
use std::collections::HashMap;

use fusuma_render::{PathCmd, Point, Rect};

/// How many bytes of kept paths there may be before all are dropped and kept again from then on.
const MOST: usize = 16 << 20;

/// A path's coverage in pieces: rectangles it covers wholly, and boxes of its edges with their bytes (each box's,
/// `w × h`, row by row, one after another). Device pixels.
#[derive(Clone, Debug, Default)]
pub(super) struct Cut {
    pub solids: Vec<[i32; 4]>,
    pub boxes: Vec<[i32; 4]>,
    pub bytes: Vec<u8>,
    /// Where `bytes` are in the atlas, and in which of its generations.
    pub atlas: Option<(u32, u32)>,
}

impl Cut {
    pub fn clear(&mut self) {
        self.solids.clear();
        self.boxes.clear();
        self.bytes.clear();
        self.atlas = None;
    }

    /// The box around every piece; empty (`x0 >= x1`) when there are none.
    pub fn area(&self) -> [i32; 4] {
        self.solids.iter().chain(&self.boxes).fold(
            [i32::MAX, i32::MAX, i32::MIN, i32::MIN],
            |a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            },
        )
    }

    fn size(&self) -> usize {
        self.bytes.len() + 16 * (self.solids.len() + self.boxes.len())
    }
}

/// Where a path was drawn: its translation and the clip it was rasterized in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub offset: (i64, i64),
    pub clip: Rect,
}

#[derive(Debug)]
struct Entry {
    path: Vec<PathCmd>,
    stroke: Option<u32>,
    place: Place,
    cut: Cut,
}

/// The kept paths, by a hash of the path, its stroke and its place; an entry is used only when all three are equal.
#[derive(Debug, Default)]
pub(super) struct Kept {
    map: HashMap<u64, Entry>,
    bytes: usize,
    /// In tests: every key the same, so a found entry is right only by its comparison.
    #[cfg(test)]
    collide: bool,
}

impl Kept {
    /// The coverage kept for `path` (stroked `stroke` wide, or filled) at `place`.
    pub fn get(&mut self, path: &[PathCmd], stroke: Option<u32>, place: Place) -> Option<&mut Cut> {
        let key = self.key(path, stroke, place);
        self.map
            .get_mut(&key)
            .filter(|e| e.stroke == stroke && e.place == place && e.path == path)
            .map(|e| &mut e.cut)
    }

    /// Keeps `cut` for `path` at `place`, in place of what had its hash. When the kept paths grow past [`MOST`],
    /// all are dropped first.
    pub fn keep(&mut self, path: &[PathCmd], stroke: Option<u32>, place: Place, cut: &Cut) {
        let more = cut.size() + 12 * path.len();
        if more > MOST {
            return;
        }
        if self.bytes + more > MOST {
            self.map.clear();
            self.bytes = 0;
        }
        let entry = Entry {
            path: path.to_vec(),
            stroke,
            place,
            cut: cut.clone(),
        };
        if let Some(old) = self.map.insert(self.key(path, stroke, place), entry) {
            self.bytes -= old.cut.size() + 12 * old.path.len();
        }
        self.bytes += more;
    }
}

impl Kept {
    fn key(&self, path: &[PathCmd], stroke: Option<u32>, place: Place) -> u64 {
        #[cfg(test)]
        if self.collide {
            return 0;
        }
        key(path, stroke, place)
    }
}

/// FNV-1a over the words of a path, its stroke and its place.
fn key(path: &[PathCmd], stroke: Option<u32>, place: Place) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mut eat = |v: u64| {
        for b in v.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    let point = |eat: &mut dyn FnMut(u64), p: &Point| {
        eat(u64::from(p.x as u32) | (u64::from(p.y as u32) << 32));
    };
    for c in path {
        match c {
            PathCmd::MoveTo(a) => {
                eat(1);
                point(&mut eat, a);
            }
            PathCmd::LineTo(a) => {
                eat(2);
                point(&mut eat, a);
            }
            PathCmd::QuadTo(a, b) => {
                eat(3);
                point(&mut eat, a);
                point(&mut eat, b);
            }
            PathCmd::CubicTo(a, b, c) => {
                eat(4);
                point(&mut eat, a);
                point(&mut eat, b);
                point(&mut eat, c);
            }
            PathCmd::Close => eat(5),
        }
    }
    eat(stroke.map_or(u64::MAX, u64::from));
    eat(place.offset.0 as u64);
    eat(place.offset.1 as u64);
    let c = place.clip;
    eat(u64::from(c.x as u32) | (u64::from(c.y as u32) << 32));
    eat(u64::from(c.w) | (u64::from(c.h) << 32));
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri(x: i32) -> [PathCmd; 4] {
        [
            PathCmd::MoveTo(Point::new(x, 0)),
            PathCmd::LineTo(Point::new(x + 10, 0)),
            PathCmd::LineTo(Point::new(x, 10)),
            PathCmd::Close,
        ]
    }

    fn place(x: i64) -> Place {
        Place {
            offset: (x, 0),
            clip: Rect::new(0, 0, 100, 100),
        }
    }

    fn cut(n: usize) -> Cut {
        Cut {
            solids: alloc::vec![[0, 0, 1, 1]],
            boxes: alloc::vec![[0, 0, 4, 4]],
            bytes: alloc::vec![7; n],
            atlas: None,
        }
    }

    #[test]
    fn a_path_is_found_only_with_the_same_stroke_place_and_points() {
        let mut k = Kept::default();
        k.keep(&tri(0), None, place(0), &cut(16));
        assert_eq!(
            k.get(&tri(0), None, place(0)).map(|c| c.bytes.len()),
            Some(16)
        );
        assert!(k.get(&tri(1), None, place(0)).is_none());
        assert!(k.get(&tri(0), Some(1), place(0)).is_none());
        assert!(k.get(&tri(0), None, place(1)).is_none());
        let mut other = place(0);
        other.clip = Rect::new(0, 0, 100, 99);
        assert!(k.get(&tri(0), None, other).is_none());
    }

    #[test]
    fn an_entry_with_the_same_hash_is_found_only_when_it_is_the_same() {
        let mut k = Kept {
            collide: true,
            ..Kept::default()
        };
        k.keep(&tri(0), None, place(0), &cut(16));
        assert!(k.get(&tri(0), None, place(0)).is_some());
        assert!(k.get(&tri(0), None, place(1)).is_none());
        assert!(k.get(&tri(1), None, place(0)).is_none());
        assert!(k.get(&tri(0), Some(2), place(0)).is_none());
    }

    #[test]
    fn places_and_strokes_hash_apart() {
        let a = key(&tri(0), None, place(0));
        assert_ne!(a, key(&tri(0), None, place(1)));
        assert_ne!(a, key(&tri(0), Some(0), place(0)));
        let mut lower = place(0);
        lower.offset.1 = 1;
        assert_ne!(a, key(&tri(0), None, lower));
        let mut clipped = place(0);
        clipped.clip = Rect::new(1, 0, 100, 100);
        assert_ne!(a, key(&tri(0), None, clipped));
        clipped.clip = Rect::new(0, 0, 100, 99);
        assert_ne!(a, key(&tri(0), None, clipped));
    }

    #[test]
    fn past_the_most_everything_is_dropped_and_kept_again() {
        let mut k = Kept::default();
        let big = MOST / 4;
        for x in 0..3 {
            k.keep(&tri(x), None, place(0), &cut(big));
        }
        // Three fit; the fourth drops them and is kept alone.
        assert!(k.get(&tri(2), None, place(0)).is_some());
        k.keep(&tri(9), None, place(0), &cut(big));
        assert!(k.get(&tri(0), None, place(0)).is_none());
        assert!(k.get(&tri(9), None, place(0)).is_some());
        assert!(k.bytes <= MOST);
        // Kept again in place of itself: counted once.
        let before = k.bytes;
        k.keep(&tri(9), None, place(0), &cut(big));
        assert_eq!(k.bytes, before);
        // A path larger than all there may be is not kept.
        k.keep(&tri(4), None, place(0), &cut(MOST + 1));
        assert!(k.get(&tri(4), None, place(0)).is_none());
    }

    #[test]
    fn the_area_is_around_every_piece() {
        let c = Cut {
            solids: alloc::vec![[5, 6, 9, 9]],
            boxes: alloc::vec![[1, 8, 3, 12]],
            bytes: Vec::new(),
            atlas: None,
        };
        assert_eq!(c.area(), [1, 6, 9, 12]);
        assert!(Cut::default().area()[0] >= Cut::default().area()[2]);
    }
}
