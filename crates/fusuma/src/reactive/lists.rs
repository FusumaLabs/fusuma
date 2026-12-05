//! A list of any length in a tree that has room for a few rows: [`virtual_list`].

use fusuma_ui::{BuildError, Length, NodeId, Style};

use super::{Cx, Handler, View, ViewMarker};

/// A list of `count` rows of one height, drawn from a small pool of row nodes that moves along the list as it scrolls.
/// The rows are text rows ([`item`](super::item) look): `label(i)` is the text of row `i`, and is asked only for the
/// rows in the pool, each time the window moves or the state changes. The tree holds `pool` rows however long the list is.
#[derive(Clone, Copy)]
pub struct VirtualList<'a, M, F> {
    count: usize,
    row_h: u32,
    pool: usize,
    height: Length,
    label: F,
    selected: Option<usize>,
    on_pick: Option<fn(usize) -> M>,
    _text: core::marker::PhantomData<&'a str>,
}

impl<M, F> core::fmt::Debug for VirtualList<'_, M, F> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("VirtualList")
            .field("count", &self.count)
            .field("row_h", &self.row_h)
            .field("pool", &self.pool)
            .finish_non_exhaustive()
    }
}

/// A list of `count` rows, each `row_h` pixels high, with `pool` row nodes (the rows that show, plus two:
/// `height / row_h + 2`) and the text of row `i` from `label(i)`. It takes the room it is given (`Length::Fill`) until
/// [`height`](VirtualList::height) says otherwise.
///
/// Only the rows that show have nodes (`pool` of them), however long the list is: a million rows cost the same as ten. `.selected(..)` marks one, `.on_pick(f)` sends the index of the one pressed.
///
/// # Example
///
/// ```
/// use fusuma::{Length, virtual_list};
/// let names = ["Ada", "Grace", "Linus"];
/// let view = virtual_list(names.len(), 32, 6, |i| names[i]).height(Length::Fixed(96)).on_pick(|i| i);
/// # fusuma::doc::picture::<usize, _>("virtual_list", &view);
/// let built = fusuma::doc::built::<usize, _>(&view);
/// assert!(built.texts().contains(&"Ada"));
/// ```
#[must_use]
pub const fn virtual_list<'a, M, F: Fn(usize) -> &'a str>(
    count: usize,
    row_h: u32,
    pool: usize,
    label: F,
) -> VirtualList<'a, M, F> {
    VirtualList {
        count,
        row_h,
        pool,
        height: Length::Fill(1),
        label,
        selected: None,
        on_pick: None,
        _text: core::marker::PhantomData,
    }
}

impl<'a, M, F> VirtualList<'a, M, F> {
    /// The list's height, which has to be fixed or filling: a list that grows to its content grows to all of it. It
    /// is set when the list is built.
    pub const fn height(mut self, height: Length) -> Self {
        self.height = height;
        self
    }

    /// The row that is chosen (drawn as a chosen row, wherever the list is scrolled to).
    pub const fn selected(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// Sends a message made from the index of the row that is chosen.
    pub const fn on_pick(mut self, f: fn(usize) -> M) -> Self {
        self.on_pick = Some(f);
        self
    }
}

impl<'a, M: Clone, F: Fn(usize) -> &'a str> VirtualList<'a, M, F> {
    /// Fills the pool for the window the list is scrolled to.
    fn fill<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, list: NodeId) {
        cx.tree.set_virtual_count(list, self.count);
        cx.tree.set_virtual_row_height(list, self.row_h);
        let Some(window) = cx.tree.virtual_window(list) else {
            return;
        };
        // The pool is made of row nodes; collect their ids first, as the tree is changed while they are visited.
        for k in 0..window.rows {
            let Some(row) = cx.tree.virtual_rows(list).nth(k) else {
                break;
            };
            let at = window.first + k;
            cx.tree.set_text(row, (self.label)(at));
            cx.tree.set_checked(row, self.selected == Some(at));
        }
        cx.tree.virtual_shown(list, window.first);
        cx.msgs.on(list, Handler::Virtual(self.on_pick));
    }
}

impl<'a, M: Clone, F: Fn(usize) -> &'a str> View<M> for VirtualList<'a, M, F> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let style = Style::new().width(Length::Fill(1)).height(self.height);
        let list = cx
            .tree
            .virtual_list(parent, style, self.count, self.row_h, self.pool)?;
        self.fill(cx, list);
        Ok(list)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.fill(cx, node);
    }
}

