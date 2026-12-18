//! Styled strokes: the legacy picture and geometric edge cases.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, PathCmd, Point, Probe, Renderer, StrokeCap, StrokeJoin, StrokeStyle};

fn line() -> [PathCmd; 2] {
    [
        PathCmd::MoveTo(Point::new(10, 12)),
        PathCmd::LineTo(Point::new(20, 12)),
    ]
}

#[test]
fn regression_default_style_preserves_the_legacy_stroke() {
    let mut old = sumie::new(32, 24).unwrap();
    let mut styled = sumie::new(32, 24).unwrap();
    old.stroke_path(&line(), 8, Color::rgba(100, 40, 200, 190))
        .unwrap();
    assert!(
        styled
            .stroke_path_styled(
                &line(),
                &StrokeStyle::new(8),
                Color::rgba(100, 40, 200, 190)
            )
            .unwrap()
    );
    for y in 0..24 {
        for x in 0..32 {
            assert_eq!(styled.pixel(x, y), old.pixel(x, y), "{x},{y}");
        }
    }
}

#[test]
fn regression_caps_change_the_end_geometry() {
    let mut butt = sumie::new(32, 24).unwrap();
    let mut round = sumie::new(32, 24).unwrap();
    let mut square = sumie::new(32, 24).unwrap();
    for (r, cap) in [
        (&mut butt, StrokeCap::Butt),
        (&mut round, StrokeCap::Round),
        (&mut square, StrokeCap::Square),
    ] {
        assert!(
            r.stroke_path_styled(&line(), &StrokeStyle::new(8).with_cap(cap), Color::WHITE)
                .unwrap()
        );
    }
    assert_eq!(butt.pixel(7, 12).unwrap().a, 0);
    assert_eq!(round.pixel(7, 12).unwrap().a, 255);
    assert_eq!(square.pixel(7, 12).unwrap().a, 255);
    assert!(square.pixel(7, 9).unwrap().a > round.pixel(7, 9).unwrap().a);
}

#[test]
fn regression_miter_threshold_and_smooth_curve_joins() {
    let corner = [
        PathCmd::MoveTo(Point::new(4, 16)),
        PathCmd::LineTo(Point::new(16, 16)),
        PathCmd::LineTo(Point::new(16, 4)),
    ];
    let mut bevel = sumie::new(24, 24).unwrap();
    let mut low = sumie::new(24, 24).unwrap();
    let mut high = sumie::new(24, 24).unwrap();
    let mut legacy = sumie::new(24, 24).unwrap();
    for (r, join) in [
        (&mut bevel, StrokeJoin::Bevel),
        (&mut low, StrokeJoin::Miter { limit: 1400 }),
        (&mut high, StrokeJoin::Miter { limit: 1500 }),
        (&mut legacy, StrokeJoin::Miter { limit: 4000 }),
    ] {
        let style = StrokeStyle::new(8)
            .with_cap(StrokeCap::Butt)
            .with_join(join);
        assert!(r.stroke_path_styled(&corner, &style, Color::WHITE).unwrap());
    }
    let mut high_diff = 0;
    let mut legacy_diff = 0;
    for y in 0..24 {
        for x in 0..24 {
            assert_eq!(low.pixel(x, y), bevel.pixel(x, y), "low {x},{y}");
            high_diff += usize::from(high.pixel(x, y) != bevel.pixel(x, y));
            legacy_diff += usize::from(legacy.pixel(x, y) != bevel.pixel(x, y));
        }
    }
    assert!(high_diff > 0);
    assert!(legacy_diff > 0);
    let mut classic = sumie::new(24, 24).unwrap();
    classic.stroke_path(&corner, 8, Color::WHITE).unwrap();
    let mut classic_corner_diff = 0;
    for y in 12..22 {
        for x in 12..22 {
            classic_corner_diff += usize::from(classic.pixel(x, y) != bevel.pixel(x, y));
        }
    }
    assert!(classic_corner_diff > 0);
    let curve = [
        PathCmd::MoveTo(Point::new(2, 20)),
        PathCmd::CubicTo(Point::new(3, -15), Point::new(22, 38), Point::new(22, 3)),
    ];
    let mut round = sumie::new(24, 24).unwrap();
    let mut cut = sumie::new(24, 24).unwrap();
    for (r, join) in [
        (&mut round, StrokeJoin::Round),
        (&mut cut, StrokeJoin::Bevel),
    ] {
        assert!(
            r.stroke_path_styled(&curve, &StrokeStyle::new(8).with_join(join), Color::WHITE)
                .unwrap()
        );
    }
    for y in 0..24 {
        for x in 0..24 {
            assert_eq!(round.pixel(x, y), cut.pixel(x, y), "curve {x},{y}");
        }
    }
}

