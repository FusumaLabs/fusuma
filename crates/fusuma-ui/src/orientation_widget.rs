//! Composable, host-controlled orientation controls.
//!
//! A body paints the projection and takes orbit gestures; individual transparent children expose
//! axis and Home buttons to focus and semantics. Add the body first and the other parts in the
//! order returned by `Parts`, pinned at their bounds inside a square surface child. This is a
//! single-pointer control: the tree's cancellation must reach the captured child.
//!
//! Signed axes remain distinct semantic buttons and in fixed keyboard order even when their
//! projections overlap. [`crate::Tree::pointer`] selects the frontmost axis at a shared point;
//! named [`crate::Assist::Click`] actions address their individual semantic nodes. On macOS,
//! coincident accessibility bounds may make a rear-axis node ambiguous to platform point-based
//! discovery; native assistive-technology behavior is not guaranteed by the tree-level test.

use fusuma_render::{PathCmd, Point, Rect, Size, TextStyle};

use crate::orientation::{Action, Axis, Basis, Hit, Interaction, PixelGeometry, Press};
use crate::orientation_paint::{self, PaintState};
use crate::{
    Canvas, Description, EventCx, Key, MeasureCx, Pack, PaintCx, PointerEvent, Role, Widget,
};

/// The immutable camera snapshot associated with one published revision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    /// Camera vectors in world coordinates.
    pub basis: Basis,
    /// Bits 0 through 5 choose the corresponding entries of [`Axis::ALL`].
    pub axes: u8,
    /// Whether this camera supports the separate zoom-in and zoom-out actions.
    pub zoom: bool,
}

impl Snapshot {
    fn geometry(self, size: u32) -> Option<PixelGeometry> {
        if self.axes & !0x3f != 0 {
            return None;
        }
        let mut axes = [Axis::PosX; 6];
        let mut len = 0;
        for (i, axis) in Axis::ALL.into_iter().enumerate() {
            if self.axes & (1 << i) != 0 {
                axes[len] = axis;
                len += 1;
            }
        }
        PixelGeometry::new(size, self.basis, &axes[..len])
    }
}

/// Host-owned camera snapshots and action delivery. No camera or application object is stored in
/// the tree. A given `(id, revision)` must always return the same snapshot until every tree node
/// using it has been updated and painted. The host applies actions and publishes a new revision;
/// it must synchronize the part positions/props, layout and repaint before dispatching input.
/// `action` is called synchronously and must not re-enter the tree.
pub trait Source: Sync {
    /// Read the immutable snapshot for this version, or return `None` if unavailable.
    fn snapshot(&self, id: u16, revision: u16) -> Option<Snapshot>;
    /// Deliver an action to the owning application; the application owns orbit sensitivity.
    fn action(&self, id: u16, action: Action);
}

/// Props of one real tree child. Obtain these from [`Parts::new`], rather than constructing them
/// separately from the geometry. The host positions the child at [`Part::bounds`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    id: u16,
    revision: u16,
    size: u16,
    target: u8,
    x: i32,
    y: i32,
    side: u16,
}

impl Part {
    /// Position and size relative to the square parent.
    #[must_use]
    pub const fn bounds(self) -> Rect {
        Rect::new(self.x, self.y, self.side as u32, self.side as u32)
    }

    /// Which semantic target this child represents.
    #[must_use]
    pub fn target(self) -> Hit {
        decode(self.target)
    }
}

impl Pack for Part {
    const WORDS: usize = 4;
    fn pack(&self, out: &mut [u32]) {
        out[0] = u32::from(self.id) | (u32::from(self.revision) << 16);
        out[1] = u32::from(self.size) | (u32::from(self.target) << 16);
        out[2] = self.x as u32;
        out[3] = self.y as u32;
        // `side` is derived from the same immutable snapshot at measure time, not packed.
    }
    fn unpack(words: &[u32]) -> Self {
        Self {
            id: words[0] as u16,
            revision: (words[0] >> 16) as u16,
            size: words[1] as u16,
            target: (words[1] >> 16) as u8,
            x: words[2] as i32,
            y: words[3] as i32,
            side: side_for(words[1] as u16, (words[1] >> 16) as u8),
        }
    }
}

fn side_for(size: u16, target: u8) -> u16 {
    if target == 1 {
        return size;
    }
    let scale = match target {
        2 => 0.115,
        3..=5 => 0.1,
        6..=8 => 0.07,
        _ => return 0,
    };
    let radius = ((f32::from(size) * scale + 0.5) as u16).max(1);
    radius * 2 + 1
}

/// Parts in stable focus order: orbit, signed axes in [`Axis::ALL`] order, then Home. This order
/// deliberately does not follow depth; the body painter and shape hit tests handle depth instead.
#[derive(Clone, Copy, Debug)]
pub struct Parts {
    items: [Part; 8],
    len: usize,
    zoom: bool,
}

impl Parts {
    /// Project a revision into child bounds. The side is 64–16,000 pixels so the accessible orbit
    /// buttons have room and positions fit the tree's pinned coordinates for valid bases.
    #[must_use]
    pub fn new(id: u16, revision: u16, size: u16, snapshot: Snapshot) -> Option<Self> {
        if !(64..=16_000).contains(&size) {
            return None;
        }
        let geometry = snapshot.geometry(u32::from(size))?;
        let blank = Part {
            id,
            revision,
            size,
            target: 1,
            x: 0,
            y: 0,
            side: size,
        };
        let mut out = Self {
            items: [blank; 8],
            len: 1,
            zoom: snapshot.zoom,
        };
        for axis in Axis::ALL {
            if let Some(placed) = geometry.placed().iter().find(|p| p.axis == axis) {
                out.push(
                    id,
                    revision,
                    size,
                    Hit::Axis(axis),
                    placed.centre,
                    placed.radius,
                )?;
            }
        }
        out.push(
            id,
            revision,
            size,
            Hit::Home,
            geometry.home_centre(),
            geometry.home_radius(),
        )?;
        Some(out)
    }

    fn push(
        &mut self,
        id: u16,
        revision: u16,
        size: u16,
        target: Hit,
        centre: [i32; 2],
        radius: u32,
    ) -> Option<()> {
        let radius = i32::try_from(radius).ok()?;
        let x = centre[0].checked_sub(radius)?;
        let y = centre[1].checked_sub(radius)?;
        // Pin offsets are i16; fail rather than silently misposition malformed bases.
        i16::try_from(x).ok()?;
        i16::try_from(y).ok()?;
        let side = u16::try_from(radius.checked_mul(2)?.checked_add(1)?).ok()?;
        self.items[self.len] = Part {
            id,
            revision,
            size,
            target: encode(target),
            x,
            y,
            side,
        };
        self.len += 1;
        Some(())
    }

    /// Ordered, distinct children. Preserve their node identities when a revision changes.
    #[must_use]
    pub fn as_slice(&self) -> &[Part] {
        &self.items[..self.len]
    }

    /// Four visible orbit buttons and, when supported, two zoom buttons below the square.
    #[must_use]
    pub fn buttons(&self) -> Buttons {
        let body = self.items[0];
        let size = u32::from(body.size);
        let (gap, row) = button_metrics(size);
        let width = (size - gap) / 2;
        let right = size - width - gap;
        let y = (size + gap) as i32;
        let next = (gap + row) as i32;
        let items = [
            OrbitButtonPart {
                props: OrbitButtonProps {
                    id: body.id,
                    direction: 0,
                },
                bounds: Rect::new(0, y, width, row),
            },
            OrbitButtonPart {
                props: OrbitButtonProps {
                    id: body.id,
                    direction: 1,
                },
                bounds: Rect::new((width + gap) as i32, y, right, row),
            },
            OrbitButtonPart {
                props: OrbitButtonProps {
                    id: body.id,
                    direction: 2,
                },
                bounds: Rect::new(0, y + next, width, row),
            },
            OrbitButtonPart {
                props: OrbitButtonProps {
                    id: body.id,
                    direction: 3,
                },
                bounds: Rect::new((width + gap) as i32, y + next, right, row),
            },
            OrbitButtonPart {
                props: OrbitButtonProps {
                    id: body.id,
                    direction: 4,
                },
                bounds: Rect::new(0, y + next * 2, width, row),
            },
            OrbitButtonPart {
                props: OrbitButtonProps {
                    id: body.id,
                    direction: 5,
                },
                bounds: Rect::new((width + gap) as i32, y + next * 2, right, row),
            },
        ];
        Buttons {
            items,
            len: if self.zoom { 6 } else { 4 },
        }
    }

    /// The four visible orbit controls without the legacy rectangular zoom row.
    #[must_use]
    pub fn orbit_buttons(&self) -> Buttons {
        let mut buttons = self.buttons();
        buttons.len = 4;
        buttons
    }

    /// Optional round zoom controls on the disc, with painted circles as their pointer targets.
    /// Add them after all axis/Home children so they paint and hit on top. Combine with
    /// [`Self::orbit_buttons`] rather than [`Self::buttons`] to avoid duplicate zoom controls.
    /// Reconcile the children when the host changes [`Snapshot::zoom`].
    #[must_use]
    pub fn embedded_zoom(&self) -> Buttons {
        let mut buttons = self.buttons();
        let body = self.items[0];
        let home = self.items[self.len - 1];
        let low = home.x + i32::from(home.side / 2);
        let high = i32::from(body.size) - low;
        let radius = ((u32::from(body.size) + 5) / 10).max(1);
        let side = radius * 2 + 1;
        for (index, x) in [low, high].into_iter().enumerate() {
            buttons.items[index] = OrbitButtonPart {
                props: OrbitButtonProps {
                    id: body.id,
                    direction: 6 + index as u8,
                },
                bounds: Rect::new(x - radius as i32, high - radius as i32, side, side),
            };
        }
        buttons.len = if self.zoom { 2 } else { 0 };
        buttons
    }

