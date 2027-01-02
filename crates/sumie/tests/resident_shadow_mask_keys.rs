//! What a resident R8 shadow mask cache must key, bound and forget, modelled without a device.
//!
//! A resident R8 mask is a shadow's alpha, one byte a pixel, uploaded once and sampled by every draw that shares its
//! key. `crates/sumie/tests/resident_shadow_prototype.rs` uploads such masks and holds them to the CPU engine on a
//! device; this file is the *key and lifetime* those bytes must obey, as a test-only model. No adapter is opened, no
//! GPU code is reached, and nothing here changes the engine: the CPU engine is used only to make the bytes, and every
//! claim below is checked against a capture it makes.
//!
//! Four rules, each pinned by a test:
//!
//! 1. **The key is the shape and the opacity.** Every input that changes the alpha bytes is in the key — the box's
//!    width and height, the corner radius, the blur, the spread, and the shadow's own alpha. Nothing else can be.
//! 2. **Movement and colour are not in the key.** The mask is cropped at the ink's anchor and put back translated by
//!    whole pixels, so the box's position, the shadow's offset and the renderer's translation only move the
//!    placement; the plane holds no colour, so a colour's channels only tint it at draw. Whole-pixel movement is the
//!    only movement the plain shadow path has (`Renderer::translate` takes `i32` pairs).
//! 3. **The store is bounded and forgets the least recently used first**, and a mask too big to fit is not kept.
//! 4. **Lifetime is the target and the device.** A resize or a lost device drops every mask, and an overwrite of a key
//!    replaces its bytes and makes every handle taken before it stale, so nothing reads a plane it did not ask for.
//!
//! Not claimed: a GPU pixel result, a latency, or the production cache. `sumie` is built here without the `gpu`
//! feature and the CPU engine is the only renderer.
#![allow(clippy::unwrap_used)]

use fusuma_render::{Color, Probe, Rect, Renderer, effects::Shadow};
use sumie::{Embedded, Frame32};

/// The surface every capture is drawn on. Each shadow's ink is kept well inside it, so no capture is cut by an edge
/// (a cut capture could not be reproduced by a moved plane, and the helper checks it).
const W: i32 = 128;
const H: i32 = 96;

/// One frame, cleared to black: the CPU engine's RGBA8 target, where a shadow drawn in white at its own opacity leaves
/// `(coverage × opacity)` in the red channel — the same bytes `resident_shadow_prototype::alpha` takes for the sprite.
fn blank() -> Embedded<Frame32<Vec<u32>>, [u32; 0]> {
    Embedded::new(Frame32::new(W as u16, H as u16, vec![0u32; (W * H) as usize]).unwrap())
}

/// A plane of alpha, a byte a pixel. For a capture `(x, y)` is (0, 0); for a mask it is where the plane's top-left
/// byte sits from the anchor of the shadow it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Plane {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    bytes: Vec<u8>,
}

impl Plane {
    fn blank() -> Self {
        Self {
            x: 0,
            y: 0,
            w: W,
            h: H,
            bytes: vec![0u8; (W * H) as usize],
        }
    }

    /// The byte at a surface pixel, 0 outside the plane.
    fn at(&self, x: i32, y: i32) -> u8 {
        let (dx, dy) = (x - self.x, y - self.y);
        if dx < 0 || dy < 0 || dx >= self.w || dy >= self.h {
            return 0;
        }
        self.bytes[(dy * self.w + dx) as usize]
    }

    /// This plane cropped to the bytes that are not zero: the ink, with where it starts. `None` where it inks nothing.
    fn crop(&self) -> Option<Self> {
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.at(self.x + x, self.y + y) != 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        if x1 <= x0 {
            return None;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let mut bytes = Vec::with_capacity((w * h) as usize);
        for y in y0..y1 {
            for x in x0..x1 {
                bytes.push(self.at(self.x + x, self.y + y));
            }
        }
        Some(Self {
            x: self.x + x0,
            y: self.y + y0,
            w,
            h,
            bytes,
        })
    }

    /// The same bytes, saying they now start at `(x, y)`: a crop keeps its shape and moves its origin.
    fn offset(&self, x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            w: self.w,
            h: self.h,
            bytes: self.bytes.clone(),
        }
    }

