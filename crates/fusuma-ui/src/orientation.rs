//! Geometry for a viewport orientation control, independent of the host camera and renderer.
//!
//! Coordinates are local to the square, with screen y increasing downwards. The supplied basis
//! defines the host's world convention; positive depth is towards the viewer. This is an orbit
//! orientation control, not an object transform gizmo. The caller supplies and updates its camera.
//!
//! Design and proportions adapted from `dodai-core/src/orientation.rs` in Dodai UI
//! (commit d851262832c1ec6e399fcbf0f13cb565604d93e3), Copyright (c) 2025 Sorin Albu-Irimies,
//! MIT licensed; see `crates/fusuma-ui/third-party/dodai-ui-LICENSE`.

/// Signed world axis to show in the orientation control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Positive X.
    PosX,
    /// Positive Y.
    PosY,
    /// Positive Z.
    PosZ,
    /// Negative X.
    NegX,
    /// Negative Y.
    NegY,
    /// Negative Z.
    NegZ,
}

impl Axis {
    /// All six directions, in stable tie-break order.
    pub const ALL: [Self; 6] = [
        Self::PosX,
        Self::PosY,
        Self::PosZ,
        Self::NegX,
        Self::NegY,
        Self::NegZ,
    ];

    const fn direction(self) -> [f32; 3] {
        match self {
            Self::PosX => [1.0, 0.0, 0.0],
            Self::PosY => [0.0, 1.0, 0.0],
            Self::PosZ => [0.0, 0.0, 1.0],
            Self::NegX => [-1.0, 0.0, 0.0],
            Self::NegY => [0.0, -1.0, 0.0],
            Self::NegZ => [0.0, 0.0, -1.0],
        }
    }

    const fn positive(self) -> bool {
        matches!(self, Self::PosX | Self::PosY | Self::PosZ)
    }
}

/// Camera screen-right, screen-up and scene-to-viewer vectors in the host's world coordinates.
/// The host is responsible for a valid orthonormal basis; non-finite components are rejected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basis {
    /// Screen-right in world coordinates.
    pub right: [f32; 3],
    /// Screen-up in world coordinates.
    pub up: [f32; 3],
    /// Scene-to-viewer in world coordinates.
    pub back: [f32; 3],
}

/// One axis ball, sorted from back to front for painting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The world direction.
    pub axis: Axis,
    /// Ball centre in local coordinates.
    pub centre: [f32; 2],
    /// Positive means towards the viewer.
    pub depth: f32,
    /// Ball hit radius in pixels.
    pub radius: f32,
}

/// Result of a hit test in the control's local coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// An axis ball; the application decides how to change the view.
    Axis(Axis),
    /// The home control.
    Home,
    /// Empty area of the orientation circle, available for dragging.
    Body,
    /// Outside the interactive shapes.
    Outside,
}

/// Placed orientation axes and home control, without allocation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    size: f32,
    items: [Placed; 6],
    count: usize,
}

impl Geometry {
    /// Projects at most six axes. Returns `None` for a nonpositive/non-finite size, a
    /// non-finite basis, or more than six axes. The caller owns camera normalization.
    #[must_use]
    pub fn new(size: f32, basis: Basis, axes: impl AsRef<[Axis]>) -> Option<Self> {
        let axes = axes.as_ref();
        if !size.is_finite()
            || size <= 0.0
            || axes.len() > 6
            || basis
                .right
                .iter()
                .chain(&basis.up)
                .chain(&basis.back)
                .any(|x| !x.is_finite())
        {
            return None;
        }
        let blank = Placed {
            axis: Axis::PosX,
            centre: [0.0; 2],
            depth: 0.0,
            radius: 0.0,
        };
        let mut result = Self {
            size,
            items: [blank; 6],
            count: 0,
        };
        let c = size * 0.5;
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for &axis in axes {
            let d = axis.direction();
            let item = Placed {
                axis,
                centre: [
                    c + dot(d, basis.right) * size * 0.29,
                    c - dot(d, basis.up) * size * 0.29,
                ],
                depth: dot(d, basis.back),
                radius: size * if axis.positive() { 0.1 } else { 0.07 },
            };
            if !item.centre[0].is_finite() || !item.centre[1].is_finite() || !item.depth.is_finite()
            {
                return None;
            }
            // Stable insertion sort: at equal depth later axes paint and hit on top.
            let mut i = result.count;
            while i > 0 && result.items[i - 1].depth > item.depth {
                result.items[i] = result.items[i - 1];
                i -= 1;
            }
            result.items[i] = item;
            result.count += 1;
        }
        Some(result)
    }