impl<M, F> ViewMarker for VirtualList<'_, M, F> {}

/// A list of `count` rows of one height whose rows are views of any kind (a name, a price and a button, say), drawn from a
/// small pool that moves along the list as it scrolls. `row(i)` is the view of row `i`, and is asked only for the rows in
/// the pool, each time the window moves or the state changes: the messages the row's widgets send are made with the row's
/// own `i`, so there is no list-level pick. Each row is given `row_h` pixels and the list's width. The tree holds `pool`
/// rows and what is in them, however long the list is.
#[derive(Clone, Copy)]
pub struct VirtualRows<M, F> {
    count: usize,
    row_h: u32,
    pool: usize,
    height: Length,
    heights: Option<fn(usize) -> u32>,
    row: F,
    _msg: core::marker::PhantomData<fn() -> M>,
}

impl<M, F> core::fmt::Debug for VirtualRows<M, F> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("VirtualRows")
            .field("count", &self.count)
            .field("row_h", &self.row_h)
            .field("pool", &self.pool)
            .finish_non_exhaustive()
    }
}

/// A list of `count` rows, each `row_h` pixels high, with `pool` row boxes (the rows that show, plus two:
/// `height / row_h + 2`), and the view of row `i` from `row(i)`.
///
/// Rows of your own views instead of a line of text. `.heights(f)` gives rows of different heights.
///
/// # Example
///
/// ```
/// use fusuma::{Length, text, virtual_rows};
/// let view = virtual_rows(1000, 32, 6, |i| text(if i % 2 == 0 { "even" } else { "odd" })).height(Length::Fixed(96));
/// # fusuma::doc::picture::<(), _>("virtual_rows", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert!(built.nodes() < 40, "a thousand rows, a few nodes");
/// ```
#[must_use]
pub const fn virtual_rows<M, V, F: Fn(usize) -> V>(
    count: usize,
    row_h: u32,
    pool: usize,
    row: F,
) -> VirtualRows<M, F> {
    VirtualRows {
        count,
        row_h,
        pool,
        height: Length::Fill(1),
        heights: None,
        row,
        _msg: core::marker::PhantomData,
    }
}

impl<M, F> VirtualRows<M, F> {
    /// Rows of different heights: `height(i)` is the height of row `i` in pixels (`row_h` is then only the guess the pool is
    /// sized for, so size the pool for the shortest row). `height` must be a plain function, the same on every frame.
    pub const fn heights(mut self, height: fn(usize) -> u32) -> Self {
        self.heights = Some(height);
        self
    }

    /// The list's height, which has to be fixed or filling (see [`VirtualList::height`]).
    pub const fn height(mut self, height: Length) -> Self {
        self.height = height;
        self
    }
}

impl<M: Clone, V: View<M>, F: Fn(usize) -> V> VirtualRows<M, F> {
    /// Makes each row of the pool the view of the row of the list it stands for.
    fn fill<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, list: NodeId) {
        cx.tree.set_virtual_count(list, self.count);
        cx.tree.set_virtual_row_height(list, self.row_h);
        cx.tree.set_virtual_heights(list, self.heights);
        let Some(window) = cx.tree.virtual_window(list) else {
            return;
        };
        for k in 0..window.rows {
            let Some(slot) = cx.tree.virtual_rows(list).nth(k) else {
                break;
            };
            let view = (self.row)(window.first + k);
            let child = cx.tree.children(slot).next();
            match child {
                Some(child) => {
                    cx.rebuild(&view, child);
                }
                None => {
                    // The tree is full: the row stays empty, as any view that does not fit.
                    let _ = view.build(cx, Some(slot));
                }
            }
        }
        cx.tree.virtual_shown(list, window.first);
        cx.msgs.on(list, Handler::Virtual(None));
    }
}

impl<M: Clone, V: View<M>, F: Fn(usize) -> V> View<M> for VirtualRows<M, F> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let style = Style::new().width(Length::Fill(1)).height(self.height);
        let list = cx
            .tree
            .virtual_list_of_boxes(parent, style, self.count, self.row_h, self.pool)?;
        self.fill(cx, list);
        Ok(list)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.fill(cx, node);
    }
}

impl<M, F> ViewMarker for VirtualRows<M, F> {}
