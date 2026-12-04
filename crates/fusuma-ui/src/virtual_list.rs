//! Virtual lists: hundreds or thousands of rows in a tree that has room for a few. The list is a scroll container
//! with a spacer above and below a small pool of rows; the spacers are as tall as the rows that are not there, so the
//! scrollbar and the offsets are those of the whole list, and as the list scrolls the pool is moved along it. The
//! app asks [`Tree::virtual_window`] before each frame and puts the text of the rows it names into the pool's rows.

use crate::tree::{BuildError, CrossAlign, Flags, Kind, Length, NodeId, Style, Tree};

/// Most virtual lists one tree keeps track of.
pub const MAX_LISTS: usize = 2;

/// What a virtual list is and where its window is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Virt {
    list: NodeId,
    count: u32,
    row_h: u32,
    pool: u32,
    /// The index of the first row in the pool.
    first: u32,
    /// Rows of different heights: the height of row `i`; `None` is `row_h` for all.
    heights: Option<fn(usize) -> u32>,
    /// With `heights`: the pixels above row `first`, and the height of the whole list.
    above: u64,
    total: u64,
    /// The `first` the pool's rows were last filled for ([`Tree::virtual_shown`]); `u32::MAX` before the first time.
    shown: u32,
}

/// The rows that are in the pool now: row `first + k` is the pool's row number `k`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// The index of the first row of the pool in the list.
    pub first: usize,
    /// How many rows of the pool have something to show (fewer than the pool at the end of a short list).
    pub rows: usize,
}

impl Virt {
    fn rows(&self) -> u32 {
        self.pool.min(self.count)
    }

    /// The height of row `i`.
    fn height_of(&self, i: u32) -> u32 {
        self.heights.map_or(self.row_h, |f| f(i as usize).max(1))
    }

    /// The last index the pool may start at.
    fn last_first(&self) -> u32 {
        self.count.saturating_sub(self.rows())
    }

    /// The first index of the pool for a list scrolled `offset` pixels, and the pixels above it. With heights it walks
    /// from where the pool is now, so a small scroll costs a few rows, not the whole list.
    fn first_for(&self, offset: i32) -> (u32, u64) {
        let offset = u64::try_from(offset.max(0)).unwrap_or(0);
        if self.heights.is_none() {
            let at =
                (offset / u64::from(self.row_h.max(1))).min(u64::from(self.last_first())) as u32;
            return (at, u64::from(at) * u64::from(self.row_h));
        }
        let (mut first, mut above) = (self.first.min(self.last_first()), self.above);
        while first > 0 && above > offset {
            first -= 1;
            above -= u64::from(self.height_of(first));
        }
        while first < self.last_first() && above + u64::from(self.height_of(first)) <= offset {
            above += u64::from(self.height_of(first));
            first += 1;
        }
        (first, above)
    }

    /// The height of all the rows, for rows of different heights.
    fn sum(&self) -> u64 {
        (0..self.count).map(|i| u64::from(self.height_of(i))).sum()
    }
}

impl<const N: usize> Tree<N> {
    /// Adds a virtual list of `count` rows, each `row_h` pixels high, kept in a pool of `pool` row nodes (enough for
    /// the view and one more: `view_height / row_h + 2`). `style` gives the size, which should be fixed or filling
    /// (a list that grows to its content would grow to all of it); its gap is not used. Bind the rows with
    /// [`virtual_window`](Self::virtual_window) before every frame.
    ///
    /// # Errors
    /// [`BuildError`] when the nodes cannot be added there, or the tree already holds the most virtual lists.
    pub fn virtual_list(
        &mut self,
        parent: Option<NodeId>,
        style: Style,
        count: usize,
        row_h: u32,
        pool: usize,
    ) -> Result<NodeId, BuildError> {
        self.make_virtual(parent, style, count, row_h, pool, false)
    }

