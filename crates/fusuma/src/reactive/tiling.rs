//! Tiling: panes cut by draggable bars, like a window manager or an editor with split views. The app keeps a [`Tiles`] (small,
//! `Copy`, no allocation) and gives it to [`tiling`]; a drag on a bar sends which split moved and where, and `update` hands that
//! to [`Tiles::resize`]. The tree is ordinary rows, columns and `Kind::Splitter` bars, so layout, hit testing and the keyboard
//! work as they do everywhere else.

use super::{Cx, Handler, View, ViewMarker};
use fusuma_ui::{Axis, BuildError, CrossAlign, Length, NodeId, Style};

/// One place of a [`Tiles`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tile {
    Free,
    Pane(u16),
    /// Two tiles side by side (`vertical` false) or one above the other, `permille` of the room to the first.
    Split {
        vertical: bool,
        permille: u16,
        first: u8,
        second: u8,
    },
}

/// Neither side of a bar can be dragged shut: the share is held between these (thousandths).
const MIN_SHARE: u16 = 50;

/// How the panes of a screen are cut up: a binary tree of splits in `T` places, so up to `(T + 1) / 2` panes. A pane has a number
/// the app chose (what it shows); a split is named by the place it has, which the bar reports when it is dragged. A place never
/// moves while it is in use, so a name stays good until the split is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiles<const T: usize> {
    tiles: [Tile; T],
}

impl<const T: usize> Tiles<T> {
    /// One pane, number `pane`, filling the whole area.
    #[must_use]
    pub const fn new(pane: u16) -> Self {
        let mut tiles = [Tile::Free; T];
        if T > 0 {
            tiles[0] = Tile::Pane(pane);
        }
        Self { tiles }
    }

    fn pane_at(&self, pane: u16) -> Option<usize> {
        self.tiles.iter().position(|t| *t == Tile::Pane(pane))
    }

    /// Whether a pane of this number is on the screen.
    #[must_use]
    pub fn has(&self, pane: u16) -> bool {
        self.pane_at(pane).is_some()
    }

    /// How many panes there are.
    #[must_use]
    pub fn panes(&self) -> usize {
        self.tiles
            .iter()
            .filter(|t| matches!(t, Tile::Pane(_)))
            .count()
    }

    /// Cuts `pane` in two: it keeps one half (the first), `new` takes the other. `vertical` puts the new one below, else to the
    /// right. Returns false when there is no such pane, `new` is already in use, or there is no room for two more places.
    pub fn split(&mut self, pane: u16, vertical: bool, new: u16) -> bool {
        let Some(at) = self.pane_at(pane) else {
            return false;
        };
        if self.has(new) {
            return false;
        }
        let mut free = (0..T).filter(|&k| self.tiles[k] == Tile::Free);
        let (Some(a), Some(b)) = (free.next(), free.next()) else {
            return false;
        };
        self.tiles[a] = Tile::Pane(pane);
        self.tiles[b] = Tile::Pane(new);
        self.tiles[at] = Tile::Split {
            vertical,
            permille: 500,
            first: a as u8,
            second: b as u8,
        };
        true
    }

    /// Closes `pane`: the one next to it takes its room. Returns false for the last pane (a screen has at least one) or one that
    /// is not there.
    pub fn close(&mut self, pane: u16) -> bool {
        let Some(at) = self.pane_at(pane) else {
            return false;
        };
        let Some((parent, sibling)) = self.tiles.iter().enumerate().find_map(|(k, t)| match *t {
            Tile::Split { first, second, .. } if usize::from(first) == at => {
                Some((k, usize::from(second)))
            }
            Tile::Split { first, second, .. } if usize::from(second) == at => {
                Some((k, usize::from(first)))
            }
            _ => None,
        }) else {
            return false;
        };
        // The sibling moves up into its parent's place (a split inside it keeps its own children where they are).
        self.tiles[parent] = self.tiles[sibling];
        self.tiles[sibling] = Tile::Free;
        self.tiles[at] = Tile::Free;
        true
    }

