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

/// One definite axis in a batch, in the order its output widths are stored.
#[derive(Clone, Copy, Debug)]
pub struct Axis<'a> {
    /// Caller-owned track descriptions.
    pub tracks: &'a [Track],
    /// Definite available width or height, including gaps.
    pub available: u32,
    /// Distance between adjacent tracks.
    pub gap: u32,
}

/// Why a multi-axis request was rejected, before any buffer was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchError {
    /// The sum of track counts cannot fit in a `usize`.
    CountOverflow,
    /// The output has fewer slots than the sum of all axis track counts.
    OutputTooShort,
    /// The scratch has fewer slots than the sum of all axis track counts.
    ScratchTooShort,
    /// The extent output has fewer slots than the number of axes.
    ExtentsTooShort,
    /// An axis has an invalid track list or an overflowing gap/minimum/weight sum.
    InvalidAxis {
        /// Index into the input axis slice.
        index: usize,
        /// The axis-specific error.
        error: Error,
    },
}

/// Validate a complete batch without changing any geometry or storage.
///
/// This checks definite-axis inputs and the provided buffer capacities only. It
/// does not walk a tree, calculate intrinsic sizes, or ensure that later layout
/// constraints will produce the same definite sizes. The caller must keep the
/// track descriptions and capacities unchanged until sizing.
///
/// # Errors
///
/// Returns the first invalid axis, count overflow, or a short buffer.
pub fn preflight_axes(
    axes: &[Axis<'_>],
    output_len: usize,
    scratch_len: usize,
    extents_len: usize,
) -> Result<(), BatchError> {
    let mut total = 0usize;
    for (index, axis) in axes.iter().enumerate() {
        total = total
            .checked_add(axis.tracks.len())
            .ok_or(BatchError::CountOverflow)?;
        validate_axis(axis.tracks, axis.gap)
            .map_err(|error| BatchError::InvalidAxis { index, error })?;
    }
    if output_len < total {
        return Err(BatchError::OutputTooShort);
    }
    if scratch_len < total {
        return Err(BatchError::ScratchTooShort);
    }
    if extents_len < axes.len() {
        return Err(BatchError::ExtentsTooShort);
    }
    Ok(())
}

/// Size several definite axes, rejecting the entire batch before any writes.
///
/// Widths and scratch slots are concatenated in axis order; `extents[i]`
/// belongs to `axes[i]`. Unused buffer tails are not touched. This primitive
/// does not configure either tree walk or provide intrinsic or row placement.
///
/// # Errors
///
/// Returns [`BatchError`] from [`preflight_axes`] without writing to any buffer.
pub fn size_axes(
    axes: &[Axis<'_>],
    output: &mut [u32],
    scratch: &mut [Scratch],
    extents: &mut [Extent],
) -> Result<(), BatchError> {
    preflight_axes(axes, output.len(), scratch.len(), extents.len())?;
    let mut offset = 0;
    for (axis, extent) in axes.iter().zip(extents.iter_mut()) {
        let end = offset + axis.tracks.len();
        // Preflight checked every axis before the first write. Revalidate with
        // the same immutable tracks and gap rather than keeping allocated state.
        let validated =
            validate_axis(axis.tracks, axis.gap).expect("a preflighted axis remains valid");
        *extent = size_validated(
            axis.tracks,
            axis.available,
            &mut output[offset..end],
            &mut scratch[offset..end],
            validated,
        );
        offset = end;
    }
    Ok(())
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
    let validated = validate_axis(tracks, gap)?;
    Ok(size_validated(
        tracks, available, output, scratch, validated,
    ))
}

#[derive(Clone, Copy)]
struct Validated {
    gaps: u32,
    minimum: u32,
    weights: u32,
}

fn validate_axis(tracks: &[Track], gap: u32) -> Result<Validated, Error> {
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

    Ok(Validated {
        gaps,
        minimum,
        weights,
    })
}

fn size_validated(
    tracks: &[Track],
    available: u32,
    output: &mut [u32],
    scratch: &mut [Scratch],
    validated: Validated,
) -> Extent {
    let Validated {
        gaps,
        minimum,
        mut weights,
    } = validated;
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
    Extent {
        occupied,
        unused: available.saturating_sub(occupied),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_sizes_nested_axis_inputs_without_touching_tails() {
        let outer = [Track::Fraction { min: 0, weight: 1 }; 12];
        let rows = [Track::Fixed(40), Track::Fixed(180), Track::Fixed(64)];
        let inner = [Track::Fixed(20), Track::Fraction { min: 0, weight: 2 }];
        let axes = [
            Axis {
                tracks: &outer,
                available: 1202,
                gap: 10,
            },
            Axis {
                tracks: &rows,
                available: 300,
                gap: 0,
            },
            Axis {
                tracks: &inner,
                available: 100,
                gap: 4,
            },
        ];
        let mut output = [0xfeed; 18];
        let untouched = Scratch {
            width: 0xbeef,
            frozen: true,
        };
        let mut scratch = [untouched; 18];
        let sentinel = Extent {
            occupied: 77,
            unused: 88,
        };
        let mut extents = [sentinel; 4];
        assert_eq!(
            size_axes(&axes, &mut output, &mut scratch, &mut extents),
            Ok(())
        );
        assert_eq!(&output[..12], &[91; 12]);
        assert_eq!(&output[12..15], &[40, 180, 64]);
        assert_eq!(&output[15..17], &[20, 76]);
        assert_eq!(
            (output[17], scratch[17], extents[3]),
            (0xfeed, untouched, sentinel)
        );
        assert_eq!(
            &extents[..3],
            &[
                Extent {
                    occupied: 1202,
                    unused: 0
                },
                Extent {
                    occupied: 284,
                    unused: 16
                },
                Extent {
                    occupied: 100,
                    unused: 0
                },
            ]
        );
    }

    #[test]
    fn batch_matches_individual_axis_sizing_across_room_and_gap() {
        let cols = [
            Track::Fraction { min: 5, weight: 1 },
            Track::Fixed(7),
            Track::Fraction { min: 12, weight: 3 },
        ];
        let rows = [Track::Fixed(9), Track::Fraction { min: 3, weight: 2 }];
        let placeholder = Extent {
            occupied: 0,
            unused: 0,
        };
        for available in 0..=100 {
            for gap in 0..=4 {
                let axes = [
                    Axis {
                        tracks: &cols,
                        available,
                        gap,
                    },
                    Axis {
                        tracks: &rows,
                        available: 100 - available,
                        gap,
                    },
                ];
                let mut output = [0; 5];
                let mut scratch = [Scratch::default(); 5];
                let mut extents = [placeholder; 2];
                size_axes(&axes, &mut output, &mut scratch, &mut extents).unwrap();
                let mut expected = [0; 5];
                let mut separate_scratch = [Scratch::default(); 5];
                let first = size_axis(
                    &cols,
                    available,
                    gap,
                    &mut expected[..3],
                    &mut separate_scratch[..3],
                )
                .unwrap();
                let second = size_axis(
                    &rows,
                    100 - available,
                    gap,
                    &mut expected[3..],
                    &mut separate_scratch[3..],
                )
                .unwrap();
                assert_eq!(output, expected);
                assert_eq!(scratch, separate_scratch);
                assert_eq!(extents, [first, second]);
            }
        }
    }

    #[test]
    fn batch_preflight_rejects_late_failure_before_any_mutation() {
        let good = [Track::Fixed(10)];
        let bad = [Track::Fraction { min: 0, weight: 0 }];
        let axes = [
            Axis {
                tracks: &good,
                available: 20,
                gap: 1,
            },
            Axis {
                tracks: &bad,
                available: 20,
                gap: 1,
            },
        ];
        let mut output = [42; 2];
        let initial_scratch = Scratch {
            width: 23,
            frozen: true,
        };
        let mut scratch = [initial_scratch; 2];
        let initial_extent = Extent {
            occupied: 17,
            unused: 19,
        };
        let mut extents = [initial_extent; 2];
        assert_eq!(
            size_axes(&axes, &mut output, &mut scratch, &mut extents),
            Err(BatchError::InvalidAxis {
                index: 1,
                error: Error::ZeroWeight
            })
        );
        assert_eq!(output, [42; 2]);
        assert_eq!(scratch, [initial_scratch; 2]);
        assert_eq!(extents, [initial_extent; 2]);
    }

    #[test]
    fn batch_preflight_rejects_each_short_buffer_and_late_overflow() {
        let tracks = [Track::Fixed(1), Track::Fraction { min: 0, weight: 1 }];
        let axis = Axis {
            tracks: &tracks,
            available: 100,
            gap: 1,
        };
        let axes = [axis, axis];
        assert_eq!(preflight_axes(&axes, 4, 4, 2), Ok(()));
        let mut output = [7; 4];
        let mut scratch = [Scratch::default(); 4];
        let initial = Extent {
            occupied: 9,
            unused: 8,
        };
        let mut extents = [initial; 2];
        assert_eq!(
            size_axes(&axes, &mut output[..3], &mut scratch, &mut extents),
            Err(BatchError::OutputTooShort)
        );
        assert_eq!(
            size_axes(&axes, &mut output, &mut scratch[..3], &mut extents),
            Err(BatchError::ScratchTooShort)
        );
        assert_eq!(
            size_axes(&axes, &mut output, &mut scratch, &mut extents[..1]),
            Err(BatchError::ExtentsTooShort)
        );
        let overflow = [Track::Fixed(u32::MAX), Track::Fixed(1)];
        let overflow_axes = [
            axis,
            Axis {
                tracks: &overflow,
                available: 100,
                gap: 0,
            },
        ];
        assert_eq!(
            size_axes(&overflow_axes, &mut output, &mut scratch, &mut extents),
            Err(BatchError::InvalidAxis {
                index: 1,
                error: Error::Overflow
            })
        );
        assert_eq!(output, [7; 4]);
        assert_eq!(scratch, [Scratch::default(); 4]);
        assert_eq!(extents, [initial; 2]);
        assert_eq!(size_axes(&[], &mut [], &mut [], &mut []), Ok(()));
    }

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

    // A definite axis with fixed minimums is the supported minmax subset; it does not model
    // intrinsic item contributions or an indefinite containing size.
    #[test]
    fn definite_minmax_redistributes_after_multiple_freeze_passes() {
        let tracks = [
            Track::Fixed(7),
            Track::Fraction { min: 40, weight: 1 },
            Track::Fraction { min: 31, weight: 1 },
            Track::Fraction { min: 0, weight: 1 },
        ];
        let sentinel = Scratch {
            width: 999,
            frozen: true,
        };
        let mut widths = [999; 5];
        let mut scratch = [sentinel; 5];
        // 122px minus three 3px gaps and 7px fixed leaves 106px. The first
        // equal share (35⅓) freezes the 40px minimum; the next (33px) does
        // not freeze 31px, so this is the non-cascading control.
        assert_eq!(
            size_axis(&tracks, 122, 3, &mut widths, &mut scratch),
            Ok(Extent {
                occupied: 122,
                unused: 0
            })
        );
        assert_eq!(widths, [7, 40, 33, 33, 999]);
        // 116 - 9 - 7 = 100: 33⅓ < 40, then 30 < 31. The last
        // track receives the remaining 29px after a second freeze pass.
        assert_eq!(
            size_axis(&tracks, 116, 3, &mut widths, &mut scratch),
            Ok(Extent {
                occupied: 116,
                unused: 0
            })
        );
        assert_eq!(widths, [7, 40, 31, 29, 999]);
        assert_eq!(scratch[4], sentinel);
        // The 87px minimum (including gaps) overflows a smaller available
        // size instead of shrinking any fixed minimum.
        assert_eq!(
            size_axis(&tracks, 80, 3, &mut widths, &mut scratch),
            Ok(Extent {
                occupied: 87,
                unused: 0
            })
        );
        assert_eq!(widths, [7, 40, 31, 0, 999]);
        assert_eq!(scratch[4], sentinel);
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

#[cfg(any(test, kani))]
#[path = "kani_extended_grid.rs"]
mod kani_extended_grid;
