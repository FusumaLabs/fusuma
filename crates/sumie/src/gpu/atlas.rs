//! Coverage and pictures kept on the GPU from one frame to the next: glyph masks, paths drawn again and pictures
//! with an id (`Image::keep`), in a region of the masks'
//! buffer after the one each frame's coverage is staged in. Filled from its start; emptied, all at once, only between
//! two draws (what waits is drawn first), so nothing drawn reads a place that is written again.

use alloc::vec::Vec;
use std::collections::HashMap;

/// A region of the masks' buffer and what is in it.
#[derive(Debug, Default)]
pub(crate) struct Atlas {
    /// Where the region starts in the buffer, and how large it is, in bytes.
    base: u32,
    size: u32,
    /// How much of it is used.
    next: u32,
    /// Counted up each time it is emptied: what was placed before is gone.
    pub generation: u32,
    /// Where each glyph mask, by its serial, is in the buffer.
    pub glyphs: HashMap<u64, u32>,
    /// Where each picture's pixels, by its id, are in the buffer, with its width and height.
    pub pictures: HashMap<u64, (u32, u32, u32)>,
    /// What was placed and is not on the GPU yet, and where in the region it starts.
    upload: Vec<u8>,
    upload_from: u32,
    sent: core::cell::Cell<bool>,
}

impl Atlas {
    pub fn new(base: u32, size: u32) -> Self {
        Self {
            base,
            size,
            ..Self::default()
        }
    }

    /// Places `bytes` (each place starts on a whole word): where they start in the buffer, or `None` when they do
    /// not fit.
    pub fn put(&mut self, bytes: &[u8]) -> Option<u32> {
        let n = u32::try_from(bytes.len().next_multiple_of(4)).ok()?;
        if n > self.size - self.next {
            return None;
        }
        if self.sent.replace(false) {
            self.upload.clear();
        }
        if self.upload.is_empty() {
            self.upload_from = self.next;
        }
        self.upload.extend_from_slice(bytes);
        self.upload.resize(self.upload.len().next_multiple_of(4), 0);
        let at = self.base + self.next;
        self.next += n;
        Some(at)
    }

    /// Whether `bytes` are few enough to keep: no more than a quarter of the region, so a few large pictures do not
    /// push everything else out each frame.
    pub fn keeps(&self, bytes: usize) -> bool {
        bytes <= self.size as usize / 4
    }

    /// Whether less than an eighth of it is free.
    pub fn nearly_full(&self) -> bool {
        self.size - self.next < self.size / 8
    }

    /// Forgets everything placed.
    pub fn empty(&mut self) {
        self.next = 0;
        self.generation = self.generation.wrapping_add(1);
        self.glyphs.clear();
        self.pictures.clear();
        self.upload.clear();
    }

    /// Whether a padded insertion would take a deferred batch over its byte budget.
    pub fn exceeds_batch(&self, len: usize, budget: usize) -> bool {
        let pending = self.upload().map_or(0, |(_, bytes)| bytes.len());
        let padded = len.saturating_add(3) & !3;
        pending.saturating_add(padded) > budget
    }

    /// What was placed and is not on the GPU yet, and where in the buffer it goes.
    pub fn upload(&self) -> Option<(u32, &[u8])> {
        (!self.sent.get() && !self.upload.is_empty())
            .then_some((self.base + self.upload_from, self.upload.as_slice()))
    }

