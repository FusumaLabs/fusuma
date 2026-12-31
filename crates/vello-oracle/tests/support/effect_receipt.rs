//! Diagnostic receipt seam for a future three-engine, clipped-blur fixture.
//! This validates caller-supplied pixels, not renderer identity or authenticity.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Engine {
    Sumie,
    VelloHybrid,
    VelloCompute,
}

/// The exact fixture, not a generic assertion about all clips or filters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scene {
    IsolatedBlurRectangularClip,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub enum Capture<'a> {
    Pixels {
        scene: Scene,
        width: u32,
        height: u32,
        rgba: &'a [u8],
    },
    Unsupported,
    Missing,
}

#[derive(Clone, Copy, Debug)]
pub struct Receipt<'a> {
    pub engine: Engine,
    pub capture: Capture<'a>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    WrongEngine,
    Unsupported,
    Missing,
    WrongScene,
    Dimensions,
    InvalidLength,
    EmptyScene,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Comparison {
    Exact,
    WithinTolerance { max_channel_delta: u8 },
    Mismatch { max_channel_delta: u8 },
}

/// Validated shape for every engine. Callers must also document the complete
/// scene, color space, alpha representation, adapter and completion boundary.
fn pixels<'a>(receipt: Receipt<'a>, engine: Engine, size: (u32, u32)) -> Result<&'a [u8], Error> {
    if receipt.engine != engine {
        return Err(Error::WrongEngine);
    }
    let (scene, width, height, rgba) = match receipt.capture {
        Capture::Pixels {
            scene,
            width,
            height,
            rgba,
        } => (scene, width, height, rgba),
        Capture::Unsupported => return Err(Error::Unsupported),
        Capture::Missing => return Err(Error::Missing),
    };
    if scene != Scene::IsolatedBlurRectangularClip {
        return Err(Error::WrongScene);
    }
    if width == 0 || height == 0 || (width, height) != size {
        return Err(Error::Dimensions);
    }
    let len = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|n| n.checked_mul(4));
    if len != Some(rgba.len()) {
        return Err(Error::InvalidLength);
    }
    // The prospective fixture specifies opaque black as its clear color. Do not
    // accept a completely absent draw as image equality.
    if !rgba.as_chunks::<4>().0.iter().any(|p| *p != [0, 0, 0, 255]) {
        return Err(Error::EmptyScene);
    }
    Ok(rgba)
}

/// A successful result says only that the supplied pixels meet this explicitly
/// supplied per-channel diagnostic bound. It is not a new project tolerance.
/// Missing/unsupported captures cannot become successful comparisons.
pub fn compare(
    sumie: Receipt<'_>,
    hybrid: Receipt<'_>,
    compute: Receipt<'_>,
    size: (u32, u32),
    max_channel_delta: u8,
) -> Result<[Comparison; 2], Error> {
    let baseline = pixels(sumie, Engine::Sumie, size)?;
    let hybrid = pixels(hybrid, Engine::VelloHybrid, size)?;
    let compute = pixels(compute, Engine::VelloCompute, size)?;
    let classify = |other: &[u8]| {
        let max = baseline
            .iter()
            .zip(other)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0);
        if max == 0 {
            Comparison::Exact
        } else if max <= max_channel_delta {
            Comparison::WithinTolerance {
                max_channel_delta: max,
            }
        } else {
            Comparison::Mismatch {
                max_channel_delta: max,
            }
        }
    };
    Ok([classify(hybrid), classify(compute)])
}
