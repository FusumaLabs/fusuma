//! Complete path coverage kept in local space and reused at any whole-pixel translation.

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use std::collections::HashMap;

use fusuma_render::{PathCmd, Point};

/// Logical budget for entry/key storage and initialized vector contents, not allocator or hash-table capacity.
const MOST: usize = 16 << 20;
/// Bound eviction work for one insertion; if it cannot fit, draw without caching it.
const EVICT_PROBES: usize = 8;

/// The conservative local raster box and its origin in path coordinates. Large paths and paths whose placed
/// outlines may saturate the filler's 24.8 coordinates use the ordinary clipped rasterizer instead.
pub(super) fn local_box(
    path: &[PathCmd],
    stroke: Option<u32>,
    offset: (i64, i64),
) -> Option<[i64; 4]> {
    let mut bounds = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    let mut point = |p: Point| {
        bounds[0] = bounds[0].min(i64::from(p.x));
        bounds[1] = bounds[1].min(i64::from(p.y));
        bounds[2] = bounds[2].max(i64::from(p.x));
        bounds[3] = bounds[3].max(i64::from(p.y));
    };
    if !matches!(path.first(), Some(PathCmd::MoveTo(_))) {
        point(Point::new(0, 0));
    }
    for cmd in path {
        match *cmd {
            PathCmd::MoveTo(a) | PathCmd::LineTo(a) => point(a),
            PathCmd::QuadTo(a, b) => {
                point(a);
                point(b);
            }
            PathCmd::CubicTo(a, b, c) => {
                point(a);
                point(b);
                point(c);
            }
            PathCmd::Close => {}
        }
    }
    // Miter limit 4 times the half-width, plus a pixel for centre placement and rounding.
    let pad = i64::from(stroke.unwrap_or(0).min(1024)) * 2 + 2;
    let [x0, y0, x1, y1] = bounds;
    let b = [x0 - pad, y0 - pad, x1 + pad + 1, y1 + pad + 1];
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    const SAFE: i64 = (i32::MAX as i64) / 256;
    if w.checked_mul(h).is_none_or(|area| area > 1_048_576)
        || b[0] + offset.0 < -SAFE
        || b[1] + offset.1 < -SAFE
        || b[2] + offset.0 > SAFE
        || b[3] + offset.1 > SAFE
    {
        return None;
    }
    Some(b)
}

/// A path's coverage in pieces: rectangles it covers wholly, and boxes of its edges with their bytes (each box's,
/// `w × h`, row by row, one after another). Local pixels for cached paths; device pixels for the clipped fallback.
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
        self.bytes.len().saturating_add(
            core::mem::size_of::<[i32; 4]>()
                .saturating_mul(self.solids.len().saturating_add(self.boxes.len())),
        )
    }
}

#[derive(Debug)]
struct Entry {
    path: Vec<PathCmd>,
    stroke: Option<u32>,
    cut: Cut,
    recent: bool,
}

impl Entry {
    /// Charge the key/value and initialized contents, not spare capacity or allocator metadata.
    fn size(path_len: usize, cut: &Cut) -> usize {
        core::mem::size_of::<(u64, Self)>()
            .saturating_add(core::mem::size_of::<u64>()) // one clock-queue key
            .saturating_add(core::mem::size_of::<PathCmd>().saturating_mul(path_len))
            .saturating_add(cut.size())
    }
}

/// One draw's immutable identity and its already-computed lookup key.
#[derive(Clone, Copy)]
pub(super) struct PathKey<'a> {
    path: &'a [PathCmd],
    stroke: Option<u32>,
    hash: u64,
}