    /// Axes sorted in back-to-front paint order.
    #[must_use]
    pub fn placed(&self) -> &[Placed] {
        &self.items[..self.count]
    }

    /// Home button centre, on the top-left diagonal of the control circle.
    #[must_use]
    pub fn home_centre(&self) -> [f32; 2] {
        let centre = self.size * 0.5;
        let at = centre - centre * core::f32::consts::FRAC_1_SQRT_2;
        [at, at]
    }

    /// Hit home first, then the frontmost ball, then the body circle.
    #[must_use]
    pub fn hit(&self, point: [f32; 2]) -> Hit {
        // Match a half-open widget rectangle even if a malformed basis places an axis outside it.
        if !point[0].is_finite()
            || !point[1].is_finite()
            || point[0] < 0.0
            || point[1] < 0.0
            || point[0] >= self.size
            || point[1] >= self.size
        {
            return Hit::Outside;
        }
        if within(point, self.home_centre(), self.size * 0.115) {
            return Hit::Home;
        }
        for item in self.placed().iter().rev() {
            if within(point, item.centre, item.radius) {
                return Hit::Axis(item.axis);
            }
        }
        let c = self.size * 0.5;
        if within(point, [c, c], c) {
            Hit::Body
        } else {
            Hit::Outside
        }
    }
}

/// An axis projected into the integer coordinates used by the native canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelAxis {
    /// Which axis the ball represents.
    pub axis: Axis,
    /// Ball centre in local pixels.
    pub centre: [i32; 2],
    /// Ball radius in pixels, shared by paint and hit testing.
    pub radius: u32,
    /// Depth, with larger values towards the viewer.
    pub depth: f32,
}

/// Integer projection for a native control. Use one snapshot for both painting and hit testing;
/// recompute it only when the host changes the basis, axes or control size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelGeometry {
    size: u32,
    home: [i32; 2],
    home_radius: u32,
    items: [PixelAxis; 6],
    count: usize,
}

impl PixelGeometry {
    /// Project and round the same ball centres and radii used for both paint and hit testing.
    #[must_use]
    pub fn new(size: u32, basis: Basis, axes: impl AsRef<[Axis]>) -> Option<Self> {
        if size == 0 || size > i32::MAX as u32 {
            return None;
        }
        let geometry = Geometry::new(size as f32, basis, axes)?;
        let blank = PixelAxis {
            axis: Axis::PosX,
            centre: [0; 2],
            radius: 0,
            depth: 0.0,
        };
        let home = geometry.home_centre();
        let mut result = Self {
            size,
            home: [round_pixel(home[0]), round_pixel(home[1])],
            home_radius: ((size as f32 * 0.115 + 0.5) as u32).max(1),
            items: [blank; 6],
            count: geometry.count,
        };
        for (to, from) in result.items.iter_mut().zip(geometry.placed()) {
            *to = PixelAxis {
                axis: from.axis,
                centre: [round_pixel(from.centre[0]), round_pixel(from.centre[1])],
                radius: ((from.radius + 0.5) as u32).max(1),
                depth: from.depth,
            };
        }
        Some(result)
    }

    /// Side of the square this projection belongs to.
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// Balls in back-to-front drawing order.
    #[must_use]
    pub fn placed(&self) -> &[PixelAxis] {
        &self.items[..self.count]
    }

