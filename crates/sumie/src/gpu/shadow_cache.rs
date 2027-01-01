//! A bounded, opacity-specific ordinary-shadow RunSink cache. No GPU atlas state is retained.

use alloc::vec::Vec;
use fusuma_render::{Color, Rect, Shadow};

use crate::cpu::{RunSink, SinkRun};
use crate::raster::soft::Soft;

/// Retained vector capacity in bytes, excluding allocator metadata and temporary replay copies.
const BUDGET: usize = 64 * 1024;
const ENTRIES: usize = 4;
/// One in this many pressured insertions gets normal MRU admission, letting a
/// changed working set displace old protected entries. Other newcomers enter at LRU.
const MRU_INTERVAL: u8 = 16;
/// Prevent rasterizing a huge complete reach merely to cache it.
const MAX_AREA: i64 = 256 * 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    width: u32,
    height: u32,
    radius: u32,
    blur: u32,
    spread: i32,
    opacity: u8,
}

/// The entire conservative reach is inside the plain rectangular clip. Coordinates and row ends fit i32.
#[derive(Clone, Copy, Debug)]
pub(super) struct Candidate {
    key: Key,
    anchor: (i32, i32),
}

impl Candidate {
    pub fn new(
        rect: Rect,
        radius: u32,
        shadow: Shadow,
        offset: (i64, i64),
        clip: Rect,
    ) -> Option<Self> {
        if rect.is_empty() || shadow.color.a == 0 {
            return None;
        }
        let at = (
            i64::from(rect.x)
                .checked_add(i64::from(shadow.offset.0))?
                .checked_add(offset.0)?,
            i64::from(rect.y)
                .checked_add(i64::from(shadow.offset.1))?
                .checked_add(offset.1)?,
        );
        let anchor = (i32::try_from(at.0).ok()?, i32::try_from(at.1).ok()?);
        let soft = Soft::new(at, (rect.w, rect.h), [radius; 4], &shadow)?;
        let (x0, y0, x1, y1) = soft.reach();
        let w = x1.checked_sub(x0)?;
        let h = y1.checked_sub(y0)?;
        if w <= 0
            || h <= 0
            || w.checked_mul(h)? > MAX_AREA
            || x0 < i64::from(clip.x)
            || y0 < i64::from(clip.y)
            || x1 > i64::from(clip.x) + i64::from(clip.w)
            || y1 > i64::from(clip.y) + i64::from(clip.h)
            || i32::try_from(x0).is_err()
            || i32::try_from(y0).is_err()
            || i32::try_from(x1).is_err()
            || i32::try_from(y1).is_err()
        {
            return None;
        }
        Some(Self {
            key: Key {
                width: rect.w,
                height: rect.h,
                radius,
                blur: shadow.blur,
                spread: shadow.spread,
                opacity: shadow.color.a,
            },
            anchor,
        })
    }
}

#[derive(Debug, Default)]
pub(super) struct Cache {
    entries: [Option<Entry>; ENTRIES],
    hits: u64,
    pressured_inserts: u8,
}

#[derive(Debug)]
struct Entry {
    key: Key,
    anchor: (i32, i32),
    runs: Vec<SinkRun>,
    alpha: Vec<u8>,
}

impl Cache {
    fn retained_capacity(&self) -> usize {
        self.entries
            .iter()
            .flatten()
            .map(|entry| {
                entry.runs.capacity() * core::mem::size_of::<SinkRun>() + entry.alpha.capacity()
            })
            .sum()
    }

    pub fn hits(&self) -> u64 {
        self.hits
    }

    /// Copy the retained exact alpha runs, translated as integers and with a new opaque RGB.
    /// Failure to reserve or represent every run is a miss, before any draw is queued.
    pub fn get(&mut self, candidate: Candidate, color: Color) -> Option<RunSink> {
        let index = self
            .entries
            .iter()
            .position(|e| e.as_ref().is_some_and(|entry| entry.key == candidate.key))?;
        let entry = self.entries[index].as_ref()?;
        let dx = i64::from(candidate.anchor.0) - i64::from(entry.anchor.0);
        let dy = i64::from(candidate.anchor.1) - i64::from(entry.anchor.1);
        let mut sink = RunSink::default();
        sink.runs.try_reserve_exact(entry.runs.len()).ok()?;
        sink.alpha.try_reserve_exact(entry.alpha.len()).ok()?;
        sink.colors.try_reserve_exact(1).ok()?;
        for &run in &entry.runs {
            let x = i32::try_from(i64::from(run.x) + dx).ok()?;
            let y = i32::try_from(i64::from(run.y) + dy).ok()?;
            i32::try_from(i64::from(x) + i64::from(run.n)).ok()?;
            sink.runs.push(SinkRun { x, y, ..run });
        }
        sink.alpha.extend_from_slice(&entry.alpha);
        sink.colors
            .push(Color::rgba(color.r, color.g, color.b, 255));
        // Only a successful replay is a use. Most-recent entry stays at index zero.
        self.entries[..=index].rotate_right(1);
        self.hits = self.hits.saturating_add(1);
        Some(sink)
    }