    /// Like [`virtual_list`](Self::virtual_list), but each row of the pool is an empty box, `row_h` high and as wide as the
    /// list, for the caller to build a row into (any widgets): the first child of
    /// each of [`virtual_rows`](Self::virtual_rows). The rows are the caller's to bind to the window.
    ///
    /// # Errors
    /// [`BuildError`] when the nodes cannot be added there, or the tree already holds the most virtual lists.
    pub fn virtual_list_of_boxes(
        &mut self,
        parent: Option<NodeId>,
        style: Style,
        count: usize,
        row_h: u32,
        pool: usize,
    ) -> Result<NodeId, BuildError> {
        self.make_virtual(parent, style, count, row_h, pool, true)
    }

    fn make_virtual(
        &mut self,
        parent: Option<NodeId>,
        style: Style,
        count: usize,
        row_h: u32,
        pool: usize,
        boxes: bool,
    ) -> Result<NodeId, BuildError> {
        let slot = self
            .virts
            .iter()
            .position(Option::is_none)
            .ok_or(BuildError::Full)?;
        let list = self.scroll(parent, style.gap(0).align(CrossAlign::Stretch))?;
        let virt = Virt {
            list,
            count: u32::try_from(count).unwrap_or(u32::MAX),
            row_h: row_h.max(1),
            pool: u32::try_from(pool.max(1)).unwrap_or(u32::MAX),
            first: 0,
            heights: None,
            above: 0,
            total: 0,
            shown: u32::MAX,
        };
        self.spacer(Some(list), Style::new().height(Length::Fixed(0)))?;
        for _ in 0..virt.rows() {
            if boxes {
                let row = Style::new()
                    .width(Length::Fill(1))
                    .align(CrossAlign::Stretch);
                self.column(Some(list), row)?;
            } else {
                self.list_item(Some(list), "", false)?;
            }
        }
        self.spacer(Some(list), Style::new().height(Length::Fixed(0)))?;
        self.virts[slot] = Some(virt);
        self.apply_virtual(slot);
        Ok(list)
    }

    fn virt_slot(&self, list: NodeId) -> Option<usize> {
        self.virts
            .iter()
            .position(|v| v.is_some_and(|v| v.list == list))
            .filter(|_| self.slot(list).is_some())
    }

    /// The window of virtual list `list` for where it is scrolled now: moves the pool along the list (the spacers
    /// change size) and says which rows are in it. Call it before each frame and put the text of row
    /// `first + k` into the pool's row `k` ([`virtual_rows`](Self::virtual_rows)).
    pub fn virtual_window(&mut self, list: NodeId) -> Option<Window> {
        let s = self.virt_slot(list)?;
        let i = self.slot(list)?;
        let offset = match self.nodes[i].kind {
            Kind::Scroll { offset, .. } => offset,
            _ => 0,
        };
        let v = self.virts[s]?;
        let (first, above) = v.first_for(offset);
        if first != v.first {
            if let Some(v) = &mut self.virts[s] {
                v.first = first;
                v.above = above;
            }
            self.apply_virtual(s);
        }
        let v = self.virts[s]?;
        Some(Window {
            first: v.first as usize,
            rows: v.rows() as usize,
        })
    }

    /// Whether the pool of virtual list `list` has moved since its rows were last filled (see
    /// [`virtual_shown`](Self::virtual_shown)): the list was scrolled to a window other than the one on show. Moves the
    /// pool, as [`virtual_window`](Self::virtual_window) does.
    pub fn virtual_stale(&mut self, list: NodeId) -> bool {
        let Some(w) = self.virtual_window(list) else {
            return false;
        };
        let shown = self
            .virt_slot(list)
            .and_then(|s| self.virts[s])
            .map(|v| v.shown);
        shown != u32::try_from(w.first).ok()
    }

