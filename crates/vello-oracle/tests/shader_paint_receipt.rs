//! Offline admission fixture for prospective TextShader shader-as-paint routing.
//!
//! This validates caller-supplied pixels and route labels, not their provenance.

const BG: [u8; 4] = [2, 3, 4, 255];
// Surface 6x4; rect (1,1,4,2); clip (2,1,2,2). Expression:
// x*10+p0, y*20+7, w+h, 255, where x/y are rect-local.
// The two visible columns are local x=1,2 and rows local y=0,1.
const INSIDE: [[u8; 4]; 24] = [
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    [13, 7, 6, 255],
    [23, 7, 6, 255],
    BG,
    BG,
    BG,
    BG,
    [13, 27, 6, 255],
    [23, 27, 6, 255],
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
];
const OUTSIDE: [[u8; 4]; 24] = [
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    [17, 7, 6, 255],
    [27, 7, 6, 255],
    BG,
    BG,
    BG,
    BG,
    [17, 27, 6, 255],
    [27, 27, 6, 255],
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
    BG,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Frame {
    Inside,
    Outside,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Route {
    CpuReference,
    ProductionNative,
    ProductionFallback,
    IsolatedCompute,
}
#[derive(Clone, Copy)]
struct Capture<'a> {
    frame: Frame,
    route: Route,
    pixels: &'a [[u8; 4]],
}
#[derive(Debug, Eq, PartialEq)]
enum Error {
    Missing,
    Frame,
    Route,
    Pixels,
}

// Four distinct captures are mandatory; a test compute pass is not draw_shader.
// Exact opaque RGBA expectations are independent of TextShader and the renderer.
fn accept(captures: [Option<Capture<'_>>; 4]) -> Result<(), Error> {
    let slots = [
        (Frame::Inside, Route::CpuReference, &INSIDE),
        (Frame::Inside, Route::ProductionNative, &INSIDE),
        (Frame::Outside, Route::CpuReference, &OUTSIDE),
        (Frame::Outside, Route::ProductionFallback, &OUTSIDE),
    ];
    for (capture, (frame, route, expected)) in captures.into_iter().zip(slots) {
        let capture = capture.ok_or(Error::Missing)?;
        if capture.frame != frame {
            return Err(Error::Frame);
        }
        if capture.route != route {
            return Err(Error::Route);
        }
        if capture.pixels != expected {
            return Err(Error::Pixels);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> [Option<Capture<'static>>; 4] {
        [
            Some(Capture {
                frame: Frame::Inside,
                route: Route::CpuReference,
                pixels: &INSIDE,
            }),
            Some(Capture {
                frame: Frame::Inside,
                route: Route::ProductionNative,
                pixels: &INSIDE,
            }),
            Some(Capture {
                frame: Frame::Outside,
                route: Route::CpuReference,
                pixels: &OUTSIDE,
            }),
            Some(Capture {
                frame: Frame::Outside,
                route: Route::ProductionFallback,
                pixels: &OUTSIDE,
            }),
        ]
    }

    #[test]
    fn synthetic_receipt_requires_all_four_correct_routes_and_frames() {
        assert_eq!(accept(valid()), Ok(()));
        let mut c = valid();
        c[1] = None;
        assert_eq!(accept(c), Err(Error::Missing));
        let mut c = valid();
        c[1].as_mut().unwrap().route = Route::IsolatedCompute;
        assert_eq!(accept(c), Err(Error::Route));
        let mut c = valid();
        c[3].as_mut().unwrap().route = Route::ProductionNative;
        assert_eq!(accept(c), Err(Error::Route));
        let mut c = valid();
        c[2].as_mut().unwrap().frame = Frame::Inside;
        assert_eq!(accept(c), Err(Error::Frame));
    }

    #[test]
    fn pixels_are_exact_including_clip_origin_and_outside_uniform() {
        let mut pixels = OUTSIDE;
        pixels[8] = BG; // losing a visible pixel to an incorrectly shifted clip
        let mut c = valid();
        c[3].as_mut().unwrap().pixels = &pixels;
        assert_eq!(accept(c), Err(Error::Pixels));
        let mut pixels = OUTSIDE;
        pixels[7] = [7, 7, 6, 255]; // draw outside the clip
        c[3].as_mut().unwrap().pixels = &pixels;
        assert_eq!(accept(c), Err(Error::Pixels));
        let mut pixels = OUTSIDE;
        pixels[8] = [27, 27, 6, 255]; // surface rather than box-local coordinates
        c[3].as_mut().unwrap().pixels = &pixels;
        assert_eq!(accept(c), Err(Error::Pixels));
        c[3].as_mut().unwrap().pixels = &INSIDE; // stale previous uniform
        assert_eq!(accept(c), Err(Error::Pixels));
        c[3].as_mut().unwrap().pixels = &OUTSIDE[..23];
        assert_eq!(accept(c), Err(Error::Pixels));
    }

    #[test]
    fn literal_pixels_match_independent_fixture_arithmetic() {
        for (frame, p0) in [(&INSIDE, 3), (&OUTSIDE, 7)] {
            for y in 0..4usize {
                for x in 0..6usize {
                    let expected = if (2..4).contains(&x) && (1..3).contains(&y) {
                        [((x - 1) * 10 + p0) as u8, ((y - 1) * 20 + 7) as u8, 6, 255]
                    } else {
                        BG
                    };
                    assert_eq!(frame[y * 6 + x], expected, "({x},{y})");
                }
            }
        }
    }
}