/// The kept paths, by a hash of the path and its stroke; collisions are checked exactly.
#[derive(Debug, Default)]
pub(super) struct Kept {
    map: HashMap<u64, Entry>,
    order: VecDeque<u64>,
    bytes: usize,
    /// Disabled unless explicitly selected at runtime; observed fingerprints never substitute for exact keys.
    #[cfg(feature = "gpu-admission-trial")]
    admission: Option<super::admission::Admission>,
    /// In tests: every key the same, so a found entry is right only by its comparison.
    #[cfg(test)]
    collide: bool,
    #[cfg(test)]
    pub hits: usize,
    #[cfg(test)]
    hashes: core::cell::Cell<usize>,
}

impl Kept {
    #[cfg(feature = "gpu-admission-trial")]
    pub(super) fn set_admission_trial(&mut self, enabled: bool) {
        self.admission = enabled.then(super::admission::Admission::default);
    }

    #[cfg(all(feature = "gpu-admission-trial", feature = "gpu-profile"))]
    pub(super) fn admission_set_trace(
        &self,
        set: usize,
    ) -> Option<super::admission::AdmissionSetTrace> {
        self.admission.as_ref()?.set_trace(set)
    }

    #[cfg(test)]
    pub(super) fn benchmark_usage(&self) -> (usize, usize) {
        (self.map.len(), self.bytes)
    }

    /// Compute one key for the draw; the path and stroke cannot diverge from that key.
    pub fn path_key<'a>(&self, path: &'a [PathCmd], stroke: Option<u32>) -> PathKey<'a> {
        PathKey {
            path,
            stroke,
            hash: self.key(path, stroke),
        }
    }

    /// The complete local coverage kept for the exact path and stroke.
    pub fn get_key(&mut self, key: PathKey<'_>) -> Option<&mut Cut> {
        let found = self
            .map
            .get_mut(&key.hash)
            .filter(|e| e.stroke == key.stroke && e.path == key.path)
            .map(|e| {
                e.recent = true;
                &mut e.cut
            });
        #[cfg(test)]
        if found.is_some() {
            self.hits += 1;
        }
        found
    }

    /// Keeps `cut` for `path`, replacing any hash collision. On budget pressure,
    /// give recently used entries a second chance and evict incrementally.
    pub fn keep_key(&mut self, identity: PathKey<'_>, cut: &Cut) {
        let PathKey {
            path,
            stroke,
            hash: key,
        } = identity;
        let more = Entry::size(path.len(), cut);
        if more > MOST {
            return;
        }
        #[cfg(feature = "gpu-admission-trial")]
        if self.admission.as_mut().is_some_and(|a| !a.repeat(key)) {
            return;
        }
        let old = self
            .map
            .get(&key)
            .map_or(0, |e| Entry::size(e.path.len(), &e.cut));
        let probes = self.order.len().min(EVICT_PROBES);
        for probe in 0..probes {
            if self.bytes - old + more <= MOST {
                break;
            }
            let victim = self.order.pop_front().expect("each cached path is queued");
            // A replacement must not evict itself before its new size is admitted.
            if victim == key {
                self.order.push_back(victim);
                continue;
            }
            let entry = self.map.get_mut(&victim).expect("queued path exists");
            if !entry.recent || probe + 1 == probes {
                let removed = self.map.remove(&victim).expect("queued path exists");
                self.bytes -= Entry::size(removed.path.len(), &removed.cut);
            } else {
                entry.recent = false;
                self.order.push_back(victim);
            }
        }
        // A very large one-shot entry may need more eviction than the per-draw
        // limit allows. It was still drawn; leave it uncached this time.
        if self.bytes - old + more > MOST {
            return;
        }
        let entry = Entry {
            path: path.to_vec(),
            stroke,
            cut: cut.clone(),
            recent: false,
        };
        if old == 0 {
            self.order.push_back(key);
        }
        self.map.insert(key, entry);
        self.bytes = self.bytes - old + more;
    }
}

impl Kept {
    #[cfg(test)]
    pub fn get(&mut self, path: &[PathCmd], stroke: Option<u32>) -> Option<&mut Cut> {
        let key = self.path_key(path, stroke);
        self.get_key(key)
    }