    /// Says the rows of virtual list `list` now show the window starting at `first`, so
    /// [`virtual_stale`](Self::virtual_stale) is false until the list scrolls on.
    pub fn virtual_shown(&mut self, list: NodeId, first: usize) {
        if let Some(s) = self.virt_slot(list)
            && let Some(v) = &mut self.virts[s]
        {
            v.shown = u32::try_from(first).unwrap_or(u32::MAX);
        }
    }

    /// The pool's row nodes of virtual list `list`, in order: row `k` shows the list's row `first + k`.
    pub fn virtual_rows(&self, list: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let rows = self
            .virt_slot(list)
            .and_then(|s| self.virts[s])
            .map_or(0, |v| v.rows() as usize);
        self.children(list).skip(1).take(rows)
    }

    /// The index in the list of pool row `row`, if it is one of the rows of virtual list `list`.
    #[must_use]
    pub fn virtual_index(&self, list: NodeId, row: NodeId) -> Option<usize> {
        let v = self.virts[self.virt_slot(list)?]?;
        let at = self
            .children(list)
            .skip(1)
            .take(v.rows() as usize)
            .position(|c| c == row)?;
        Some(v.first as usize + at)
    }

    /// Changes how many rows virtual list `list` has.
    pub fn set_virtual_count(&mut self, list: NodeId, count: usize) {
        let Some(s) = self.virt_slot(list) else {
            return;
        };
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        if let Some(v) = &mut self.virts[s] {
            if v.count == count {
                return;
            }
            v.count = count;
            v.first = v.first.min(count.saturating_sub(v.rows()));
            if v.heights.is_some() {
                v.above = (0..v.first).map(|i| u64::from(v.height_of(i))).sum();
                v.total = v.sum();
            }
        }
        self.apply_virtual(s);
    }

    /// Changes how high each row of virtual list `list` is (a screen of another scale, a person's larger text). The
    /// rows keep their place in the list, so the one at the top of the window stays the first shown.
    pub fn set_virtual_row_height(&mut self, list: NodeId, row_h: u32) {
        let row_h = row_h.max(1);
        let Some(s) = self.virt_slot(list) else {
            return;
        };
        if let Some(v) = &mut self.virts[s] {
            if v.row_h == row_h {
                return;
            }
            v.row_h = row_h;
        }
        self.apply_virtual(s);
    }

    /// Gives the rows of virtual list `list` heights of their own: `height(i)` is the height of row `i` (at least 1),
    /// for rows with one line next to rows with three, headers among items. `None` goes back to one `row_h`. The
    /// function must answer the same for the same `i`; giving the same function again does nothing, so to say the answers changed give another one. The pool should be
    /// sized for the shortest rows. Costs one pass over the list, and then a few rows for each scroll.
    pub fn set_virtual_heights(&mut self, list: NodeId, height: Option<fn(usize) -> u32>) {
        let Some(s) = self.virt_slot(list) else {
            return;
        };
        if let Some(v) = &self.virts[s]
            && match (v.heights, height) {
                (None, None) => true,
                (Some(a), Some(b)) => core::ptr::fn_addr_eq(a, b),
                _ => false,
            }
        {
            return;
        }
        if let Some(v) = &mut self.virts[s] {
            v.heights = height;
            v.first = 0;
            v.above = 0;
            v.total = if height.is_some() { v.sum() } else { 0 };
        }
        // Back where the scroll is.
        if let Some(i) = self.slot(list)
            && let Kind::Scroll { offset, .. } = self.nodes[i].kind
            && let Some(v) = self.virts[s]
        {
            let (first, above) = v.first_for(offset);
            if let Some(v) = &mut self.virts[s] {
                v.first = first;
                v.above = above;
            }
        }
        self.apply_virtual(s);
    }