    /// Moves the bar of split `split` (the number the message carried) to `permille` of its room, held between 50 and 950.
    /// Returns whether anything changed.
    pub fn resize(&mut self, split: u16, permille: u16) -> bool {
        let p = permille.clamp(MIN_SHARE, 1000 - MIN_SHARE);
        match self.tiles.get_mut(usize::from(split)) {
            Some(Tile::Split { permille: now, .. }) if *now != p => {
                *now = p;
                true
            }
            _ => false,
        }
    }

    /// The numbers of the panes, in the order they are on the screen (left to right, top to bottom).
    pub fn pane_ids(&self) -> impl Iterator<Item = u16> + '_ {
        let mut out = [0u16; T];
        let mut n = 0;
        self.walk(0, &mut |p| {
            out[n] = p;
            n += 1;
        });
        (0..n).map(move |k| out[k])
    }

    fn walk(&self, at: usize, f: &mut impl FnMut(u16)) {
        match self.tiles.get(at) {
            Some(Tile::Pane(p)) => f(*p),
            Some(Tile::Split { first, second, .. }) => {
                self.walk(usize::from(*first), f);
                self.walk(usize::from(*second), f);
            }
            _ => {}
        }
    }
}

/// The panes of `tiles`, each made by `pane` from its number, with a bar over every cut. `on_resize` makes the message of a drag
/// from the split's number and its new position in thousandths; the app answers it with [`Tiles::resize`].
///
/// The app keeps the [`Tiles`] (which panes there are and where the cuts are); a drag on a bar sends `on_resize`, and the app answers with `tiles.resize(split, permille)`.
///
/// # Example
///
/// ```
/// use fusuma::{Tiles, text, tiling};
/// let mut tiles = Tiles::<4>::new(1);
/// tiles.split(1, false, 2);
/// let view = tiling(&tiles, |split, permille| (split, permille), |pane| text(if pane == 1 { "Left" } else { "Right" }));
/// # fusuma::doc::picture::<(u16, u16), _>("tiling", &view);
/// let built = fusuma::doc::built::<(u16, u16), _>(&view);
/// assert_eq!(built.texts(), ["Left", "Right"]);
/// ```
#[must_use]
pub fn tiling<'a, M: Clone + 'a, V: View<M> + 'a, const T: usize>(
    tiles: &'a Tiles<T>,
    on_resize: fn(u16, u16) -> M,
    pane: fn(u16) -> V,
) -> impl View<M> + 'a {
    Part {
        tiles: &tiles.tiles,
        at: 0,
        weight: None,
        on_resize,
        pane,
    }
}

/// One place of the tree of tiles as a view, and how it is sized inside its parent: the axis it shares and its weight.
struct Part<'a, M, V> {
    tiles: &'a [Tile],
    at: u8,
    weight: Option<(Axis, u16)>,
    on_resize: fn(u16, u16) -> M,
    pane: fn(u16) -> V,
}

impl<M, V> ViewMarker for Part<'_, M, V> {}

/// What is written on a node of this view so a rebuild knows what it was: 1 and 2 are the two kinds of split, 3 and up are
/// panes (3 + the pane's number). It takes the bits of the branch tag from `shift` up, which an `Either` around it leaves alone.
fn tag_of(tile: Tile) -> u16 {
    match tile {
        Tile::Split {
            vertical: false, ..
        } => 1,
        Tile::Split { vertical: true, .. } => 2,
        Tile::Pane(p) => 3u16.saturating_add(p),
        Tile::Free => 0,
    }
}