#[test]
fn regression_miter_limit_four_keeps_gentle_nonlegacy_joins_pointed() {
    let path = [
        PathCmd::MoveTo(Point::new(20, 90)),
        PathCmd::LineTo(Point::new(120, 90)),
        PathCmd::LineTo(Point::new(220, 70)),
    ];
    let mut miter = sumie::new(240, 160).unwrap();
    let mut bevel = sumie::new(240, 160).unwrap();
    let style = StrokeStyle::new(80).with_cap(StrokeCap::Butt);
    assert!(
        miter
            .stroke_path_styled(&path, &style, Color::WHITE)
            .unwrap()
    );
    assert!(
        bevel
            .stroke_path_styled(&path, &style.with_join(StrokeJoin::Bevel), Color::WHITE)
            .unwrap()
    );
    let mut differs = 0;
    for y in 40..140 {
        for x in 80..160 {
            differs += usize::from(miter.pixel(x, y) != bevel.pixel(x, y));
        }
    }
    assert!(differs > 0);
}

#[test]
fn regression_join_and_miter_limit_select_the_outer_corner() {
    let path = [
        PathCmd::MoveTo(Point::new(8, 20)),
        PathCmd::LineTo(Point::new(16, 6)),
        PathCmd::LineTo(Point::new(24, 20)),
    ];
    let mut miter = sumie::new(32, 24).unwrap();
    let mut limited = sumie::new(32, 24).unwrap();
    let mut bevel = sumie::new(32, 24).unwrap();
    let mut round = sumie::new(32, 24).unwrap();
    for (r, join) in [
        (&mut miter, StrokeJoin::Miter { limit: 10000 }),
        (&mut limited, StrokeJoin::Miter { limit: 1000 }),
        (&mut bevel, StrokeJoin::Bevel),
        (&mut round, StrokeJoin::Round),
    ] {
        let style = StrokeStyle::new(8)
            .with_cap(StrokeCap::Butt)
            .with_join(join);
        assert!(r.stroke_path_styled(&path, &style, Color::WHITE).unwrap());
    }
    let mut miter_diff = 0;
    let mut round_diff = 0;
    for y in 0..24 {
        for x in 0..32 {
            assert_eq!(limited.pixel(x, y), bevel.pixel(x, y), "limited at {x},{y}");
            miter_diff += usize::from(miter.pixel(x, y) != bevel.pixel(x, y));
            round_diff += usize::from(round.pixel(x, y) != bevel.pixel(x, y));
        }
    }
    assert!(miter_diff > 0);
    assert!(round_diff > 0);
}

#[test]
fn regression_dash_array_and_phase_move_the_pattern() {
    let path = [
        PathCmd::MoveTo(Point::new(3, 10)),
        PathCmd::LineTo(Point::new(35, 10)),
    ];
    let mut a = sumie::new(40, 20).unwrap();
    let mut b = sumie::new(40, 20).unwrap();
    for (r, phase) in [(&mut a, 0), (&mut b, 3)] {
        let style = StrokeStyle::new(2)
            .with_cap(StrokeCap::Butt)
            .with_dash(&[6, 4], phase);
        assert!(r.stroke_path_styled(&path, &style, Color::WHITE).unwrap());
    }
    assert!(a.pixel(7, 10).unwrap().a > 0);
    assert_eq!(a.pixel(10, 10).unwrap().a, 0);
    assert_eq!(b.pixel(7, 10).unwrap().a, 0);
    assert!(b.pixel(10, 10).unwrap().a > 0);
}