    /// Sizes the spacers and the rows of virtual list `s` for its window.
    fn apply_virtual(&mut self, s: usize) {
        let Some(v) = self.virts[s] else { return };
        let Some(list) = self.slot(v.list) else {
            return;
        };
        let rows = u64::from(v.rows());
        let window = (v.first..v.first + v.rows())
            .map(|i| u64::from(v.height_of(i)))
            .sum::<u64>();
        let (above, below) = if v.heights.is_some() {
            (v.above, v.total.saturating_sub(v.above + window))
        } else {
            (
                u64::from(v.first) * u64::from(v.row_h),
                (u64::from(v.count) - u64::from(v.first).min(u64::from(v.count)))
                    .saturating_sub(rows)
                    * u64::from(v.row_h),
            )
        };
        let px = |n: u64| u32::try_from(n).unwrap_or(u32::MAX);
        let mut child = self.nodes[list].first.map(usize::from);
        let mut at = 0u64;
        while let Some(c) = child {
            let next = self.nodes[c].next.map(usize::from);
            let h = if at == 0 {
                px(above)
            } else if at <= rows {
                v.height_of(v.first + u32::try_from(at - 1).unwrap_or(0))
            } else {
                px(below)
            };
            let id = self.id_of(c);
            let style = Style {
                height: Length::Fixed(h),
                ..self.nodes[c].style
            };
            self.set_style(id, style);
            child = next;
            at += 1;
        }
        self.request(list, Flags::LAYOUT | Flags::PAINT);
    }
}

#[cfg(test)]
mod tests {
    use fusuma_render::{Color, Point, Probe, Rect, Renderer};
    use fusuma_render_vello_cpu::VelloCpu;

    use super::*;
    use crate::event::Pointer;
    use crate::theme::Theme;
    use crate::tree::ActionKind;

    const THEME: Theme = crate::theme::BITMAP_TEST;
    const W: u32 = 200;
    const H: u32 = 200;
    const BOUNDS: Rect = Rect::new(0, 0, W, H);
    const COUNT: usize = 300;
    const VIEW: u32 = 120;

    fn screen() -> VelloCpu {
        fusuma_render_vello_cpu::new(W, H).unwrap()
    }

    fn row_h() -> u32 {
        THEME.control_height
    }

    fn name(i: usize) -> String {
        format!("Row {i}")
    }

    fn style() -> Style {
        Style::new()
            .height(Length::Fixed(VIEW))
            .width(Length::Fixed(160))
    }

    fn pool() -> usize {
        (VIEW / row_h()) as usize + 2
    }

    /// The list, with its rows bound to the names.
    struct Ui {
        t: Tree<24>,
        list: NodeId,
        selected: Option<usize>,
    }

    impl Ui {
        fn new() -> Self {
            let mut t = Tree::<24>::new();
            let root = t.column(None, Style::new().padding(10)).unwrap();
            let list = t
                .virtual_list(Some(root), style(), COUNT, row_h(), pool())
                .unwrap();
            let mut u = Self {
                t,
                list,
                selected: None,
            };
            u.bind();
            u.t.update(&screen(), &THEME, BOUNDS);
            u
        }

        /// What an app does before each frame.
        fn bind(&mut self) {
            let w = self.t.virtual_window(self.list).unwrap();
            let rows: Vec<NodeId> = self.t.virtual_rows(self.list).collect();
            assert_eq!(rows.len(), w.rows);
            for (k, row) in rows.into_iter().enumerate() {
                self.t.set_text(row, &name(w.first + k));
                self.t.set_checked(row, self.selected == Some(w.first + k));
            }
        }

        fn frame(&mut self) {
            self.bind();
            self.t.update(&screen(), &THEME, BOUNDS);
        }
    }

    fn pixels_of(s: &VelloCpu, r: Rect) -> Vec<Color> {
        (r.y..r.bottom())
            .flat_map(|y| (r.x..r.right()).map(move |x| (x, y)))
            .map(|(x, y)| s.pixel(x, y).unwrap())
            .collect()
    }