    /// These bytes put down at `(x, y)` on an empty surface, keeping only what lands on it: the plane a draw samples.
    fn blit(&self, x: i32, y: i32) -> Self {
        let mut out = Plane::blank();
        for row in 0..self.h {
            for col in 0..self.w {
                let (px, py) = (x + col, y + row);
                if px < 0 || py < 0 || px >= W || py >= H {
                    continue;
                }
                out.bytes[(py * W + px) as usize] = self.bytes[(row * self.w + col) as usize];
            }
        }
        out
    }
}

/// Where a shadow's ink is anchored: the box, the shadow's own offset, and the whole-pixel translation the renderer
/// applies. The plain shadow path puts the ink here and nowhere else (`at` in the CPU engine's `draw_shadow`), which
/// is what makes the mask's placement integer and its key free of all three.
fn anchor(rect: Rect, shadow: Shadow, translate: (i32, i32)) -> (i32, i32) {
    (
        rect.x + shadow.offset.0 + translate.0,
        rect.y + shadow.offset.1 + translate.1,
    )
}

/// The whole surface, drawn once `put` has drawn: the red channel a byte a pixel.
fn drawn(put: impl FnOnce(&mut Embedded<Frame32<Vec<u32>>, [u32; 0]>)) -> Plane {
    let mut cpu = blank();
    cpu.clear(Color::rgb(0, 0, 0)).unwrap();
    put(&mut cpu);
    let mut bytes = Vec::with_capacity((W * H) as usize);
    for y in 0..H {
        for x in 0..W {
            bytes.push(cpu.pixel(x, y).unwrap().r);
        }
    }
    let plane = Plane {
        x: 0,
        y: 0,
        w: W,
        h: H,
        bytes,
    };
    // A capture that touches the surface's edge was cut by it, and then a moved plane could not reproduce it.
    for x in 0..W {
        assert_eq!(
            (plane.at(x, 0), plane.at(x, H - 1)),
            (0, 0),
            "ink at an edge"
        );
    }
    for y in 0..H {
        assert_eq!(
            (plane.at(0, y), plane.at(W - 1, y)),
            (0, 0),
            "ink at an edge"
        );
    }
    plane
}

/// The CPU engine's own alpha for a shadow, over the whole surface: white at the shadow's own opacity over black, so
/// the red channel is the alpha the engine blends with and carries no colour of the shadow's.
fn capture(rect: Rect, radius: u32, shadow: Shadow, translate: (i32, i32)) -> Plane {
    let mut white = shadow;
    white.color = Color::rgba(255, 255, 255, shadow.color.a);
    drawn(|cpu| {
        cpu.save().unwrap();
        cpu.translate(translate.0, translate.1).unwrap();
        cpu.draw_shadow(rect, radius, white).unwrap();
        cpu.restore().unwrap();
    })
}

/// The same shadow in its own colour: what the engine shows once the mask is tinted at draw, which the resident store
/// never sees. A red channel, so two colours that differ in red are told apart.
fn picture(rect: Rect, radius: u32, shadow: Shadow, translate: (i32, i32)) -> Plane {
    drawn(|cpu| {
        cpu.save().unwrap();
        cpu.translate(translate.0, translate.1).unwrap();
        cpu.draw_shadow(rect, radius, shadow).unwrap();
        cpu.restore().unwrap();
    })
}

/// The mask of a shadow drawn there: the alpha cropped to its ink, with where that crop sits from the anchor — the
/// plane an `R8Unorm` texture holds.
fn mask_of(rect: Rect, radius: u32, shadow: Shadow, translate: (i32, i32)) -> Plane {
    let plane = capture(rect, radius, shadow, translate);
    let at = anchor(rect, shadow, translate);
    let ink = plane.crop().expect("the shadow inks something");
    ink.offset(ink.x - at.0, ink.y - at.1)
}

/// Everything about a shadow that changes the bytes of its mask, and nothing that only moves or tints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    width: u32,
    height: u32,
    radius: u32,
    blur: u32,
    spread: i32,
}

impl Shape {
    /// The shape of a shadow as the plain path draws it: the box, its corner radius, and the shadow's blur and spread.
    /// The box's position, the shadow's offset, the renderer's translation and every colour channel are left out.
    fn of(rect: Rect, radius: u32, shadow: Shadow) -> Self {
        Self {
            width: rect.w,
            height: rect.h,
            radius,
            blur: shadow.blur,
            spread: shadow.spread,
        }
    }
}

/// The whole key: the shape, and the shadow's own alpha, baked into the mask so one plane serves every colour of that
/// opacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    shape: Shape,
    opacity: u8,
}

