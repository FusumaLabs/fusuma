use super::*;

fn path_quad() -> Quad {
    Quad {
        area: [i32::MIN, -9, 127, i32::MAX],
        outer: [i32::MIN, -9, 127, i32::MAX],
        inner: [u32::MAX as i32, i32::MIN, 0, 0],
        rads: [0, -1, 0, 1],
        paint: [0x8123_abcd, 0, 0, 0],
        clips: [[i32::MIN, -4, 8, i32::MAX], [1, 2, 3, 4]],
        clip_rads: [-1, i32::MAX],
        masks: 4,
    }
}

#[test]
fn compact_path_preserves_every_supplied_word_and_sign() {
    let q = path_quad();
    let v = q.compact_path().expect("eligible");
    assert_eq!(&v[..4], &q.area.map(|i| i as u32));
    assert_eq!(
        &v[4..8],
        &[q.paint[0], q.inner[0] as u32, q.inner[1] as u32, 1]
    );
    assert_eq!(&v[8..12], &q.clips[0].map(|i| i as u32));
    assert_eq!(&v[12..16], &q.clips[1].map(|i| i as u32));
    assert_eq!(&v[16..], &[u32::MAX, i32::MAX as u32, 4, 0]);
    let solid = Quad {
        inner: [0; 4],
        rads: [0, -1, 0, 0],
        ..q
    };
    assert_eq!(
        solid.compact_path().expect("solid")[4..8],
        [q.paint[0], 0, 0, 0]
    );
}

#[test]
fn compact_path_rejects_each_non_reconstructible_field() {
    let q = path_quad();
    for invalid in [
        Quad { outer: [0; 4], ..q },
        Quad {
            inner: [0, 0, 1, 0],
            ..q
        },
        Quad {
            inner: [0, 0, 0, 1],
            ..q
        },
        Quad {
            rads: [1, -1, 0, 1],
            ..q
        },
        Quad {
            rads: [0, 0, 0, 1],
            ..q
        },
        Quad {
            rads: [0, -1, 1, 1],
            ..q
        },
        Quad {
            rads: [0, -1, 0, 2],
            ..q
        },
        Quad {
            rads: [0, -1, 0, 0],
            ..q
        },
        Quad {
            paint: [q.paint[0], 1, 0, 0],
            ..q
        },
        Quad {
            paint: [q.paint[0], 0, 1, 0],
            ..q
        },
        Quad {
            paint: [q.paint[0], 0, 0, 1],
            ..q
        },
    ] {
        assert!(invalid.compact_path().is_none());
    }
}

#[test]
fn compact_path_fallback_and_mixed_runs_stay_in_order() {
    let mut p = Pending {
        sprites: Vec::new(),
        quads: Vec::new(),
        compact_paths: Vec::new(),
        compact_path_trial: true,
        #[cfg(feature = "gpu-profile")]
        path_quads: 0,
        runs: Vec::new(),
        uploads: Vec::new(),
        shelves: Shelves::new(1, 1),
    };
    let q = path_quad();
    p.path_quad(q);
    p.path_quad(q);
    p.quad(q);
    p.path_quad(Quad { outer: [0; 4], ..q });
    p.path_quad(q);
    p.compact_path_trial = false;
    p.path_quad(q);
    assert_eq!(
        p.runs,
        [
            (Pipe::CompactPath, 0, 2),
            (Pipe::Quad, 0, 2),
            (Pipe::CompactPath, 2, 3),
            (Pipe::Quad, 2, 3),
        ]
    );
    assert_eq!(p.compact_paths.len(), 3);
    assert_eq!(p.quads.len(), 3);
}

#[test]
fn compact_cross_pipeline_matching_indices_never_merge() {
    // Both independent buffers reach length two before switching back. At each
    // later boundary the next index equals the previous run's exclusive end,
    // but that index belongs to a different pipeline's buffer.
    for compact_first in [false, true] {
        let mut p = Pending {
            sprites: Vec::new(),
            quads: Vec::new(),
            compact_paths: Vec::new(),
            compact_path_trial: true,
            #[cfg(feature = "gpu-profile")]
            path_quads: 0,
            runs: Vec::new(),
            uploads: Vec::new(),
            shelves: Shelves::new(1, 1),
        };
        let q = path_quad();
        for compact in [compact_first, !compact_first, compact_first, !compact_first] {
            for _ in 0..2 {
                if compact {
                    p.path_quad(q);
                } else {
                    p.quad(q);
                }
            }
        }
        let (first, second) = if compact_first {
            (Pipe::CompactPath, Pipe::Quad)
        } else {
            (Pipe::Quad, Pipe::CompactPath)
        };
        assert_eq!(
            p.runs,
            [(first, 0, 2), (second, 0, 2), (first, 2, 4), (second, 2, 4)]
        );
        assert_eq!((p.quads.len(), p.compact_paths.len()), (4, 4));
    }
}