    /// The same list as real rows, scrolled to the same place.
    fn real_picture(offset: i32, selected: Option<usize>) -> (Vec<Color>, Rect) {
        let mut t = Tree::<{ COUNT + 8 }>::new();
        let root = t.column(None, Style::new().padding(10)).unwrap();
        let list = t
            .scroll(Some(root), style().gap(0).align(CrossAlign::Stretch))
            .unwrap();
        for i in 0..COUNT {
            t.list_item(Some(list), &name(i), selected == Some(i))
                .unwrap();
        }
        let mut s = screen();
        t.update(&s, &THEME, BOUNDS);
        t.scroll_to(list, offset);
        t.update(&s, &THEME, BOUNDS);
        s.clear(THEME.colors.background).unwrap();
        t.paint(&mut s, &THEME).unwrap();
        let view = t.rect(list).unwrap();
        (pixels_of(&s, view), view)
    }

    fn virtual_picture(u: &mut Ui) -> (Vec<Color>, Rect) {
        u.frame();
        let mut s = screen();
        s.clear(THEME.colors.background).unwrap();
        u.t.paint(&mut s, &THEME).unwrap();
        let view = u.t.rect(u.list).unwrap();
        (pixels_of(&s, view), view)
    }

    #[test]
    fn rows_can_be_made_higher_and_lower_and_the_list_follows() {
        let mut u = Ui::new();
        let rows = |u: &Ui| -> Vec<Rect> {
            u.t.virtual_rows(u.list)
                .map(|r| u.t.rect(r).unwrap())
                .collect()
        };
        assert!(rows(&u).iter().all(|r| r.h == row_h()));
        u.t.set_virtual_row_height(u.list, row_h() * 2);
        u.frame();
        let tall = rows(&u);
        assert!(tall.iter().all(|r| r.h == row_h() * 2), "{tall:?}");
        assert!(
            tall.windows(2).all(|w| w[1].y == w[0].bottom()),
            "no gap, no overlap"
        );
        // The whole list is as long as its rows make it: scrolled to the end, the last row ends at the list's edge.
        let list = u.t.rect(u.list).unwrap();
        u.t.scroll_to(u.list, i32::MAX / 2);
        u.frame();
        let last = rows(&u).last().copied().unwrap();
        assert!(
            last.bottom() <= list.bottom() + 1 && last.bottom() >= list.bottom() - 1,
            "{last:?} in {list:?}"
        );
        u.t.set_virtual_row_height(u.list, 0);
        u.frame();
        assert!(
            rows(&u).iter().all(|r| r.h == 1),
            "a row is a pixel high at least"
        );
    }

    /// One line, two or three: a header every seventh row.
    fn varied(i: usize) -> u32 {
        let h = THEME.control_height;
        if i.is_multiple_of(7) {
            h * 3
        } else {
            h + (i as u32 % 3) * 5
        }
    }

    fn whole() -> u32 {
        (0..COUNT).map(varied).sum()
    }

    fn varied_ui() -> Ui {
        let mut u = Ui::new();
        u.t.set_virtual_heights(u.list, Some(varied));
        u.frame();
        u
    }