    /// Centre of the home circle.
    #[must_use]
    pub const fn home_centre(&self) -> [i32; 2] {
        self.home
    }

    /// Radius of the home circle.
    #[must_use]
    pub const fn home_radius(&self) -> u32 {
        self.home_radius
    }

    /// Centre of the background circle.
    #[must_use]
    pub fn body_centre(&self) -> [i32; 2] {
        let c = round_pixel(self.size as f32 * 0.5);
        [c, c]
    }

    /// Radius of the background circle.
    #[must_use]
    pub fn body_radius(&self) -> u32 {
        ((self.size as f32 * 0.5 + 0.5) as u32).max(1)
    }

    /// Hit home first, then the frontmost ball, then the body, using the exact painted centres and radii.
    #[must_use]
    pub fn hit(&self, point: [i32; 2]) -> Hit {
        if point[0] < 0
            || point[1] < 0
            || point[0] as u32 >= self.size
            || point[1] as u32 >= self.size
        {
            return Hit::Outside;
        }
        if pixel_within(point, self.home, self.home_radius) {
            return Hit::Home;
        }
        for item in self.placed().iter().rev() {
            if pixel_within(point, item.centre, item.radius) {
                return Hit::Axis(item.axis);
            }
        }
        if pixel_within(point, self.body_centre(), self.body_radius()) {
            Hit::Body
        } else {
            Hit::Outside
        }
    }
}

fn round_pixel(n: f32) -> i32 {
    if n < 0.0 {
        (n - 0.5) as i32
    } else {
        (n + 0.5) as i32
    }
}

fn pixel_within(p: [i32; 2], centre: [i32; 2], radius: u32) -> bool {
    let x = i128::from(p[0]) - i128::from(centre[0]);
    let y = i128::from(p[1]) - i128::from(centre[1]);
    let r = i128::from(radius);
    x * x + y * y <= r * r
}

/// Result of an orientation-control interaction. The host owns the camera and applies changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A signed axis was clicked without dragging.
    Select(Axis),
    /// Home was clicked without dragging.
    Home,
    /// A host-enabled zoom-in button was activated.
    ZoomIn,
    /// A host-enabled zoom-out button was activated.
    ZoomOut,
    /// A captured pointer moved after crossing the drag threshold, in local pixels.
    Drag {
        /// Horizontal movement since the preceding pointer event.
        dx: i64,
        /// Vertical movement since the preceding pointer event.
        dy: i64,
    },
}

/// Pointer capture and click-versus-drag state. One pointer owns a gesture until release or cancel.
///
/// Movement is measured as the sum of segment lengths, not distance from the press, matching the
/// Dodai click-or-drag behavior. Segment lengths use unsigned Q16 pixels rounded down; a click is
/// permitted at exactly four pixels of travel. Only movement after the threshold is emitted,
/// including the event that crosses it. Applications decide how those deltas change their camera.
///
/// Fusuma's public `Pointer` is currently a single stream without native pointer IDs. A host
/// using it must assign one stable synthetic ID per gesture and call [`Self::cancel_all`] on
/// `Leave`, modal interruption, or capture loss. IDs here do not imply multi-touch support in a
/// host. An outside `Up` ends capture without activating a target or emitting a final delta.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Interaction {
    pub(crate) press: Option<Press>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Press {
    pub(crate) pointer: u64,
    pub(crate) target: Hit,
    pub(crate) last: [i32; 2],
    pub(crate) travelled_q16: u64,
}

impl Interaction {
    /// Currently captured pointer, if any.
    #[must_use]
    pub fn owner(&self) -> Option<u64> {
        self.press.map(|press| press.pointer)
    }

    /// Cancel any active gesture, such as on window leave or modal opening.
    pub fn cancel_all(&mut self) {
        self.press = None;
    }

    /// Capture `pointer` if no other gesture is active and the press is on an interactive shape.
    /// The caller assigns pointer IDs consistently, including for a single-pointer platform.
    #[must_use]
    pub fn press(&mut self, pointer: u64, point: [i32; 2], geometry: &Geometry) -> bool {
        self.press_hit(
            pointer,
            point,
            geometry.hit([point[0] as f32, point[1] as f32]),
        )
    }

