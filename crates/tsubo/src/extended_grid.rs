//! Borrowed definite track sizing for a single grid axis.
//!
//! This standalone primitive does not configure either tree walk or perform
//! placement. It accepts fixed tracks and `minmax(fixed, fr)` tracks on an
//! axis whose available size is already definite. Intrinsic tracks, content
//! contributions, percentages, auto-fit, implicit tracks and row spans are not
//! represented. All temporary and result storage is supplied by the caller.

use crate::wrap::distribute_definite_fill;

/// One definite track; `Fraction { min: 0, .. }` represents `minmax(0, fr)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track {
    /// A fixed width or height, in pixels.
    Fixed(u32),
    /// A fixed minimum and positive fractional maximum weight.
    Fraction {
        /// The smallest allowed track size, in pixels.
        min: u32,
        /// The fraction's positive weight. Zero is rejected.
        weight: u32,
    },
}

/// Caller-owned working slot. Its contents after a successful call are opaque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scratch {
    width: u32,
    frozen: bool,
}

/// Why a track sizing request was rejected before changing either buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The output has fewer entries than the input track list.
    OutputTooShort,
    /// The scratch buffer has fewer entries than the input track list.
    ScratchTooShort,
    /// A fractional track has zero weight.
    ZeroWeight,
    /// The count, gap sum, minimum extent, or total fraction weight overflowed.
    Overflow,
}

/// Definite axis extent after sizing, including gaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// Track sizes plus gaps. Can exceed the available size when minimums overflow.
    pub occupied: u32,
    /// Space left unassigned when no flexible tracks consume it.
    pub unused: u32,
}