    #[test]
    fn rows_of_their_own_heights_sit_edge_to_edge_and_the_list_is_as_long_as_their_sum() {
        let mut u = varied_ui();
        assert_eq!(u.t.scroll_max(u.list), Some((whole() - VIEW) as i32));
        let list = u.t.rect(u.list).unwrap();
        for off in [
            varied(0) as i32,
            varied(0) as i32 + varied(1) as i32,
            0,
            1,
            40,
            333,
            1000,
            2500,
            whole() as i32 - VIEW as i32,
        ] {
            u.t.scroll_to(u.list, off);
            u.frame();
            let w = u.t.virtual_window(u.list).unwrap();
            let rects: Vec<Rect> =
                u.t.virtual_rows(u.list)
                    .map(|r| u.t.rect(r).unwrap())
                    .collect();
            for (k, r) in rects.iter().enumerate() {
                assert_eq!(r.h, varied(w.first + k), "row {} at {off}", w.first + k);
            }
            assert!(
                rects.windows(2).all(|p| p[1].y == p[0].bottom()),
                "edge to edge at {off}"
            );
            // The row that holds the top edge of the view is in the window, and the first row is at or above it.
            let above: u32 = (0..w.first).map(varied).sum();
            let top = off as u32;
            assert!(
                above <= top,
                "first {} starts at {above}, view at {top}",
                w.first
            );
            assert!(
                top < above + rects.iter().map(|r| r.h).sum::<u32>()
                    || off == whole() as i32 - VIEW as i32,
                "the view starts inside the pool at {off}"
            );
            // The first row is the one that holds the top edge, unless the pool is at its end.
            if w.first + w.rows < COUNT {
                assert!(
                    above + u64::from(varied(w.first)) as u32 > top,
                    "first {} ends before the view at {off}",
                    w.first
                );
            }
            // Where the first row is on screen is where it is in the list, less the scroll.
            assert_eq!(rects[0].y, list.y - off + above as i32, "at {off}");
        }
        let last =
            u.t.virtual_rows(u.list)
                .last()
                .map(|r| u.t.rect(r).unwrap())
                .unwrap();
        assert_eq!(last.bottom(), list.bottom(), "the end is the end");
    }

    #[test]
    fn heights_given_to_a_list_already_scrolled_keep_the_view_and_a_zero_is_a_pixel() {
        let mut u = Ui::new();
        u.t.scroll_to(u.list, 2000);
        u.frame();
        u.t.set_virtual_heights(u.list, Some(varied));
        u.frame();
        let w = u.t.virtual_window(u.list).unwrap();
        let above: u32 = (0..w.first).map(varied).sum();
        let r0 = u.t.rect(u.t.virtual_rows(u.list).next().unwrap()).unwrap();
        assert_eq!(r0.y, u.t.rect(u.list).unwrap().y - 2000 + above as i32);
        assert!(above <= 2000 && above + varied(w.first) > 2000);
        u.t.set_virtual_heights(u.list, Some(|_| 0));
        u.frame();
        assert!(
            u.t.virtual_rows(u.list)
                .all(|r| u.t.rect(r).unwrap().h == 1)
        );
        assert_eq!(u.t.scroll_max(u.list), Some(COUNT as i32 - VIEW as i32));
    }

    #[test]
    fn fewer_rows_at_the_end_of_the_list_leave_the_end_at_the_end() {
        let mut u = varied_ui();
        u.t.scroll_to(u.list, i32::MAX / 2);
        u.frame();
        u.t.set_virtual_count(u.list, COUNT - 5);
        u.frame();
        u.frame();
        let list = u.t.rect(u.list).unwrap();
        let last =
            u.t.virtual_rows(u.list)
                .last()
                .map(|r| u.t.rect(r).unwrap())
                .unwrap();
        assert_eq!(last.bottom(), list.bottom());
        let total: u32 = (0..COUNT - 5).map(varied).sum();
        assert_eq!(u.t.scroll_max(u.list), Some((total - VIEW) as i32));
    }