    /// Capture using the same integer geometry as a native canvas.
    #[must_use]
    pub fn press_pixel(&mut self, pointer: u64, point: [i32; 2], geometry: &PixelGeometry) -> bool {
        self.press_hit(pointer, point, geometry.hit(point))
    }

    fn press_hit(&mut self, pointer: u64, point: [i32; 2], target: Hit) -> bool {
        if self.press.is_some() || target == Hit::Outside {
            return false;
        }
        self.press = Some(Press {
            pointer,
            target,
            last: point,
            travelled_q16: 0,
        });
        true
    }

    /// Advance the captured pointer, even outside the widget. Other pointer IDs are ignored.
    pub fn move_to(&mut self, pointer: u64, point: [i32; 2]) -> Option<Action> {
        let press = self
            .press
            .as_mut()
            .filter(|press| press.pointer == pointer)?;
        let dx = i64::from(point[0]) - i64::from(press.last[0]);
        let dy = i64::from(point[1]) - i64::from(press.last[1]);
        press.last = point;
        // Once dragging, the threshold state is permanent: no more square roots are needed.
        if press.travelled_q16 <= (4 << 16) && (dx != 0 || dy != 0) {
            // Differences of i32 coordinates fit i64. u128 holds both squares shifted to Q32.
            let x = dx.unsigned_abs() as u128;
            let y = dy.unsigned_abs() as u128;
            let segment_q16 = ((x * x + y * y) << 32).isqrt() as u64;
            press.travelled_q16 = press.travelled_q16.saturating_add(segment_q16);
        }
        (press.travelled_q16 > (4 << 16)).then_some(Action::Drag { dx, dy })
    }

    /// Release the owning pointer. `inside` is supplied by the host's captured up event.
    /// An inside release emits a nonzero final drag delta, so a coalesced move is not lost.
    /// Outside releases suppress actions entirely: a tree `Leave` supplies no usable position.
    /// A click requires the release to hit the same target in the current geometry. This is
    /// stricter than GPUI's root-wide mouse-up handler and avoids activating another axis.
    /// The final-delta policy also extends GPUI, which emits movement only on move events.
    pub fn release(
        &mut self,
        pointer: u64,
        point: [i32; 2],
        inside: bool,
        geometry: &Geometry,
    ) -> Option<Action> {
        self.release_hit(
            pointer,
            point,
            inside,
            geometry.hit([point[0] as f32, point[1] as f32]),
        )
    }

    /// Release against the same integer geometry as a native canvas.
    pub fn release_pixel(
        &mut self,
        pointer: u64,
        point: [i32; 2],
        inside: bool,
        geometry: &PixelGeometry,
    ) -> Option<Action> {
        self.release_hit(pointer, point, inside, geometry.hit(point))
    }

    fn release_hit(
        &mut self,
        pointer: u64,
        point: [i32; 2],
        inside: bool,
        target: Hit,
    ) -> Option<Action> {
        if self
            .press
            .as_ref()
            .is_none_or(|press| press.pointer != pointer)
        {
            return None;
        }
        if !inside {
            self.press = None;
            return None;
        }
        let final_delta = self.move_to(pointer, point);
        let press = self.press.take()?;
        if press.travelled_q16 > (4 << 16) {
            return final_delta.filter(
                |action| matches!(action, Action::Drag { dx, dy } if *dx != 0 || *dy != 0),
            );
        }
        if target != press.target {
            return None;
        }
        match press.target {
            Hit::Axis(axis) => Some(Action::Select(axis)),
            Hit::Home => Some(Action::Home),
            Hit::Body | Hit::Outside => None,
        }
    }

    /// Cancel only the owning pointer, without activating anything.
    pub fn cancel(&mut self, pointer: u64) {
        if self
            .press
            .as_ref()
            .is_some_and(|press| press.pointer == pointer)
        {
            self.press = None;
        }
    }
}