    #[cfg(test)]
    pub fn keep(&mut self, path: &[PathCmd], stroke: Option<u32>, cut: &Cut) {
        let key = self.path_key(path, stroke);
        self.keep_key(key, cut);
    }

    fn key(&self, path: &[PathCmd], stroke: Option<u32>) -> u64 {
        #[cfg(test)]
        self.hashes.set(self.hashes.get() + 1);
        #[cfg(test)]
        if self.collide {
            return 0;
        }
        key(path, stroke)
    }
}

/// FNV-1a over the words of a path and its stroke.
fn key(path: &[PathCmd], stroke: Option<u32>) -> u64 {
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

    fn cut(n: usize) -> Cut {
        Cut {
            solids: alloc::vec![[0, 0, 1, 1]],
            boxes: alloc::vec![[0, 0, 4, 4]],
            bytes: alloc::vec![7; n],
            atlas: None,
        }
    }

    #[test]
    fn a_path_is_found_only_with_the_same_stroke_and_points() {
        let mut k = Kept::default();
        k.keep(&tri(0), None, &cut(16));
        assert_eq!(k.get(&tri(0), None).map(|c| c.bytes.len()), Some(16));
        assert!(k.get(&tri(1), None).is_none());
        assert!(k.get(&tri(0), Some(1)).is_none());
    }

    #[test]
    fn an_entry_with_the_same_hash_is_found_only_when_it_is_the_same() {
        let mut k = Kept {
            collide: true,
            ..Kept::default()
        };
        k.keep(&tri(0), None, &cut(16));
        assert!(k.get(&tri(0), None).is_some());
        assert!(k.get(&tri(1), None).is_none());
        assert!(k.get(&tri(0), Some(2)).is_none());
    }

    #[cfg(feature = "gpu-admission-trial")]
    #[test]
    fn trial_admission_retains_repeats_and_rejects_one_shots_without_wrong_hits() {
        let mut k = Kept::default();
        k.set_admission_trial(true);
        for n in 0..64 {
            k.keep(&tri(n), None, &cut(16));
            assert!(k.get(&tri(n), None).is_none());
        }
        // Repeat exact identity, including stroke, promotes. Geometric translation through the renderer's offset
        // is not part of this key; changing the path coordinates themselves is a different identity.
        k.keep(&tri(0), Some(1), &cut(16));
        assert!(k.get(&tri(0), Some(1)).is_none());
        k.keep(&tri(0), None, &cut(16));
        assert!(k.get(&tri(0), None).is_some());
        assert!(k.get(&tri(1), None).is_none());
        k.set_admission_trial(false);
        k.keep(&tri(200), None, &cut(4));
        assert!(k.get(&tri(200), None).is_some());
    }

    #[cfg(all(feature = "gpu-admission-trial", feature = "gpu-profile"))]
    #[test]
    fn trial_admission_set_trace_is_opt_in_and_resets() {
        let mut k = Kept::default();
        assert!(k.admission_set_trace(0).is_none());
        k.set_admission_trial(true);
        assert!(k.admission_set_trace(256).is_none());
        let set = k.key(&tri(0), None) as usize % 256;
        k.keep(&tri(0), None, &cut(4));
        k.keep(&tri(0), None, &cut(4));
        let trace = k.admission_set_trace(set).unwrap();
        assert_eq!(
            (trace.observations, trace.repeats, trace.occupied),
            (2, 1, 1)
        );
        assert_eq!((trace.collisions, trace.evictions), (0, 0));
        k.set_admission_trial(false);
        assert!(k.admission_set_trace(set).is_none());
        k.set_admission_trial(true);
        assert_eq!(k.admission_set_trace(set).unwrap().observations, 0);
    }

    #[cfg(feature = "gpu-admission-trial")]
    #[test]
    fn trial_hash_collision_is_only_an_admission_hint_never_a_false_hit() {
        let mut k = Kept {
            collide: true,
            ..Kept::default()
        };
        k.set_admission_trial(true);
        k.keep(&tri(0), None, &cut(16));
        // Identical fingerprints may promote an unrelated path, but must not return the first path's coverage.
        k.keep(&tri(1), None, &cut(4));
        assert!(k.get(&tri(0), None).is_none());
        assert_eq!(k.get(&tri(1), None).map(|c| c.bytes.len()), Some(4));
    }

    #[test]
    fn regression_local_bounds_include_implicit_start_curves_and_strokes() {
        let path = [
            PathCmd::LineTo(Point::new(1, 2)),
            PathCmd::QuadTo(Point::new(-4, 3), Point::new(2, 8)),
            PathCmd::CubicTo(Point::new(9, -3), Point::new(3, 5), Point::new(4, 7)),
            PathCmd::Close,
        ];
        assert_eq!(local_box(&path, None, (0, 0)), Some([-6, -5, 12, 11]));
        assert_eq!(local_box(&path, Some(3), (0, 0)), Some([-12, -11, 18, 17]));
        let starts_far = [
            PathCmd::MoveTo(Point::new(1000, 1000)),
            PathCmd::LineTo(Point::new(1001, 1001)),
        ];
        assert_eq!(
            local_box(&starts_far, None, (0, 0)),
            Some([998, 998, 1004, 1004])
        );
        assert!(local_box(&path, None, (i64::from(i32::MAX), 0)).is_none());
        let huge = [
            PathCmd::MoveTo(Point::new(i32::MIN, i32::MIN)),
            PathCmd::LineTo(Point::new(i32::MAX, i32::MAX)),
        ];
        assert!(local_box(&huge, None, (0, 0)).is_none());
        let large = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(2000, 2000)),
        ];
        assert!(local_box(&large, None, (0, 0)).is_none());
    }

    #[test]
    fn regression_local_box_limits_are_inclusive_on_each_placed_edge() {
        let path = tri(0);
        let b = local_box(&path, None, (0, 0)).unwrap();
        let safe = i64::from(i32::MAX) / 256;
        let inside = [
            (-safe - b[0], 0),
            (0, -safe - b[1]),
            (safe - b[2], 0),
            (0, safe - b[3]),
        ];
        let outside = [
            (inside[0].0 - 1, 0),
            (0, inside[1].1 - 1),
            (inside[2].0 + 1, 0),
            (0, inside[3].1 + 1),
        ];
        for offset in inside {
            assert_eq!(local_box(&path, None, offset), Some(b), "{offset:?}");
        }
        for offset in outside {
            assert_eq!(local_box(&path, None, offset), None, "{offset:?}");
        }
        let exact = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(1019, 1019)),
        ];
        assert!(local_box(&exact, None, (0, 0)).is_some());
        let over = [
            PathCmd::MoveTo(Point::new(0, 0)),
            PathCmd::LineTo(Point::new(1020, 1019)),
        ];
        assert!(local_box(&over, None, (0, 0)).is_none());
    }

    #[test]
    fn regression_one_hash_per_streaming_miss_and_exact_collision_identity() {
        let mut k = Kept {
            collide: true,
            ..Kept::default()
        };
        let short = [PathCmd::MoveTo(Point::new(0, 0))];
        let first = k.path_key(&short, None);
        assert_eq!(k.hashes.get(), 1);
        assert!(k.get_key(first).is_none());
        k.keep_key(first, &cut(4));
        assert_eq!(k.hashes.get(), 1, "miss and insertion reuse one key");
        let hit = k.path_key(&short, None);
        assert_eq!(
            k.get_key(hit).map(|c| c.bytes.clone()),
            Some(alloc::vec![7; 4])
        );
        assert_eq!(k.hashes.get(), 2, "hit hashes once");

        let other = tri(3);
        let mismatch = k.path_key(&other, Some(2));
        assert!(
            k.get_key(mismatch).is_none(),
            "same hash is not same geometry"
        );
        k.keep_key(mismatch, &cut(6));
        assert!(
            k.get_key(first).is_none(),
            "collision replacement does not return stale coverage"
        );
        assert_eq!(
            k.get_key(mismatch).map(|c| c.bytes.clone()),
            Some(alloc::vec![7; 6])
        );
        assert_eq!(k.hashes.get(), 3);
    }

    #[cfg(feature = "gpu-admission-trial")]
    #[test]
    fn regression_single_hash_admission_preserves_repeat_and_stroke_identity() {
        let mut k = Kept::default();
        k.set_admission_trial(true);
        let path = tri(0);
        let one = k.path_key(&path, None);
        assert!(k.get_key(one).is_none());
        k.keep_key(one, &cut(4));
        assert!(k.get_key(one).is_none());
        let two = k.path_key(&path, None);
        assert!(k.get_key(two).is_none());
        k.keep_key(two, &cut(4));
        assert!(k.get_key(two).is_some());
        let stroke = k.path_key(&path, Some(1));
        assert!(k.get_key(stroke).is_none());
        k.keep_key(stroke, &cut(6));
        assert!(k.get_key(stroke).is_none());
        assert!(k.get_key(two).is_some());
        assert_eq!(k.hashes.get(), 3);
    }

    #[test]
    fn strokes_and_points_hash_apart() {
        let a = key(&tri(0), None);
        assert_ne!(a, key(&tri(0), Some(0)));
        assert_ne!(a, key(&tri(1), None));
    }

    #[test]
    fn regression_path_cache_accounts_for_commands_and_entry_overhead() {
        let mut k = Kept::default();
        let path = tri(0);
        let c = cut(16);
        k.keep(&path, None, &c);
        let expected = core::mem::size_of::<(u64, Entry)>()
            + core::mem::size_of::<u64>()
            + path.len() * core::mem::size_of::<PathCmd>()
            + 2 * core::mem::size_of::<[i32; 4]>()
            + 16;
        assert_eq!(k.bytes, expected);
        assert!(core::mem::size_of::<PathCmd>() > 12);
    }

    #[test]
    fn regression_hot_path_survives_budget_pressure() {
        let mut k = Kept::default();
        let hot = tri(99);
        let big = cut(MOST / 4 - 512);
        k.keep(&hot, None, &cut(16));
        for x in 0..4 {
            k.keep(&tri(x), None, &big);
        }
        assert!(k.get(&hot, None).is_some());
        k.keep(&tri(4), None, &big);
        assert!(
            k.get(&hot, None).is_some(),
            "budget pressure must not clear a recently reused path"
        );
        assert!(k.bytes <= MOST);
    }

    #[test]
    fn regression_replacing_a_path_does_not_evict_unrelated_entries() {
        let mut k = Kept::default();
        let big = cut(MOST / 2 - 1024);
        k.keep(&tri(0), None, &big);
        k.keep(&tri(1), None, &big);
        let before = k.bytes;
        k.keep(&tri(0), None, &big);
        assert_eq!(k.bytes, before);
        assert!(k.get(&tri(1), None).is_some());
    }

    #[test]
    fn regression_all_recent_paths_still_admit_a_new_path_with_bounded_probes() {
        let mut k = Kept::default();
        let big = cut(MOST / 4 - 512);
        for x in 0..4 {
            k.keep(&tri(x), None, &big);
        }
        for x in 0..4 {
            assert!(k.get(&tri(x), None).is_some());
        }
        k.keep(&tri(4), None, &big);
        assert!(k.get(&tri(4), None).is_some());
        assert!(k.get(&tri(3), None).is_none());
        assert_eq!(k.map.len(), 4);
        assert_eq!(k.order.len(), 4);
        assert!(k.bytes <= MOST);
    }

    #[test]
    fn regression_large_replacement_cannot_evict_unbounded_entries_or_lose_old_value() {
        let mut k = Kept::default();
        let small = cut(MOST / 20 - 512);
        for x in 0..20 {
            k.keep(&tri(x), None, &small);
        }
        assert_eq!(k.map.len(), 20);
        k.keep(&tri(0), None, &cut(MOST / 2));
        assert!(k.map.len() >= 20 - EVICT_PROBES);
        assert_eq!(k.order.len(), k.map.len());
        assert_eq!(k.get(&tri(0), None).unwrap().bytes.len(), small.bytes.len());
        assert!(k.bytes <= MOST);
    }

    #[test]
    fn regression_budget_boundary_and_collision_replacement() {
        let mut k = Kept {
            collide: true,
            ..Kept::default()
        };
        let path = tri(0);
        let overhead = core::mem::size_of::<(u64, Entry)>()
            + core::mem::size_of::<u64>()
            + path.len() * core::mem::size_of::<PathCmd>()
            + 2 * core::mem::size_of::<[i32; 4]>();
        let exact = cut(MOST - overhead);
        k.keep(&path, None, &exact);
        assert_eq!(k.bytes, MOST);
        assert!(k.get(&path, None).is_some());
        let bigger = cut(MOST - overhead + 1);
        k.keep(&tri(1), None, &bigger);
        assert!(
            k.get(&path, None).is_some(),
            "oversized replacements preserve the old entry"
        );
        k.keep(&tri(1), Some(3), &cut(17));
        assert_eq!(
            k.order.len(),
            1,
            "collision replacement must not duplicate the clock key"
        );
        assert!(k.get(&path, None).is_none());
        assert!(k.get(&tri(1), Some(3)).is_some());
        let expected = core::mem::size_of::<(u64, Entry)>()
            + core::mem::size_of::<u64>()
            + path.len() * core::mem::size_of::<PathCmd>()
            + 2 * core::mem::size_of::<[i32; 4]>()
            + 17;
        assert_eq!(k.bytes, expected);
    }

    #[test]
    fn regression_many_small_entries_are_charged_and_evicted_at_budget() {
        let mut k = Kept::default();
        let c = cut(0);
        let each = core::mem::size_of::<(u64, Entry)>()
            + core::mem::size_of::<u64>()
            + tri(0).len() * core::mem::size_of::<PathCmd>()
            + 2 * core::mem::size_of::<[i32; 4]>();
        let count = MOST / each;
        for x in 0..count {
            k.keep(&tri(x as i32), None, &c);
        }
        assert_eq!(k.bytes, count * each);
        assert!(k.get(&tri(0), None).is_some());
        k.keep(&tri(count as i32), None, &c);
        assert!(
            k.get(&tri(0), None).is_some(),
            "recent path gets a second chance"
        );
        assert_eq!(k.bytes, count * each);
        assert_eq!(k.map.len(), k.order.len());
    }

    #[test]
    fn past_the_most_cold_paths_are_evicted_and_hot_paths_stay() {
        let mut k = Kept::default();
        let big = MOST / 4;
        for x in 0..3 {
            k.keep(&tri(x), None, &cut(big));
        }
        // Three fit; the fourth evicts a cold entry but keeps the recently reused path.
        assert!(k.get(&tri(2), None).is_some());
        k.keep(&tri(9), None, &cut(big));
        assert!(k.get(&tri(0), None).is_none());
        assert!(k.get(&tri(2), None).is_some());
        assert!(k.get(&tri(9), None).is_some());
        assert!(k.bytes <= MOST);
        // Kept again in place of itself: counted once.
        let before = k.bytes;
        k.keep(&tri(9), None, &cut(big));
        assert_eq!(k.bytes, before);
        // A path larger than all there may be is not kept.
        k.keep(&tri(4), None, &cut(MOST + 1));
        assert!(k.get(&tri(4), None).is_none());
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