    #[test]
    fn scrolling_back_and_forth_ends_where_a_fresh_list_does_and_heights_can_be_removed() {
        let mut a = varied_ui();
        for off in [900, 3000, 20, 1700, 1699, 1701, 5, 0, 2000] {
            a.t.scroll_to(a.list, off);
            a.frame();
        }
        let mut b = varied_ui();
        b.t.scroll_to(b.list, 2000);
        b.frame();
        let first = |u: &mut Ui| u.t.virtual_window(u.list).unwrap().first;
        assert_eq!(first(&mut a), first(&mut b));
        assert!(first(&mut a) > 20);
        // Fewer rows: still consistent. Heights removed: all rows are one height again.
        a.t.set_virtual_count(a.list, 40);
        a.frame();
        let w = a.t.virtual_window(a.list).unwrap();
        let r0 = a.t.rect(a.t.virtual_rows(a.list).next().unwrap()).unwrap();
        let above: u32 = (0..w.first).map(varied).sum();
        let at = a.t.scroll_offset(a.list).unwrap_or(0);
        assert_eq!(r0.y, a.t.rect(a.list).unwrap().y - at + above as i32);
        assert!(
            above as i32 <= at && (above + varied(w.first)) as i32 > at - 1,
            "{} {at} {above}",
            w.first
        );
        let total: u32 = (0..40).map(varied).sum();
        assert_eq!(a.t.scroll_max(a.list), Some((total - VIEW) as i32));
        a.t.set_virtual_heights(a.list, None);
        a.frame();
        assert!(
            a.t.virtual_rows(a.list)
                .all(|r| a.t.rect(r).unwrap().h == row_h())
        );
        assert_eq!(a.t.scroll_max(a.list), Some((40 * row_h() - VIEW) as i32));
    }

    #[test]
    fn a_few_nodes_stand_for_the_whole_list() {
        let u = Ui::new();
        assert!(u.t.len() < 12, "{} nodes for {COUNT} rows", u.t.len());
        assert_eq!(
            u.t.scroll_max(u.list),
            Some((COUNT as u32 * row_h() - VIEW) as i32)
        );
        let rows: Vec<_> = u.t.virtual_rows(u.list).collect();
        assert_eq!(rows.len(), pool());
        assert_eq!(u.t.text(rows[0]), Some("Row 0"));
        assert_eq!(u.t.virtual_index(u.list, rows[3]), Some(3));
    }

    #[test]
    fn at_any_offset_the_picture_is_the_picture_of_the_real_list() {
        let mut u = Ui::new();
        let max = u.t.scroll_max(u.list).unwrap();
        let mut seed = 1u64;
        let mut offsets = vec![
            0,
            1,
            row_h() as i32 - 1,
            row_h() as i32,
            max,
            max - 1,
            5 * row_h() as i32 + 7,
        ];
        for _ in 0..25 {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            offsets.push(((seed >> 33) as i32).rem_euclid(max + 1));
        }
        for off in offsets {
            u.t.scroll_to(u.list, off);
            let (got, view) = virtual_picture(&mut u);
            assert_eq!(u.t.scroll_offset(u.list), Some(off));
            let (want, rview) = real_picture(off, None);
            assert_eq!(view, rview);
            assert!(got == want, "different at offset {off}");
        }
    }

    #[test]
    fn the_window_follows_the_scroll_and_never_leaves_the_list() {
        let mut u = Ui::new();
        let max = u.t.scroll_max(u.list).unwrap();
        for off in [0, 100, 5000, max] {
            u.t.scroll_to(u.list, off);
            let w = u.t.virtual_window(u.list).unwrap();
            assert_eq!(
                w.first as i32,
                (off / row_h() as i32).min((COUNT - pool()) as i32),
                "offset {off}"
            );
            assert!(w.first + w.rows <= COUNT);
        }
        // A fling and a drag keep every frame right: each visible row shows its own text where it belongs.
        let at = u.t.rect(u.list).unwrap();
        let x = at.x + 20;
        u.t.pointer(Pointer::Down(Point::new(x, at.y + 100)));
        for k in 1..=6 {
            u.t.pointer(Pointer::Move(Point::new(x, at.y + 100 - k * 25)));
            u.t.advance(&THEME, 16);
            u.frame();
        }
        u.t.pointer(Pointer::Up(Point::new(x, at.y + 100 - 150)));
        for _ in 0..120 {
            let moving = u.t.advance(&THEME, 16);
            u.frame();
            let off = u.t.scroll_offset(u.list).unwrap() + u.t.scroll_over(u.list).unwrap();
            let view = u.t.rect(u.list).unwrap();
            for row in u.t.virtual_rows(u.list) {
                let idx = u.t.virtual_index(u.list, row).unwrap();
                let r = u.t.rect(row).unwrap();
                assert_eq!(
                    r.y,
                    view.y + (idx as u32 * row_h()) as i32 - off,
                    "row {idx} at offset {off}"
                );
                assert_eq!(u.t.text(row), Some(name(idx).as_str()));
            }
            if !moving && !u.t.needs_frame() {
                break;
            }
        }
        assert!(
            u.t.scroll_offset(u.list).unwrap() > 1000,
            "the fling went a long way"
        );
    }