#[test]
fn regression_closed_dash_joins_at_the_seam_without_caps() {
    let path = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(20, 10)),
        PathCmd::LineTo(Point::new(20, 20)),
        PathCmd::LineTo(Point::new(10, 20)),
        PathCmd::Close,
    ];
    let style = StrokeStyle::new(4)
        .with_cap(StrokeCap::Butt)
        .with_join(StrokeJoin::Round);
    let mut solid = sumie::new(32, 32).unwrap();
    let mut dashed = sumie::new(32, 32).unwrap();
    let translucent = Color::rgba(200, 80, 30, 128);
    assert!(
        solid
            .stroke_path_styled(&path, &style, translucent)
            .unwrap()
    );
    assert!(
        dashed
            .stroke_path_styled(&path, &style.with_dash(&[30, 5], 0), translucent)
            .unwrap()
    );
    for y in 7..14 {
        for x in 7..14 {
            assert_eq!(dashed.pixel(x, y), solid.pixel(x, y), "seam {x},{y}");
        }
    }
}

#[test]
fn regression_odd_zero_and_large_phase_patterns_are_well_defined() {
    let path = [
        PathCmd::MoveTo(Point::new(1, 8)),
        PathCmd::LineTo(Point::new(38, 8)),
    ];
    let paint = |dash: &[u32], phase| {
        let mut r = sumie::new(40, 16).unwrap();
        let style = StrokeStyle::new(2)
            .with_cap(StrokeCap::Butt)
            .with_dash(dash, phase);
        assert!(r.stroke_path_styled(&path, &style, Color::WHITE).unwrap());
        r
    };
    let odd = paint(&[2, 3, 4], u32::MAX);
    let doubled = paint(&[2, 3, 4, 2, 3, 4], u32::MAX % 18);
    let solid = paint(&[], 0);
    let all_zero = paint(&[0, 0], 123);
    let continuous = paint(&[2, 0, 3, 0], 0);
    let gap_only = paint(&[0, 3], 0);
    for y in 0..16 {
        for x in 0..40 {
            assert_eq!(odd.pixel(x, y), doubled.pixel(x, y), "odd {x},{y}");
            assert_eq!(solid.pixel(x, y), all_zero.pixel(x, y), "all zero {x},{y}");
            assert_eq!(
                solid.pixel(x, y),
                continuous.pixel(x, y),
                "zero gaps {x},{y}"
            );
            assert_eq!(gap_only.pixel(x, y).unwrap().a, 0, "zero dashes {x},{y}");
        }
    }
}