impl<M: Clone, V: View<M>> Part<'_, M, V> {
    fn tile(&self) -> Tile {
        self.tiles
            .get(usize::from(self.at))
            .copied()
            .unwrap_or(Tile::Free)
    }

    /// The same tree of tiles, at another place.
    fn at(&self, at: u8, weight: Option<(Axis, u16)>) -> Self {
        Part {
            tiles: self.tiles,
            at,
            weight,
            on_resize: self.on_resize,
            pane: self.pane,
        }
    }

    /// How this place is sized: the root fills its area; a child takes its weight along the cut.
    fn style(&self) -> Style {
        let s = Style::new().align(CrossAlign::Stretch);
        match self.weight {
            None => s.width(Length::Fill(1)).height(Length::Fill(1)),
            Some((Axis::Row, w)) => s.width(Length::Fill(w)),
            Some((Axis::Column, w)) => s.height(Length::Fill(w)),
        }
    }

    fn written<const N: usize, const K: usize>(
        cx: &mut Cx<'_, M, N, K>,
        node: NodeId,
        shift: u8,
        tag: u16,
    ) {
        let keep = (1u16 << shift) - 1;
        let now = (cx.tree.branch_of(node) & keep) | tag.checked_shl(u32::from(shift)).unwrap_or(0);
        cx.tree.set_branch(node, now);
    }

    fn written_tag<const N: usize, const K: usize>(
        cx: &Cx<'_, M, N, K>,
        node: NodeId,
        shift: u8,
    ) -> u16 {
        cx.tree.branch_of(node) >> shift
    }
}

impl<M: Clone, V: View<M>> View<M> for Part<'_, M, V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let shift = cx.branch_shift;
        // What is inside is other nodes with tags of their own.
        cx.branch_shift = 0;
        let built = match self.tile() {
            Tile::Split {
                vertical,
                permille,
                first,
                second,
            } => {
                let axis = if vertical { Axis::Column } else { Axis::Row };
                let node = if vertical {
                    cx.tree.column(parent, self.style())
                } else {
                    cx.tree.row(parent, self.style())
                };
                node.and_then(|node| {
                    let (a, b) = (permille, 1000 - permille);
                    self.at(first, Some((axis, a))).build(cx, Some(node))?;
                    let bar = cx.tree.splitter(Some(node), permille)?;
                    cx.msgs
                        .on(bar, Handler::ValueOf(u16::from(self.at), self.on_resize));
                    self.at(second, Some((axis, b))).build(cx, Some(node))?;
                    Ok(node)
                })
            }
            Tile::Pane(p) => cx.tree.column(parent, self.style()).and_then(|node| {
                (self.pane)(p).build(cx, Some(node))?;
                Ok(node)
            }),
            Tile::Free => Err(BuildError::Full),
        };
        cx.branch_shift = shift;
        let node = built?;
        Self::written(cx, node, shift, tag_of(self.tile()));
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let shift = cx.branch_shift;
        if Self::written_tag(cx, node, shift) != tag_of(self.tile()) {
            // Another cut or another pane here: what was there is torn down and this is built in its place.
            cx.replace(self, node);
            return;
        }
        cx.tree.set_style(node, self.style());
        cx.branch_shift = 0;
        match self.tile() {
            Tile::Split {
                vertical,
                permille,
                first,
                second,
            } => {
                let axis = if vertical { Axis::Column } else { Axis::Row };
                // A part that is replaced gives its place to a new node, so the next one is found after it.
                if let Some(a) = cx.tree.first_child(node) {
                    let a = cx.rebuild(&self.at(first, Some((axis, permille))), a);
                    if let Some(bar) = cx.tree.next_sibling(a) {
                        if !cx.tree.is_active(bar) {
                            cx.tree.set_slider(bar, permille);
                        }
                        cx.msgs
                            .on(bar, Handler::ValueOf(u16::from(self.at), self.on_resize));
                        if let Some(b) = cx.tree.next_sibling(bar) {
                            cx.rebuild(&self.at(second, Some((axis, 1000 - permille))), b);
                        }
                    }
                }
            }
            Tile::Pane(p) => {
                if let Some(c) = cx.tree.first_child(node) {
                    cx.rebuild(&(self.pane)(p), c);
                }
            }
            Tile::Free => {}
        }
        cx.branch_shift = shift;
    }
}