// Normalized distances avoid squaring huge pixel coordinates. Nonfinite points never hit.
fn within(point: [f32; 2], centre: [f32; 2], radius: f32) -> bool {
    if !point[0].is_finite() || !point[1].is_finite() || radius <= 0.0 {
        return false;
    }
    let x = (point[0] - centre[0]) / radius;
    let y = (point[1] - centre[1]) / radius;
    x * x + y * y <= 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRONT_X: Basis = Basis {
        right: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
        back: [1.0, 0.0, 0.0],
    };

    // Dodai's static spec fixes Z-up yaw=0/pitch=0 at side 130. Its default
    // omits -Z; Fusuma supports all six and lets the host choose the subset.
    #[test]
    fn dodai_static_five_axis_projection_and_depth_are_preserved() {
        let basis = Basis {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            back: [0.0, -1.0, 0.0],
        };
        let axes = [Axis::PosX, Axis::PosY, Axis::PosZ, Axis::NegX, Axis::NegY];
        let g = Geometry::new(130.0, basis, axes).unwrap();
        let expected = [
            (Axis::PosY, [65.0, 65.0], -1.0, 13.0),
            (Axis::PosX, [102.7, 65.0], 0.0, 13.0),
            (Axis::PosZ, [65.0, 27.3], 0.0, 13.0),
            (Axis::NegX, [27.3, 65.0], 0.0, 9.1),
            (Axis::NegY, [65.0, 65.0], 1.0, 9.1),
        ];
        for (placed, (axis, centre, depth, radius)) in g.placed().iter().zip(expected) {
            assert_eq!(placed.axis, axis);
            for (actual, expected) in placed.centre.into_iter().zip(centre) {
                assert!((actual - expected).abs() < 0.001);
            }
            assert!((placed.depth - depth).abs() < 0.001);
            assert!((placed.radius - radius).abs() < 0.001);
        }
        assert_eq!(g.hit([65.0, 65.0]), Hit::Axis(Axis::NegY));
        let home = g.home_centre();
        assert!((home[0] - 19.03806).abs() < 0.001);
        assert!((home[1] - 19.03806).abs() < 0.001);
        assert_eq!(g.hit(home), Hit::Home);
        let full = Geometry::new(130.0, basis, Axis::ALL).unwrap();
        assert!(full.placed().iter().any(|p| p.axis == Axis::NegZ));
    }

    #[test]
    fn drag_emits_only_crossing_segment_not_pre_slop_travel() {
        let g = Geometry::new(100.0, FRONT_X, Axis::ALL).unwrap();
        let mut interaction = Interaction::default();
        assert!(interaction.press(1, [50, 50], &g));
        assert_eq!(interaction.move_to(1, [52, 50]), None);
        assert_eq!(interaction.move_to(1, [54, 50]), None);
        assert_eq!(
            interaction.move_to(1, [55, 50]),
            Some(Action::Drag { dx: 1, dy: 0 })
        );
        assert_eq!(
            interaction.move_to(1, [55, 53]),
            Some(Action::Drag { dx: 0, dy: 3 })
        );
        assert_eq!(interaction.release(1, [55, 53], true, &g), None);
    }

    #[test]
    fn regression_axes_are_sorted_back_to_front_and_nearest_hits_first() {
        let geometry = Geometry::new(100.0, FRONT_X, Axis::ALL).unwrap();
        assert_eq!(geometry.placed()[0].axis, Axis::NegX);
        assert_eq!(geometry.placed()[5].axis, Axis::PosX);
        assert_eq!(geometry.hit([50.0, 50.0]), Hit::Axis(Axis::PosX));
        assert_eq!(geometry.hit([79.0, 50.0]), Hit::Axis(Axis::PosY));
        assert_eq!(geometry.hit([-10.0, 50.0]), Hit::Outside);
    }

    #[test]
    fn regression_empty_subset_and_equal_depth_follow_supplied_order() {
        let empty = Geometry::new(100.0, FRONT_X, []).unwrap();
        assert_eq!(empty.placed(), []);
        assert_eq!(empty.hit([50.0, 50.0]), Hit::Body);
        let equal = Basis {
            right: [0.0; 3],
            up: [0.0; 3],
            back: [0.0; 3],
        };
        let geometry = Geometry::new(100.0, equal, [Axis::PosY, Axis::PosZ]).unwrap();
        assert_eq!(geometry.placed()[0].axis, Axis::PosY);
        assert_eq!(geometry.hit([50.0, 50.0]), Hit::Axis(Axis::PosZ));
        assert_eq!(geometry.hit([f32::NAN, 50.0]), Hit::Outside);
        assert!(Geometry::new(100.0, FRONT_X, [Axis::PosX; 7]).is_none());
        assert!(
            Geometry::new(
                100.0,
                Basis {
                    right: [f32::INFINITY, 0.0, 0.0],
                    ..FRONT_X
                },
                []
            )
            .is_none()
        );
    }

    #[test]
    fn regression_click_drag_and_cancel_own_one_pointer() {
        let geometry = Geometry::new(100.0, FRONT_X, Axis::ALL).unwrap();
        let mut state = Interaction::default();
        assert!(!state.press(1, [-10, 50], &geometry));
        assert!(state.press(1, [50, 50], &geometry));
        assert!(!state.press(2, [50, 50], &geometry));
        assert_eq!(state.move_to(2, [100, 50]), None);
        assert_eq!(state.release(2, [100, 50], true, &geometry), None);
        assert_eq!(state.move_to(1, [52, 50]), None);
        assert_eq!(state.move_to(1, [54, 50]), None); // exactly four pixels is still a click
        assert_eq!(
            state.release(1, [54, 50], true, &geometry),
            Some(Action::Select(Axis::PosX))
        );
        assert!(state.press(1, [50, 50], &geometry));
        assert_eq!(
            state.move_to(1, [53, 54]),
            Some(Action::Drag { dx: 3, dy: 4 })
        );
        assert_eq!(
            state.move_to(1, [150, 50]),
            Some(Action::Drag { dx: 97, dy: -4 })
        );
        assert_eq!(state.release(1, [150, 50], true, &geometry), None);
        assert!(state.press(1, [15, 15], &geometry));
        state.cancel(2);
        assert_eq!(
            state.release(1, [15, 15], true, &geometry),
            Some(Action::Home)
        );
        assert!(state.press(1, [15, 15], &geometry));
        state.cancel(1);
        assert_eq!(state.release(1, [15, 15], true, &geometry), None);
        assert!(state.press(1, [15, 15], &geometry));
        assert_eq!(state.release(1, [15, 15], false, &geometry), None);
        assert!(state.press(1, [15, 15], &geometry));
        assert_eq!(
            state.release(1, [22, 15], true, &geometry),
            Some(Action::Drag { dx: 7, dy: 0 })
        ); // missing move event
        assert!(state.press(1, [15, 15], &geometry));
        assert_eq!(
            state.move_to(1, [20, 15]),
            Some(Action::Drag { dx: 5, dy: 0 })
        );
        assert_eq!(state.release(1, [20, 15], true, &geometry), None); // dragging home is orbit, not Home
    }

    #[test]
    fn regression_travel_not_displacement_decides_drag() {
        let geometry = Geometry::new(100.0, FRONT_X, Axis::ALL).unwrap();
        let mut state = Interaction::default();
        assert!(state.press(7, [50, 50], &geometry));
        assert_eq!(state.move_to(7, [52, 50]), None);
        assert_eq!(state.move_to(7, [50, 50]), None);
        assert_eq!(
            state.move_to(7, [51, 50]),
            Some(Action::Drag { dx: 1, dy: 0 })
        );
        assert_eq!(state.release(7, [51, 50], true, &geometry), None);
    }

    #[test]
    fn regression_diagonal_slop_and_extreme_outside_capture_do_not_overflow() {
        let geometry = Geometry::new(100.0, FRONT_X, []).unwrap();
        let mut state = Interaction::default();
        assert!(state.press(1, [50, 50], &geometry));
        assert_eq!(state.move_to(1, [52, 52]), None);
        assert_eq!(
            state.move_to(1, [53, 53]),
            Some(Action::Drag { dx: 1, dy: 1 })
        );
        assert_eq!(
            state.move_to(1, [i32::MIN, i32::MAX]),
            Some(Action::Drag {
                dx: i64::from(i32::MIN) - 53,
                dy: i64::from(i32::MAX) - 53
            })
        );
        state.cancel(1);
        assert_eq!(
            state.release(1, [i32::MIN, i32::MAX], true, &geometry),
            None
        );
        assert!(state.press(1, [50, 50], &geometry));
        assert_eq!(state.release(1, [50, 50], true, &geometry), None); // body click is not an action
    }

    #[test]
    fn regression_up_applies_unseen_delta_but_leave_or_modal_never_does() {
        let geometry = Geometry::new(100.0, FRONT_X, Axis::ALL).unwrap();
        let mut state = Interaction::default();
        assert_eq!(state.owner(), None);
        assert!(state.press(1, [50, 50], &geometry));
        assert_eq!(state.owner(), Some(1));
        assert_eq!(
            state.release(1, [55, 50], true, &geometry),
            Some(Action::Drag { dx: 5, dy: 0 })
        );
        assert_eq!(state.owner(), None);
        assert!(state.press(1, [50, 50], &geometry));
        assert_eq!(
            state.move_to(1, [55, 50]),
            Some(Action::Drag { dx: 5, dy: 0 })
        );
        assert_eq!(
            state.release(1, [56, 50], true, &geometry),
            Some(Action::Drag { dx: 1, dy: 0 })
        );
        assert!(state.press(1, [50, 50], &geometry));
        assert_eq!(
            state.move_to(1, [55, 50]),
            Some(Action::Drag { dx: 5, dy: 0 })
        );
        assert_eq!(state.release(1, [0, 0], false, &geometry), None); // Tree::Leave has no usable coordinate
        assert!(state.press(1, [50, 50], &geometry));
        state.cancel_all(); // opening a modal must clear any host-owned gesture
        assert_eq!(state.owner(), None);
        assert_eq!(state.release(1, [50, 50], true, &geometry), None);
    }

    #[test]
    fn regression_axis_click_requires_matching_release_target() {
        let basis = Basis {
            right: [0.0, 0.1, 0.0],
            up: [0.0, 0.0, 1.0],
            back: [0.5, 1.0, 0.0],
        };
        let geometry = Geometry::new(100.0, basis, [Axis::PosX, Axis::PosY]).unwrap();
        assert_eq!(geometry.hit([40.0, 50.0]), Hit::Axis(Axis::PosX));
        assert_eq!(geometry.hit([44.0, 50.0]), Hit::Axis(Axis::PosY));
        let mut state = Interaction::default();
        assert!(state.press(1, [40, 50], &geometry));
        assert_eq!(state.release(1, [44, 50], true, &geometry), None);
    }

    #[test]
    fn regression_nonfinite_and_out_of_bounds_points_never_hit() {
        let basis = Basis {
            right: [-3.0, 0.0, 0.0],
            ..FRONT_X
        };
        let geometry = Geometry::new(100.0, basis, [Axis::PosX]).unwrap();
        assert_eq!(geometry.hit([-37.0, 50.0]), Hit::Outside);
        assert_eq!(geometry.hit([100.0, 50.0]), Hit::Outside);
        assert_eq!(geometry.hit([f32::INFINITY, 50.0]), Hit::Outside);
        assert_eq!(geometry.hit([50.0, f32::NAN]), Hit::Outside);
    }

    #[test]
    fn regression_single_pointer_leave_and_modal_cancel_the_host_gesture() {
        // Model the documented adapter contract; this does not exercise a platform host.
        const PRIMARY: u64 = 0;
        let geometry = Geometry::new(100.0, FRONT_X, Axis::ALL).unwrap();
        let mut state = Interaction::default();
        assert!(state.press(PRIMARY, [50, 50], &geometry));
        state.cancel_all(); // public Pointer::Leave
        assert_eq!(state.release(PRIMARY, [50, 50], true, &geometry), None);
        assert!(state.press(PRIMARY, [50, 50], &geometry));
        state.cancel_all(); // dialog opened while down
        assert_eq!(state.move_to(PRIMARY, [80, 50]), None);
        assert_eq!(state.release(PRIMARY, [80, 50], true, &geometry), None);
        assert!(state.press(PRIMARY, [50, 50], &geometry));
        assert_eq!(
            state.release(PRIMARY, [50, 50], true, &geometry),
            Some(Action::Select(Axis::PosX))
        );
    }

    #[test]
    fn regression_integer_paint_and_hit_share_axis_and_home_bounds_at_scale() {
        for size in [80, 130, 260] {
            let pixels = PixelGeometry::new(size, FRONT_X, Axis::ALL).unwrap();
            let x = pixels
                .placed()
                .iter()
                .find(|p| p.axis == Axis::PosX)
                .unwrap();
            let y = pixels
                .placed()
                .iter()
                .find(|p| p.axis == Axis::PosY)
                .unwrap();
            assert_eq!(
                pixels.hit(x.centre),
                Hit::Axis(Axis::PosX),
                "front ball wins the overlap"
            );
            assert_eq!(pixels.hit(y.centre), Hit::Axis(Axis::PosY));
            assert_eq!(
                pixels.hit([y.centre[0] + y.radius as i32, y.centre[1]]),
                Hit::Axis(Axis::PosY)
            );
            assert_ne!(
                pixels.hit([y.centre[0] + y.radius as i32 + 1, y.centre[1]]),
                Hit::Axis(Axis::PosY)
            );
            assert_eq!(pixels.hit(pixels.home_centre()), Hit::Home);
            let home = pixels.home_centre();
            assert_eq!(
                pixels.hit([home[0] + pixels.home_radius() as i32, home[1]]),
                Hit::Home
            );
            assert_ne!(
                pixels.hit([home[0] + pixels.home_radius() as i32 + 1, home[1]]),
                Hit::Home
            );
            assert_eq!(pixels.hit([-1, 0]), Hit::Outside);
            assert_eq!(pixels.hit([size as i32, 0]), Hit::Outside);
        }
        assert!(PixelGeometry::new(0, FRONT_X, []).is_none());
        assert!(PixelGeometry::new(u32::MAX, FRONT_X, []).is_none());
    }

    #[test]
    fn regression_pixel_gesture_uses_the_rendered_hit_shape() {
        let geometry = PixelGeometry::new(130, FRONT_X, Axis::ALL).unwrap();
        let axis = geometry
            .placed()
            .iter()
            .find(|p| p.axis == Axis::PosY)
            .unwrap();
        let edge = [axis.centre[0] + axis.radius as i32, axis.centre[1]];
        let mut interaction = Interaction::default();
        assert!(interaction.press_pixel(0, edge, &geometry));
        assert_eq!(
            interaction.release_pixel(0, edge, true, &geometry),
            Some(Action::Select(Axis::PosY))
        );
        assert!(interaction.press_pixel(0, edge, &geometry));
        assert_eq!(
            interaction.release_pixel(0, [edge[0] + 1, edge[1]], true, &geometry),
            None
        );
    }

    #[test]
    fn regression_home_takes_precedence_and_zero_or_nonfinite_size_is_rejected() {
        let geometry = Geometry::new(100.0, FRONT_X, Axis::ALL).unwrap();
        assert_eq!(geometry.hit(geometry.home_centre()), Hit::Home);
        assert!(Geometry::new(0.0, FRONT_X, Axis::ALL).is_none());
        assert!(Geometry::new(f32::NAN, FRONT_X, Axis::ALL).is_none());
    }
}