#[test]
fn regression_zero_entries_merge_adjacent_runs_and_phase_wraps() {
    let path = [
        PathCmd::MoveTo(Point::new(8, 2)),
        PathCmd::LineTo(Point::new(8, 38)),
    ];
    let paint = |dash: &[u32], phase| {
        let mut r = sumie::new(16, 40).unwrap();
        let style = StrokeStyle::new(2)
            .with_cap(StrokeCap::Butt)
            .with_dash(dash, phase);
        assert!(r.stroke_path_styled(&path, &style, Color::WHITE).unwrap());
        r
    };
    let vertical = paint(&[2, 3], 0);
    assert!(vertical.pixel(8, 33).unwrap().a > 0);
    assert_eq!(vertical.pixel(8, 35).unwrap().a, 0);
    for (a, pa, b, pb) in [
        (&[2, 0, 3, 4][..], 0, &[5, 4][..], 0),
        (&[0, 2, 3, 4][..], 0, &[3, 6][..], 7),
        (&[2, 3, 4][..], 9, &[2, 3, 4, 2, 3, 4][..], 9),
        (&[5, 3][..], 9, &[5, 3][..], 1),
    ] {
        let left = paint(a, pa);
        let right = paint(b, pb);
        for y in 0..40 {
            for x in 0..16 {
                assert_eq!(
                    left.pixel(x, y),
                    right.pixel(x, y),
                    "{a:?}/{pa} {b:?}/{pb} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn regression_reversing_a_diagonal_preserves_the_phased_dashes() {
    let forward = [
        PathCmd::MoveTo(Point::new(2, 2)),
        PathCmd::LineTo(Point::new(14, 18)),
    ];
    let backward = [
        PathCmd::MoveTo(Point::new(14, 18)),
        PathCmd::LineTo(Point::new(2, 2)),
    ];
    let mut a = sumie::new(20, 24).unwrap();
    let mut b = sumie::new(20, 24).unwrap();
    let style = StrokeStyle::new(3).with_cap(StrokeCap::Butt);
    assert!(
        a.stroke_path_styled(&forward, &style.with_dash(&[5, 5], 0), Color::WHITE)
            .unwrap()
    );
    assert!(
        b.stroke_path_styled(&backward, &style.with_dash(&[5, 5], 5), Color::WHITE)
            .unwrap()
    );
    for y in 0..24 {
        for x in 0..20 {
            assert_eq!(a.pixel(x, y), b.pixel(x, y), "{x},{y}");
        }
    }
}

#[test]
fn regression_zero_length_pattern_entries_preserve_a_corner_join() {
    let path = [
        PathCmd::MoveTo(Point::new(3, 10)),
        PathCmd::LineTo(Point::new(5, 10)),
        PathCmd::LineTo(Point::new(5, 24)),
    ];
    for (a, pa, b, pb) in [
        (&[2, 0, 3, 4][..], 0, &[5, 4][..], 0),
        (&[0, 2, 3, 4][..], 0, &[3, 6][..], 7),
    ] {
        let mut left = sumie::new(24, 28).unwrap();
        let mut right = sumie::new(24, 28).unwrap();
        let style = StrokeStyle::new(6)
            .with_cap(StrokeCap::Butt)
            .with_join(StrokeJoin::Round);
        assert!(
            left.stroke_path_styled(&path, &style.with_dash(a, pa), Color::WHITE)
                .unwrap()
        );
        assert!(
            right
                .stroke_path_styled(&path, &style.with_dash(b, pb), Color::WHITE)
                .unwrap()
        );
        for y in 0..28 {
            for x in 0..24 {
                assert_eq!(
                    left.pixel(x, y),
                    right.pixel(x, y),
                    "{a:?}/{pa} {b:?}/{pb} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn regression_solid_equivalent_patterns_preserve_legacy_zero_length_strokes() {
    let path = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(10, 10)),
    ];
    assert!(StrokeStyle::new(6).is_solid());
    assert!(StrokeStyle::new(6).with_dash(&[0, 0, 0], 0).is_solid());
    assert!(StrokeStyle::new(6).with_dash(&[3, 0], 0).is_solid());
    assert!(!StrokeStyle::new(6).with_dash(&[3], 0).is_solid());
    assert!(!StrokeStyle::new(6).with_dash(&[0, 3], 0).is_solid());
    let mut baseline = sumie::new(24, 24).unwrap();
    let mut all_zero = sumie::new(24, 24).unwrap();
    let mut no_gaps = sumie::new(24, 24).unwrap();
    assert!(
        baseline
            .stroke_path_styled(&path, &StrokeStyle::new(6), Color::WHITE)
            .unwrap()
    );
    assert!(
        all_zero
            .stroke_path_styled(
                &path,
                &StrokeStyle::new(6).with_dash(&[0, 0], 99),
                Color::WHITE
            )
            .unwrap()
    );
    assert!(
        no_gaps
            .stroke_path_styled(
                &path,
                &StrokeStyle::new(6).with_dash(&[3, 0], 0),
                Color::WHITE
            )
            .unwrap()
    );
    for y in 0..24 {
        for x in 0..24 {
            assert_eq!(baseline.pixel(x, y), all_zero.pixel(x, y), "zero {x},{y}");
            assert_eq!(baseline.pixel(x, y), no_gaps.pixel(x, y), "gaps {x},{y}");
        }
    }
}

#[test]
fn regression_zero_dashes_or_gaps_do_not_exhaust_the_work_budget() {
    let path = [
        PathCmd::MoveTo(Point::new(-100_000, 8)),
        PathCmd::LineTo(Point::new(100_000, 8)),
    ];
    let mut solid = sumie::new(24, 16).unwrap();
    let mut gaps = sumie::new(24, 16).unwrap();
    let base = StrokeStyle::new(2).with_cap(StrokeCap::Butt);
    assert!(
        solid
            .stroke_path_styled(&path, &base.with_dash(&[1, 0], 0), Color::WHITE)
            .unwrap()
    );
    assert!(
        gaps.stroke_path_styled(&path, &base.with_dash(&[0, 1], 0), Color::WHITE)
            .unwrap()
    );
    assert_eq!(solid.pixel(12, 8).unwrap().a, 255);
    assert_eq!(gaps.pixel(12, 8).unwrap().a, 0);
}

#[test]
fn regression_full_dash_on_a_closed_path_matches_a_solid_stroke() {
    let path = [
        PathCmd::MoveTo(Point::new(8, 8)),
        PathCmd::LineTo(Point::new(20, 8)),
        PathCmd::LineTo(Point::new(20, 20)),
        PathCmd::LineTo(Point::new(8, 20)),
        PathCmd::Close,
    ];
    for join in [
        StrokeJoin::Miter { limit: 2000 },
        StrokeJoin::Round,
        StrokeJoin::Bevel,
    ] {
        let style = StrokeStyle::new(5)
            .with_cap(StrokeCap::Square)
            .with_join(join);
        let mut a = sumie::new(32, 32).unwrap();
        let mut b = sumie::new(32, 32).unwrap();
        let color = Color::rgba(100, 50, 200, 150);
        assert!(a.stroke_path_styled(&path, &style, color).unwrap());
        assert!(
            b.stroke_path_styled(&path, &style.with_dash(&[100, 5], 0), color)
                .unwrap()
        );
        for y in 0..32 {
            for x in 0..32 {
                assert_eq!(a.pixel(x, y), b.pixel(x, y), "{join:?} {x},{y}");
            }
        }
    }
}

#[test]
fn regression_styled_strokes_are_centred_on_pixel_centres() {
    let path = [
        PathCmd::MoveTo(Point::new(3, 10)),
        PathCmd::LineTo(Point::new(20, 10)),
    ];
    let mut r = sumie::new(24, 24).unwrap();
    let style = StrokeStyle::new(2).with_cap(StrokeCap::Butt);
    assert!(r.stroke_path_styled(&path, &style, Color::WHITE).unwrap());
    assert_eq!(r.pixel(8, 10).unwrap().a, 255);
    assert!((120..=135).contains(&r.pixel(8, 9).unwrap().a));
    assert!((120..=135).contains(&r.pixel(8, 11).unwrap().a));
}

#[test]
fn regression_empty_transparent_and_out_of_range_strokes_draw_nothing() {
    let mut r = sumie::new(24, 24).unwrap();
    r.clear(Color::BLACK).unwrap();
    let style = StrokeStyle::new(0).with_cap(StrokeCap::Square);
    assert!(r.stroke_path_styled(&line(), &style, Color::WHITE).unwrap());
    assert!(
        r.stroke_path_styled(
            &line(),
            &StrokeStyle::new(5).with_cap(StrokeCap::Butt),
            Color::rgba(255, 255, 255, 0)
        )
        .unwrap()
    );
    let far = [
        PathCmd::MoveTo(Point::new(i32::MAX, 0)),
        PathCmd::LineTo(Point::new(i32::MAX, 12)),
    ];
    assert!(
        r.stroke_path_styled(
            &far,
            &StrokeStyle::new(5).with_cap(StrokeCap::Butt),
            Color::WHITE
        )
        .unwrap()
    );
    for y in 0..24 {
        for x in 0..24 {
            assert_eq!(r.pixel(x, y), Some(Color::BLACK));
        }
    }
    let huge = [
        PathCmd::MoveTo(Point::new(0, 8)),
        PathCmd::LineTo(Point::new(20_000, 8)),
    ];
    let dash = [1, 1];
    assert!(
        r.stroke_path_styled(
            &huge,
            &StrokeStyle::new(0)
                .with_cap(StrokeCap::Butt)
                .with_dash(&dash, 0),
            Color::WHITE
        )
        .unwrap()
    );
    assert!(
        r.stroke_path_styled(
            &huge,
            &StrokeStyle::new(3)
                .with_cap(StrokeCap::Butt)
                .with_dash(&dash, 0),
            Color::rgba(255, 255, 255, 0)
        )
        .unwrap()
    );
}

#[test]
fn regression_dash_phase_restarts_for_each_subpath() {
    let path = [
        PathCmd::MoveTo(Point::new(2, 5)),
        PathCmd::LineTo(Point::new(22, 5)),
        PathCmd::MoveTo(Point::new(2, 12)),
        PathCmd::LineTo(Point::new(22, 12)),
    ];
    let mut r = sumie::new(26, 18).unwrap();
    let style = StrokeStyle::new(2)
        .with_cap(StrokeCap::Butt)
        .with_dash(&[5, 3], 4);
    assert!(r.stroke_path_styled(&path, &style, Color::WHITE).unwrap());
    for x in 0..26 {
        assert_eq!(r.pixel(x, 5), r.pixel(x, 12), "{x}");
    }
}

#[test]
fn regression_excessive_dash_work_returns_an_error_without_drawing() {
    let path = [
        PathCmd::MoveTo(Point::new(0, 8)),
        PathCmd::LineTo(Point::new(20_000, 8)),
    ];
    let mut r = sumie::new(24, 16).unwrap();
    r.clear(Color::BLACK).unwrap();
    let style = StrokeStyle::new(2)
        .with_cap(StrokeCap::Butt)
        .with_dash(&[1, 1], 0);
    assert!(r.stroke_path_styled(&path, &style, Color::WHITE).is_err());
    assert_eq!(r.pixel(4, 8), Some(Color::BLACK));
}

#[test]
fn regression_closed_dash_does_not_depend_on_an_explicit_closing_line() {
    let implicit = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(20, 10)),
        PathCmd::LineTo(Point::new(20, 20)),
        PathCmd::LineTo(Point::new(10, 20)),
        PathCmd::Close,
    ];
    let explicit = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(20, 10)),
        PathCmd::LineTo(Point::new(20, 20)),
        PathCmd::LineTo(Point::new(10, 20)),
        PathCmd::LineTo(Point::new(10, 10)),
        PathCmd::Close,
    ];
    for (pattern, phase) in [(&[30, 5][..], 0), (&[40, 5][..], 0), (&[3, 2][..], 1)] {
        let style = StrokeStyle::new(4)
            .with_cap(StrokeCap::Butt)
            .with_join(StrokeJoin::Round)
            .with_dash(pattern, phase);
        let mut a = sumie::new(32, 32).unwrap();
        let mut b = sumie::new(32, 32).unwrap();
        assert!(
            a.stroke_path_styled(&implicit, &style, Color::WHITE)
                .unwrap()
        );
        assert!(
            b.stroke_path_styled(&explicit, &style, Color::WHITE)
                .unwrap()
        );
        for y in 0..32 {
            for x in 0..32 {
                assert_eq!(
                    a.pixel(x, y),
                    b.pixel(x, y),
                    "{pattern:?} phase {phase} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn regression_zero_length_segments_follow_the_cap() {
    let dot = [
        PathCmd::MoveTo(Point::new(10, 10)),
        PathCmd::LineTo(Point::new(10, 10)),
    ];
    let mut butt = sumie::new(24, 24).unwrap();
    let mut round = sumie::new(24, 24).unwrap();
    let mut square = sumie::new(24, 24).unwrap();
    for (r, cap) in [
        (&mut butt, StrokeCap::Butt),
        (&mut round, StrokeCap::Round),
        (&mut square, StrokeCap::Square),
    ] {
        let style = StrokeStyle::new(6)
            .with_cap(cap)
            .with_join(StrokeJoin::Bevel);
        assert!(r.stroke_path_styled(&dot, &style, Color::WHITE).unwrap());
    }
    assert_eq!(butt.pixel(10, 10).unwrap().a, 0);
    assert_eq!(round.pixel(10, 10).unwrap().a, 255);
    assert_eq!(square.pixel(10, 10).unwrap().a, 255);
    assert!(square.pixel(7, 7).unwrap().a > round.pixel(7, 7).unwrap().a);
    let closed = [dot[0], dot[1], PathCmd::Close];
    for cap in [StrokeCap::Round, StrokeCap::Square] {
        for dash in [&[][..], &[4, 2][..]] {
            let mut r = sumie::new(24, 24).unwrap();
            let style = StrokeStyle::new(6)
                .with_cap(cap)
                .with_join(StrokeJoin::Bevel)
                .with_dash(dash, 0);
            assert!(r.stroke_path_styled(&closed, &style, Color::WHITE).unwrap());
            for y in 0..24 {
                for x in 0..24 {
                    assert_eq!(r.pixel(x, y).unwrap().a, 0);
                }
            }
        }
    }
}