/// Sizes an axis without allocation, using the compact grid's fractional rounding.
///
/// Fractional tracks that cannot satisfy their minimum are frozen at that
/// minimum and the remaining room is redistributed. If the combined minima and
/// gaps exceed `available`, all tracks keep their minimum and overflow it.
/// A freeze pass visits all tracks, so worst-case time is quadratic in the
/// track count; the caller supplies one output and one scratch slot per track.
/// The result and scratch entries beyond `tracks.len()` are not touched.
///
/// # Errors
///
/// Returns an error before writing to *either* buffer if storage is short, a
/// fraction has zero weight, or required counts and sums cannot fit in `u32`.
///
/// # Example
///
/// ```
/// use tsubo::extended_grid::{size_axis, Scratch, Track};
/// let tracks = [Track::Fixed(20), Track::Fraction { min: 0, weight: 1 }];
/// let mut widths = [0; 2];
/// let mut scratch = [Scratch::default(); 2];
/// size_axis(&tracks, 100, 4, &mut widths, &mut scratch).unwrap();
/// assert_eq!(widths, [20, 76]);
/// ```
pub fn size_axis(
    tracks: &[Track],
    available: u32,
    gap: u32,
    output: &mut [u32],
    scratch: &mut [Scratch],
) -> Result<Extent, Error> {
    if output.len() < tracks.len() {
        return Err(Error::OutputTooShort);
    }
    if scratch.len() < tracks.len() {
        return Err(Error::ScratchTooShort);
    }
    let count = u32::try_from(tracks.len()).map_err(|_| Error::Overflow)?;
    let gaps = gap
        .checked_mul(count.saturating_sub(1))
        .ok_or(Error::Overflow)?;
    let mut minimum = gaps;
    let mut weights = 0u32;
    for track in tracks {
        let min = match *track {
            Track::Fixed(px) => px,
            Track::Fraction { min, weight } => {
                if weight == 0 {
                    return Err(Error::ZeroWeight);
                }
                weights = weights.checked_add(weight).ok_or(Error::Overflow)?;
                min
            }
        };
        minimum = minimum.checked_add(min).ok_or(Error::Overflow)?;
    }

    let scratch = &mut scratch[..tracks.len()];
    let output = &mut output[..tracks.len()];
    if minimum >= available {
        for (track, slot) in tracks.iter().zip(scratch.iter_mut()) {
            slot.width = match *track {
                Track::Fixed(px) => px,
                Track::Fraction { min, .. } => min,
            };
            slot.frozen = true;
        }
    } else {
        let mut room = available - gaps;
        for (track, slot) in tracks.iter().zip(scratch.iter_mut()) {
            match *track {
                Track::Fixed(px) => {
                    slot.width = px;
                    slot.frozen = true;
                    room -= px;
                }
                Track::Fraction { .. } => {
                    slot.width = 0;
                    slot.frozen = false;
                }
            }
        }
        while weights > 0 {
            let active = tracks
                .iter()
                .zip(scratch.iter_mut())
                .filter_map(|(track, slot)| match *track {
                    Track::Fraction { weight, .. } if !slot.frozen => {
                        Some((weight, &mut slot.width))
                    }
                    _ => None,
                });
            distribute_definite_fill(room, weights, active);
            let mut changed = false;
            for (track, slot) in tracks.iter().zip(scratch.iter_mut()) {
                if let Track::Fraction { min, weight } = *track
                    && !slot.frozen
                    && slot.width < min
                {
                    slot.width = min;
                    slot.frozen = true;
                    room -= min;
                    weights -= weight;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }
    let mut occupied = gaps;
    for (width, slot) in output.iter_mut().zip(scratch.iter()) {
        *width = slot.width;
        // Preflight bounds the sum of minima, while proportional sizing never
        // exceeds the definite available room.
        occupied += slot.width;
    }
    Ok(Extent {
        occupied,
        unused: available.saturating_sub(occupied),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_columns_and_independent_rows() {
        let columns = [Track::Fraction { min: 0, weight: 1 }; 12];
        let mut out = [0; 12];
        let mut scratch = [Scratch::default(); 12];
        assert_eq!(
            size_axis(&columns, 1198, 10, &mut out, &mut scratch),
            Ok(Extent {
                occupied: 1198,
                unused: 0
            })
        );
        assert_eq!(out.iter().sum::<u32>(), 1088);
        assert!(out.iter().all(|w| (90..=91).contains(w)));
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        assert_eq!(
            size_axis(&rows, 300, 0, &mut out, &mut scratch),
            Ok(Extent {
                occupied: 284,
                unused: 16
            })
        );
        assert_eq!(&out[..3], &[40, 180, 64]);
    }

    #[test]
    fn fixed_minimum_freezes_and_overflow_is_preserved() {
        let tracks = [
            Track::Fraction {
                min: 240,
                weight: 1,
            },
            Track::Fraction { min: 0, weight: 2 },
        ];
        let (mut out, mut scratch) = ([0; 2], [Scratch::default(); 2]);
        size_axis(&tracks, 600, 0, &mut out, &mut scratch).unwrap();
        assert_eq!(out, [240, 360]);
        size_axis(&tracks, 800, 0, &mut out, &mut scratch).unwrap();
        assert_eq!(out, [267, 533]);
        assert_eq!(
            size_axis(&tracks, 100, 0, &mut out, &mut scratch),
            Ok(Extent {
                occupied: 240,
                unused: 0
            })
        );
        assert_eq!(out, [240, 0]);
    }

    #[test]
    fn bounded_constraints_conserve_or_overflow_by_minima() {
        let mut out = [0; 3];
        let mut scratch = [Scratch::default(); 3];
        for available in 0..=24 {
            for first in 0..=5 {
                for second in 0..=5 {
                    let tracks = [
                        Track::Fixed(2),
                        Track::Fraction {
                            min: first,
                            weight: 1,
                        },
                        Track::Fraction {
                            min: second,
                            weight: 3,
                        },
                    ];
                    let extent = size_axis(&tracks, available, 1, &mut out, &mut scratch).unwrap();
                    assert_eq!(out[0], 2);
                    assert!(out[1] >= first && out[2] >= second);
                    assert_eq!(extent.occupied, out.iter().sum::<u32>() + 2);
                    assert_eq!(extent.occupied, available.max(4 + first + second));
                }
            }
        }
    }

    #[test]
    fn compact_distribution_rounding_and_extra_slots() {
        let tracks = [Track::Fraction { min: 0, weight: 1 }; 3];
        let (mut out, mut scratch) = ([99; 4], [Scratch::default(); 4]);
        assert_eq!(
            size_axis(&tracks, 2, 0, &mut out, &mut scratch)
                .unwrap()
                .occupied,
            2
        );
        assert_eq!(out, [1, 1, 0, 99]);
    }

    #[test]
    fn matches_compact_definite_tracks_across_small_rooms_and_gaps() {
        use crate::wrap::{Cell, Cells, Wrap};
        struct Empty;
        impl Cells for Empty {
            type Id = ();
            fn first(&self) -> Option<()> {
                None
            }
            fn after(&self, _: ()) -> Option<()> {
                None
            }
            fn cell(&self, _: ()) -> Cell {
                unreachable!()
            }
        }
        let tracks = [
            Track::Fixed(7),
            Track::Fraction { min: 0, weight: 1 },
            Track::Fraction { min: 0, weight: 3 },
        ];
        for gap in 0..=4 {
            let mut wrap = Wrap::grid(3, gap);
            wrap.tracks[..3].copy_from_slice(&[
                crate::Track::fixed(7),
                crate::Track::fill(1),
                crate::Track::fill(3),
            ]);
            for available in 0..=100 {
                let mut out = [0; 3];
                let mut scratch = [Scratch::default(); 3];
                size_axis(&tracks, available, gap, &mut out, &mut scratch).unwrap();
                let compact = wrap.cols(&Empty, available, false, None);
                assert_eq!(
                    out,
                    [compact.width(0), compact.width(1), compact.width(2)],
                    "available={available} gap={gap}"
                );
            }
        }
    }

    #[test]
    fn errors_do_not_write_either_buffer() {
        let valid = [Track::Fixed(1), Track::Fraction { min: 0, weight: 1 }];
        let initial = Scratch {
            width: 77,
            frozen: true,
        };
        let (mut out, mut scratch) = ([42; 2], [initial; 2]);
        assert_eq!(
            size_axis(&valid, 10, 0, &mut out[..1], &mut scratch),
            Err(Error::OutputTooShort)
        );
        assert_eq!(
            size_axis(&valid, 10, 0, &mut out, &mut scratch[..1]),
            Err(Error::ScratchTooShort)
        );
        assert_eq!(
            size_axis(
                &[Track::Fraction { min: 0, weight: 0 }],
                10,
                0,
                &mut out,
                &mut scratch
            ),
            Err(Error::ZeroWeight)
        );
        assert_eq!(
            size_axis(
                &[Track::Fixed(u32::MAX), Track::Fixed(1)],
                10,
                0,
                &mut out,
                &mut scratch
            ),
            Err(Error::Overflow)
        );
        assert_eq!(
            size_axis(
                &[
                    Track::Fraction {
                        min: 0,
                        weight: u32::MAX
                    },
                    Track::Fraction { min: 0, weight: 1 }
                ],
                10,
                0,
                &mut out,
                &mut scratch
            ),
            Err(Error::Overflow)
        );
        assert_eq!(
            size_axis(&valid, 10, u32::MAX, &mut out, &mut scratch),
            Err(Error::Overflow)
        );
        assert_eq!(out, [42; 2]);
        assert_eq!(scratch, [initial; 2]);
    }
}
