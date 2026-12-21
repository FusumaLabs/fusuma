//! Coverage of the original box when a shadow cuts under it or is drawn inside it.
//!
//! Every radius is clamped independently to half the short side by `Shape::radii`. Hence each
//! corner lies wholly inside its quadrant. Reusing the existing single-radius coverage in that
//! quadrant retains its exact antialiasing and gives uniform shapes precisely their old pixels.

use super::cover::RoundRect;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShadowMask {
    /// A bounding rectangle with the largest radius, also used to skip straight rows.
    pub(crate) bounds: RoundRect,
    corners: [RoundRect; 4],
    uniform: bool,
}

impl ShadowMask {
    pub(crate) fn new(x0: i64, y0: i64, x1: i64, y1: i64, radii: [u32; 4]) -> Self {
        let corners = radii.map(|r| RoundRect::new(x0, y0, x1, y1, i64::from(r) * 256));
        let largest = radii.into_iter().max().unwrap_or(0);
        Self {
            bounds: RoundRect::new(x0, y0, x1, y1, i64::from(largest) * 256),
            uniform: radii.iter().all(|&r| r == radii[0]),
            corners,
        }
    }

    pub(crate) fn curved_row(&self, y: i64) -> bool {
        self.bounds.curved_row(y)
    }

    pub(crate) fn coverage(&self, x: i64, y: i64) -> u8 {
        if self.uniform {
            return self.bounds.coverage(x, y);
        }
        let right = x >= self.bounds.x0 + (self.bounds.x1 - self.bounds.x0) / 2;
        let bottom = y >= self.bounds.y0 + (self.bounds.y1 - self.bounds.y0) / 2;
        let corner = match (right, bottom) {
            (false, false) => 0,
            (true, false) => 1,
            (true, true) => 2,
            (false, true) => 3,
        };
        self.corners[corner].coverage(x, y)
    }
}