    /// Space the parent must reserve for the square and the legacy [`Self::buttons`] layout.
    #[must_use]
    pub fn area(&self) -> Size {
        Self::area_for(self.items[0].size, self.zoom)
    }

    /// Space for the legacy button layout; use `false` for the two-row orbit-only layout
    /// with [`Self::embedded_zoom`].
    #[must_use]
    pub fn area_for(size: u16, zoom: bool) -> Size {
        let size = u32::from(size);
        let (gap, row) = button_metrics(size);
        Size::new(size, size + (gap + row) * if zoom { 3 } else { 2 })
    }
}

fn button_metrics(size: u32) -> (u32, u32) {
    (
        ((size * 6 + 65) / 130).max(6),
        ((size * 28 + 65) / 130).max(28),
    )
}

/// Fixed-capacity list of visible orbit and optional zoom button parts.
#[derive(Clone, Copy, Debug)]
pub struct Buttons {
    items: [OrbitButtonPart; 6],
    len: usize,
}

impl Buttons {
    /// Parts in stable focus order.
    #[must_use]
    pub fn as_slice(&self) -> &[OrbitButtonPart] {
        &self.items[..self.len]
    }
}

/// Props for a separately named camera-orbit direction or zoom button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrbitButtonProps {
    id: u16,
    direction: u8,
}

impl Pack for OrbitButtonProps {
    const WORDS: usize = 1;
    fn pack(&self, out: &mut [u32]) {
        out[0] = u32::from(self.id) | (u32::from(self.direction) << 16);
    }
    fn unpack(words: &[u32]) -> Self {
        Self {
            id: words[0] as u16,
            direction: (words[0] >> 16) as u8,
        }
    }
}

/// One visible orbit control's props and pinned bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrbitButtonPart {
    /// Props for a [`OrbitButton`] child.
    pub props: OrbitButtonProps,
    /// Position relative to the orientation parent.
    pub bounds: Rect,
}

/// A visible camera-orbit button, separately discoverable as a semantic button.
/// Add all enabled children from [`Parts::buttons`] after the axis and Home children.
pub struct OrbitButton {
    source: &'static dyn Source,
}

impl core::fmt::Debug for OrbitButton {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OrbitButton").finish_non_exhaustive()
    }
}

impl OrbitButton {
    /// An orbit button backed by the same host as the orientation body.
    #[must_use]
    pub const fn new(source: &'static dyn Source) -> Self {
        Self { source }
    }

    fn activate(&self, props: &OrbitButtonProps) {
        let action = match props.direction {
            0 => Action::Drag { dx: -5, dy: 0 },
            1 => Action::Drag { dx: 5, dy: 0 },
            2 => Action::Drag { dx: 0, dy: -5 },
            3 => Action::Drag { dx: 0, dy: 5 },
            4 | 6 => Action::ZoomOut,
            5 | 7 => Action::ZoomIn,
            _ => return,
        };
        self.source.action(props.id, action);
    }
}

impl Widget for OrbitButton {
    type Props = OrbitButtonProps;
    type State = ();
    const INTERACTIVE: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, _: &OrbitButtonProps, _: &()) -> Size {
        Size::new(56, 28)
    }

    fn paint(&self, cx: &PaintCx<'_, OrbitButtonProps, ()>, canvas: &mut dyn Canvas) {
        let c = cx.theme.colors;
        if matches!(cx.props.direction, 6 | 7) {
            let side = cx.size.w.min(cx.size.h);
            let radius = side.saturating_sub(1) / 2;
            let centre = Point::new((cx.size.w / 2) as i32, (cx.size.h / 2) as i32);
            let fill = if cx.disabled || cx.hovered || cx.pressed {
                c.surface_raised
            } else {
                c.surface_raised.with_alpha(217)
            };
            let ink = if cx.disabled { c.text_disabled } else { c.text };
            canvas.fill_circle(centre, radius, fill);
            let width = ((side + 13) / 27).max(1);
            canvas.stroke_rect(
                Rect::new(0, 0, side - 1, side - 1),
                radius,
                if cx.focused { width * 2 } else { width },
                if cx.focused { c.primary } else { c.border },
            );
            let length = (side * 44 / 100).max(1);
            let thickness = (side * 8 / 100).max(1);
            let x = |w| (cx.size.w.saturating_sub(w) / 2) as i32;
            let y = |h| (cx.size.h.saturating_sub(h) / 2) as i32;
            canvas.fill_rect(
                Rect::new(x(length), y(thickness), length, thickness),
                0,
                ink,
            );
            if cx.props.direction == 7 {
                canvas.fill_rect(
                    Rect::new(x(thickness), y(length), thickness, length),
                    0,
                    ink,
                );
            }
            return;
        }
        let fill = if cx.disabled {
            c.surface
        } else if cx.pressed {
            c.primary_active
        } else if cx.hovered {
            c.surface_raised
        } else {
            c.surface
        };
        let ink = if cx.disabled {
            c.text_disabled
        } else if cx.pressed {
            c.on_primary
        } else {
            c.text
        };
        let rect = Rect::new(0, 0, cx.size.w, cx.size.h);
        let scale = ((cx.size.h.saturating_add(14)) / 28).max(1);
        canvas.fill_rect(rect, 5 * scale, fill);
        canvas.stroke_rect(
            rect,
            5 * scale,
            if cx.focused { 2 * scale } else { scale },
            if cx.focused {
                c.primary
            } else {
                c.border_strong
            },
        );
        if matches!(cx.props.direction, 4 | 5) {
            // Match the bar proportions of Dodai Bevy's font-independent zoom glyphs.
            let side = cx.size.w.min(cx.size.h);
            let length = (side * 44 / 100).max(1);
            let thickness = (side * 8 / 100).max(1);
            let x = |w| (cx.size.w.saturating_sub(w) / 2) as i32;
            let y = |h| (cx.size.h.saturating_sub(h) / 2) as i32;
            canvas.fill_rect(
                Rect::new(x(length), y(thickness), length, thickness),
                0,
                ink,
            );
            if cx.props.direction == 5 {
                canvas.fill_rect(
                    Rect::new(x(thickness), y(length), thickness, length),
                    0,
                    ink,
                );
            }
            return;
        }
        let label = match cx.props.direction {
            0 => "Orbit left",
            1 => "Orbit right",
            2 => "Tilt up",
            3 => "Tilt down",
            _ => "Orbit",
        };
        let text = TextStyle::new((cx.size.h.saturating_mul(11) / 28).max(11), ink);
        let measured = canvas.measure_text(label, &text);
        if measured.w.saturating_add(8) <= cx.size.w {
            canvas.draw_text(
                label,
                Point::new(
                    ((cx.size.w - measured.w) / 2) as i32,
                    (cx.size.h.saturating_sub(measured.h) / 2) as i32,
                ),
                &text,
            );
        } else {
            // Small orbit controls use a chevron, retaining their full semantic name.
            let x = (cx.size.w / 2) as i32;
            let y = (cx.size.h / 2) as i32;
            let s = scale as i32;
            let points = match cx.props.direction {
                0 => [
                    (x.saturating_add(3 * s), y.saturating_sub(5 * s)),
                    (x.saturating_sub(3 * s), y),
                    (x.saturating_add(3 * s), y.saturating_add(5 * s)),
                ],
                1 => [
                    (x.saturating_sub(3 * s), y.saturating_sub(5 * s)),
                    (x.saturating_add(3 * s), y),
                    (x.saturating_sub(3 * s), y.saturating_add(5 * s)),
                ],
                2 => [
                    (x.saturating_sub(5 * s), y.saturating_add(3 * s)),
                    (x, y.saturating_sub(3 * s)),
                    (x.saturating_add(5 * s), y.saturating_add(3 * s)),
                ],
                _ => [
                    (x.saturating_sub(5 * s), y.saturating_sub(3 * s)),
                    (x, y.saturating_add(3 * s)),
                    (x.saturating_add(5 * s), y.saturating_sub(3 * s)),
                ],
            };
            let path = [
                PathCmd::MoveTo(Point::new(points[0].0, points[0].1)),
                PathCmd::LineTo(Point::new(points[1].0, points[1].1)),
                PathCmd::LineTo(Point::new(points[2].0, points[2].1)),
            ];
            canvas.stroke_path(&path, 2 * scale, ink);
        }
    }

    fn hit_test(&self, props: &OrbitButtonProps, _: &(), at: Point, size: Size) -> bool {
        if !matches!(props.direction, 6 | 7) {
            return true;
        }
        let radius = i128::from(size.w.min(size.h).saturating_sub(1) / 2);
        let dx = i128::from(at.x) - i128::from(size.w / 2);
        let dy = i128::from(at.y) - i128::from(size.h / 2);
        dx * dx + dy * dy <= radius * radius
    }

    fn pointer(&self, cx: &mut EventCx<'_, OrbitButtonProps, ()>, event: PointerEvent) {
        if matches!(event, PointerEvent::Up { inside: true, .. }) {
            self.activate(cx.props);
        }
    }

    fn key(&self, cx: &mut EventCx<'_, OrbitButtonProps, ()>, key: Key) -> bool {
        if key == Key::Activate {
            self.activate(cx.props);
            true
        } else {
            false
        }
    }

    fn describe(&self, p: &OrbitButtonProps, _: &()) -> Description {
        Description::new(Role::Button).label(match p.direction {
            0 => "Orbit camera left",
            1 => "Orbit camera right",
            2 => "Tilt camera up",
            3 => "Tilt camera down",
            4 | 6 => "Zoom out",
            5 | 7 => "Zoom in",
            _ => "Orbit camera",
        })
    }
}

