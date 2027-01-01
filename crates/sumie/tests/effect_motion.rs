//! Checked content bounds and partial redraw against full-frame CPU references.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Filter, Rect, Renderer};
use sumie::effect_bounds::{Frame, Ink, Scope, plan_motion};

const SURFACE: Rect = Rect::new(0, 0, 120, 80);
const BACK: Color = Color::rgb(20, 40, 60);
const SHADOW: Filter = Filter::DropShadow {
    offset: (6, -4),
    sigma: 4,
    color: Color::rgba(3, 5, 7, 180),
};

#[derive(Clone, Copy, Debug)]
struct Scene {
    pieces: [Rect; 2],
    filter: Filter,
    clip: Rect,
}

fn bounds(scene: &Scene) -> [Ink; 2] {
    [
        Ink {
            rect: scene.pieces[0],
            padding: [1, 2, 1, 2],
        },
        Ink {
            rect: scene.pieces[1],
            padding: [0; 4],
        },
    ]
}

fn frame<'a>(scene: &Scene, ink: &'a [Ink]) -> Frame<'a> {
    Frame {
        ink,
        filter: scene.filter,
        clip: scene.clip,
        scope: Scope::Isolated,
    }
}

fn paint(r: &mut sumie::Rgba, scene: &Scene, layer: Rect) {
    r.save().unwrap();
    r.clip(scene.clip).unwrap();
    assert!(r.push_filter_layer(layer, scene.filter).unwrap());
    r.fill_rect(scene.pieces[0], 4, Color::rgba(220, 30, 50, 165))
        .unwrap();
    r.fill_rect(scene.pieces[1], 0, Color::rgba(20, 180, 90, 130))
        .unwrap();
    r.pop_layer().unwrap();
    r.restore().unwrap();
}

fn reference(scene: &Scene) -> sumie::Rgba {
    let mut r = sumie::new(SURFACE.w, SURFACE.h).unwrap();
    r.clear(BACK).unwrap();
    paint(&mut r, scene, SURFACE);
    r
}

#[test]
fn motion_damage_repaints_old_and_new_clipped_filter_output() {
    let scenes = [
        Scene {
            pieces: [Rect::new(12, 14, 11, 12), Rect::new(28, 17, 7, 8)],
            filter: SHADOW,
            clip: SURFACE,
        },
        Scene {
            pieces: [Rect::new(62, 33, 11, 12), Rect::new(78, 36, 7, 8)],
            filter: SHADOW,
            clip: Rect::new(50, 8, 55, 60),
        },
        Scene {
            pieces: [Rect::new(3, 3, 14, 12), Rect::new(23, 8, 7, 8)],
            filter: Filter::Blur(3),
            clip: Rect::new(0, 0, 50, 36),
        },
        Scene {
            pieces: [Rect::new(84, 58, 12, 10), Rect::new(101, 63, 7, 7)],
            filter: SHADOW,
            clip: SURFACE,
        },
    ];
    let mut retained = reference(&scenes[0]);
    for pair in scenes.windows(2) {
        let old = &pair[0];
        let new = &pair[1];
        let (old_ink, new_ink) = (bounds(old), bounds(new));
        let motion = plan_motion(
            Some(frame(old, &old_ink)),
            Some(frame(new, &new_ink)),
            (SURFACE.w, SURFACE.h),
        )
        .unwrap();
        let damage = motion.damage.unwrap();
        let tight = motion.after.unwrap().input;
        // Clear only the planned damage, then reproduce all current content with
        // the same outer damage clip. The filter must still read ink beyond it.
        retained.save().unwrap();
        retained.clip(damage).unwrap();
        retained.fill_rect(damage, 0, BACK).unwrap();
        paint(&mut retained, new, tight);
        retained.restore().unwrap();
        assert_eq!(
            sumie::rgba8(&retained),
            sumie::rgba8(&reference(new)),
            "{old:?} -> {new:?}"
        );
    }
}

#[test]
fn insertion_removal_and_offscreen_clip_match_full_frame() {
    let scene = Scene {
        pieces: [Rect::new(35, 18, 12, 14), Rect::new(53, 26, 4, 5)],
        filter: SHADOW,
        clip: Rect::new(0, 0, 70, 50),
    };
    let ink = bounds(&scene);
    let description = frame(&scene, &ink);
    let mut retained = sumie::new(SURFACE.w, SURFACE.h).unwrap();
    retained.clear(BACK).unwrap();
    let insertion = plan_motion(None, Some(description), (SURFACE.w, SURFACE.h)).unwrap();
    let damage = insertion.damage.unwrap();
    retained.save().unwrap();
    retained.clip(damage).unwrap();
    paint(&mut retained, &scene, insertion.after.unwrap().input);
    retained.restore().unwrap();
    assert_eq!(sumie::rgba8(&retained), sumie::rgba8(&reference(&scene)));

    let removal = plan_motion(Some(description), None, (SURFACE.w, SURFACE.h)).unwrap();
    retained
        .fill_rect(removal.damage.unwrap(), 0, BACK)
        .unwrap();
    let mut empty = sumie::new(SURFACE.w, SURFACE.h).unwrap();
    empty.clear(BACK).unwrap();
    assert_eq!(sumie::rgba8(&retained), sumie::rgba8(&empty));

    let hidden = Scene {
        clip: Rect::new(105, 0, 15, 15),
        ..scene
    };
    let hidden_ink = bounds(&hidden);
    assert_eq!(
        plan_motion(
            None,
            Some(frame(&hidden, &hidden_ink)),
            (SURFACE.w, SURFACE.h)
        )
        .unwrap()
        .damage,
        None
    );
    assert_eq!(sumie::rgba8(&reference(&hidden)), sumie::rgba8(&empty));
}
