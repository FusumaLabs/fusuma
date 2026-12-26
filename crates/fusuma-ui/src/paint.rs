//! The paint pass: the tree and the theme draw through a [`Renderer`].

use fusuma_anim::{Easing, Fx};
use fusuma_render::{Color, Point, Rect, Renderer, Size};

use crate::theme::{ButtonState, ButtonStyle, Theme};
#[cfg(feature = "alloc")]
use crate::toast::Phase;
use crate::tree::{Flags, Kind, Tree};

fn contains(outer: &Rect, inner: &Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.right() <= outer.right()
        && inner.bottom() <= outer.bottom()
}

/// An unchanged extent only needs whole-ink damage when its allocation changed. Other
/// intersections are already repainted through the region clip, including ink overhang.
#[cfg(feature = "alloc")]
fn ink_needs_damage(
    entry: (crate::tree::NodeId, Rect),
    other: &[(crate::tree::NodeId, Rect)],
    allocation: Option<Rect>,
    dirty: &crate::Pieces,
) -> bool {
    let same_extent = other
        .binary_search_by_key(&entry.0.to_raw(), |(id, _)| id.to_raw())
        .is_ok_and(|index| other[index].1 == entry.1);
    !same_extent
        || allocation.is_some_and(|rect| {
            dirty
                .as_slice()
                .iter()
                .any(|part| !part.intersect(&rect).is_empty())
        })
}

/// Paint the same scene on every repaint, including a clipped damage repaint.
fn backdrop<R: Renderer>(
    r: &mut R,
    rect: Rect,
    theme: &Theme,
    scene: crate::Backdrop,
) -> Result<(), R::Error> {
    use fusuma_render::effects::Gradient;
    if scene == crate::Backdrop::None || rect.is_empty() {
        return Ok(());
    }
    let c = &theme.colors;
    r.fill_rect(rect, 0, c.background)?;
    let blobs = [
        (0u32, 0u32, 78u32, 92u32, c.primary),
        (48, 10, 70, 90, c.info),
        (15, 54, 80, 72, c.success),
    ];
    for (x, y, w, h, color) in blobs {
        let dim =
            |v: u32, p: u32| ((u64::from(v) * u64::from(p)) / 100).min(u64::from(u32::MAX)) as u32;
        let area = Rect::new(
            rect.x
                .saturating_add(dim(rect.w, x).min(i32::MAX as u32) as i32),
            rect.y
                .saturating_add(dim(rect.h, y).min(i32::MAX as u32) as i32),
            dim(rect.w, w),
            dim(rect.h, h),
        );
        let glow = color.with_alpha(150);
        r.fill_gradient(
            area,
            0,
            Gradient::radial(glow, glow.with_alpha(0)).stop(650, glow.with_alpha(0)),
        )?;
    }
    Ok(())
}

/// Whether this design draws the surface as glass, including its ordinary page cards.
fn is_frost(surface: crate::theme::Surface, theme: &Theme) -> bool {
    use crate::theme::Surface;
    surface == Surface::Frost
        || (theme.decor.frost_panels && matches!(surface, Surface::Surface | Surface::Raised))
}

/// The same where nothing can be blurred: nearly solid, so the text on it is as easy to read.
const FROST_SOLID: u8 = 245;

/// A colour part-way between two, in whole channel steps.
fn mix(a: Color, b: Color, t: Fx) -> Color {
    let ch = |x: u8, y: u8| {
        Fx::from_int(i32::from(x))
            .lerp(Fx::from_int(i32::from(y)), t)
            .round()
            .clamp(0, 255) as u8
    };
    Color::rgba(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b), ch(a.a, b.a))
}

/// An outline that may be absent at either end of a fade: it switches half way.
fn mix_border(a: Option<Color>, b: Option<Color>, t: Fx) -> Option<Color> {
    match (a, b) {
        (Some(x), Some(y)) => Some(mix(x, y, t)),
        (None, None) => None,
        _ => {
            if t < Fx::HALF {
                a
            } else {
                b
            }
        }
    }
}

/// The left and top of something `inner` big, centred in `outer`.
pub(crate) fn centred(outer: Rect, inner: Size) -> Point {
    let c = |o: u32, i: u32| (i64::from(o) - i64::from(i)) / 2;
    let clamp = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    Point::new(
        clamp(i64::from(outer.x) + c(outer.w, inner.w)),
        clamp(i64::from(outer.y) + c(outer.h, inner.h)),
    )
}

impl<const N: usize> Tree<N> {
    /// Draws every node, parents before children, in the theme's colours. It does not clear the
    /// surface: call [`Renderer::clear`] first when the whole frame is redrawn. Afterwards no node
    /// is waiting for a redraw.
    ///
    /// # Errors
    /// The renderer's error.
    pub fn paint<R: Renderer>(&mut self, renderer: &mut R, theme: &Theme) -> Result<(), R::Error> {
        #[cfg(feature = "alloc")]
        self.retire_label_ink();
        let Some(root) = self.root.map(usize::from) else {
            return Ok(());
        };
        // Everything is drawn: nothing is left of a shift to make.
        self.shift = None;
        backdrop(renderer, self.nodes[root].rect, theme, self.backdrop)?;
        self.paint_walk(root, renderer, theme, None)?;
        self.paint_dialogs(renderer, theme, None)?;
        self.paint_toasts(renderer, theme, None)?;
        self.paint_drag(renderer, theme, None)?;
        self.clear_requests(Flags::PAINT);
        self.damage = None;
        self.pieces.clear();
        self.rest = None;
        #[cfg(feature = "alloc")]
        {
            self.label_ink_painted.clear();
            self.label_ink_candidate.clear();
        }
        Ok(())
    }