/// A widget shared by the body and each independent semantic target. Keep it in a `static` as
/// required by `Tree::custom`; the snapshot source remains owned by the host.
pub struct OrientationBox {
    source: &'static dyn Source,
}

impl core::fmt::Debug for OrientationBox {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OrientationBox").finish_non_exhaustive()
    }
}

impl OrientationBox {
    /// Make a widget backed by `source`.
    #[must_use]
    pub const fn new(source: &'static dyn Source) -> Self {
        Self { source }
    }

    fn geometry(&self, p: &Part) -> Option<PixelGeometry> {
        self.source
            .snapshot(p.id, p.revision)?
            .geometry(u32::from(p.size))
    }

    pub(crate) fn paint_internal(
        &self,
        cx: &PaintCx<'_, Part, State>,
        canvas: &mut dyn crate::custom::StemCanvas,
    ) {
        let Some(g) = self.geometry(cx.props) else {
            return;
        };
        let target = cx.props.target();
        if target == Hit::Body {
            orientation_paint::paint_internal(
                canvas,
                &g,
                cx.theme,
                PaintState {
                    hovered: cx.hovered.then_some(target),
                    pressed: cx.pressed.then_some(target),
                    focused: cx.focused.then_some(target),
                    disabled: cx.disabled,
                },
            );
        } else if cx.focused || cx.hovered || cx.pressed {
            let radius = cx.size.w.saturating_sub(1) / 2;
            let color = if cx.disabled {
                cx.theme.colors.text_disabled
            } else if cx.pressed {
                cx.theme.colors.primary_active
            } else if cx.focused {
                cx.theme.colors.primary
            } else {
                cx.theme.colors.border_strong
            };
            orientation_paint::focus(
                canvas.canvas(),
                [radius as i32, radius as i32],
                radius,
                color,
            );
        }
    }
}

/// Packed gesture state, with one synthetic pointer ID. The accumulated travel is capped only
/// after it exceeds the threshold, when its exact value no longer affects future actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    last: [i32; 2],
    distance: u32,
    target: u8,
}

impl State {
    fn interaction(self) -> Interaction {
        let press = (self.target != 0).then(|| Press {
            pointer: 0,
            target: decode(self.target),
            last: self.last,
            travelled_q16: u64::from(self.distance),
        });
        Interaction { press }
    }
    fn save(&mut self, interaction: Interaction) {
        *self = interaction.press.map_or(Self::default(), |p| Self {
            last: p.last,
            distance: p.travelled_q16.min((4 << 16) + 1) as u32,
            target: encode(p.target),
        });
    }
}

impl Pack for State {
    const WORDS: usize = 4;
    fn pack(&self, out: &mut [u32]) {
        out.copy_from_slice(&[
            self.last[0] as u32,
            self.last[1] as u32,
            self.distance,
            u32::from(self.target),
        ]);
    }
    fn unpack(words: &[u32]) -> Self {
        Self {
            last: [words[0] as i32, words[1] as i32],
            distance: words[2],
            target: words[3] as u8,
        }
    }
}

fn encode(hit: Hit) -> u8 {
    match hit {
        Hit::Body => 1,
        Hit::Home => 2,
        Hit::Axis(Axis::PosX) => 3,
        Hit::Axis(Axis::PosY) => 4,
        Hit::Axis(Axis::PosZ) => 5,
        Hit::Axis(Axis::NegX) => 6,
        Hit::Axis(Axis::NegY) => 7,
        Hit::Axis(Axis::NegZ) => 8,
        Hit::Outside => 0,
    }
}
fn decode(n: u8) -> Hit {
    match n {
        1 => Hit::Body,
        2 => Hit::Home,
        3 => Hit::Axis(Axis::PosX),
        4 => Hit::Axis(Axis::PosY),
        5 => Hit::Axis(Axis::PosZ),
        6 => Hit::Axis(Axis::NegX),
        7 => Hit::Axis(Axis::NegY),
        8 => Hit::Axis(Axis::NegZ),
        _ => Hit::Outside,
    }
}

impl Widget for OrientationBox {
    type Props = Part;
    type State = State;
    const INTERACTIVE: bool = true;

    fn measure(&self, _: &MeasureCx<'_>, p: &Part, _: &State) -> Size {
        let side = self
            .geometry(p)
            .and_then(|g| match p.target() {
                Hit::Body => Some(u32::from(p.size)),
                Hit::Home => Some(g.home_radius().saturating_mul(2).saturating_add(1)),
                Hit::Axis(axis) => g
                    .placed()
                    .iter()
                    .find(|a| a.axis == axis)
                    .map(|a| a.radius.saturating_mul(2).saturating_add(1)),
                Hit::Outside => None,
            })
            .unwrap_or(0);
        Size::new(side, side)
    }

    fn paint(&self, cx: &PaintCx<'_, Part, State>, canvas: &mut dyn Canvas) {
        self.paint_internal(cx, &mut orientation_paint::Direct(canvas));
    }

    fn hit_test(&self, p: &Part, _: &State, at: Point, _: Size) -> bool {
        let point = [at.x.saturating_add(p.x), at.y.saturating_add(p.y)];
        self.geometry(p).is_some_and(|g| g.hit(point) == p.target())
    }

    fn pointer(&self, cx: &mut EventCx<'_, Part, State>, event: PointerEvent) {
        let mut interaction = cx.state.interaction();
        let local = |p: Point| {
            [
                p.x.saturating_add(cx.props.x),
                p.y.saturating_add(cx.props.y),
            ]
        };
        let action = match event {
            PointerEvent::Down(p) => {
                if let Some(g) = self.geometry(cx.props) {
                    let _ = interaction.press_pixel(0, local(p), &g);
                }
                None
            }
            PointerEvent::Move(p) => interaction.move_to(0, local(p)),
            PointerEvent::Up { at, inside } => match self.geometry(cx.props) {
                Some(g) => interaction.release_pixel(0, local(at), inside, &g),
                None => {
                    interaction.cancel_all();
                    None
                }
            },
            PointerEvent::Cancel => {
                interaction.cancel_all();
                None
            }
        };
        cx.state.save(interaction);
        if let Some(action) = action {
            self.source.action(cx.props.id, action);
        }
    }

    fn key(&self, cx: &mut EventCx<'_, Part, State>, key: Key) -> bool {
        let action = match (cx.props.target(), key) {
            (Hit::Axis(axis), Key::Activate) => Some(Action::Select(axis)),
            (Hit::Home, Key::Activate) => Some(Action::Home),
            (Hit::Body, Key::Left) => Some(Action::Drag { dx: -5, dy: 0 }),
            (Hit::Body, Key::Right) => Some(Action::Drag { dx: 5, dy: 0 }),
            (Hit::Body, Key::Up) => Some(Action::Drag { dx: 0, dy: -5 }),
            (Hit::Body, Key::Down) => Some(Action::Drag { dx: 0, dy: 5 }),
            _ => None,
        };
        if let Some(action) = action {
            self.source.action(cx.props.id, action);
            true
        } else {
            false
        }
    }

