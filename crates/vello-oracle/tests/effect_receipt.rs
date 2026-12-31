//! Synthetic validation of a future three-engine effect receipt; no renderer is run.
#[path = "support/effect_receipt.rs"]
mod effect_receipt;

use effect_receipt::{Capture, Comparison, Engine, Error, Receipt, Scene, compare};

fn capture(engine: Engine, rgba: &[u8]) -> Receipt<'_> {
    Receipt {
        engine,
        capture: Capture::Pixels {
            scene: Scene::IsolatedBlurRectangularClip,
            width: 2,
            height: 1,
            rgba,
        },
    }
}

#[test]
fn exact_tolerance_and_mismatch_are_distinct_including_alpha() {
    let original = [0, 4, 17, 255, 7, 9, 15, 128];
    let near = [0, 4, 17, 254, 7, 9, 15, 128];
    let far = [0, 4, 17, 253, 7, 9, 15, 128];
    let s = capture(Engine::Sumie, &original);
    let h = capture(Engine::VelloHybrid, &near);
    let c = capture(Engine::VelloCompute, &far);
    assert_eq!(
        compare(s, h, c, (2, 1), 1),
        Ok([
            Comparison::WithinTolerance {
                max_channel_delta: 1
            },
            Comparison::Mismatch {
                max_channel_delta: 2
            }
        ])
    );
    assert_eq!(
        compare(
            s,
            capture(Engine::VelloHybrid, &original),
            capture(Engine::VelloCompute, &original),
            (2, 1),
            0
        ),
        Ok([Comparison::Exact, Comparison::Exact])
    );
    assert_eq!(
        compare(s, h, c, (2, 1), 0),
        Ok([
            Comparison::Mismatch {
                max_channel_delta: 1
            },
            Comparison::Mismatch {
                max_channel_delta: 2
            }
        ])
    );
}

#[test]
fn missing_unsupported_and_wrong_engines_fail_closed() {
    let rgba = [0, 0, 0, 255, 1, 0, 0, 255];
    let s = capture(Engine::Sumie, &rgba);
    let h = capture(Engine::VelloHybrid, &rgba);
    let c = capture(Engine::VelloCompute, &rgba);
    assert_eq!(
        compare(
            s,
            h,
            Receipt {
                engine: Engine::VelloCompute,
                capture: Capture::Unsupported
            },
            (2, 1),
            1
        ),
        Err(Error::Unsupported)
    );
    assert_eq!(
        compare(
            s,
            Receipt {
                engine: Engine::VelloHybrid,
                capture: Capture::Missing
            },
            c,
            (2, 1),
            1
        ),
        Err(Error::Missing)
    );
    assert_eq!(compare(s, c, h, (2, 1), 1), Err(Error::WrongEngine));
}

#[test]
fn wrong_scene_dimensions_and_truncated_pixels_are_rejected() {
    let rgba = [0, 0, 0, 255, 1, 0, 0, 255];
    let s = capture(Engine::Sumie, &rgba);
    let h = capture(Engine::VelloHybrid, &rgba);
    let c = capture(Engine::VelloCompute, &rgba);
    let wrong = Receipt {
        engine: Engine::VelloCompute,
        capture: Capture::Pixels {
            scene: Scene::Other,
            width: 2,
            height: 1,
            rgba: &rgba,
        },
    };
    assert_eq!(compare(s, h, wrong, (2, 1), 1), Err(Error::WrongScene));
    assert_eq!(compare(s, h, c, (1, 2), 1), Err(Error::Dimensions));
    assert_eq!(compare(s, h, c, (0, 0), 1), Err(Error::Dimensions));
    assert_eq!(
        compare(s, h, capture(Engine::VelloCompute, &rgba[..4]), (2, 1), 1),
        Err(Error::InvalidLength)
    );
    assert_eq!(
        compare(s, h, capture(Engine::VelloCompute, &[0; 12]), (2, 1), 1),
        Err(Error::InvalidLength)
    );
    let empty = [0, 0, 0, 255, 0, 0, 0, 255];
    assert_eq!(
        compare(s, h, capture(Engine::VelloCompute, &empty), (2, 1), 1),
        Err(Error::EmptyScene)
    );
}