    /// Retain only bounded, single-color captures; oversized or failed allocations leave the cache alone.
    pub fn insert(&mut self, candidate: Candidate, sink: &RunSink) {
        let Some(bytes) = sink
            .runs
            .len()
            .checked_mul(core::mem::size_of::<SinkRun>())
            .and_then(|n| n.checked_add(sink.alpha.len()))
            .and_then(|n| n.checked_add(core::mem::size_of::<Color>()))
        else {
            return;
        };
        if bytes > BUDGET
            || sink.runs.is_empty()
            || sink.colors.len() != 1
            || sink.runs.iter().any(|r| r.color != 0)
        {
            return;
        }
        let mut runs = Vec::new();
        let mut alpha = Vec::new();
        if runs.try_reserve_exact(sink.runs.len()).is_err()
            || alpha.try_reserve_exact(sink.alpha.len()).is_err()
        {
            return;
        }
        runs.extend_from_slice(&sink.runs);
        alpha.extend_from_slice(&sink.alpha);
        let Some(capacity) = runs
            .capacity()
            .checked_mul(core::mem::size_of::<SinkRun>())
            .and_then(|n| n.checked_add(alpha.capacity()))
        else {
            return;
        };
        if capacity > BUDGET {
            return;
        }
        if let Some(index) = self
            .entries
            .iter()
            .position(|e| e.as_ref().is_some_and(|entry| entry.key == candidate.key))
        {
            self.entries[index..].rotate_left(1);
            self.entries[ENTRIES - 1] = None;
        }
        // Drop least-recent entries until both the entry count and retained allocation fit.
        let mut pressured = false;
        while self.entries[ENTRIES - 1].is_some() || self.retained_capacity() > BUDGET - capacity {
            let Some(index) = self.entries.iter().rposition(Option::is_some) else {
                return;
            };
            self.entries[index] = None;
            pressured = true;
        }
        // Bimodal insertion protects established entries from a scan longer than
        // the cache while periodic MRU insertion lets an entirely new set warm.
        // Successful replays still promote exactly as in the original LRU.
        let promote = if pressured {
            self.pressured_inserts = (self.pressured_inserts + 1) % MRU_INTERVAL;
            self.pressured_inserts == 0
        } else {
            true
        };
        let index = if promote {
            self.entries.rotate_right(1);
            0
        } else {
            // Eviction above leaves a free slot, and entries remain compact.
            let Some(index) = self.entries.iter().position(Option::is_none) else {
                return;
            };
            index
        };
        self.entries[index] = Some(Entry {
            key: candidate.key,
            anchor: candidate.anchor,
            runs,
            alpha,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_render::Renderer;

    const CLIP: Rect = Rect::new(0, 0, 128, 128);

    fn captured(rect: Rect, radius: u32, spec: Shadow) -> RunSink {
        let mut cpu = crate::new(128, 128).expect("surface");
        cpu.run_sink = Some(RunSink::default());
        cpu.draw_shadow(rect, radius, spec).expect("shadow");
        cpu.run_sink.take().expect("run sink")
    }

    fn same_runs(a: &RunSink, b: &RunSink) {
        assert_eq!(a.colors, b.colors);
        assert_eq!(a.alpha, b.alpha);
        assert_eq!(a.runs.len(), b.runs.len());
        for (a, b) in a.runs.iter().zip(&b.runs) {
            assert_eq!(
                (a.x, a.y, a.n, a.at, a.flat, a.color),
                (b.x, b.y, b.n, b.at, b.flat, b.color)
            );
        }
    }

    #[test]
    fn reuse_matches_real_translated_rgb_runs_with_exact_opacity() {
        let mut shadow = Shadow::drop(7, 2, 137);
        shadow.spread = 3;
        shadow.color = Color::rgba(22, 75, 181, 137);
        let a = Rect::new(26, 28, 24, 19);
        let c = Candidate::new(a, 8, shadow, (0, 0), CLIP).expect("whole reach");
        let mut cache = Cache::default();
        cache.insert(c, &captured(a, 8, shadow));
        shadow.color = Color::rgba(200, 17, 7, 137);
        let b = Rect::new(33, 39, 24, 19);
        let moved = Candidate::new(b, 8, shadow, (0, 0), CLIP).expect("whole reach");
        let replay = cache.get(moved, shadow.color).expect("hit");
        same_runs(&replay, &captured(b, 8, shadow));
        assert_eq!(cache.hits(), 1);
        shadow.color.a = 138;
        let changed = Candidate::new(b, 8, shadow, (0, 0), CLIP).expect("whole reach");
        assert!(cache.get(changed, shadow.color).is_none());
        shadow.color.a = 137;
        let changed_radius = Candidate::new(b, 9, shadow, (0, 0), CLIP).expect("whole reach");
        assert!(cache.get(changed_radius, shadow.color).is_none());
        shadow.spread = -2;
        let changed_spread = Candidate::new(b, 8, shadow, (0, 0), CLIP).expect("whole reach");
        assert!(cache.get(changed_spread, shadow.color).is_none());
        shadow.spread = 3;
        shadow.blur = 8;
        let changed_blur = Candidate::new(b, 8, shadow, (0, 0), CLIP).expect("whole reach");
        assert!(cache.get(changed_blur, shadow.color).is_none());
        shadow.blur = 7;
        let wider = Candidate::new(Rect::new(33, 39, 25, 19), 8, shadow, (0, 0), CLIP)
            .expect("whole reach");
        assert!(cache.get(wider, shadow.color).is_none());
        let taller = Candidate::new(Rect::new(33, 39, 24, 20), 8, shadow, (0, 0), CLIP)
            .expect("whole reach");
        assert!(cache.get(taller, shadow.color).is_none());
        assert_eq!(cache.hits(), 1);
    }

    #[test]
    fn alternating_styles_keep_exact_runs_after_warmup() {
        let rect = Rect::new(26, 28, 24, 19);
        let a = Shadow::drop(7, 2, 137);
        let b = Shadow::drop(9, 2, 137);
        let mut cache = Cache::default();
        for (index, shadow) in [a, b, a, b, a, b].into_iter().enumerate() {
            let candidate = Candidate::new(rect, 8, shadow, (0, 0), CLIP).expect("whole reach");
            let fresh = captured(rect, 8, shadow);
            match cache.get(candidate, shadow.color) {
                Some(replay) => {
                    assert!(index >= 2, "cold style unexpectedly hit");
                    same_runs(&replay, &fresh);
                }
                None => {
                    assert!(index < 2, "warm alternating style was evicted");
                    cache.insert(candidate, &fresh);
                }
            }
        }
        assert_eq!(cache.hits(), 4);
    }

    #[test]
    fn bounded_lru_keeps_recent_style_and_enforces_capacity_budget() {
        let rect = Rect::new(26, 28, 24, 19);
        let shadows = [1, 2, 3, 4, 5].map(|blur| Shadow::drop(blur, 2, 137));
        let candidates = shadows
            .map(|shadow| Candidate::new(rect, 8, shadow, (0, 0), CLIP).expect("whole reach"));
        let mut cache = Cache::default();
        for (candidate, shadow) in candidates[..4].iter().zip(&shadows[..4]) {
            cache.insert(*candidate, &captured(rect, 8, *shadow));
            assert!(cache.retained_capacity() <= BUDGET);
        }
        assert!(cache.get(candidates[0], shadows[0].color).is_some());
        cache.insert(candidates[4], &captured(rect, 8, shadows[4]));
        assert!(cache.get(candidates[1], shadows[1].color).is_none());
        assert!(cache.get(candidates[0], shadows[0].color).is_some());
        assert!(cache.get(candidates[4], shadows[4].color).is_some());
        assert!(cache.retained_capacity() <= BUDGET);

        let mut large = captured(rect, 8, shadows[0]);
        large.alpha.resize(BUDGET / 3, 42);
        let mut capacity_cache = Cache::default();
        for candidate in candidates {
            capacity_cache.insert(candidate, &large);
            assert!(capacity_cache.retained_capacity() <= BUDGET);
        }
        assert!(
            capacity_cache
                .get(candidates[0], shadows[0].color)
                .is_none()
        );
        assert!(
            capacity_cache
                .get(candidates[4], shadows[4].color)
                .is_some()
        );
    }

    #[test]
    fn cyclic_styles_keep_useful_hits_and_exact_runs_under_scan_pressure() {
        let rect = Rect::new(26, 28, 24, 19);
        let shadow = Shadow::drop(7, 2, 137);
        for styles in [1, 2, 4, 5, 6] {
            let mut cache = Cache::default();
            let fresh: Vec<_> = (0..styles)
                .map(|style| captured(rect, 3 + style, shadow))
                .collect();
            let mut measured_hits = 0;
            for round in 0..80 {
                for style in 0..styles {
                    let candidate =
                        Candidate::new(rect, 3 + style, shadow, (0, 0), CLIP).expect("whole reach");
                    if let Some(replay) = cache.get(candidate, shadow.color) {
                        same_runs(&replay, &fresh[style as usize]);
                        if round >= 16 {
                            measured_hits += 1;
                        }
                    } else {
                        cache.insert(candidate, &fresh[style as usize]);
                    }
                    assert!(cache.retained_capacity() <= BUDGET);
                }
            }
            std::eprintln!(
                "styles={styles} steady hits={measured_hits}/{}",
                64 * styles
            );
            if styles <= 4 {
                assert_eq!(measured_hits, 64 * styles, "styles={styles}");
            } else {
                assert!(
                    measured_hits >= 64 * 2,
                    "styles={styles} hits={measured_hits}"
                );
            }
        }
    }

    #[test]
    fn changing_working_set_replaces_old_protected_entries() {
        let rect = Rect::new(26, 28, 24, 19);
        let shadow = Shadow::drop(7, 2, 137);
        let mut cache = Cache::default();
        let fresh: Vec<_> = (0..8)
            .map(|style| captured(rect, 3 + style, shadow))
            .collect();
        for style in 0..4 {
            let c = Candidate::new(rect, 3 + style, shadow, (0, 0), CLIP).unwrap();
            cache.insert(c, &fresh[style as usize]);
        }
        for _ in 0..160 {
            for style in 4..8 {
                let c = Candidate::new(rect, 3 + style, shadow, (0, 0), CLIP).unwrap();
                if cache.get(c, shadow.color).is_none() {
                    cache.insert(c, &fresh[style as usize]);
                }
                assert!(cache.retained_capacity() <= BUDGET);
            }
        }
        for style in 4..8 {
            let c = Candidate::new(rect, 3 + style, shadow, (0, 0), CLIP).unwrap();
            same_runs(
                &cache.get(c, shadow.color).expect("new set warmed"),
                &fresh[style as usize],
            );
        }
    }

    #[test]
    fn candidate_rejects_clip_edges_empty_and_oversized_reach() {
        let shadow = Shadow::drop(7, 2, 137);
        assert!(Candidate::new(Rect::new(0, 0, 24, 19), 8, shadow, (0, 0), CLIP).is_none());
        assert!(Candidate::new(Rect::new(26, 28, 0, 19), 8, shadow, (0, 0), CLIP).is_none());
        let large_clip = Rect::new(0, 0, 900, 900);
        assert!(
            Candidate::new(Rect::new(30, 30, 300, 300), 8, shadow, (0, 0), large_clip).is_none()
        );
        assert!(
            Candidate::new(Rect::new(26, 28, 24, 19), 8, shadow, (i64::MAX, 0), CLIP).is_none()
        );
    }

    #[test]
    fn oversized_capture_cannot_replace_bounded_entry() {
        let shadow = Shadow::drop(7, 2, 137);
        let rect = Rect::new(26, 28, 24, 19);
        let c = Candidate::new(rect, 8, shadow, (0, 0), CLIP).expect("whole reach");
        let mut cache = Cache::default();
        cache.insert(c, &captured(rect, 8, shadow));
        let mut oversized = captured(rect, 8, shadow);
        oversized.alpha.resize(BUDGET + 1, 0);
        cache.insert(c, &oversized);
        let replay = cache.get(c, shadow.color).expect("previous entry");
        same_runs(&replay, &captured(rect, 8, shadow));
    }
}