    #[test]
    fn a_tap_names_its_index_and_the_choice_follows_the_row_through_scrolling() {
        let mut u = Ui::new();
        u.t.scroll_to(u.list, 40 * row_h() as i32 + 9);
        u.frame();
        let row = u.t.virtual_rows(u.list).nth(2).unwrap();
        let r = u.t.rect(row).unwrap();
        let p = Point::new(r.x + 10, r.y + 5);
        for e in [Pointer::Down(p), Pointer::Up(p), Pointer::Leave] {
            u.t.pointer(e);
        }
        let a = u.t.pop_action().unwrap();
        assert_eq!(a.kind, ActionKind::Selected);
        let idx = u.t.virtual_index(u.list, a.source).unwrap();
        assert_eq!(idx, 42);
        u.selected = Some(idx);
        // Away and back: the chosen row is chosen, and no other.
        u.t.scroll_to(u.list, 0);
        u.frame();
        assert!(u.t.virtual_rows(u.list).all(|r| !u.t.is_checked(r)));
        u.t.scroll_to(u.list, 40 * row_h() as i32 + 9);
        u.frame();
        let chosen: Vec<_> =
            u.t.virtual_rows(u.list)
                .filter(|&r| u.t.is_checked(r))
                .collect();
        assert_eq!(chosen.len(), 1);
        assert_eq!(u.t.virtual_index(u.list, chosen[0]), Some(42));
        let (got, _) = virtual_picture(&mut u);
        let (want, _) = real_picture(40 * row_h() as i32 + 9, Some(42));
        assert!(got == want, "the choice is drawn as in the real list");
    }

    #[test]
    fn the_count_can_change_a_short_list_has_fewer_rows_and_odd_calls_are_harmless() {
        let mut u = Ui::new();
        u.t.scroll_to(u.list, 100 * row_h() as i32);
        u.frame();
        u.t.set_virtual_count(u.list, 2);
        u.frame();
        let w = u.t.virtual_window(u.list).unwrap();
        assert_eq!((w.first, w.rows), (0, 2));
        assert_eq!(
            u.t.scroll_max(u.list),
            Some(0),
            "two rows fit: nothing to scroll"
        );
        let shown = u.t.virtual_rows(u.list).count();
        assert_eq!(shown, 2);
        u.t.set_virtual_count(u.list, 0);
        u.frame();
        assert_eq!(u.t.virtual_rows(u.list).count(), 0);
        u.t.set_virtual_count(u.list, 1000);
        u.frame();
        assert_eq!(u.t.scroll_max(u.list), Some((1000 * row_h() - VIEW) as i32));
        // Not a virtual list, a stale handle.
        let root = u.t.root().unwrap();
        assert_eq!(u.t.virtual_window(root), None);
        assert_eq!(u.t.virtual_rows(root).count(), 0);
        assert_eq!(u.t.virtual_index(root, root), None);
        u.t.set_virtual_count(root, 5);
        let gone = u.list;
        u.t.remove(gone);
        assert_eq!(u.t.virtual_window(gone), None);
        // Only so many virtual lists in one tree.
        let mut t = Tree::<40>::new();
        let r = t.column(None, Style::new()).unwrap();
        for _ in 0..MAX_LISTS {
            t.virtual_list(Some(r), style(), 10, 20, 3).unwrap();
        }
        assert_eq!(
            t.virtual_list(Some(r), style(), 10, 20, 3),
            Err(BuildError::Full)
        );
    }
}