    /// The exact run and anchor shared by ink preparation and actual painting.
    fn placed_label<'a, R: Renderer>(
        &'a self,
        i: usize,
        r: &R,
        theme: &Theme,
        short: &'a mut [u8; crate::ellipsis::ROOM],
    ) -> (&'a str, fusuma_render::TextStyle, Size, Point) {
        let n = &self.nodes[i];
        let Kind::Label { text, role } = &n.kind else {
            unreachable!("label only")
        };
        let mut style = theme.text_style(*role);
        if let Some(c) = n
            .parent
            .and_then(|p| theme.text_on(self.nodes[usize::from(p)].style.background))
        {
            style.color = c;
        }
        if *role == crate::TextRole::Icon {
            style.knockout = Some(self.behind(i, theme));
        }
        let inner = self.effective_style(n).inner(n.rect);
        let shown = if *role == crate::TextRole::Icon {
            text.as_str()
        } else {
            crate::ellipsis::shortened(
                text.as_str(),
                inner.w,
                crate::ellipsis::DOTS,
                |s| r.measure_text(s, &style).w,
                short,
            )
        };
        let size = r.measure_text(shown, &style);
        let at = Point::new(inner.x, centred(n.rect, size).y);
        (shown, style, size, at)
    }

    /// Prepared extent is used only inside a hosted frame transaction. Raw region painting stays clipped.
    fn label_paint_rect(&self, i: usize) -> Rect {
        #[cfg(feature = "alloc")]
        if self.label_ink_active && matches!(self.nodes[i].kind, Kind::Label { .. }) {
            let id = self.id_of(i).to_raw();
            if let Ok(index) = self
                .label_ink_candidate
                .binary_search_by_key(&id, |(key, _)| key.to_raw())
            {
                return self.label_ink_candidate[index].1;
            }
        }
        self.nodes[i].rect
    }

    /// Retire any previously painted/partly attempted overhang before a raw region consumer takes damage.
    #[cfg(feature = "alloc")]
    pub(crate) fn retire_label_ink(&mut self) {
        self.label_ink_active = false;
        let mut area = None;
        for (_, rect) in self
            .label_ink_painted
            .iter()
            .chain(&self.label_ink_candidate)
        {
            area = Some(area.map_or(*rect, |old: Rect| old.union(rect)));
        }
        if let Some(rect) = area {
            self.add_damage(rect);
        }
    }

    /// Whether a layer that the paint pass draws over the tree is really there: an open
    /// dialog or, in host mode, a surface the host fills. Registered but closed
    /// layers cover nothing. Toasts are checked separately against each ink extent.
    #[cfg(feature = "alloc")]
    fn covers_screen(&self) -> bool {
        if self.overlays == 0 && !self.host_surfaces {
            return false;
        }
        let Some(root) = self.root.map(usize::from) else {
            return false;
        };
        let mut cur = Some(root);
        while let Some(i) = cur {
            cur = self.preorder_next(i, root);
            let n = &self.nodes[i];
            let over = match &n.kind {
                Kind::Dialog { open, .. } => *open,
                Kind::Surface { .. } => self.host_surfaces && !n.hidden(),
                _ => false,
            };
            if over && !self.in_hidden(i) {
                return true;
            }
        }
        false
    }

    /// A toast is drawn above the tree; reserve its full travel and shadow, including
    /// entering and leaving phases, even if its current opacity is zero.
    #[cfg(feature = "alloc")]
    fn toast_covers_ink(&self, root: usize, rect: Rect, theme: &Theme) -> bool {
        if self.overlays == 0 {
            return false;
        }
        let mut cur = Some(root);
        while let Some(i) = cur {
            cur = self.preorder_next(i, root);
            let n = &self.nodes[i];
            if !matches!(n.kind, Kind::Toast { phase, .. } if phase != Phase::Hidden)
                || n.rect.is_empty()
                || self.in_hidden(i)
            {
                continue;
            }
            // Custom panel hooks can supply a shadow wider than layout's usual
            // damage bound. If it cannot be proved inside travel, retain the old
            // whole-screen veto rather than guessing at the renderer's blur reach.
            if theme.elevation_style == crate::ElevationStyle::Off
                && let Some(shadow) = theme
                    .panel_in(n.class, crate::theme::PanelKind::Toast)
                    .shadow
            {
                let offset = shadow
                    .offset
                    .0
                    .unsigned_abs()
                    .max(shadow.offset.1.unsigned_abs());
                let reach = offset
                    .saturating_add(shadow.spread.max(0) as u32)
                    .saturating_add(shadow.blur);
                if reach > self.shadow_reach {
                    return true;
                }
            }
            if !self.toast_travel(i).intersect(&rect).is_empty() {
                return true;
            }
        }
        false
    }

    /// Prepare label extents using the renderer at its actual host placement, before taking damage.
    /// A candidate must fit all ancestor rectangles and not enter another branch's allocation.
    /// A scroll ancestor, hosted surface, open dialog or fade pass keeps the clipped path.
    /// A shown toast vetoes only ink touching its complete travel and shadow bounds.
    #[cfg(feature = "alloc")]
    pub(crate) fn prepare_label_ink<R: Renderer>(
        &mut self,
        r: &mut R,
        theme: &Theme,
        screen: Rect,
    ) {
        self.label_ink_active = false;
        if self.damage.is_none() {
            return;
        }
        let mut candidates = core::mem::take(&mut self.label_ink_candidate);
        candidates.clear();
        if let Some(root) = self.root.map(usize::from).filter(|_| !self.covers_screen()) {
            let mut cur = Some(root);
            while let Some(i) = cur {
                cur = self.preorder_next(i, root);
                let n = &self.nodes[i];
                let Kind::Label { text, role } = &n.kind else {
                    continue;
                };
                if *role == crate::TextRole::Icon || n.first.is_some() || n.parent.is_none() {
                    continue;
                }
                let mut ancestors = n.parent.map(usize::from);
                let mut allowed = screen;
                let mut safe = !n.hidden() && self.fade_of(i).is_none();
                while let Some(p) = ancestors {
                    let a = &self.nodes[p];
                    if a.hidden()
                        || matches!(a.kind, Kind::Scroll { .. })
                        || a.kind.out_of_flow()
                        || self.fade_of(p).is_some()
                        || a.style.round != crate::Round::None
                    {
                        safe = false;
                        break;
                    }
                    allowed = allowed.intersect(&a.rect);
                    ancestors = a.parent.map(usize::from);
                }
                if !safe || !contains(&allowed, &n.rect) {
                    continue;
                }
                let mut short = [0; crate::ellipsis::ROOM];
                let (shown, style, _, at) = self.placed_label(i, r, theme, &mut short);
                // Truncated runs intentionally stay within their allocation.
                if shown != text.as_str() {
                    continue;
                }
                let Some(ink) = r.measure_text_ink(shown, at, &style).and_then(|m| m.ink) else {
                    continue;
                };
                let (Ok(x), Ok(y), Ok(right), Ok(bottom)) = (
                    i32::try_from(ink.left),
                    i32::try_from(ink.top),
                    i32::try_from(ink.right),
                    i32::try_from(ink.bottom),
                ) else {
                    continue;
                };
                let (Ok(w), Ok(h)) = (
                    u32::try_from(i64::from(right) - i64::from(x)),
                    u32::try_from(i64::from(bottom) - i64::from(y)),
                ) else {
                    continue;
                };
                let rect = n.rect.union(&Rect::new(x, y, w, h)).intersect(&allowed);
                if rect == n.rect || !contains(&rect, &n.rect) {
                    continue;
                }
                if self.toast_covers_ink(root, rect, theme) {
                    continue;
                }
                // The added ink must not intrude into another visible branch's allocation.
                let mut other = Some(root);
                let mut blocked = false;
                while let Some(j) = other {
                    other = self.preorder_next(j, root);
                    if j == i || self.nodes[j].hidden() {
                        continue;
                    }
                    let intersection = rect.intersect(&self.nodes[j].rect);
                    if !intersection.is_empty()
                        && !contains(&n.rect, &intersection)
                        && !self.is_inside(i, j)
                    {
                        blocked = true;
                        break;
                    }
                }
                if blocked
                    || candidates
                        .iter()
                        .any(|(_, prior): &(crate::tree::NodeId, Rect)| {
                            let overlap = prior.intersect(&rect);
                            !overlap.is_empty() && !contains(&n.rect, &overlap)
                        })
                {
                    continue;
                }
                if candidates.try_reserve(1).is_err() {
                    candidates.clear();
                    break;
                }
                candidates.push((self.id_of(i), rect));
            }
        }
        // Admission is still in paint order. Sort only after resolving collisions so
        // retained comparisons and paint lookups can use the full generational ID.
        candidates.sort_unstable_by_key(|(id, _)| id.to_raw());
        self.label_ink_candidate = candidates;
        // A shift may reuse pixels only if neither the previously painted nor the newly
        // prepared expansion touches its window. Do not disable shifts for disjoint labels.
        let shifted = self
            .shift
            .and_then(|s| self.slot(s.scroll))
            .map(|i| self.nodes[i].rect);
        if shifted.is_some_and(|window| {
            self.label_ink_painted
                .iter()
                .chain(&self.label_ink_candidate)
                .any(|(_, rect)| !rect.intersect(&window).is_empty())
        }) {
            self.cancel_shift();
        }
        // Snapshot true dirty pieces before expanding them: newly added label damage must
        // not cascade through unrelated labels. A generation-keyed identity/extent change
        // retires both pictures; unchanged extents are expanded only when the label's own
        // allocation is dirty (text, colour and metrics can change without changing bounds).
        let dirty = self.pieces;
        for i in 0..self.label_ink_painted.len() {
            let (id, old) = self.label_ink_painted[i];
            let allocation = self.slot(id).map(|index| self.nodes[index].rect);
            if ink_needs_damage((id, old), &self.label_ink_candidate, allocation, &dirty) {
                self.add_damage(old);
            }
        }
        for i in 0..self.label_ink_candidate.len() {
            let (id, next) = self.label_ink_candidate[i];
            let allocation = self.slot(id).map(|index| self.nodes[index].rect);
            if ink_needs_damage((id, next), &self.label_ink_painted, allocation, &dirty) {
                self.add_damage(next);
            }
        }
        self.label_ink_active = true;
    }

    /// Whether node `i` is a sticky child of a scroll container.
    pub(crate) fn is_sticky_child(&self, i: usize) -> bool {
        self.nodes[i].style.is_sticky()
            && self.nodes[i]
                .parent
                .is_some_and(|p| matches!(self.nodes[usize::from(p)].kind, Kind::Scroll { .. }))
    }

    /// Whether node `i` is inside (a descendant of) node `ancestor`.
    pub(crate) fn is_inside(&self, i: usize, ancestor: usize) -> bool {
        let mut cur = self.nodes[i].parent.map(usize::from);
        while let Some(p) = cur {
            if p == ancestor {
                return true;
            }
            cur = self.nodes[p].parent.map(usize::from);
        }
        false
    }

    /// Draws the nodes from `root` on, parents before children. A scroll container clips what is inside it
    /// and draws its scrollbar over it when its children are done. With a `region`, nodes that do not touch
    /// it are skipped.
    pub(crate) fn paint_walk<R: Renderer>(
        &self,
        root: usize,
        r: &mut R,
        theme: &Theme,
        region: Option<Rect>,
    ) -> Result<(), R::Error> {
        // Scroll containers whose children are being drawn, outermost first. Deeper nesting than this is
        // drawn without its own clip (the outer ones still clip).
        const OPEN: usize = 8;
        // (node, true for a fade and false for a scroll clip)
        let mut open = [(0usize, false); OPEN];
        let mut depth = 0;
        let mut result = Ok(());
        let mut cur = Some(root);
        while let Some(i) = cur {
            while depth > 0 && !self.is_inside(i, open[depth - 1].0) {
                depth -= 1;
                let done = if open[depth].1 {
                    r.pop_layer()
                } else {
                    self.end_scroll(open[depth].0, r, theme)
                };
                result = result.and(done);
            }
            // A hidden node, and all it holds, is not drawn.
            if i != root && self.nodes[i].hidden() {
                cur = self.after_subtree(i, root);
                continue;
            }
            // A sticky child of a scroll container is drawn last inside it (see `end_scroll`), over what scrolls under it.
            if i != root && self.is_sticky_child(i) {
                cur = self.after_subtree(i, root);
                continue;
            }
            // A dialog is drawn after everything else, on top (see `paint_dialogs`), not here in its tree order.
            if i != root && self.nodes[i].kind.out_of_flow() {
                cur = self.after_subtree(i, root);
                continue;
            }
            let seen = region.is_none_or(|g| {
                let o = self.label_paint_rect(i).intersect(&g);
                o.w > 0 && o.h > 0
            });
            // A fading node is drawn as one at its opacity (a renderer with no layers shows it or not, at the half).
            if result.is_ok()
                && seen
                && let Some(alpha) = self.fade_of(i).filter(|a| *a < 255)
            {
                // `pop_layer` is called whether or not the renderer could fade the group.
                let mut skip = depth >= OPEN && alpha < 128;
                if depth < OPEN && alpha > 0 {
                    match r.push_layer(self.nodes[i].rect, alpha) {
                        Ok(faded) => {
                            open[depth] = (i, true);
                            depth += 1;
                            // Where it cannot be faded it is there or not, at the half.
                            skip = !faded && alpha < 128;
                        }
                        Err(e) => {
                            result = Err(e);
                            skip = true;
                        }
                    }
                } else if alpha == 0 {
                    skip = true;
                }
                if skip {
                    // Ends the layer it began, and leaves what it holds undrawn.
                    cur = self.after_subtree(i, root);
                    if depth > 0 && open[depth - 1] == (i, true) {
                        depth -= 1;
                        result = result.and(r.pop_layer());
                    }
                    continue;
                }
            }
            if result.is_ok() && seen {
                result = self.paint_node(i, r, theme);
            }
            if result.is_ok() && depth < OPEN && matches!(self.nodes[i].kind, Kind::Scroll { .. }) {
                let n = &self.nodes[i];
                result = r
                    .save()
                    .and_then(|()| theme.corners_of(n.style.round).clip(r, n.rect));
                open[depth] = (i, false);
                depth += 1;
            }
            // What lies over a surface is drawn after the host has filled it (see `paint_over`).
            if i != root && self.host_surfaces && matches!(self.nodes[i].kind, Kind::Surface { .. })
            {
                cur = self.after_subtree(i, root);
                continue;
            }
            cur = self.preorder_next(i, root);
        }
        while depth > 0 {
            depth -= 1;
            let done = if open[depth].1 {
                r.pop_layer()
            } else {
                self.end_scroll(open[depth].0, r, theme)
            };
            result = result.and(done);
        }
        result
    }

    /// Draws the scrollbar of container `i` (inside its clip) and ends the clip.
    fn end_scroll<R: Renderer>(&self, i: usize, r: &mut R, theme: &Theme) -> Result<(), R::Error> {
        let n = &self.nodes[i];
        let mut result = Ok(());
        let mut child = n.first;
        while let Some(c) = child {
            let c = usize::from(c);
            if result.is_ok() && !self.nodes[c].hidden() && self.nodes[c].style.is_sticky() {
                result = self.paint_walk(c, r, theme, None);
            }
            child = self.nodes[c].next;
        }
        if let Kind::Scroll {
            offset,
            content,
            bar: shown,
            cue,
            ..
        } = n.kind
        {
            let sideways = n.kind.scrolls_x();
            let style = self.effective_style(n);
            let inner = style.inner(n.rect);
            let view = if sideways { inner.w } else { inner.h };
            if cue.fade() && content > view && view > 0 && r.capabilities().alpha {
                let back = theme
                    .surface(n.style.background)
                    .unwrap_or(theme.colors.background);
                let len = crate::scrollbar::FADE_LEN.min(view / 3);
                let (more_before, more_after) =
                    (offset > 0, i64::from(offset) < i64::from(content - view));
                let clear = back.with_alpha(0);
                let (a, b) = (inner.x, inner.y);
                let (at_start, at_end) = if sideways {
                    (
                        Rect::new(a, n.rect.y, len, n.rect.h),
                        Rect::new(inner.right() - len as i32, n.rect.y, len, n.rect.h),
                    )
                } else {
                    (
                        Rect::new(n.rect.x, b, n.rect.w, len),
                        Rect::new(n.rect.x, inner.bottom() - len as i32, n.rect.w, len),
                    )
                };
                let fade = |from, to| {
                    if sideways {
                        fusuma_render::effects::Gradient::horizontal(from, to)
                    } else {
                        fusuma_render::effects::Gradient::vertical(from, to)
                    }
                };
                if more_before {
                    result = result.and(r.fill_gradient(at_start, 0, fade(back, clear)));
                }
                if more_after {
                    result = result.and(r.fill_gradient(at_end, 0, fade(clear, back)));
                }
            }
            let alpha = crate::scrollbar::bar_alpha(shown, cue, theme);
            let color = crate::scrollbar::bar_color(theme, alpha, r.capabilities().alpha);
            if let Some(color) = color.filter(|_| content > view && view > 0) {
                let track = n.rect;
                let thumb = (u64::from(view) * u64::from(view) / u64::from(content)) as u32;
                let thumb = thumb.max(theme.track_height * 2).min(view);
                let range = u64::from(view - thumb);
                let max = u64::from(content - view);
                let at = (range * offset.max(0) as u64 / max).min(range) as u32;
                let bar = theme.track_height.clamp(2, 4);
                let gap = i32::try_from(bar).unwrap_or(0) + 2;
                result = if sideways {
                    let y = track.bottom().saturating_sub(gap);
                    let x = track.x.saturating_add(
                        i32::try_from(style.pads()[0].saturating_add(at)).unwrap_or(i32::MAX),
                    );
                    r.fill_rect(Rect::new(x, y, thumb, bar), bar / 2, color)
                } else {
                    let x = track.right().saturating_sub(gap);
                    let y = track.y.saturating_add(
                        i32::try_from(style.pads()[1].saturating_add(at)).unwrap_or(i32::MAX),
                    );
                    r.fill_rect(Rect::new(x, y, bar, thumb), bar / 2, color)
                };
            }
        }
        let restored = r.restore();
        result.and(restored)
    }

    /// Draws only the part of the tree that overlaps `region`, limited to it: the way to redraw what
    /// [`take_damage`](Self::take_damage) reported without touching the rest of the screen.
    ///
    /// The caller prepares the surface: the renderer's coordinates are the tree's (translate it first
    /// if the surface is just the region), and the region must be cleared to the background before,
    /// because widgets draw over what is behind them (`Renderer::clear` inside a clip does that).
    /// If `region` covers all the damage (the usual case: it is what `take_damage` returned) nothing
    /// is waiting for a redraw afterwards. If it covers less, the damage and the redraw requests stay,
    /// so nothing is lost.
    ///
    /// # Errors
    /// The renderer's error.
    pub fn paint_region<R: Renderer>(
        &mut self,
        renderer: &mut R,
        theme: &Theme,
        region: Rect,
    ) -> Result<(), R::Error> {
        #[cfg(feature = "alloc")]
        self.retire_label_ink();
        if region.is_empty() {
            return Ok(());
        }
        if self.root.is_some() {
            self.paint_region_draw(renderer, theme, region)?;
        }
        // Everything that changed lies inside the region: nothing is left to redraw.
        let covered = self.damage.is_none_or(|d| region.intersect(&d) == d);
        if covered {
            self.clear_requests(Flags::PAINT);
            self.damage = None;
            self.pieces.clear();
            self.rest = None;
            #[cfg(feature = "alloc")]
            {
                self.label_ink_painted.clear();
                self.label_ink_candidate.clear();
            }
        }
        Ok(())
    }

    /// Draw a frame piece without committing any retained requests. The caller must commit only
    /// after every piece and its outer renderer state have succeeded.
    pub(crate) fn paint_region_draw<R: Renderer>(
        &self,
        renderer: &mut R,
        theme: &Theme,
        region: Rect,
    ) -> Result<(), R::Error> {
        let Some(root) = self.root.map(usize::from) else {
            return Ok(());
        };
        if region.is_empty() {
            return Ok(());
        }
        renderer.save()?;
        let mut result = renderer.clip(region);
        if result.is_ok() {
            result = backdrop(renderer, self.nodes[root].rect, theme, self.backdrop);
        }
        if result.is_ok() {
            result = self.paint_walk(root, renderer, theme, Some(region));
        }
        if result.is_ok() {
            result = self.paint_dialogs(renderer, theme, Some(region));
        }
        if result.is_ok() {
            result = self.paint_toasts(renderer, theme, Some(region));
        }
        if result.is_ok() {
            result = self.paint_drag(renderer, theme, Some(region));
        }
        let restored = renderer.restore();
        result.and(restored)
    }

    /// The look of a button right now.
    fn button_look(&self, i: usize, theme: &Theme) -> Option<ButtonStyle> {
        let n = &self.nodes[i];
        let Kind::Button { variant, blend, .. } = n.kind else {
            return None;
        };
        let class = n.class;
        Some(if n.disabled_eff {
            theme.button_in(class, variant, ButtonState::Disabled)
        } else if let Some(m) = theme.m3.filter(|_| self.dragging() == Some(self.id_of(i))) {
            crate::material3::button_layer(theme, variant, m.state.drag)
        } else if n.active {
            // A press shows at once; only the hover fades.
            theme.button_in(class, variant, ButtonState::Pressed)
        } else if let Some(m) = theme.m3.filter(|_| self.focus_ring_shown(i)) {
            crate::material3::button_layer(theme, variant, m.state.focus)
        } else {
            let rest = theme.button_in(class, variant, ButtonState::Idle);
            let hover = theme.button_in(class, variant, ButtonState::Hovered);
            let t = Easing::CubicOut.apply(blend);
            ButtonStyle {
                background: mix(rest.background, hover.background, t),
                border: mix_border(rest.border, hover.border, t),
                text: mix(rest.text, hover.text, t),
                radius: rest.radius,
            }
        })
    }

    /// `part` grown to take in every frosted box it touches, whole: the blur of such a box reads the picture under it, which
    /// has to be the page and not the box's own earlier picture, so the page under all of it is drawn again. A box that
    /// the growth then reaches is taken in too.
    pub(crate) fn grown_for_frost(&self, part: Rect, theme: &Theme) -> Rect {
        let mut part = part;
        // Each round that grows the region adds at least one node, so this also handles long chains of overlapping panes.
        for _ in 0..self.len() {
            let mut grew = false;
            for n in self.nodes.iter().filter(|n| n.alive()) {
                if is_frost(n.style.background, theme) {
                    let o = n.rect.intersect(&part);
                    if o.w > 0 && o.h > 0 && !contains(&part, &n.rect) {
                        part = part.union(&n.rect);
                        grew = true;
                    }
                }
            }
            if !grew {
                break;
            }
        }
        part
    }

    fn paint_node<R: Renderer>(&self, i: usize, r: &mut R, theme: &Theme) -> Result<(), R::Error> {
        let n = &self.nodes[i];
        let rect = n.rect;
        if rect.is_empty() {
            return Ok(());
        }
        match n.kind {
            Kind::Stack(_, _)
            | Kind::LabelledStack { .. }
            | Kind::Flow { .. }
            | Kind::Scroll { .. } => {
                if let Some(color) = theme.surface_in(n.class, n.style.background) {
                    // A lifted box is drawn inside the room it keeps for what is under it.
                    let level = crate::Theme::resolve_elevation(
                        n.style.elevation,
                        false,
                        theme.decor.flat_cards,
                    );
                    let lifted = level != crate::Elevation::Flat
                        && theme.elevation_style != crate::ElevationStyle::Off;
                    let rect = rect.inset(level.margin());
                    if lifted {
                        crate::paint_elevation(
                            r,
                            rect,
                            theme.radius(n.style.round),
                            level,
                            theme.elevation_style,
                            theme.elevation_blur,
                            &theme.colors,
                        )?;
                    }
                    let radius = theme.radius(n.style.round);
                    let corners = theme.corners(radius);
                    let frost = is_frost(n.style.background, theme);
                    match theme.gradient(n.style.background) {
                        Some(g) => {
                            corners.within(r, rect, |r, radius| r.fill_gradient(rect, radius, g))?
                        }
                        None if frost => {
                            let saturated = corners.within(r, rect, |r, radius| {
                                r.saturate_backdrop(rect, radius, theme.decor.frost_saturation)
                            })?;
                            let blurred = theme.decor.frost_blur == 0
                                || corners.within(r, rect, |r, radius| {
                                    r.blur_backdrop(rect, radius, u32::from(theme.decor.frost_blur))
                                })?;
                            let tint = theme.decor.frost_tint.max(theme.decor.frost_floor);
                            let a = if blurred && saturated {
                                tint
                            } else {
                                FROST_SOLID.max(tint)
                            };
                            corners.fill(r, rect, color.with_alpha(a))?;
                            if theme.decor.edge_light != 0 {
                                use fusuma_render::{
                                    Border, Paint, Shape,
                                    effects::{Gradient, Shadow},
                                };
                                let alpha = theme.decor.edge_light;
                                let high = Color::WHITE.with_alpha(alpha);
                                let low = Color::WHITE.with_alpha(alpha / 4);
                                corners.within(r, rect, |r, radius| {
                                    let shape =
                                        Shape::rounded(radius.min(u32::from(u16::MAX)) as u16);
                                    r.draw_inner_shadow(
                                        rect,
                                        shape,
                                        Shadow {
                                            offset: (0, 0),
                                            blur: 8,
                                            spread: 1,
                                            color: high.with_alpha(alpha / 4),
                                        },
                                    )?;
                                    r.stroke_shape(
                                        rect,
                                        shape,
                                        Border::painted(
                                            1,
                                            Paint::Gradient(Gradient::angle(high, low, 135)),
                                        ),
                                    )
                                })?;
                            }
                        }
                        None => corners.fill(r, rect, color)?,
                    }
                    // A card gets an outline and ticks in the corners.
                    if (theme.decor.ticks != 0
                        || theme.decor.lattice != 0
                        || theme.decor.outline
                        || lifted)
                        && !frost
                        && matches!(
                            n.style.background,
                            crate::theme::Surface::Surface | crate::theme::Surface::Raised
                        )
                    {
                        corners.stroke(r, rect, theme.border_width, theme.colors.border)?;
                        crate::decor::ticks(
                            r,
                            rect,
                            theme.decor.ticks,
                            theme.border_width,
                            theme.colors.border_strong,
                            corners,
                        )?;
                        crate::decor::lattice(
                            r,
                            rect,
                            theme.decor.lattice,
                            crate::theme::mix(color, theme.colors.border, 800),
                        )?;
                    }
                }
                Ok(())
            }
            Kind::Spacer | Kind::Surface { .. } | Kind::Toast { .. } => Ok(()),
            Kind::Custom { .. } => self.paint_custom(i, r, theme),
            Kind::Dialog { open, .. } => {
                if open {
                    self.paint_dialog_panel(i, r, theme)
                } else {
                    Ok(())
                }
            }
            Kind::Checkbox { .. }
            | Kind::Radio { .. }
            | Kind::ListItem { .. }
            | Kind::Progress { .. }
            | Kind::Segments { .. }
            | Kind::Sprite { .. }
            | Kind::Gauge { .. }
            | Kind::Spinner { .. }
            | Kind::Switch { .. }
            | Kind::Slider { .. }
            | Kind::Splitter { .. }
            | Kind::Image { .. }
            | Kind::Chart { .. }
            | Kind::TextInput { .. } => self.paint_widget(i, r, theme),
            Kind::Label { .. } => {
                #[cfg(feature = "q2-label-probe")]
                let Kind::Label { text, role } = n.kind else {
                    unreachable!("label only")
                };
                let mut short = [0; crate::ellipsis::ROOM];
                let (shown, style, size, at) = self.placed_label(i, r, theme, &mut short);
                #[cfg(not(feature = "q2-label-probe"))]
                let _ = size;
                let clip = self.label_paint_rect(i);
                Self::in_clip(r, clip, |r| {
                    #[cfg(feature = "q2-label-probe")]
                    crate::q2_label_probe::observe(crate::q2_label_probe::LabelDraw {
                        original: text.as_str(),
                        shown,
                        role,
                        style,
                        measured: size,
                        label_clip: clip,
                        at,
                        theme,
                    });
                    r.draw_text(shown, at, &style)
                })
            }
            Kind::Tab { .. } => self.paint_tab(i, r, theme),
            Kind::Paragraph { .. } => self.paint_paragraph(i, r, theme),
            Kind::Button {
                text, icon, filled, ..
            } => {
                let Some(look) = self.button_look(i, theme) else {
                    return Ok(());
                };
                let corners = theme.corners(look.radius);
                corners.fill(r, rect, look.background)?;
                if let Some(border) = look.border {
                    corners.stroke(r, rect, theme.border_width, border)?;
                }
                // A button in a box narrower than its text ends in an ellipsis.
                let mut short = [0; crate::ellipsis::ROOM];
                let pad = if theme.density == crate::Density::Compact
                    && icon.is_some()
                    && text.as_str().is_empty()
                {
                    theme.spacing.sm
                } else {
                    theme
                        .m3
                        .map_or(theme.pad_md(), |m| theme.m3_px(m.size.button_padding))
                };
                let room = rect.w.saturating_sub(pad.saturating_mul(2));
                let (m, shown) =
                    Self::fit_icon_text(r, theme, icon, filled, text.as_str(), room, &mut short);
                let x = centred(rect, m.size()).x;
                Self::paint_icon_text(r, theme, rect, x, m, shown, (look.text, look.background))?;
                self.ring(i, r, theme, look.radius)
            }
        }
    }

    /// Runs `draw` limited to `rect`, and always puts the clip back.
    pub(crate) fn in_clip<R: Renderer>(
        r: &mut R,
        rect: Rect,
        draw: impl FnOnce(&mut R) -> Result<(), R::Error>,
    ) -> Result<(), R::Error> {
        r.save()?;
        let result = r.clip(rect).and_then(|()| draw(r));
        r.restore()?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Pointer;
    use crate::theme::{ButtonVariant, Round, Surface, TextRole};
    use crate::tree::{CrossAlign, Length, NodeId, Style};
    use fusuma_render::{Probe, Renderer};
    use sumie::Rgba;

    #[cfg(feature = "alloc")]
    #[test]
    fn retained_ink_damage_tracks_identity_extent_and_dirty_allocation() {
        let id = NodeId::from_raw(1);
        let stale_id = NodeId::from_raw(0x1_0001);
        let allocation = Rect::new(10, 10, 20, 10);
        let ink = Rect::new(8, 8, 24, 14);
        let entry = (id, ink);
        let mut dirty = crate::Pieces::new();
        dirty.add(Rect::new(100, 100, 4, 4));
        assert!(!ink_needs_damage(entry, &[entry], Some(allocation), &dirty));
        // A dirty overhang is redrawn through the region clip, without promoting the
        // whole label; a changed text or colour dirties the allocation itself.
        dirty.add(Rect::new(8, 8, 2, 2));
        assert!(!ink_needs_damage(entry, &[entry], Some(allocation), &dirty));
        dirty.add(Rect::new(15, 15, 1, 1));
        assert!(ink_needs_damage(entry, &[entry], Some(allocation), &dirty));
        let disjoint = crate::Pieces::new();
        assert!(ink_needs_damage(entry, &[], Some(allocation), &disjoint));
        assert!(ink_needs_damage(
            entry,
            &[(stale_id, ink)],
            Some(allocation),
            &disjoint
        ));
        assert!(ink_needs_damage(
            entry,
            &[(id, Rect::new(7, 8, 25, 14))],
            Some(allocation),
            &disjoint
        ));
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn toast_ink_veto_covers_shadow_and_travel_not_disjoint_ink() {
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let toast = tree.toast(Some(root)).unwrap();
        tree.show_toast(toast, "Saved", 1000);
        tree.update(&screen(), &THEME, Rect::new(0, 0, W, H));
        let root_index = usize::from(root.index);
        let toast_index = usize::from(toast.index);
        let panel = tree.nodes[toast_index].rect;
        let travel = tree.toast_travel(toast_index);
        assert!(!panel.is_empty());
        assert!(tree.toast_covers_ink(root_index, panel, &THEME));
        let lower_travel = Rect::new(panel.x, panel.bottom(), 1, 1);
        assert!(!travel.intersect(&lower_travel).is_empty());
        assert!(tree.toast_covers_ink(root_index, lower_travel, &THEME));
        let disjoint = Rect::new(travel.x.saturating_sub(2), travel.y, 1, 1);
        assert!(!tree.toast_covers_ink(root_index, disjoint, &THEME));
        fn wide_shadow(
            theme: &Theme,
            _: crate::theme::Class,
            kind: crate::theme::PanelKind,
        ) -> crate::PanelStyle {
            let mut plain = *theme;
            plain.hooks.panel = None;
            let mut panel = plain.panel(kind);
            panel.shadow = Some(fusuma_render::Shadow::drop(100, 100, 100));
            panel
        }
        let mut custom = THEME;
        custom.elevation_style = crate::ElevationStyle::Off;
        custom.hooks.panel = Some(wide_shadow);
        assert!(
            tree.toast_covers_ink(root_index, disjoint, &custom),
            "unbounded custom shadow retains the global veto"
        );
        tree.hide_toast(toast);
        assert!(tree.toast_covers_ink(root_index, panel, &THEME));
        tree.advance(&THEME, THEME.motion.normal_ms.saturating_mul(2));
        assert!(!tree.toast_covers_ink(root_index, panel, &THEME));
    }

    const THEME: Theme = crate::theme::BITMAP_TEST;
    const W: u32 = 160;
    const H: u32 = 120;

    fn screen() -> Rgba {
        sumie::new(W, H).unwrap()
    }

    fn app() -> (Tree<8>, NodeId, NodeId, NodeId) {
        let mut t = Tree::<8>::new();
        let root = t
            .column(
                None,
                Style::new()
                    .padding(10)
                    .gap(8)
                    .align(CrossAlign::Start)
                    .background(Surface::Surface)
                    .round(Round::Medium),
            )
            .unwrap();
        let title = t.label(Some(root), "Hi", TextRole::Title).unwrap();
        let primary = t.button(Some(root), "OK", ButtonVariant::Primary).unwrap();
        t.set_style(primary, Style::new().width(Length::Fixed(100)));
        let secondary = t
            .button(Some(root), "No", ButtonVariant::Secondary)
            .unwrap();
        t.set_style(secondary, Style::new().width(Length::Fixed(100)));
        (t, title, primary, secondary)
    }

    fn frame(t: &mut Tree<8>, s: &mut Rgba) {
        t.update(s, &THEME, Rect::new(0, 0, W, H));
        s.clear(THEME.colors.background).unwrap();
        t.paint(s, &THEME).unwrap();
    }

    /// A point inside a button, left of its centred label, away from the rounded corners.
    fn edge_of(t: &Tree<8>, id: NodeId) -> (i32, i32) {
        let r = t.rect(id).unwrap();
        (r.x + 8, r.y + (r.h / 2) as i32)
    }

    #[test]
    fn regression_material3_focus_and_drag_use_content_state_layers() {
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new().padding(10)).unwrap();
        let id = tree
            .button(Some(root), "OK", ButtonVariant::Primary)
            .unwrap();
        let screen = screen();
        let theme = Theme::MATERIAL3;
        tree.update(&screen, &theme, Rect::new(0, 0, W, H));
        let i = tree.slot(id).unwrap();
        tree.key(crate::Key::Next);
        assert_eq!(
            tree.button_look(i, &theme).unwrap().background,
            crate::state_layer(theme.colors.primary, theme.colors.on_primary, 100)
        );
        let r = tree.rect(id).unwrap();
        let p = Point::new(r.x + 1, r.y + 1);
        tree.drag_begin(i, p, p);
        assert_eq!(
            tree.button_look(i, &theme).unwrap().background,
            crate::state_layer(theme.colors.primary, theme.colors.on_primary, 160)
        );
        tree.drag_end(None);
        assert_eq!(
            tree.button_look(i, &theme).unwrap().background,
            crate::state_layer(theme.colors.primary, theme.colors.on_primary, 100)
        );
    }

    #[test]
    fn a_gradient_surface_fades_from_its_first_colour_to_its_second_down_the_box() {
        use crate::theme::Fade;
        for fade in [Fade::Sheen, Fade::Primary, Fade::Tone(crate::Tone::Danger)] {
            let mut t: Tree<8> = Tree::new();
            let root = t
                .column(
                    None,
                    Style::new()
                        .width(Length::Fixed(60))
                        .height(Length::Fixed(100))
                        .background(Surface::Gradient(fade)),
                )
                .unwrap();
            let mut s = screen();
            frame(&mut t, &mut s);
            let r = t.rect(root).unwrap();
            let (top, bottom) = THEME.fade_ends(fade);
            let near = |a: Color, b: Color| {
                [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
                    .iter()
                    .all(|&(x, y)| x.abs_diff(y) <= 8)
            };
            let at = |dy: i32| s.pixel(r.x + 30, r.y + dy).unwrap();
            assert!(near(at(1), top), "{fade:?} starts at its first colour");
            assert!(
                near(at(r.h as i32 - 1), bottom),
                "{fade:?} ends at its second colour: {:?} vs {bottom:?}",
                at(r.h as i32 - 1)
            );
            let mid = at(r.h as i32 / 2);
            assert!(
                mid != top && mid != bottom,
                "{fade:?} is between at the middle: {mid:?}"
            );
        }
        // A plain surface is one colour.
        assert_eq!(THEME.gradient(Surface::Surface), None);
    }

    #[test]
    fn text_on_a_fade_is_the_text_of_its_first_colour() {
        use crate::theme::Fade;
        assert_eq!(
            THEME.text_on(Surface::Gradient(Fade::Primary)),
            THEME.text_on(Surface::Primary)
        );
        assert_eq!(
            THEME.text_on(Surface::Gradient(Fade::Tone(crate::Tone::Danger))),
            THEME.text_on(Surface::Tone(crate::Tone::Danger))
        );
        assert_eq!(THEME.text_on(Surface::Gradient(Fade::Sheen)), None);
        assert_eq!(
            THEME.surface(Surface::Gradient(Fade::Sheen)),
            Some(THEME.colors.surface_raised)
        );
    }

    #[test]
    fn paints_containers_and_buttons_in_the_theme_colours() {
        let (mut t, _, primary, secondary) = app();
        let mut s = screen();
        frame(&mut t, &mut s);
        let at = |s: &Rgba, (x, y)| s.pixel(x, y).unwrap();
        assert_eq!(at(&s, edge_of(&t, primary)), THEME.colors.primary);
        assert_eq!(at(&s, edge_of(&t, secondary)), THEME.colors.surface_raised);
        // Inside the container, between the widgets, and outside of it.
        let panel = t.rect(t.root().unwrap()).unwrap();
        assert_eq!(
            s.pixel(panel.x + 5, panel.y + 50).unwrap(),
            THEME.colors.surface
        );
        assert_eq!(
            s.pixel(0, 0).unwrap(),
            THEME.colors.background,
            "the panel's rounded corner shows the page behind it"
        );
    }

    #[test]
    fn a_secondary_button_has_an_outline_and_a_primary_one_has_none() {
        let (mut t, _, primary, secondary) = app();
        let mut s = screen();
        frame(&mut t, &mut s);
        let sr = t.rect(secondary).unwrap();
        assert_eq!(
            s.pixel(sr.x + (sr.w / 2) as i32, sr.y).unwrap(),
            THEME.colors.border
        );
        let pr = t.rect(primary).unwrap();
        assert_eq!(
            s.pixel(pr.x + (pr.w / 2) as i32 + 30, pr.y).unwrap(),
            THEME.colors.primary
        );
    }

    #[test]
    fn the_label_text_is_drawn_inside_its_box() {
        let (mut t, title, _, _) = app();
        let mut s = screen();
        frame(&mut t, &mut s);
        let r = t.rect(title).unwrap();
        let lit = |c: Color| c == THEME.colors.text;
        let inside =
            (r.x..r.right()).any(|x| (r.y..r.bottom()).any(|y| lit(s.pixel(x, y).unwrap())));
        assert!(inside, "text pixels inside {r:?}");
        let below = (r.x..r.right())
            .any(|x| (r.bottom()..r.bottom() + 4).any(|y| lit(s.pixel(x, y).unwrap())));
        assert!(!below);
    }

    #[test]
    fn a_press_shows_at_once_and_a_hover_fades_in() {
        let (mut t, _, primary, _) = app();
        let mut s = screen();
        frame(&mut t, &mut s);
        let spot = edge_of(&t, primary);
        let pr = t.rect(primary).unwrap();
        let centre = Point::new(pr.x + (pr.w / 2) as i32, pr.y + (pr.h / 2) as i32);
        t.pointer(Pointer::Move(centre));
        t.advance(&THEME, THEME.motion.fast_ms / 3);
        frame(&mut t, &mut s);
        let mid = s.pixel(spot.0, spot.1).unwrap();
        assert_ne!(mid, THEME.colors.primary);
        assert_ne!(mid, THEME.colors.primary_hover, "part-way: neither end");
        t.advance(&THEME, 1000);
        frame(&mut t, &mut s);
        assert_eq!(s.pixel(spot.0, spot.1).unwrap(), THEME.colors.primary_hover);
        t.pointer(Pointer::Down(centre));
        frame(&mut t, &mut s);
        assert_eq!(
            s.pixel(spot.0, spot.1).unwrap(),
            THEME.colors.primary_active,
            "no waiting for the fade"
        );
    }

    #[test]
    fn a_disabled_button_looks_disabled() {
        let (mut t, _, primary, _) = app();
        t.set_enabled(primary, false);
        let mut s = screen();
        frame(&mut t, &mut s);
        assert_eq!(
            s.pixel(edge_of(&t, primary).0, edge_of(&t, primary).1)
                .unwrap(),
            THEME.colors.surface
        );
    }

    #[test]
    fn painting_clears_the_redraw_request_and_changes_ask_for_a_new_one() {
        let (mut t, title, _, _) = app();
        let mut s = screen();
        assert!(t.needs_frame());
        frame(&mut t, &mut s);
        assert!(!t.needs_frame(), "everything is drawn");
        t.set_text(title, "Hello");
        assert!(t.needs_frame());
        frame(&mut t, &mut s);
        assert!(!t.needs_frame());
    }

    #[test]
    fn a_light_theme_paints_light_colours() {
        let (mut t, _, primary, _) = app();
        let mut s = screen();
        t.update(&s, &Theme::LIGHT, Rect::new(0, 0, W, H));
        s.clear(Theme::LIGHT.colors.background).unwrap();
        t.paint(&mut s, &Theme::LIGHT).unwrap();
        let (x, y) = edge_of(&t, primary);
        assert_eq!(s.pixel(x, y).unwrap(), Theme::LIGHT.colors.primary);
    }

    #[test]
    fn mixing_colours_and_outlines() {
        let (a, b) = (Color::rgb(0, 100, 255), Color::rgb(200, 100, 55));
        assert_eq!(mix(a, b, Fx::ZERO), a);
        assert_eq!(mix(a, b, Fx::ONE), b);
        assert_eq!(mix(a, b, Fx::HALF), Color::rgb(100, 100, 155));
        assert_eq!(
            mix(a, b, Fx::from_int(9)),
            Color::rgb(255, 100, 0),
            "clamped to a valid colour"
        );
        assert_eq!(mix_border(None, None, Fx::HALF), None);
        assert_eq!(mix_border(Some(a), None, Fx::from_ratio(1, 4)), Some(a));
        assert_eq!(mix_border(Some(a), None, Fx::from_ratio(3, 4)), None);
        assert_eq!(
            mix_border(Some(a), Some(b), Fx::HALF),
            Some(Color::rgb(100, 100, 155))
        );
    }

    #[test]
    fn a_rounded_scroll_box_cuts_its_rows_at_its_round_corners() {
        let bg = THEME.colors.background;
        let corner = |round: Round| {
            let mut t = Tree::<8>::new();
            let root = t
                .column(None, Style::new().align(CrossAlign::Stretch))
                .unwrap();
            let sc = t
                .scroll(
                    Some(root),
                    Style::new()
                        .height(Length::Fixed(60))
                        .align(CrossAlign::Stretch)
                        .round(round),
                )
                .unwrap();
            t.column(
                Some(sc),
                Style::new()
                    .height(Length::Fixed(200))
                    .background(Surface::Surface),
            )
            .unwrap();
            let mut s = screen();
            t.update(&s, &THEME, Rect::new(0, 0, W, H));
            s.clear(bg).unwrap();
            t.paint(&mut s, &THEME).unwrap();
            let at = t.rect(sc).unwrap();
            (
                s.pixel(at.x, at.y).unwrap(),
                s.pixel(at.x + 30, at.y + 30).unwrap(),
            )
        };
        let (square, inside) = corner(Round::None);
        assert_ne!(square, bg, "the row reaches the corner of a square box");
        assert_ne!(inside, bg);
        let (cut, inside) = corner(Round::Large);
        assert_eq!(cut, bg, "a round corner shows what is behind it");
        assert_ne!(inside, bg, "the middle still shows the row");
    }

    #[test]
    fn empty_and_off_screen_trees_paint_without_error() {
        let mut empty = Tree::<2>::new();
        empty.paint(&mut screen(), &THEME).unwrap();
        let (mut t, _, _, _) = app();
        let mut s = screen();
        t.update(&s, &THEME, Rect::new(i32::MAX - 5, i32::MIN, 40, 40));
        t.paint(&mut s, &THEME).unwrap();
        t.update(&s, &THEME, Rect::new(0, 0, 0, 0));
        t.paint(&mut s, &THEME).unwrap();
    }

    #[test]
    fn the_integer_and_the_anti_aliased_backends_agree_on_layout_and_flat_colour() {
        let (mut a, _, primary, secondary) = app();
        let (mut b, ..) = app();
        let mut small = screen();
        frame(&mut a, &mut small);
        let mut rgba = sumie::new(W, H).unwrap();
        b.update(&rgba, &THEME, Rect::new(0, 0, W, H));
        rgba.clear(THEME.colors.background).unwrap();
        b.paint(&mut rgba, &THEME).unwrap();
        // Text is measured by the same fonts, so the layouts are identical.
        for id in [primary, secondary] {
            assert_eq!(a.rect(id), b.rect(id));
        }
        let near = |p: Color, q: Color| {
            p.r.abs_diff(q.r) <= 10 && p.g.abs_diff(q.g) <= 10 && p.b.abs_diff(q.b) <= 10
        };
        for id in [primary, secondary] {
            let (x, y) = edge_of(&a, id);
            assert!(
                near(small.pixel(x, y).unwrap(), rgba.pixel(x, y).unwrap()),
                "{x},{y}"
            );
        }
    }

    #[test]
    fn invalidating_repaints_everything_and_an_empty_tree_ignores_it() {
        let (mut t, ..) = app();
        let mut s = screen();
        frame(&mut t, &mut s);
        assert!(!t.needs_frame() && t.take_damage().is_none());
        t.invalidate();
        assert!(t.needs_frame());
        assert_eq!(t.take_damage(), t.rect(t.root().unwrap()));
        Tree::<2>::new().invalidate();
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let linear = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let lum = |c: Color| 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b);
        let (a, b) = (lum(a), lum(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn regression_glass_text_and_controls_contrast_over_extreme_backdrops() {
        let bounds = Rect::new(0, 0, 80, 60);
        let (mut worst_body, mut worst_control) = (f64::INFINITY, f64::INFINITY);
        for dark in [true, false] {
            let mut theme = Theme::GLASS
                .with_colors(crate::Palette::GLASS.colors(dark))
                .with_frost(14, 0);
            theme.decor.edge_light = 0;
            for ground in [Color::BLACK, Color::WHITE] {
                for surface in [Surface::Frost, Surface::Surface, Surface::Raised] {
                    let mut tree = Tree::<4>::new();
                    tree.column(
                        None,
                        Style::new()
                            .width(Length::Fixed(80))
                            .height(Length::Fixed(60))
                            .background(surface),
                    )
                    .unwrap();
                    let mut r = sumie::new(80, 60).unwrap();
                    tree.update(&r, &theme, bounds);
                    r.clear(ground).unwrap();
                    tree.paint(&mut r, &theme).unwrap();
                    let fill = r.pixel(40, 30).unwrap();
                    let body = contrast(theme.colors.text, fill);
                    worst_body = worst_body.min(body);
                    assert!(body >= 4.5, "{dark} {ground:?} {surface:?}: body {body}");
                    for ink in [theme.colors.border_strong, theme.colors.primary] {
                        let control = contrast(ink, fill);
                        worst_control = worst_control.min(control);
                        assert!(
                            control >= 3.0,
                            "{dark} {ground:?} {surface:?}: {ink:?} control {control}"
                        );
                    }
                }
            }
        }
        std::println!("glass worst body {worst_body:.3}:1, controls {worst_control:.3}:1");
    }

    #[test]
    fn regression_glass_edge_is_brighter_at_the_top_and_left() {
        let bounds = Rect::new(0, 0, 80, 60);
        let mut tree = Tree::<4>::new();
        tree.column(
            None,
            Style::new()
                .width(Length::Fixed(80))
                .height(Length::Fixed(60))
                .background(Surface::Frost),
        )
        .unwrap();
        let mut plain_theme = Theme::GLASS.with_frost(0, 255);
        plain_theme.decor.edge_light = 0;
        let mut lit_theme = plain_theme;
        lit_theme.decor.edge_light = 180;
        let mut plain = sumie::new(80, 60).unwrap();
        let mut lit = sumie::new(80, 60).unwrap();
        tree.update(&plain, &plain_theme, bounds);
        plain.clear(Color::BLACK).unwrap();
        tree.paint(&mut plain, &plain_theme).unwrap();
        lit.clear(Color::BLACK).unwrap();
        tree.paint(&mut lit, &lit_theme).unwrap();
        let lift =
            |x, y| i32::from(lit.pixel(x, y).unwrap().r) - i32::from(plain.pixel(x, y).unwrap().r);
        assert!(
            lift(40, 0) > lift(40, 59),
            "top {} bottom {}",
            lift(40, 0),
            lift(40, 59)
        );
        assert!(
            lift(0, 30) > lift(79, 30),
            "left {} right {}",
            lift(0, 30),
            lift(79, 30)
        );
        assert!(
            lift(40, 2) > lift(40, 30),
            "inner glow reaches inside: edge {} inner {} middle {}",
            lift(40, 0),
            lift(40, 2),
            lift(40, 30)
        );
    }

    #[test]
    fn regression_opt_in_scene_is_redrawn_under_damaged_glass() {
        let bounds = Rect::new(0, 0, 100, 60);
        let theme = Theme::GLASS;
        let mut tree = Tree::<8>::new();
        let root = tree
            .column(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(60)),
            )
            .unwrap();
        let pane = tree
            .column(
                Some(root),
                Style::new()
                    .width(Length::Fixed(80))
                    .height(Length::Fixed(50))
                    .background(Surface::Surface)
                    .round(Round::Medium),
            )
            .unwrap();
        let label = tree.label(Some(pane), "Old", TextRole::Body).unwrap();
        let mut partial = sumie::new(100, 60).unwrap();
        tree.update(&partial, &theme, bounds);
        tree.paint_frame(&mut partial, &theme, bounds).unwrap();
        assert_eq!(tree.backdrop(), crate::Backdrop::None);
        let before = partial.pixel(90, 20).unwrap();
        assert_eq!(
            before, theme.colors.background,
            "no scene is painted by default"
        );
        tree.set_backdrop(theme.decor.backdrop);
        assert!(tree.needs_frame());
        tree.update(&partial, &theme, bounds);
        tree.paint_frame(&mut partial, &theme, bounds).unwrap();
        assert_ne!(before, partial.pixel(90, 20).unwrap());
        tree.set_backdrop(theme.decor.backdrop);
        assert!(!tree.needs_frame());
        assert!(
            tree.paint_frame(&mut partial, &theme, bounds)
                .unwrap()
                .is_none(),
            "a still page reuses its picture"
        );
        tree.set_text(label, "New text");
        tree.update(&partial, &theme, bounds);
        tree.paint_frame(&mut partial, &theme, bounds).unwrap();
        let mut full = sumie::new(100, 60).unwrap();
        full.clear(theme.colors.background).unwrap();
        tree.paint(&mut full, &theme).unwrap();
        for y in 0..60 {
            for x in 0..100 {
                assert_eq!(partial.pixel(x, y), full.pixel(x, y), "at {x},{y}");
            }
        }
    }

    /// A page of two colour halves with a frosted box over the seam, and the text node under its left corner.
    #[cfg(feature = "box-model")]
    fn frosted_page(frost: Surface) -> (Tree<16>, NodeId) {
        use crate::tree::Pin;
        let mut t: Tree<16> = Tree::new();
        let root = t
            .row(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(60)),
            )
            .unwrap();
        t.column(
            Some(root),
            Style::new()
                .width(Length::Fill(1))
                .height(Length::Fill(1))
                .background(Surface::Tone(crate::Tone::Danger)),
        )
        .unwrap();
        let label = t
            .column(
                Some(root),
                Style::new()
                    .width(Length::Fill(1))
                    .height(Length::Fill(1))
                    .background(Surface::Tone(crate::Tone::Success)),
            )
            .unwrap();
        let note = t.label(Some(label), "ab", TextRole::Body).unwrap();
        t.column(
            Some(root),
            Style::new()
                .width(Length::Fixed(50))
                .height(Length::Fixed(36))
                .background(frost)
                .pin(Pin::TopLeft, 25, 12),
        )
        .unwrap();
        (t, note)
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_glass_uses_blur_and_saturation_of_the_backdrop() {
        let draw = |blur: u8, saturation: u16| {
            let (mut tree, _) = frosted_page(Surface::Frost);
            let mut theme = Theme::GLASS.with_frost(blur, 0);
            theme.decor.frost_panels = false;
            theme.decor.frost_saturation = saturation;
            theme.decor.edge_light = 0;
            let mut r = sumie::new(100, 60).unwrap();
            tree.update(&r, &theme, Rect::new(0, 0, 100, 60));
            r.clear(theme.colors.background).unwrap();
            tree.paint(&mut r, &theme).unwrap();
            r
        };
        let plain = draw(0, 1000);
        let blur = draw(14, 1000);
        let saturated = draw(0, 2000);
        let different = |a: &sumie::Rgba, b: &sumie::Rgba| {
            (12..48).any(|y| (25..75).any(|x| a.pixel(x, y) != b.pixel(x, y)))
        };
        assert!(
            different(&plain, &blur),
            "the seam is blurred through the panel"
        );
        assert!(
            different(&plain, &saturated),
            "the background colour is saturated through the panel"
        );
    }

    #[cfg(feature = "box-model")]
    type Layered = sumie::Embedded<sumie::Frame<std::vec::Vec<u16>>, std::vec::Vec<u16>>;

    #[cfg(feature = "box-model")]
    fn layered(w: u32, h: u32, room: usize) -> Layered {
        sumie::Embedded::with_layers(
            sumie::Frame::new(w as u16, h as u16, std::vec![0u16; (w * h) as usize]).unwrap(),
            std::vec![0u16; room],
        )
    }

    #[cfg(feature = "box-model")]
    fn apart(a: Color, b: Color) -> u32 {
        u32::from(a.r.abs_diff(b.r)) + u32::from(a.g.abs_diff(b.g)) + u32::from(a.b.abs_diff(b.b))
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_frosted_box_blurs_the_seam_under_it_and_is_nearly_solid_where_nothing_can_blur() {
        let seam = |frost: Surface, room: usize| {
            let (mut t, _) = frosted_page(frost);
            let mut s = layered(100, 60, room);
            t.update(&s, &THEME, Rect::new(0, 0, 100, 60));
            s.clear(THEME.colors.background).unwrap();
            t.paint(&mut s, &THEME).unwrap();
            (s.pixel(46, 30).unwrap(), s.pixel(54, 30).unwrap())
        };
        // A plain card over the seam: the two sides are both the card colour, so no seam shows.
        let (a, b) = seam(Surface::Surface, 4000);
        assert!(apart(a, b) <= 6, "a card hides the seam");
        // Frost with room to blur: the seam shows through, soft (the two sides are not the same colour, and they lie
        // between what is under them).
        let (fa, fb) = seam(Surface::Frost, 4000);
        assert!(
            apart(fa, fb) > apart(a, b) + 6,
            "the glass lets the colours through: {fa:?} {fb:?}"
        );
        // Without room the glass is nearly solid: it shows less of what is under it than with the blur.
        let (na, nb) = seam(Surface::Frost, 0);
        assert!(
            apart(na, nb) < apart(fa, fb),
            "no room, no blur: {na:?} {nb:?}"
        );
        assert!(
            apart(na, nb) <= 20,
            "and the card colour is nearly all there is"
        );
        // The blur is soft: the pixels one step either side of the seam differ less than the colours below them do.
        let (mut t, _) = frosted_page(Surface::Frost);
        let mut s = layered(100, 60, 4000);
        t.update(&s, &THEME, Rect::new(0, 0, 100, 60));
        s.clear(THEME.colors.background).unwrap();
        t.paint(&mut s, &THEME).unwrap();
        let (l, r) = (s.pixel(49, 30).unwrap(), s.pixel(50, 30).unwrap());
        let (ul, ur) = (s.pixel(10, 30).unwrap(), s.pixel(90, 30).unwrap());
        assert!(
            apart(l, r) * 4 < apart(ul, ur),
            "the seam is soft: {l:?} {r:?}"
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_fading_node_on_a_renderer_with_no_room_for_layers_is_there_or_not_and_never_fills_the_layer_stack()
     {
        let mut t = Tree::<8>::new();
        let root = t.column(None, Style::new().padding(10)).unwrap();
        let b = t
            .button(Some(root), "Go", crate::ButtonVariant::Primary)
            .unwrap();
        let bounds = Rect::new(0, 0, 100, 60);
        let mut s = layered(100, 60, 0);
        t.update(&s, &THEME, bounds);
        let at = {
            let r = t.rect(b).unwrap();
            (r.x + 3, r.y + 3)
        };
        // What is there with nothing of the button: the page under it.
        let page = {
            t.fade_to(b, 0, 1);
            t.advance(&THEME, 5);
            s.clear(THEME.colors.background).unwrap();
            t.paint(&mut s, &THEME).unwrap();
            t.fade_to(b, 255, 1);
            t.advance(&THEME, 5);
            s.pixel(at.0, at.1).unwrap()
        };
        let shown = |t: &mut Tree<8>, s: &mut Layered| {
            s.clear(THEME.colors.background).unwrap();
            t.paint(s, &THEME).unwrap();
            s.pixel(at.0, at.1).unwrap() != page
        };
        // Far more frames than the layer stack is deep: each one begins and ends its layer.
        t.fade_to(b, 200, 50);
        t.advance(&THEME, 50);
        for _ in 0..40 {
            assert!(shown(&mut t, &mut s), "more than half there: drawn");
            t.add_damage(bounds);
        }
        t.fade_to(b, 60, 1);
        t.advance(&THEME, 5);
        for _ in 0..40 {
            t.add_damage(bounds);
            assert!(!shown(&mut t, &mut s), "less than half there: left out");
        }
        // With room to keep the picture under it, the same node is drawn faded, not left out.
        let mut roomy = layered(100, 60, 4000);
        t.add_damage(bounds);
        assert!(shown(&mut t, &mut roomy), "faded, as one");
        for _ in 0..20 {
            t.add_damage(bounds);
            assert!(shown(&mut t, &mut roomy));
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn a_change_behind_a_frosted_box_draws_the_whole_box_again_and_the_picture_is_the_full_picture()
    {
        let screen = Rect::new(0, 0, 100, 60);
        let (mut t, note) = frosted_page(Surface::Frost);
        let mut s = layered(100, 60, 4000);
        t.update(&s, &THEME, screen);
        t.paint_frame(&mut s, &THEME, screen).unwrap();
        // The text under the box's right edge changes: a small damage that touches the glass.
        t.set_text(note, "a much longer note");
        t.update(&s, &THEME, screen);
        let shown = t.paint_frame(&mut s, &THEME, screen).unwrap().unwrap();
        let glass = Rect::new(25, 12, 50, 36);
        assert!(
            shown.intersect(&glass) == glass,
            "the glass is in what is shown: {shown:?}"
        );
        // The same state drawn from nothing.
        let mut whole = layered(100, 60, 4000);
        t.update(&whole, &THEME, screen);
        whole.clear(THEME.colors.background).unwrap();
        t.paint(&mut whole, &THEME).unwrap();
        for y in 0..60 {
            for x in 0..100 {
                assert_eq!(s.pixel(x, y), whole.pixel(x, y), "at {x},{y}");
            }
        }
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_frost_damage_finds_a_live_pane_after_earlier_slots_are_removed() {
        let mut tree = Tree::<16>::new();
        let root = tree
            .row(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(40)),
            )
            .unwrap();
        let mut spare = [root; 6];
        for id in &mut spare {
            *id = tree.column(Some(root), Style::new()).unwrap();
        }
        let pane = tree
            .column(
                Some(root),
                Style::new()
                    .width(Length::Fixed(30))
                    .height(Length::Fixed(20))
                    .background(Surface::Frost)
                    .pin(crate::Pin::TopLeft, 20, 10),
            )
            .unwrap();
        for id in spare {
            assert!(tree.remove(id));
        }
        tree.update(&screen(), &THEME, Rect::new(0, 0, 100, 40));
        let damage = Rect::new(25, 15, 2, 2);
        assert_eq!(
            tree.grown_for_frost(damage, &THEME),
            Rect::new(20, 10, 30, 20)
        );
        assert!(tree.remove(pane));
        assert_eq!(
            tree.grown_for_frost(damage, &THEME),
            damage,
            "a deleted pane contributes nothing"
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn regression_frost_damage_grows_through_long_reverse_order_chains() {
        let mut tree = Tree::<16>::new();
        let root = tree
            .row(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(40)),
            )
            .unwrap();
        for x in [60, 50, 40, 30, 20, 10, 0] {
            tree.column(
                Some(root),
                Style::new()
                    .width(Length::Fixed(20))
                    .height(Length::Fixed(20))
                    .background(Surface::Frost)
                    .pin(crate::Pin::TopLeft, x, 0),
            )
            .unwrap();
        }
        let r = screen();
        tree.update(&r, &THEME, Rect::new(0, 0, 100, 40));
        assert_eq!(
            tree.grown_for_frost(Rect::new(1, 1, 1, 1), &THEME),
            Rect::new(0, 0, 80, 20)
        );
    }

    #[cfg(feature = "box-model")]
    #[test]
    fn frost_grows_a_part_to_take_in_every_box_it_touches_and_leaves_a_part_that_misses_alone() {
        let screen = Rect::new(0, 0, 100, 60);
        let (mut t, _) = frosted_page(Surface::Frost);
        let s = layered(100, 60, 4000);
        t.update(&s, &THEME, screen);
        let glass = Rect::new(25, 12, 50, 36);
        let hit = Rect::new(60, 20, 10, 10);
        assert_eq!(t.grown_for_frost(hit, &THEME), hit.union(&glass));
        assert_eq!(
            t.grown_for_frost(glass, &THEME),
            glass,
            "a part that holds it already"
        );
        let miss = Rect::new(80, 50, 5, 5);
        assert_eq!(t.grown_for_frost(miss, &THEME), miss);
        // A second pane that only the first one's growth reaches is taken in too.
        let mut two: Tree<16> = Tree::new();
        let root = two
            .row(
                None,
                Style::new()
                    .width(Length::Fixed(100))
                    .height(Length::Fixed(60)),
            )
            .unwrap();
        // The farthest pane first, so one pass over the nodes is not enough.
        for (w, x) in [(30, 50), (30, 25), (30, 0)] {
            two.column(
                Some(root),
                Style::new()
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(20))
                    .background(Surface::Frost)
                    .pin(crate::tree::Pin::TopLeft, x, 10),
            )
            .unwrap();
        }
        two.update(&s, &THEME, screen);
        let poke = Rect::new(2, 12, 4, 4);
        assert_eq!(
            two.grown_for_frost(poke, &THEME),
            Rect::new(0, 10, 80, 20),
            "the pane the poke touches, and the ones that touch it, and theirs"
        );
        let (mut plain, _) = frosted_page(Surface::Surface);
        plain.update(&s, &THEME, screen);
        assert_eq!(
            plain.grown_for_frost(hit, &THEME),
            hit,
            "a card is no glass in a plain theme"
        );
        assert_eq!(
            plain.grown_for_frost(hit, &Theme::GLASS),
            hit.union(&glass),
            "the same card is frosted in Glass"
        );
    }
}