    fn describe(&self, p: &Part, _: &State) -> Description {
        let (role, label) = match p.target() {
            Hit::Body => (Role::Group, "Orbit camera with arrow keys"),
            Hit::Home => (Role::Button, "Home view"),
            Hit::Axis(Axis::PosX) => (Role::Button, "View positive X"),
            Hit::Axis(Axis::PosY) => (Role::Button, "View positive Y"),
            Hit::Axis(Axis::PosZ) => (Role::Button, "View positive Z"),
            Hit::Axis(Axis::NegX) => (Role::Button, "View negative X"),
            Hit::Axis(Axis::NegY) => (Role::Button, "View negative Y"),
            Hit::Axis(Axis::NegZ) => (Role::Button, "View negative Z"),
            Hit::Outside => (Role::Group, "Orientation"),
        };
        Description::new(role).label(label)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    const A: Snapshot = Snapshot {
        basis: Basis {
            right: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            back: [1.0, 0.0, 0.0],
        },
        axes: 0x3f,
        zoom: true,
    };
    const B: Snapshot = Snapshot {
        basis: Basis {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            back: [0.0, 0.0, 1.0],
        },
        axes: 0x3f,
        zoom: true,
    };

    #[test]
    fn parts_pack_losslessly_and_focus_order_does_not_follow_depth() {
        let a = Parts::new(4, 1, 130, A).unwrap();
        let b = Parts::new(4, 2, 130, B).unwrap();
        assert_eq!(a.as_slice().len(), 8);
        assert_eq!(
            a.as_slice()
                .iter()
                .map(|p| p.target())
                .collect::<std::vec::Vec<_>>(),
            b.as_slice()
                .iter()
                .map(|p| p.target())
                .collect::<std::vec::Vec<_>>()
        );
        assert_ne!(a.as_slice()[1].bounds(), b.as_slice()[1].bounds());
        for p in a.as_slice().iter().chain(b.as_slice()) {
            let mut words = [0; 4];
            p.pack(&mut words);
            assert_eq!(Part::unpack(&words), *p);
        }
        assert!(Parts::new(0, 0, 63, A).is_none());
        assert!(Parts::new(0, 0, 16_001, A).is_none());
        assert_eq!(a.area(), Size::new(130, 232));
        assert_eq!(a.buttons().as_slice().len(), 6);
        let without_zoom = Parts::new(4, 3, 130, Snapshot { zoom: false, ..A }).unwrap();
        assert_eq!(without_zoom.area(), Size::new(130, 198));
        assert_eq!(without_zoom.buttons().as_slice().len(), 4);
        assert_eq!(a.buttons().as_slice()[0].bounds, Rect::new(0, 136, 62, 28));
        let twice = Parts::new(4, 1, 260, A).unwrap();
        assert_eq!(twice.area(), Size::new(260, 464));
        assert_eq!(
            twice.buttons().as_slice()[0].bounds,
            Rect::new(0, 272, 124, 56)
        );
        for part in a.buttons().as_slice() {
            let mut words = [0; 1];
            part.props.pack(&mut words);
            assert_eq!(OrbitButtonProps::unpack(&words), part.props);
        }
    }

    #[test]
    fn embedded_zoom_uses_reference_corner_circles_and_is_optional() {
        for (size, out, plus) in [
            (130, Rect::new(6, 98, 27, 27), Rect::new(98, 98, 27, 27)),
            (260, Rect::new(12, 196, 53, 53), Rect::new(196, 196, 53, 53)),
        ] {
            let parts = Parts::new(4, 1, size, A).unwrap();
            let buttons = parts.embedded_zoom();
            assert_eq!(buttons.as_slice().len(), 2);
            assert_eq!(buttons.as_slice()[0].bounds, out);
            assert_eq!(buttons.as_slice()[1].bounds, plus);
            for part in buttons.as_slice() {
                let mut words = [0; 1];
                part.props.pack(&mut words);
                assert_eq!(OrbitButtonProps::unpack(&words), part.props);
            }
            let without = Parts::new(4, 1, size, Snapshot { zoom: false, ..A }).unwrap();
            assert!(without.embedded_zoom().as_slice().is_empty());
        }
    }

    #[cfg(feature = "box-model")]
    mod surface {
        use super::*;
        use crate::{Length, Pin, Pointer, Style, Theme, Tree};
        use fusuma_render::{Color, Probe, Renderer};
        use std::sync::Mutex;
        use std::vec::Vec;

        struct Host(Mutex<Vec<Action>>);
        impl Source for Host {
            fn snapshot(&self, id: u16, rev: u16) -> Option<Snapshot> {
                if id != 4 {
                    return None;
                }
                match rev {
                    1 => Some(A),
                    2 => Some(B),
                    _ => None,
                }
            }
            fn action(&self, _: u16, action: Action) {
                self.0.lock().unwrap().push(action);
            }
        }
        static HOST: Host = Host(Mutex::new(Vec::new()));
        static WIDGET: OrientationBox = OrientationBox::new(&HOST);
        static TILT: OrbitButton = OrbitButton::new(&HOST);

        #[test]
        fn embedded_zoom_paints_and_hits_round_at_both_scales() {
            static EMBED_HOST: Host = Host(Mutex::new(Vec::new()));
            static EMBED_WIDGET: OrientationBox = OrientationBox::new(&EMBED_HOST);
            static EMBED_BUTTON: OrbitButton = OrbitButton::new(&EMBED_HOST);
            for scale in [1u32, 2] {
                EMBED_HOST.0.lock().unwrap().clear();
                let size = 130 * scale;
                let mut tree = Tree::<20>::new();
                let root = tree.column(None, Style::new()).unwrap();
                let surface = tree
                    .surface(
                        Some(root),
                        17,
                        Style::new()
                            .width(Length::Fixed(size))
                            .height(Length::Fixed(size)),
                    )
                    .unwrap();
                let parent = tree
                    .column(
                        Some(surface),
                        Style::new()
                            .width(Length::Fixed(size))
                            .height(Length::Fixed(size)),
                    )
                    .unwrap();
                let parts = Parts::new(4, 1, size as u16, A).unwrap();
                for part in parts.as_slice() {
                    let r = part.bounds();
                    tree.custom(
                        Some(parent),
                        &EMBED_WIDGET,
                        *part,
                        Style::new()
                            .width(Length::Fixed(r.w))
                            .height(Length::Fixed(r.h))
                            .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                    )
                    .unwrap();
                }
                let mut nodes = [None; 2];
                for (i, part) in parts.embedded_zoom().as_slice().iter().enumerate() {
                    let r = part.bounds;
                    nodes[i] = Some(
                        tree.custom(
                            Some(parent),
                            &EMBED_BUTTON,
                            part.props,
                            Style::new()
                                .width(Length::Fixed(r.w))
                                .height(Length::Fixed(r.h))
                                .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                        )
                        .unwrap(),
                    );
                }
                tree.set_host_surfaces(true);
                let mut screen = sumie::new(size, size).unwrap();
                tree.update(&screen, &Theme::DARK, Rect::new(0, 0, size, size));
                screen.clear(Color::rgb(38, 51, 65)).unwrap();
                tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, size, size))
                    .unwrap();
                if let Some(prefix) = std::env::var_os("FUSUMA_EMBEDDED_ZOOM_RGBA") {
                    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
                    for y in 0..size {
                        for x in 0..size {
                            let c = screen.pixel(x as i32, y as i32).unwrap();
                            pixels.extend_from_slice(&[c.r, c.g, c.b, c.a]);
                        }
                    }
                    let path = std::format!("{}-{scale}x.rgba", prefix.to_string_lossy());
                    std::fs::write(path, pixels).unwrap();
                }
                let first = tree.rect(nodes[0].unwrap()).unwrap();
                let centre = Point::new(
                    first.x + (first.w / 2) as i32,
                    first.y + (first.h / 2) as i32,
                );
                let sample =
                    Point::new(centre.x + (4 * scale) as i32, centre.y + (4 * scale) as i32);
                let idle = screen.pixel(sample.x, sample.y).unwrap();
                tree.pointer(Pointer::Move(centre));
                screen.clear(Color::rgb(38, 51, 65)).unwrap();
                tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, size, size))
                    .unwrap();
                let hovered = screen.pixel(sample.x, sample.y).unwrap();
                assert_ne!(idle, hovered, "hover changes the round fill");
                assert_eq!(hovered, Theme::DARK.colors.surface_raised);
                tree.pointer(Pointer::Down(centre));
                screen.clear(Color::rgb(38, 51, 65)).unwrap();
                tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, size, size))
                    .unwrap();
                assert_eq!(
                    screen.pixel(sample.x, sample.y),
                    Some(hovered),
                    "press uses the same fill as hover"
                );
                tree.pointer(Pointer::Leave);
                screen.clear(Color::rgb(38, 51, 65)).unwrap();
                tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, size, size))
                    .unwrap();
                assert!(
                    EMBED_HOST.0.lock().unwrap().is_empty(),
                    "cancellation does not zoom"
                );
                for (i, node) in nodes.into_iter().enumerate() {
                    let node = node.unwrap();
                    let r = tree.rect(node).unwrap();
                    let centre = Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32);
                    assert_eq!(
                        screen.pixel(centre.x, centre.y),
                        Some(Theme::DARK.colors.text),
                        "glyph {i} at {scale}x"
                    );
                    assert_eq!(
                        tree.semantic(node).unwrap().name,
                        if i == 0 { "Zoom out" } else { "Zoom in" }
                    );
                    let corner = Point::new(r.x, r.y);
                    tree.pointer(Pointer::Down(corner));
                    tree.pointer(Pointer::Up(corner));
                    assert!(
                        !EMBED_HOST
                            .0
                            .lock()
                            .unwrap()
                            .iter()
                            .any(|a| matches!(a, Action::ZoomIn | Action::ZoomOut)),
                        "square corner is not a zoom hit"
                    );
                    EMBED_HOST.0.lock().unwrap().clear();
                    tree.pointer(Pointer::Down(centre));
                    tree.pointer(Pointer::Up(corner));
                    assert!(
                        !EMBED_HOST
                            .0
                            .lock()
                            .unwrap()
                            .iter()
                            .any(|a| matches!(a, Action::ZoomIn | Action::ZoomOut)),
                        "release outside circle cancels"
                    );
                    EMBED_HOST.0.lock().unwrap().clear();
                    tree.pointer(Pointer::Down(centre));
                    tree.pointer(Pointer::Up(centre));
                    assert_eq!(
                        &*EMBED_HOST.0.lock().unwrap(),
                        &[if i == 0 {
                            Action::ZoomOut
                        } else {
                            Action::ZoomIn
                        }]
                    );
                    EMBED_HOST.0.lock().unwrap().clear();
                    assert!(tree.focus(node));
                    screen.clear(Color::rgb(38, 51, 65)).unwrap();
                    tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, size, size))
                        .unwrap();
                    assert!(
                        (r.y..r.y + r.h as i32).any(|y| (r.x..r.x + r.w as i32)
                            .any(|x| screen.pixel(x, y) == Some(Theme::DARK.colors.primary))),
                        "keyboard focus must paint its ring"
                    );
                    tree.key(Key::Activate);
                    assert_eq!(
                        &*EMBED_HOST.0.lock().unwrap(),
                        &[if i == 0 {
                            Action::ZoomOut
                        } else {
                            Action::ZoomIn
                        }]
                    );
                    EMBED_HOST.0.lock().unwrap().clear();
                }
            }
        }

        #[test]
        fn embedded_zoom_clips_paint_and_pointer_to_hosted_surface() {
            static CLIP_HOST: Host = Host(Mutex::new(Vec::new()));
            static CLIP_WIDGET: OrientationBox = OrientationBox::new(&CLIP_HOST);
            static CLIP_BUTTON: OrbitButton = OrbitButton::new(&CLIP_HOST);
            for scale in [1u32, 2] {
                CLIP_HOST.0.lock().unwrap().clear();
                let size = 130 * scale;
                let clip = 110 * scale;
                let mut tree = Tree::<20>::new();
                let root = tree.column(None, Style::new()).unwrap();
                let surface = tree
                    .surface(
                        Some(root),
                        17,
                        Style::new()
                            .width(Length::Fixed(clip))
                            .height(Length::Fixed(size)),
                    )
                    .unwrap();
                let parent = tree
                    .column(
                        Some(surface),
                        Style::new()
                            .width(Length::Fixed(size))
                            .height(Length::Fixed(size)),
                    )
                    .unwrap();
                let parts = Parts::new(4, 1, size as u16, A).unwrap();
                for part in parts.as_slice() {
                    let r = part.bounds();
                    tree.custom(
                        Some(parent),
                        &CLIP_WIDGET,
                        *part,
                        Style::new()
                            .width(Length::Fixed(r.w))
                            .height(Length::Fixed(r.h))
                            .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                    )
                    .unwrap();
                }
                let mut plus = None;
                for (i, part) in parts.embedded_zoom().as_slice().iter().enumerate() {
                    let r = part.bounds;
                    let node = tree
                        .custom(
                            Some(parent),
                            &CLIP_BUTTON,
                            part.props,
                            Style::new()
                                .width(Length::Fixed(r.w))
                                .height(Length::Fixed(r.h))
                                .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                        )
                        .unwrap();
                    if i == 1 {
                        plus = Some(node);
                    }
                }
                tree.set_host_surfaces(true);
                let mut screen = sumie::new(size, size).unwrap();
                tree.update(&screen, &Theme::DARK, Rect::new(0, 0, size, size));
                let bg = Color::rgb(38, 51, 65);
                screen.clear(bg).unwrap();
                tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, size, size))
                    .unwrap();
                let r = tree.rect(plus.unwrap()).unwrap();
                let centre = Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32);
                let inside = Point::new(centre.x - (6 * scale) as i32, centre.y);
                assert!(inside.x < clip as i32 && centre.x >= clip as i32);
                assert_eq!(
                    screen.pixel(centre.x, centre.y),
                    Some(bg),
                    "clipped pixels untouched at {scale}x"
                );
                tree.pointer(Pointer::Down(inside));
                tree.pointer(Pointer::Up(centre));
                assert!(
                    CLIP_HOST.0.lock().unwrap().is_empty(),
                    "offscreen release cancels"
                );
                tree.pointer(Pointer::Down(centre));
                tree.pointer(Pointer::Up(inside));
                assert!(
                    CLIP_HOST.0.lock().unwrap().is_empty(),
                    "offscreen press cannot activate"
                );
                tree.pointer(Pointer::Down(inside));
                tree.pointer(Pointer::Up(inside));
                assert_eq!(&*CLIP_HOST.0.lock().unwrap(), &[Action::ZoomIn]);
            }
        }

        #[test]
        fn modal_interrupt_cancels_orientation_capture_until_a_fresh_press() {
            static MODAL_HOST: Host = Host(Mutex::new(Vec::new()));
            static MODAL_WIDGET: OrientationBox = OrientationBox::new(&MODAL_HOST);
            MODAL_HOST.0.lock().unwrap().clear();
            let mut tree = Tree::<16>::new();
            let root = tree.column(None, Style::new()).unwrap();
            let surface = tree
                .surface(
                    Some(root),
                    17,
                    Style::new()
                        .width(Length::Fixed(200))
                        .height(Length::Fixed(200)),
                )
                .unwrap();
            let parent = tree
                .column(
                    Some(surface),
                    Style::new()
                        .width(Length::Fixed(130))
                        .height(Length::Fixed(130)),
                )
                .unwrap();
            let parts = Parts::new(4, 1, 130, A).unwrap();
            let mut nodes = [None; 8];
            for (i, part) in parts.as_slice().iter().enumerate() {
                let r = part.bounds();
                let style = Style::new()
                    .width(Length::Fixed(r.w))
                    .height(Length::Fixed(r.h))
                    .pin(Pin::TopLeft, r.x as i16, r.y as i16);
                nodes[i] = Some(
                    tree.custom(Some(parent), &MODAL_WIDGET, *part, style)
                        .unwrap(),
                );
            }
            let dialog = tree
                .dialog(
                    Some(root),
                    Style::new()
                        .width(Length::Fixed(80))
                        .height(Length::Fixed(80)),
                )
                .unwrap();
            tree.set_host_surfaces(true);
            let mut screen = sumie::new(200, 200).unwrap();
            tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 200, 200));
            tree.paint(&mut screen, &Theme::DARK).unwrap();
            tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, 200, 200))
                .unwrap();
            let body = tree.rect(nodes[0].unwrap()).unwrap();
            let geometry = A.geometry(130).unwrap();
            let axis = geometry
                .placed()
                .iter()
                .find(|p| p.axis == Axis::PosY)
                .unwrap();
            let at = Point::new(body.x + axis.centre[0], body.y + axis.centre[1]);
            tree.pointer(Pointer::Down(at));
            assert!(tree.captured().is_some(), "axis press captured");
            tree.open_dialog(dialog);
            tree.pointer(Pointer::Move(Point::new(at.x + 10, at.y)));
            tree.close_dialog(dialog);
            tree.pointer(Pointer::Up(at));
            assert!(
                MODAL_HOST.0.lock().unwrap().is_empty(),
                "modal interruption must not orbit or snap"
            );
            assert!(tree.captured().is_none());
            tree.pointer(Pointer::Down(at));
            tree.pointer(Pointer::Up(at));
            assert_eq!(
                &*MODAL_HOST.0.lock().unwrap(),
                &[Action::Select(Axis::PosY)],
                "fresh click still works"
            );
        }

        #[test]
        fn closing_dialog_cancels_captured_axis_before_reopening() {
            static CLOSE_HOST: Host = Host(Mutex::new(Vec::new()));
            static CLOSE_WIDGET: OrientationBox = OrientationBox::new(&CLOSE_HOST);
            CLOSE_HOST.0.lock().unwrap().clear();
            let mut tree = Tree::<16>::new();
            let root = tree.column(None, Style::new()).unwrap();
            let dialog = tree
                .dialog(
                    Some(root),
                    Style::new()
                        .width(Length::Fixed(160))
                        .height(Length::Fixed(160)),
                )
                .unwrap();
            let parent = tree
                .column(
                    Some(dialog),
                    Style::new()
                        .width(Length::Fixed(130))
                        .height(Length::Fixed(130)),
                )
                .unwrap();
            let parts = Parts::new(4, 1, 130, A).unwrap();
            let mut body = None;
            for part in parts.as_slice() {
                let r = part.bounds();
                let node = tree
                    .custom(
                        Some(parent),
                        &CLOSE_WIDGET,
                        *part,
                        Style::new()
                            .width(Length::Fixed(r.w))
                            .height(Length::Fixed(r.h))
                            .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                    )
                    .unwrap();
                if part.target() == Hit::Body {
                    body = Some(node);
                }
            }
            let mut screen = sumie::new(240, 240).unwrap();
            let bounds = Rect::new(0, 0, 240, 240);
            tree.open_dialog(dialog);
            tree.update(&screen, &Theme::DARK, bounds);
            tree.paint(&mut screen, &Theme::DARK).unwrap();
            let br = tree.rect(body.unwrap()).unwrap();
            let geometry = A.geometry(130).unwrap();
            let axis = geometry
                .placed()
                .iter()
                .find(|p| p.axis == Axis::PosY)
                .unwrap();
            let p = Point::new(br.x + axis.centre[0], br.y + axis.centre[1]);
            tree.pointer(Pointer::Down(p));
            assert!(tree.captured().is_some());
            tree.close_dialog(dialog);
            tree.pointer(Pointer::Move(Point::new(p.x + 10, p.y)));
            tree.open_dialog(dialog);
            tree.update(&screen, &Theme::DARK, bounds);
            tree.paint(&mut screen, &Theme::DARK).unwrap();
            tree.pointer(Pointer::Up(p));
            assert!(
                CLOSE_HOST.0.lock().unwrap().is_empty(),
                "closed dialog must not orbit or snap"
            );
            assert!(tree.captured().is_none());
            tree.pointer(Pointer::Down(p));
            tree.pointer(Pointer::Up(p));
            assert_eq!(
                &*CLOSE_HOST.0.lock().unwrap(),
                &[Action::Select(Axis::PosY)]
            );
        }

        #[test]
        fn hosted_axis_offscreen_release_cannot_select() {
            static EDGE_HOST: Host = Host(Mutex::new(Vec::new()));
            static EDGE_WIDGET: OrientationBox = OrientationBox::new(&EDGE_HOST);
            EDGE_HOST.0.lock().unwrap().clear();
            let mut tree = Tree::<16>::new();
            let root = tree
                .column(
                    None,
                    Style::new()
                        .width(Length::Fixed(200))
                        .height(Length::Fixed(200)),
                )
                .unwrap();
            let surface = tree
                .surface(
                    Some(root),
                    17,
                    Style::new()
                        .width(Length::Fixed(150))
                        .height(Length::Fixed(150))
                        .pin(Pin::TopLeft, 120, 0),
                )
                .unwrap();
            let parent = tree
                .column(
                    Some(surface),
                    Style::new()
                        .width(Length::Fixed(130))
                        .height(Length::Fixed(130))
                        .pin(Pin::TopLeft, -25, 0),
                )
                .unwrap();
            let parts = Parts::new(4, 1, 130, A).unwrap();
            let mut body = None;
            for part in parts.as_slice() {
                let r = part.bounds();
                let node = tree
                    .custom(
                        Some(parent),
                        &EDGE_WIDGET,
                        *part,
                        Style::new()
                            .width(Length::Fixed(r.w))
                            .height(Length::Fixed(r.h))
                            .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                    )
                    .unwrap();
                if part.target() == Hit::Body {
                    body = Some(node);
                }
            }
            tree.set_host_surfaces(true);
            let bounds = Rect::new(0, 0, 200, 200);
            let mut screen = sumie::new(200, 200).unwrap();
            tree.update(&screen, &Theme::DARK, bounds);
            tree.paint(&mut screen, &Theme::DARK).unwrap();
            let bg = Color::rgb(38, 51, 65);
            screen.fill_rect(bounds, 0, bg).unwrap();
            tree.paint_over(&mut screen, &Theme::DARK, 17, bounds)
                .unwrap();
            let br = tree.rect(body.unwrap()).unwrap();
            let g = A.geometry(130).unwrap();
            let axis = g.placed().iter().find(|p| p.axis == Axis::PosY).unwrap();
            let centre = Point::new(br.x + axis.centre[0], br.y + axis.centre[1]);
            let visible = Point::new(199, centre.y);
            let offscreen = Point::new(201, centre.y);
            assert_eq!(
                g.hit([visible.x - br.x, visible.y - br.y]),
                Hit::Axis(Axis::PosY)
            );
            assert_eq!(
                g.hit([offscreen.x - br.x, offscreen.y - br.y]),
                Hit::Axis(Axis::PosY)
            );
            assert_ne!(screen.pixel(visible.x, visible.y).unwrap(), bg);
            assert!(screen.pixel(offscreen.x, offscreen.y).is_none());
            tree.pointer(Pointer::Down(visible));
            assert!(tree.captured().is_some());
            tree.pointer(Pointer::Up(offscreen));
            assert!(
                EDGE_HOST.0.lock().unwrap().is_empty(),
                "offscreen release cannot select"
            );
            tree.pointer(Pointer::Down(offscreen));
            assert!(tree.captured().is_none(), "offscreen down cannot capture");
            tree.pointer(Pointer::Up(offscreen));
            tree.pointer(Pointer::Down(visible));
            tree.pointer(Pointer::Up(visible));
            assert_eq!(
                &*EDGE_HOST.0.lock().unwrap(),
                &[Action::Select(Axis::PosY)],
                "fresh visible click works"
            );
        }

        #[test]
        fn hosted_surface_clips_straddling_axis_paint_and_pointer_at_both_scales() {
            static CLIP_HOST: Host = Host(Mutex::new(Vec::new()));
            static CLIP_WIDGET: OrientationBox = OrientationBox::new(&CLIP_HOST);
            for scale in [1u32, 2] {
                CLIP_HOST.0.lock().unwrap().clear();
                let mut tree = Tree::<16>::new();
                let root = tree
                    .column(
                        None,
                        Style::new()
                            .width(Length::Fixed(300 * scale))
                            .height(Length::Fixed(260 * scale)),
                    )
                    .unwrap();
                let surface = tree
                    .surface(
                        Some(root),
                        17,
                        Style::new()
                            .width(Length::Fixed(100 * scale))
                            .height(Length::Fixed(200 * scale))
                            .pin(Pin::TopLeft, (120 * scale) as i16, (30 * scale) as i16),
                    )
                    .unwrap();
                let axis_x = A
                    .geometry(130 * scale)
                    .unwrap()
                    .placed()
                    .iter()
                    .find(|p| p.axis == Axis::PosY)
                    .unwrap()
                    .centre[0];
                let parent = tree
                    .column(
                        Some(surface),
                        Style::new()
                            .width(Length::Fixed(130 * scale))
                            .height(Length::Fixed(130 * scale))
                            .pin(Pin::TopLeft, -(axis_x as i16), 0),
                    )
                    .unwrap();
                let parts = Parts::new(4, 1, (130 * scale) as u16, A).unwrap();
                let mut body = None;
                for part in parts.as_slice() {
                    let r = part.bounds();
                    let node = tree
                        .custom(
                            Some(parent),
                            &CLIP_WIDGET,
                            *part,
                            Style::new()
                                .width(Length::Fixed(r.w))
                                .height(Length::Fixed(r.h))
                                .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                        )
                        .unwrap();
                    if part.target() == Hit::Body {
                        body = Some(node);
                    }
                }
                tree.set_host_surfaces(true);
                let bounds = Rect::new(0, 0, 300 * scale, 260 * scale);
                let mut screen = sumie::new(bounds.w, bounds.h).unwrap();
                tree.update(&screen, &Theme::DARK, bounds);
                tree.paint(&mut screen, &Theme::DARK).unwrap();
                let background = Color::rgb(38, 51, 65);
                screen.fill_rect(bounds, 0, background).unwrap();
                tree.paint_over(&mut screen, &Theme::DARK, 17, bounds)
                    .unwrap();
                let sr = tree.rect(surface).unwrap();
                let br = tree.rect(body.unwrap()).unwrap();
                let geometry = A.geometry(130 * scale).unwrap();
                let axis = geometry
                    .placed()
                    .iter()
                    .find(|p| p.axis == Axis::PosY)
                    .unwrap();
                let centre = Point::new(br.x + axis.centre[0], br.y + axis.centre[1]);
                assert_eq!(centre.x, sr.x, "axis straddles the hosted surface edge");
                let visible = Point::new(centre.x + (3 * scale) as i32, centre.y);
                let clipped = Point::new(centre.x - (3 * scale) as i32, centre.y);
                assert_ne!(
                    screen.pixel(visible.x, visible.y).unwrap(),
                    background,
                    "visible axis pixel painted at {scale}x"
                );
                assert_eq!(
                    screen.pixel(clipped.x, clipped.y).unwrap(),
                    background,
                    "outside surface stays unchanged at {scale}x"
                );
                tree.pointer(Pointer::Down(clipped));
                tree.pointer(Pointer::Up(clipped));
                assert!(
                    CLIP_HOST.0.lock().unwrap().is_empty(),
                    "clipped half cannot activate at {scale}x"
                );
                tree.pointer(Pointer::Down(visible));
                tree.pointer(Pointer::Up(visible));
                assert_eq!(
                    &*CLIP_HOST.0.lock().unwrap(),
                    &[Action::Select(Axis::PosY)],
                    "visible half activates matching axis at {scale}x"
                );
                // A surface without a host is ordinary tree content, not a
                // host clip: preserve the old non-hosted pointer behavior.
                CLIP_HOST.0.lock().unwrap().clear();
                tree.set_host_surfaces(false);
                tree.pointer(Pointer::Down(clipped));
                tree.pointer(Pointer::Up(clipped));
                assert_eq!(&*CLIP_HOST.0.lock().unwrap(), &[Action::Select(Axis::PosY)]);
            }
        }

        #[test]
        fn overlapping_axis_paint_matches_frontmost_pointer_intent() {
            const OVERLAP: Snapshot = Snapshot {
                basis: Basis {
                    right: [0.0, 0.0, 1.0],
                    up: [
                        core::f32::consts::FRAC_1_SQRT_2,
                        core::f32::consts::FRAC_1_SQRT_2,
                        0.0,
                    ],
                    back: [
                        core::f32::consts::FRAC_1_SQRT_2,
                        -core::f32::consts::FRAC_1_SQRT_2,
                        0.0,
                    ],
                },
                axes: 0x3f,
                zoom: true,
            };
            struct OverlapHost(Mutex<Vec<Action>>);
            impl Source for OverlapHost {
                fn snapshot(&self, id: u16, rev: u16) -> Option<Snapshot> {
                    (id == 4 && rev == 1).then_some(OVERLAP)
                }
                fn action(&self, _: u16, action: Action) {
                    self.0.lock().unwrap().push(action);
                }
            }
            static OVERLAP_HOST: OverlapHost = OverlapHost(Mutex::new(Vec::new()));
            static OVERLAP_WIDGET: OrientationBox = OrientationBox::new(&OVERLAP_HOST);
            for scale in [1u32, 2] {
                OVERLAP_HOST.0.lock().unwrap().clear();
                let size = 130 * scale;
                let mut tree = Tree::<12>::new();
                let root = tree.column(None, Style::new()).unwrap();
                let surface = tree
                    .surface(
                        Some(root),
                        17,
                        Style::new()
                            .width(Length::Fixed(size))
                            .height(Length::Fixed(size)),
                    )
                    .unwrap();
                let parent = tree
                    .column(
                        Some(surface),
                        Style::new()
                            .width(Length::Fixed(size))
                            .height(Length::Fixed(size)),
                    )
                    .unwrap();
                let parts = Parts::new(4, 1, size as u16, OVERLAP).unwrap();
                let mut body = None;
                for part in parts.as_slice() {
                    let r = part.bounds();
                    let node = tree
                        .custom(
                            Some(parent),
                            &OVERLAP_WIDGET,
                            *part,
                            Style::new()
                                .width(Length::Fixed(r.w))
                                .height(Length::Fixed(r.h))
                                .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                        )
                        .unwrap();
                    if part.target() == Hit::Body {
                        body = Some(node);
                    }
                }
                tree.set_host_surfaces(true);
                let bounds = Rect::new(0, 0, size, size);
                let mut screen = sumie::new(size, size).unwrap();
                tree.update(&screen, &Theme::DARK, bounds);
                tree.paint(&mut screen, &Theme::DARK).unwrap();
                let background = Color::rgb(38, 51, 65);
                screen.fill_rect(bounds, 0, background).unwrap();
                tree.paint_over(&mut screen, &Theme::DARK, 17, bounds)
                    .unwrap();
                let geometry = OVERLAP.geometry(size).unwrap();
                let front = geometry
                    .placed()
                    .iter()
                    .find(|p| p.axis == Axis::PosX)
                    .unwrap();
                let back = geometry
                    .placed()
                    .iter()
                    .find(|p| p.axis == Axis::PosY)
                    .unwrap();
                assert_eq!(front.centre, back.centre);
                assert!(front.depth > back.depth);
                let br = tree.rect(body.unwrap()).unwrap();
                let at = Point::new(
                    br.x + front.centre[0] + (8 * scale) as i32,
                    br.y + front.centre[1] + (8 * scale) as i32,
                );
                assert_eq!(
                    geometry.hit([at.x - br.x, at.y - br.y]),
                    Hit::Axis(Axis::PosX)
                );
                assert_ne!(Theme::DARK.colors.danger, Theme::DARK.colors.success);
                assert_eq!(
                    screen.pixel(at.x, at.y).unwrap(),
                    Theme::DARK.colors.danger,
                    "front red axis painted over green at {scale}x"
                );
                tree.pointer(Pointer::Down(at));
                tree.pointer(Pointer::Up(at));
                assert_eq!(
                    &*OVERLAP_HOST.0.lock().unwrap(),
                    &[Action::Select(Axis::PosX)]
                );
            }
        }

        #[test]
        fn clipped_axis_hover_and_capture_partial_frames_equal_full_frames() {
            const COINCIDENT: Snapshot = Snapshot {
                basis: Basis {
                    right: [0.0, 0.0, 1.0],
                    up: [
                        core::f32::consts::FRAC_1_SQRT_2,
                        core::f32::consts::FRAC_1_SQRT_2,
                        0.0,
                    ],
                    back: [
                        core::f32::consts::FRAC_1_SQRT_2,
                        -core::f32::consts::FRAC_1_SQRT_2,
                        0.0,
                    ],
                },
                axes: 0x3f,
                zoom: true,
            };
            struct Fixtures;
            impl Source for Fixtures {
                fn snapshot(&self, id: u16, revision: u16) -> Option<Snapshot> {
                    if id != 4 {
                        return None;
                    }
                    match revision {
                        1 => Some(A),
                        2 => Some(COINCIDENT),
                        _ => None,
                    }
                }
                fn action(&self, _: u16, _: Action) {}
            }
            static SOURCE: Fixtures = Fixtures;
            static GIZMO: OrientationBox = OrientationBox::new(&SOURCE);
            let bg = Color::rgb(38, 51, 65);
            for size in [64u32, 130, 260] {
                for (revision, snapshot, target) in
                    [(1, A, Axis::PosY), (2, COINCIDENT, Axis::PosX)]
                {
                    let g = snapshot.geometry(size).unwrap();
                    let front = g.placed().iter().find(|p| p.axis == target).unwrap();
                    if revision == 2 {
                        let back = g.placed().iter().find(|p| p.axis == Axis::PosY).unwrap();
                        assert_eq!(front.centre, back.centre);
                        assert!(front.depth > back.depth);
                    }
                    let clip = (front.centre[0] + (front.radius / 2) as i32) as u32;
                    let at = Point::new(clip as i32 - 1, front.centre[1]);
                    assert_eq!(g.hit([at.x, at.y]), Hit::Axis(target));
                    let bounds = Rect::new(0, 0, size, size);
                    let mut tree = Tree::<12>::new();
                    let root = tree.column(None, Style::new()).unwrap();
                    let surface = tree
                        .surface(
                            Some(root),
                            17,
                            Style::new()
                                .width(Length::Fixed(clip))
                                .height(Length::Fixed(size)),
                        )
                        .unwrap();
                    let parent = tree
                        .column(
                            Some(surface),
                            Style::new()
                                .width(Length::Fixed(size))
                                .height(Length::Fixed(size)),
                        )
                        .unwrap();
                    let mut target_node = None;
                    for part in Parts::new(4, revision, size as u16, snapshot)
                        .unwrap()
                        .as_slice()
                    {
                        let r = part.bounds();
                        let node = tree
                            .custom(
                                Some(parent),
                                &GIZMO,
                                *part,
                                Style::new()
                                    .width(Length::Fixed(r.w))
                                    .height(Length::Fixed(r.h))
                                    .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                            )
                            .unwrap();
                        if part.target() == Hit::Axis(target) {
                            target_node = Some(node);
                        }
                    }
                    let target_node = target_node.unwrap();
                    tree.set_host_surfaces(true);
                    let mut incremental = sumie::new(size, size).unwrap();
                    tree.update(&incremental, &Theme::DARK, bounds);
                    tree.paint(&mut incremental, &Theme::DARK).unwrap();
                    incremental.clear(bg).unwrap();
                    tree.paint_over(&mut incremental, &Theme::DARK, 17, bounds)
                        .unwrap();
                    let _ = tree.take_damage();
                    let before_hover: Vec<_> = (0..size)
                        .flat_map(|y| {
                            let screen = &incremental;
                            (0..size).map(move |x| screen.pixel(x as i32, y as i32))
                        })
                        .collect();
                    for (step, event) in [
                        Pointer::Move(at),
                        Pointer::Down(at),
                        Pointer::Move(Point::new(clip as i32 + 1, at.y)),
                        Pointer::Up(Point::new(clip as i32 + 1, at.y)),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        tree.pointer(event);
                        if step == 0 {
                            let slot = tree.slot(target_node).unwrap();
                            assert!(tree.nodes[slot].hovered(), "target must really be hovered");
                        } else if step == 1 {
                            assert_eq!(tree.captured(), Some(target_node));
                        } else if step == 3 {
                            assert_eq!(tree.captured(), None);
                        }
                        if let Some(damage) = tree.take_damage() {
                            let damage = damage.intersect(&bounds);
                            incremental.fill_rect(damage, 0, bg).unwrap();
                            tree.paint_over(&mut incremental, &Theme::DARK, 17, damage)
                                .unwrap();
                        } else {
                            assert_ne!(step, 0, "initial hover must cause damage");
                        }
                        let mut full = sumie::new(size, size).unwrap();
                        full.clear(bg).unwrap();
                        tree.paint_over(&mut full, &Theme::DARK, 17, bounds)
                            .unwrap();
                        if step == 0 {
                            assert!(
                                (0..size).any(|y| (0..size).any(|x| {
                                    before_hover[(y * size + x) as usize]
                                        != full.pixel(x as i32, y as i32)
                                })),
                                "hover must actually change pixels"
                            );
                        }
                        for y in 0..size {
                            for x in 0..size {
                                assert_eq!(
                                    incremental.pixel(x as i32, y as i32),
                                    full.pixel(x as i32, y as i32),
                                    "size {size}, revision {revision}, step {step}, pixel {x},{y}"
                                );
                            }
                        }
                    }
                }
            }
        }

        #[test]
        fn orientation_renders_at_double_scale() {
            let mut tree = Tree::<24>::new();
            let root = tree.column(None, Style::new()).unwrap();
            let surface = tree
                .surface(
                    Some(root),
                    17,
                    Style::new()
                        .width(Length::Fixed(500))
                        .height(Length::Fixed(500)),
                )
                .unwrap();
            let parent = tree
                .column(
                    Some(surface),
                    Style::new()
                        .width(Length::Fixed(260))
                        .height(Length::Fixed(464)),
                )
                .unwrap();
            let parts = Parts::new(4, 1, 260, A).unwrap();
            let mut body = None;
            for part in parts.as_slice() {
                let r = part.bounds();
                let style = Style::new()
                    .width(Length::Fixed(r.w))
                    .height(Length::Fixed(r.h))
                    .pin(Pin::TopLeft, r.x as i16, r.y as i16);
                let node = tree.custom(Some(parent), &WIDGET, *part, style).unwrap();
                if part.target() == Hit::Body {
                    body = Some(node);
                }
            }
            for part in parts.buttons().as_slice() {
                let r = part.bounds;
                let style = Style::new()
                    .width(Length::Fixed(r.w))
                    .height(Length::Fixed(r.h))
                    .pin(Pin::TopLeft, r.x as i16, r.y as i16);
                tree.custom(Some(parent), &TILT, part.props, style).unwrap();
            }
            tree.set_host_surfaces(true);
            let mut screen = sumie::new(500, 500).unwrap();
            tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 500, 500));
            assert_eq!(tree.rect(body.unwrap()).unwrap().w, 260);
            tree.paint(&mut screen, &Theme::DARK).unwrap();
            screen
                .fill_rect(Rect::new(0, 0, 500, 500), 0, Color::rgb(38, 51, 65))
                .unwrap();
            tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, 500, 500))
                .unwrap();
            let rect = tree.rect(body.unwrap()).unwrap();
            let g = A.geometry(260).unwrap();
            let y = g.placed().iter().find(|p| p.axis == Axis::PosY).unwrap();
            assert_eq!(
                screen
                    .pixel(rect.x + y.centre[0] + 14, rect.y + y.centre[1] + 14)
                    .unwrap(),
                Theme::DARK.colors.success,
                "2x positive Y is actually painted"
            );
            if let Some(path) = std::env::var_os("FUSUMA_ORIENTATION_2X_RGBA") {
                let mut rgba = Vec::with_capacity(500 * 500 * 4);
                for y in 0..500 {
                    for x in 0..500 {
                        let c = screen.pixel(x, y).unwrap();
                        rgba.extend_from_slice(&[c.r, c.g, c.b, c.a]);
                    }
                }
                std::fs::write(path, rgba).unwrap();
            }
        }

        #[test]
        fn surface_children_receive_click_cancel_keyboard_and_share_snapshot_hit_bounds() {
            HOST.0.lock().unwrap().clear();
            let mut tree = Tree::<20>::new();
            let root = tree.column(None, Style::new()).unwrap();
            let surface = tree
                .surface(
                    Some(root),
                    17,
                    Style::new()
                        .width(Length::Fixed(260))
                        .height(Length::Fixed(260)),
                )
                .unwrap();
            let parent = tree
                .column(
                    Some(surface),
                    Style::new()
                        .width(Length::Fixed(130))
                        .height(Length::Fixed(232)),
                )
                .unwrap();
            let parts = Parts::new(4, 1, 130, A).unwrap();
            let mut nodes = [None; 8];
            for (i, part) in parts.as_slice().iter().enumerate() {
                let r = part.bounds();
                let style = Style::new()
                    .width(Length::Fixed(r.w))
                    .height(Length::Fixed(r.h))
                    .pin(Pin::TopLeft, r.x as i16, r.y as i16);
                nodes[i] = Some(tree.custom(Some(parent), &WIDGET, *part, style).unwrap());
            }
            let mut buttons = [None; 6];
            for (i, part) in parts.buttons().as_slice().iter().enumerate() {
                let r = part.bounds;
                let style = Style::new()
                    .width(Length::Fixed(r.w))
                    .height(Length::Fixed(r.h))
                    .pin(Pin::TopLeft, r.x as i16, r.y as i16);
                buttons[i] = Some(tree.custom(Some(parent), &TILT, part.props, style).unwrap());
            }
            tree.set_host_surfaces(true);
            let mut screen = sumie::new(260, 260).unwrap();
            tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 260, 260));
            tree.paint(&mut screen, &Theme::DARK).unwrap();
            screen
                .fill_rect(Rect::new(0, 0, 260, 260), 0, Color::rgb(38, 51, 65))
                .unwrap();
            tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, 260, 260))
                .unwrap();
            if let Some(path) = std::env::var_os("FUSUMA_ORIENTATION_RGBA") {
                let mut rgba = Vec::with_capacity(260 * 260 * 4);
                for y in 0..260 {
                    for x in 0..260 {
                        let c = screen.pixel(x, y).unwrap();
                        rgba.extend_from_slice(&[c.r, c.g, c.b, c.a]);
                    }
                }
                std::fs::write(path, rgba).unwrap();
            }
            for (index, vertical) in [(4, false), (5, true)] {
                let button = tree.rect(buttons[index].unwrap()).unwrap();
                let x = button.x + button.w as i32 / 2;
                let y = button.y + button.h as i32 / 2;
                let colors = Theme::DARK.colors;
                assert_eq!(screen.pixel(x + 4, y), Some(colors.text), "horizontal bar");
                assert_eq!(
                    screen.pixel(x, y - 4),
                    Some(if vertical {
                        colors.text
                    } else {
                        colors.surface
                    }),
                    "only zoom in has a vertical bar"
                );
                assert_eq!(screen.pixel(x + 4, y - 4), Some(colors.surface));
            }
            let body = tree.rect(nodes[0].unwrap()).unwrap();
            let geometry = A.geometry(130).unwrap();
            let pos_y = geometry
                .placed()
                .iter()
                .find(|p| p.axis == Axis::PosY)
                .unwrap();
            let p = Point::new(body.x + pos_y.centre[0], body.y + pos_y.centre[1]);
            assert_eq!(
                screen.pixel(p.x + 7, p.y + 7).unwrap(),
                Theme::DARK.colors.success,
                "1x positive Y is actually painted"
            );
            assert_eq!(
                tree.semantic(nodes[2].unwrap()).unwrap().name,
                "View positive Y"
            );
            tree.pointer(Pointer::Down(p));
            tree.pointer(Pointer::Up(p));
            assert_eq!(&*HOST.0.lock().unwrap(), &[Action::Select(Axis::PosY)]);
            tree.pointer(Pointer::Down(p));
            tree.pointer(Pointer::Leave);
            tree.pointer(Pointer::Up(p));
            assert_eq!(&*HOST.0.lock().unwrap(), &[Action::Select(Axis::PosY)]);
            // An up without a preceding move still delivers its final drag delta while inside.
            tree.pointer(Pointer::Down(p));
            tree.pointer(Pointer::Up(Point::new(p.x + 5, p.y)));
            assert_eq!(
                &*HOST.0.lock().unwrap(),
                &[Action::Select(Axis::PosY), Action::Drag { dx: 5, dy: 0 }]
            );
            // Capture continues outside the child; leaving the window then cancels the gesture.
            tree.pointer(Pointer::Down(p));
            tree.pointer(Pointer::Move(Point::new(p.x + 30, p.y)));
            tree.pointer(Pointer::Leave);
            assert_eq!(
                &*HOST.0.lock().unwrap(),
                &[
                    Action::Select(Axis::PosY),
                    Action::Drag { dx: 5, dy: 0 },
                    Action::Drag { dx: 30, dy: 0 }
                ]
            );
            // Every semantic axis remains keyboard-activatable even if it is behind another ball.
            assert_eq!(
                tree.assist(crate::Assist::Click(nodes[1].unwrap())),
                crate::Assisted::Done
            );
            assert_eq!(
                &*HOST.0.lock().unwrap(),
                &[
                    Action::Select(Axis::PosY),
                    Action::Drag { dx: 5, dy: 0 },
                    Action::Drag { dx: 30, dy: 0 },
                    Action::Select(Axis::PosX)
                ]
            );
            // Every signed axis, Home, and every orbit direction is available without a pointer.
            HOST.0.lock().unwrap().clear();
            for node in nodes.iter().skip(1) {
                assert_eq!(
                    tree.assist(crate::Assist::Click(node.unwrap())),
                    crate::Assisted::Done
                );
            }
            assert_eq!(
                &*HOST.0.lock().unwrap(),
                &[
                    Action::Select(Axis::PosX),
                    Action::Select(Axis::PosY),
                    Action::Select(Axis::PosZ),
                    Action::Select(Axis::NegX),
                    Action::Select(Axis::NegY),
                    Action::Select(Axis::NegZ),
                    Action::Home,
                ]
            );
            HOST.0.lock().unwrap().clear();
            for (i, label) in [
                "Orbit camera left",
                "Orbit camera right",
                "Tilt camera up",
                "Tilt camera down",
                "Zoom out",
                "Zoom in",
            ]
            .iter()
            .enumerate()
            {
                assert_eq!(tree.semantic(buttons[i].unwrap()).unwrap().name, *label);
                assert_eq!(
                    tree.assist(crate::Assist::Click(buttons[i].unwrap())),
                    crate::Assisted::Done
                );
            }
            assert_eq!(
                &*HOST.0.lock().unwrap(),
                &[
                    Action::Drag { dx: -5, dy: 0 },
                    Action::Drag { dx: 5, dy: 0 },
                    Action::Drag { dx: 0, dy: -5 },
                    Action::Drag { dx: 0, dy: 5 },
                    Action::ZoomOut,
                    Action::ZoomIn,
                ]
            );
            // Publishing a new immutable revision repositions the same semantic nodes before input.
            let updated = Parts::new(4, 2, 130, B).unwrap();
            for (i, part) in updated.as_slice().iter().enumerate() {
                let r = part.bounds();
                let node = nodes[i].unwrap();
                tree.set_custom_props(node, &WIDGET, *part);
                tree.set_style(
                    node,
                    Style::new()
                        .width(Length::Fixed(r.w))
                        .height(Length::Fixed(r.h))
                        .pin(Pin::TopLeft, r.x as i16, r.y as i16),
                );
            }
            tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 260, 260));
            let new_y = B
                .geometry(130)
                .unwrap()
                .placed()
                .iter()
                .find(|p| p.axis == Axis::PosY)
                .unwrap()
                .centre;
            let p = Point::new(body.x + new_y[0], body.y + new_y[1]);
            tree.pointer(Pointer::Down(p));
            tree.pointer(Pointer::Up(p));
            assert_eq!(
                HOST.0.lock().unwrap().last(),
                Some(&Action::Select(Axis::PosY))
            );
            // The surface has a real child and therefore an over layer, not a host-only hook.
            assert!(
                tree.layers()
                    .overs()
                    .any(|layer| layer.kind == crate::LayerKind::Over(17))
            );
            tree.paint(&mut screen, &Theme::DARK).unwrap();
            tree.paint_over(&mut screen, &Theme::DARK, 17, Rect::new(0, 0, 260, 260))
                .unwrap();
        }
    }
}