    /// After [`upload`](Self::upload): the bytes went up.
    pub fn uploaded(&self) {
        self.sent.set(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_budget_counts_only_unsent_padded_bytes() {
        let mut a = Atlas::new(100, 32);
        assert_eq!(a.put(&[1; 5]), Some(100));
        assert!(!a.exceeds_batch(4, 12));
        assert!(a.exceeds_batch(5, 12));
        a.uploaded();
        assert!(!a.exceeds_batch(5, 12));
        assert_eq!(a.put(&[2; 5]), Some(108));
        assert_eq!(a.upload(), Some((108, &[2, 2, 2, 2, 2, 0, 0, 0][..])));
        a.empty();
        assert!(a.upload().is_none());
        assert_eq!(a.put(&[3; 1]), Some(100));
        assert_eq!(a.upload(), Some((100, &[3, 0, 0, 0][..])));
    }

    #[test]
    fn places_follow_one_another_on_whole_words_and_go_up_together() {
        let mut a = Atlas::new(100, 32);
        assert_eq!(a.put(&[1, 2, 3]), Some(100));
        assert_eq!(a.put(&[4; 8]), Some(104));
        let (at, bytes) = a.upload().unwrap();
        assert_eq!(at, 100);
        assert_eq!(bytes, &[1, 2, 3, 0, 4, 4, 4, 4, 4, 4, 4, 4]);
        a.uploaded();
        assert!(a.upload().is_none());
        // The next upload starts where the last one ended.
        assert_eq!(a.put(&[9; 4]), Some(112));
        assert_eq!(a.upload().unwrap().0, 112);
        a.uploaded();
        // 16 of 32 used: more than an eighth free.
        assert!(!a.nearly_full());
        assert_eq!(a.put(&[0; 13]), Some(116));
        assert!(a.nearly_full());
        // 32 used: nothing more fits.
        assert_eq!(a.put(&[0; 1]), None);
    }

    #[test]
    fn pending_upload_survives_failed_placement_and_keeps_word_boundaries() {
        let mut a = Atlas::new(64, 24);
        assert!(a.keeps(6));
        assert!(!a.keeps(7));
        assert_eq!(a.put(&[1, 2, 3]), Some(64));
        assert_eq!(a.put(&[4, 5, 6, 7, 8]), Some(68));
        assert_eq!(
            a.upload(),
            Some((64, [1, 2, 3, 0, 4, 5, 6, 7, 8, 0, 0, 0].as_slice()))
        );
        // A failed insertion must not silently lose, pad again, or relocate earlier pending bytes.
        assert_eq!(a.put(&[9; 13]), None);
        assert_eq!(
            a.upload(),
            Some((64, [1, 2, 3, 0, 4, 5, 6, 7, 8, 0, 0, 0].as_slice()))
        );
        assert_eq!(a.put(&[10; 9]), Some(76));
        assert_eq!(a.upload().unwrap().1.len(), 24);
        a.uploaded();
        assert!(a.upload().is_none());
        assert_eq!(a.put(&[11]), None);
        a.empty();
        assert_eq!(a.put(&[12]), Some(64));
        assert_eq!(a.upload(), Some((64, [12, 0, 0, 0].as_slice())));
    }

    #[test]
    fn regression_cycling_at_exact_rotation_boundary() {
        let mut a = Atlas::new(100, 64);
        for generation in 0..3 {
            assert_eq!(a.generation, generation);
            assert_eq!(a.put(&[1; 4]), Some(100));
            a.glyphs.insert(7, 100);
            a.pictures.insert(8, (104, 1, 1));
            assert_eq!(a.put(&[2; 52]), Some(104));
            // Exactly one eighth remains: the next draw must not rotate yet.
            assert!(!a.nearly_full());
            assert_eq!(a.put(&[3; 4]), Some(156));
            assert!(a.nearly_full());
            assert_eq!(a.upload().unwrap().1.len(), 60);
            a.uploaded();
            assert!(a.upload().is_none());
            a.empty();
            assert_eq!(a.generation, generation + 1);
            assert!(a.glyphs.is_empty());
            assert!(a.pictures.is_empty());
            assert!(a.upload().is_none());
        }
        assert_eq!(a.put(&[9; 3]), Some(100));
        assert_eq!(a.upload(), Some((100, [9, 9, 9, 0].as_slice())));
    }

    #[test]
    fn emptied_it_starts_again_and_forgets_its_glyphs() {
        let mut a = Atlas::new(0, 64);
        a.glyphs.insert(7, 0);
        a.put(&[1; 40]).unwrap();
        let generation = a.generation;
        a.empty();
        assert_ne!(a.generation, generation);
        assert!(a.glyphs.is_empty());
        assert!(a.upload().is_none());
        assert_eq!(a.put(&[1; 60]), Some(0));
    }
}