impl Key {
    fn of(rect: Rect, radius: u32, shadow: Shadow) -> Self {
        Self {
            shape: Shape::of(rect, radius, shadow),
            opacity: shadow.color.a,
        }
    }
}

/// What a resident store belongs to: a target of one size, on a device that can be lost. A mask is admitted for a
/// target and lives as a texture on a device, so a resize makes it a mask of another target and a lost device takes
/// every texture with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Scope {
    surface: (i32, i32),
    device: u64,
}

/// What a lookup hands back: the key, and the version of the entry it read. An overwrite moves the version on, and
/// every older handle with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MaskId {
    key: Key,
    version: u64,
}

/// A bounded store of resident masks, most recently used first: what a GPU backend would keep as `R8Unorm` textures.
/// Test-only, and deliberately small: `Vec`, integer arithmetic, no device and no clock.
#[derive(Debug)]
struct Resident {
    scope: Scope,
    budget: usize,
    entries: Vec<Entry>,
    retained: usize,
    uploads: usize,
    hits: u64,
    version: u64,
}

#[derive(Debug)]
struct Entry {
    key: Key,
    version: u64,
    mask: Plane,
}

impl Resident {
    fn new(scope: Scope, budget: usize) -> Self {
        Self {
            scope,
            budget,
            entries: Vec::new(),
            retained: 0,
            uploads: 0,
            hits: 0,
            version: 0,
        }
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    /// The bytes the store holds, which never exceed its budget.
    fn retained(&self) -> usize {
        self.retained
    }

    /// The bytes ever written into the store: one upload a key, however often it is sampled.
    fn uploads(&self) -> usize {
        self.uploads
    }

    fn hits(&self) -> u64 {
        self.hits
    }

    fn index(&self, key: Key) -> Option<usize> {
        self.entries.iter().position(|e| e.key == key)
    }

    /// The mask for `key`, if the store holds one: it becomes the most recently used, and the handle stays valid until
    /// that entry is overwritten or dropped.
    fn get(&mut self, key: Key) -> Option<MaskId> {
        let index = self.index(key)?;
        let entry = self.entries.remove(index);
        let id = MaskId {
            key,
            version: entry.version,
        };
        self.entries.insert(0, entry);
        self.hits += 1;
        Some(id)
    }

    /// The plane a handle names, or `None` where the entry was overwritten after the handle was taken, or is gone. A
    /// stale handle never reads another capture's bytes.
    fn resolve(&self, id: MaskId) -> Option<&Plane> {
        self.entries
            .iter()
            .find(|e| e.key == id.key && e.version == id.version)
            .map(|e| &e.mask)
    }

    /// Puts `mask` in for `key`, replacing an entry of that key and evicting the least recently used until the bytes
    /// fit. A plane bigger than the whole budget is refused and leaves the store as it was.
    fn insert(&mut self, key: Key, mask: Plane) -> Option<MaskId> {
        let bytes = mask.bytes.len();
        if mask.w <= 0 || mask.h <= 0 || bytes != (mask.w * mask.h) as usize || bytes > self.budget
        {
            return None;
        }
        self.version += 1;
        self.uploads += bytes;
        if let Some(index) = self.index(key) {
            let old = self.entries.remove(index);
            self.retained -= old.mask.bytes.len();
            self.entries.insert(
                0,
                Entry {
                    key,
                    version: self.version,
                    mask,
                },
            );
        } else {
            while self.retained + bytes > self.budget {
                let last = self.entries.pop()?;
                self.retained -= last.mask.bytes.len();
            }
            self.entries.insert(
                0,
                Entry {
                    key,
                    version: self.version,
                    mask,
                },
            );
        }
        self.retained = self.entries.iter().map(|e| e.mask.bytes.len()).sum();
        assert!(
            self.retained <= self.budget,
            "the store stays inside its budget"
        );
        Some(MaskId {
            key,
            version: self.version,
        })
    }

    /// Points the store at `scope`, dropping everything it holds when the target or the device changed. The upload
    /// counter is kept: it counts what the run put on the bus, not what a device still has.
    fn retarget(&mut self, scope: Scope) -> usize {
        if scope == self.scope {
            return 0;
        }
        let dropped = self.entries.len();
        self.entries.clear();
        self.retained = 0;
        self.scope = scope;
        dropped
    }

    /// The plane a handle names, put where a shadow at `at` would put its ink: whole pixels, cut to the target.
    fn place(&self, id: MaskId, at: (i32, i32)) -> Option<Plane> {
        let mask = self.resolve(id)?;
        Some(mask.blit(at.0 + mask.x, at.1 + mask.y))
    }
}

/// The surface the model stores for.
const SURFACE: Scope = Scope {
    surface: (W, H),
    device: 1,
};

#[test]
fn the_key_holds_every_shape_input_and_the_opacity_and_no_movement_or_colour() {
    let rect = Rect::new(30, 28, 24, 19);
    let radius = 8;
    let mut shadow = Shadow::drop(7, 2, 137);
    shadow.spread = 3;
    shadow.color = Color::rgba(22, 75, 181, 137);
    let base_key = Key::of(rect, radius, shadow);
    let base = mask_of(rect, radius, shadow, (0, 0));
    assert!(base.bytes.iter().any(|&b| b != 0), "the base shadow inks");

    /// One input changed, and whether that input is part of the key.
    struct Case {
        input: &'static str,
        rect: Rect,
        radius: u32,
        shadow: Shadow,
        keyed: bool,
    }
    let cases = [
        Case {
            input: "width",
            rect: Rect::new(rect.x, rect.y, rect.w + 1, rect.h),
            radius,
            shadow,
            keyed: true,
        },
        Case {
            input: "height",
            rect: Rect::new(rect.x, rect.y, rect.w, rect.h + 1),
            radius,
            shadow,
            keyed: true,
        },
        Case {
            input: "radius",
            rect,
            radius: radius + 1,
            shadow,
            keyed: true,
        },
        Case {
            input: "blur",
            rect,
            radius,
            shadow: Shadow {
                blur: shadow.blur + 1,
                ..shadow
            },
            keyed: true,
        },
        Case {
            input: "spread",
            rect,
            radius,
            shadow: Shadow {
                spread: shadow.spread + 1,
                ..shadow
            },
            keyed: true,
        },
        Case {
            input: "opacity",
            rect,
            radius,
            shadow: Shadow {
                color: Color::rgba(shadow.color.r, shadow.color.g, shadow.color.b, 138),
                ..shadow
            },
            keyed: true,
        },
        Case {
            input: "position",
            rect: Rect::new(rect.x + 7, rect.y + 5, rect.w, rect.h),
            radius,
            shadow,
            keyed: false,
        },
        Case {
            input: "offset",
            rect,
            radius,
            shadow: Shadow {
                offset: (4, -1),
                ..shadow
            },
            keyed: false,
        },
        Case {
            input: "colour",
            rect,
            radius,
            shadow: Shadow {
                color: Color::rgba(200, 17, 7, 137),
                ..shadow
            },
            keyed: false,
        },
    ];

    let mut resident = Resident::new(SURFACE, 1 << 20);
    let first = resident
        .insert(base_key, base.clone())
        .expect("the base mask fits");
    let mut keyed = 0;
    let mut uploaded = base.bytes.len();
    let total = cases.len();
    for case in cases {
        let key = Key::of(case.rect, case.radius, case.shadow);
        let changed = mask_of(case.rect, case.radius, case.shadow, (0, 0));
        assert_eq!(
            key == base_key,
            !case.keyed,
            "{}: the key must hold exactly the inputs that change the mask",
            case.input
        );
        if case.keyed {
            keyed += 1;
            assert_ne!(
                changed.bytes, base.bytes,
                "{}: a mask of its own is needed, so the key is right to miss it",
                case.input
            );
            assert!(
                resident.get(key).is_none(),
                "{}: a different mask must never be served from another one",
                case.input
            );
            uploaded += changed.bytes.len();
            assert!(
                resident.insert(key, changed).is_some(),
                "{}: a mask of its own fits",
                case.input
            );
        } else {
            assert_eq!(
                changed, base,
                "{}: the ink only moved or was only tinted, so the mask's bytes and its crop are the same",
                case.input
            );
            let hit = resident.get(key).expect("a moved or tinted shadow hits");
            assert_eq!(
                resident.place(hit, anchor(case.rect, case.shadow, (0, 0))),
                Some(capture(case.rect, case.radius, case.shadow, (0, 0))),
                "{}: the resident mask must be the capture, byte for byte",
                case.input
            );
            if case.input == "colour" {
                assert_ne!(
                    picture(case.rect, case.radius, case.shadow, (0, 0)),
                    capture(case.rect, case.radius, case.shadow, (0, 0)),
                    "a colour that is not white must change the picture the mask is tinted into"
                );
            }
        }
    }
    assert_eq!(
        resident.uploads(),
        uploaded,
        "one upload a distinct key, and none for a move or a tint"
    );
    assert_eq!(resident.len(), 1 + keyed);
    assert!(
        resident.resolve(first).is_some(),
        "the first key is still its own entry"
    );
    assert!(resident.retained() <= 1 << 20);
    eprintln!(
        "key: {} masks, {} bytes uploaded for {} inputs; {} of them keyed",
        resident.len(),
        resident.uploads(),
        total + 1,
        keyed
    );
}

/// The geometries and opacities a resident mask must serve, one plane each.
fn cohort() -> [(&'static str, Rect, u32, Shadow, u8); 5] {
    let mut hard = Shadow::drop(0, 0, 255);
    hard.spread = 0;
    let mut inset = Shadow::drop(11, -4, 137);
    inset.spread = -2;
    let mut raised = Shadow::drop(4, 6, 96);
    raised.spread = 3;
    let mut wide = Shadow::drop(2, 1, 200);
    wide.offset = (-3, 4);
    [
        (
            "rounded card",
            Rect::new(24, 22, 24, 19),
            8,
            Shadow::drop(7, 2, 137),
            137,
        ),
        ("square", Rect::new(18, 16, 40, 12), 0, hard, 255),
        ("inset", Rect::new(40, 30, 18, 18), 9, inset, 137),
        ("raised", Rect::new(20, 24, 12, 40), 4, raised, 96),
        ("wide, offset", Rect::new(38, 20, 31, 23), 6, wide, 200),
    ]
}

#[test]
fn a_resident_mask_reproduces_the_cpu_capture_at_every_anchor_for_five_geometries() {
    let mut resident = Resident::new(SURFACE, 1 << 20);
    let (mut keys, mut uploaded, mut lookups) = (0usize, 0usize, 0u64);
    for (name, rect, radius, shadow, opacity) in cohort() {
        let key = Key::of(rect, radius, shadow);
        // The opacity is in the mask, so the ink is opaque at draw and the plane serves every colour of that opacity.
        assert_eq!(
            key.opacity, opacity,
            "{name}: the key holds the shadow's alpha"
        );
        let mask = mask_of(rect, radius, shadow, (0, 0));
        assert!(
            resident.insert(key, mask.clone()).is_some(),
            "{name}: the mask must fit the budget"
        );
        keys += 1;
        uploaded += mask.bytes.len();
        for translate in [(0, 0), (11, 7), (-9, 13), (17, -6)] {
            let plain = picture(rect, radius, shadow, translate);
            for colour in [
                Color::rgba(30, 80, 190, opacity),
                Color::rgba(200, 30, 10, opacity),
                Color::rgba(9, 9, 9, opacity),
            ] {
                let mut tinted = shadow;
                tinted.color = colour;
                let hit = resident.get(key).expect("a warm key hits");
                let at = anchor(rect, tinted, translate);
                assert_eq!(
                    resident.place(hit, at),
                    Some(capture(rect, radius, tinted, translate)),
                    "{name} at {translate:?} in {colour:?}: the resident mask must be the CPU capture, \
                     byte for byte"
                );
                // The colour did reach the engine: the mask is colour-free, not colour-blind.
                if colour != shadow.color {
                    assert_ne!(
                        picture(rect, radius, tinted, translate),
                        plain,
                        "{name}: another colour must change the picture, or the parity above proves nothing"
                    );
                }
                lookups += 1;
            }
        }
    }
    assert_eq!(
        resident.uploads(),
        uploaded,
        "one upload a key, however often it is drawn"
    );
    assert_eq!(resident.len(), keys, "one entry a key");
    assert_eq!(resident.hits(), lookups);
    eprintln!(
        "resident masks: {keys} keys, {uploaded} bytes uploaded, {lookups} lookups at {} bytes of store",
        resident.retained()
    );
}

#[test]
fn a_whole_pixel_translation_moves_the_ink_and_reuses_the_mask() {
    let rect = Rect::new(26, 24, 22, 17);
    let radius = 7;
    let mut shadow = Shadow::drop(6, 3, 160);
    shadow.color = Color::rgba(12, 90, 33, 160);
    let key = Key::of(rect, radius, shadow);
    let mut resident = Resident::new(SURFACE, 1 << 20);
    let mask = mask_of(rect, radius, shadow, (0, 0));
    let id = resident.insert(key, mask.clone()).expect("the mask fits");
    let mut moved = 0;
    // The renderer's translation is the plain path's only movement, and it is whole pixels.
    for translate in [(0, 0), (1, 0), (0, 1), (5, -4), (-8, -11), (23, 9)] {
        let at = anchor(rect, shadow, translate);
        assert_eq!(
            resident.place(id, at),
            Some(capture(rect, radius, shadow, translate)),
            "translation {translate:?}: moving the ink must not need another mask"
        );
        moved += 1;
    }
    assert_eq!(resident.uploads(), mask.bytes.len(), "one mask, six places");
    assert_eq!(resident.len(), 1);
    eprintln!(
        "translation: one mask of {} bytes served {moved} whole-pixel moves",
        mask.bytes.len()
    );
}

#[test]
fn masks_are_capped_in_bytes_and_the_least_recently_used_goes_first() {
    let rect = Rect::new(24, 20, 24, 19);
    let radius = 8;
    // One geometry, five opacities: five keys whose masks are all the same size, so the budget speaks in masks.
    let shapes: Vec<Shadow> = [100u8, 120, 140, 160, 180]
        .iter()
        .map(|alpha| Shadow::drop(7, 2, *alpha))
        .collect();
    let masks: Vec<Plane> = shapes
        .iter()
        .map(|shadow| mask_of(rect, radius, *shadow, (0, 0)))
        .collect();
    let each = masks[0].bytes.len();
    // Room for three of them and no more.
    let budget = each * 3 + each / 2;
    let mut resident = Resident::new(SURFACE, budget);
    let mut ids = Vec::new();
    for (index, mask) in masks.iter().take(3).enumerate() {
        ids.push(
            resident
                .insert(Key::of(rect, radius, shapes[index]), mask.clone())
                .expect("three masks fit the budget"),
        );
        assert!(
            resident.retained() <= budget,
            "the store is capped at {budget} bytes"
        );
    }
    assert_eq!(resident.len(), 3);
    // Touch the oldest, so the one in the middle is the least recently used.
    assert!(resident.get(Key::of(rect, radius, shapes[0])).is_some());
    assert!(
        resident
            .insert(Key::of(rect, radius, shapes[3]), masks[3].clone())
            .is_some()
    );
    assert!(resident.retained() <= budget, "an eviction makes room");
    assert_eq!(resident.len(), 3);
    assert!(
        resident.get(Key::of(rect, radius, shapes[1])).is_none(),
        "the least recently used entry goes first"
    );
    assert!(
        resident.get(Key::of(rect, radius, shapes[0])).is_some(),
        "a touched entry stays"
    );
    assert!(
        resident.get(Key::of(rect, radius, shapes[3])).is_some(),
        "the new entry is in"
    );
    for (index, id) in ids.iter().enumerate() {
        assert_eq!(
            resident.resolve(*id).is_some(),
            index != 1,
            "shape {index}: a dropped entry's handle is stale, a held one still reads"
        );
    }
    // A mask bigger than the whole budget is refused, and leaves what is there alone.
    let before = (resident.len(), resident.retained(), resident.uploads());
    let oversized = Plane {
        x: 0,
        y: 0,
        w: (budget + 1) as i32,
        h: 1,
        bytes: vec![1; budget + 1],
    };
    assert!(
        resident
            .insert(Key::of(rect, radius, shapes[4]), oversized)
            .is_none(),
        "a mask that cannot fit is not kept"
    );
    assert_eq!(
        (resident.len(), resident.retained(), resident.uploads()),
        before,
        "a refused mask changes nothing"
    );
    eprintln!(
        "bounded: {each} bytes a mask, budget {budget}, {} entries, {} bytes retained, {} bytes uploaded",
        resident.len(),
        resident.retained(),
        resident.uploads()
    );
}

#[test]
fn an_overwrite_replaces_the_bytes_once_and_every_older_handle_is_stale() {
    let rect = Rect::new(28, 26, 20, 18);
    let radius = 5;
    let shadow = Shadow::drop(5, 2, 175);
    let key = Key::of(rect, radius, shadow);
    let mask = mask_of(rect, radius, shadow, (0, 0));
    let mut resident = Resident::new(SURFACE, 1 << 20);
    let first = resident.insert(key, mask.clone()).expect("the mask fits");
    let read = resident.get(key).expect("warm");
    assert_eq!(
        resident.place(read, (0, 0)),
        Some(mask.blit(mask.x, mask.y))
    );
    let uploaded = resident.uploads();

    // A capture taken again for the same key (another device's rounding, a changed capture): the bytes are replaced in
    // place, counted once, and nothing that read the old ones may read them after.
    let mut recaptured = mask.clone();
    for byte in &mut recaptured.bytes {
        *byte = byte.wrapping_add(1);
    }
    let second = resident
        .insert(key, recaptured.clone())
        .expect("an overwrite fits");
    assert_eq!(resident.len(), 1, "an overwrite is one entry, not two");
    assert_eq!(
        resident.retained(),
        recaptured.bytes.len(),
        "the bytes are counted once"
    );
    assert_eq!(
        resident.uploads(),
        uploaded + recaptured.bytes.len(),
        "the upload counter counts the new capture"
    );
    assert!(
        resident.resolve(first).is_none(),
        "the handle taken before the overwrite must be stale"
    );
    assert!(
        resident.resolve(read).is_none(),
        "and every other handle taken before it"
    );
    let fresh = resident.get(key).expect("the new entry hits");
    assert_eq!(
        resident.place(fresh, (0, 0)),
        Some(recaptured.blit(recaptured.x, recaptured.y)),
        "a handle taken after the overwrite reads the new bytes"
    );
    assert_eq!(
        resident.resolve(second),
        resident.resolve(fresh),
        "the entry is one plane"
    );
    eprintln!(
        "overwrite: one entry of {} bytes, both older handles stale",
        resident.retained()
    );
}

#[test]
fn a_resize_or_a_lost_device_drops_the_store_though_the_mask_bytes_are_the_same() {
    let rect = Rect::new(26, 22, 22, 17);
    let radius = 6;
    let shadow = Shadow::drop(6, 2, 150);
    let key = Key::of(rect, radius, shadow);
    let mask = mask_of(rect, radius, shadow, (0, 0));
    let mut resident = Resident::new(SURFACE, 1 << 20);
    let id = resident.insert(key, mask.clone()).expect("the mask fits");
    assert_eq!(
        resident.retarget(SURFACE),
        0,
        "the same target drops nothing"
    );
    assert!(resident.resolve(id).is_some(), "and its handles still read");

    let resized = Scope {
        surface: (W * 2, H),
        ..SURFACE
    };
    assert_eq!(resident.retarget(resized), 1, "a resize drops every mask");
    assert_eq!(resident.retained(), 0, "and the bytes with them");
    assert!(resident.resolve(id).is_none(), "the handle went with it");
    assert!(
        resident.get(key).is_none(),
        "a mask admitted for another target must not be served"
    );

    // The mask's own bytes do not depend on the target: the same shadow crops the same plane on a wider surface, so
    // the target is a lifetime rule and not a key field.
    let mut wider = Embedded::new(
        Frame32::new((W * 2) as u16, H as u16, vec![0u32; (W * 2 * H) as usize]).unwrap(),
    );
    wider.clear(Color::rgb(0, 0, 0)).unwrap();
    let mut white = shadow;
    white.color = Color::rgba(255, 255, 255, shadow.color.a);
    wider.draw_shadow(rect, radius, white).unwrap();
    let mut bytes = Vec::with_capacity((W * 2 * H) as usize);
    for y in 0..H {
        for x in 0..W * 2 {
            bytes.push(wider.pixel(x, y).unwrap().r);
        }
    }
    let plane = Plane {
        x: 0,
        y: 0,
        w: W * 2,
        h: H,
        bytes,
    };
    let at = anchor(rect, shadow, (0, 0));
    let ink = plane.crop().expect("the shadow inks something");
    assert_eq!(
        ink.offset(ink.x - at.0, ink.y - at.1),
        mask,
        "the same shadow crops the same mask on another target"
    );
    assert!(
        resident.insert(key, mask.clone()).is_some(),
        "it fits the new scope"
    );
    assert!(resident.get(key).is_some(), "and hits there");

    let lost = Scope {
        device: 2,
        ..resized
    };
    assert_eq!(resident.retarget(lost), 1, "a lost device drops every mask");
    assert!(
        resident.get(key).is_none(),
        "nothing survives a device change"
    );
    eprintln!(
        "scope: a resize and a lost device each dropped the store; the mask itself is {} bytes on both targets",
        mask.bytes.len()
    );
}
