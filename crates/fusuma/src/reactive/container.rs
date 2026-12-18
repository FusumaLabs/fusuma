//! Views that hold other views: a column, a row, a card, and the two that change how one view behaves.

use fusuma_ui::{BuildError, CrossAlign, Id, Length, NodeId, Style, Surface, Track};

use super::{Children, Cx, View, ViewMarker};

/// What a container is: a column, a row, or a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Column,
    Row,
    Wrap,
    Grid(u8),
    /// Columns of the widths given (the first eight), and how many.
    Tracks([Track; 8], u8),
    Card,
}

/// A container: children laid out along an axis, with a gap, padding and a size.
#[derive(Clone, Copy, Debug)]
pub struct Container<C> {
    shape: Shape,
    style: Style,
    lines: u8,
    select_fx: Option<fusuma_ui::SelectFx>,
    children: C,
}

/// A container that stacks its children top to bottom.
pub type Column<C> = Container<C>;
/// A container that puts its children side by side.
pub type Row<C> = Container<C>;

/// Children top to bottom.
///
/// Its children are laid out by the container's style: `.gap(px)`, `.padding(px)`, `.align(..)` across, `.width(..)` and `.height(..)` (`Length::Fill(n)` shares what is left in proportion to `n`). A column of children is one value, so the whole page is `column((a, b, c))`.
///
/// # Example
///
/// ```
/// use fusuma::{Length, column, text};
/// let view = column((text("One"), text("Two"))).gap(2).width(Length::Fill(1));
/// # fusuma::doc::picture::<(), _>("column", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["One", "Two"]);
/// ```
#[must_use]
pub const fn column<C>(children: C) -> Column<C> {
    Container {
        shape: Shape::Column,
        style: Style::DEFAULT,
        lines: 0,
        select_fx: None,
        children,
    }
}

/// Children side by side.
///
/// The same words as a [`column()`], along the other direction; a [`spacer`](crate::spacer) between children pushes them apart.
///
/// # Example
///
/// ```
/// use fusuma::{button, row};
/// let view = row((button("No"), button("Yes").primary())).gap(1);
/// # fusuma::doc::picture::<(), _>("row", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["No", "Yes"]);
/// ```
#[must_use]
pub const fn row<C>(children: C) -> Row<C> {
    Container {
        shape: Shape::Row,
        style: Style::DEFAULT,
        lines: 0,
        select_fx: None,
        children,
    }
}

/// Children side by side that wrap onto the next line when they do not fit the width (give it `.width(Length::Fill(1))` or
/// a fixed width; the gap is between children and between lines): a row of chips, tags or buttons on any size of screen.
///
/// Give it a width: with none it never has a reason to wrap.
///
/// # Example
///
/// ```
/// use fusuma::{Length, chip, wrap};
/// let view = wrap((chip("Rust", true), chip("Embedded", false), chip("UI", false))).width(Length::Fixed(240)).gap(8);
/// # fusuma::doc::picture::<(), _>("wrap", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Rust", "Embedded", "UI"]);
/// ```
#[must_use]
pub const fn wrap<C>(children: C) -> Row<C> {
    Container {
        shape: Shape::Wrap,
        style: Style::DEFAULT,
        lines: 0,
        select_fx: None,
        children,
    }
}

/// `cols` columns of equal width, each row as tall as its tallest cell (give it `.width(Length::Fill(1))` or a fixed width; the
/// gap is between cells and between rows): a launcher, a settings grid, a keypad. A cell with no width of its own fills its
/// column; one with a width keeps it, at the start of the column unless `.justify_self(..)` (or the grid's `.justify_items(..)`)
/// says otherwise. Up to 255 columns are supported (0 means 1). A child's row span is treated as one if its column span
/// extends into zero-based column 16 or later; explicit heights can still overflow a row. Dense packing is limited to eight columns.
///
/// # Example
///
/// ```
/// use fusuma::{Length, grid, text};
/// let view = grid(2, (text("a"), text("b"), text("c"), text("d"))).width(Length::Fixed(200)).gap(8);
/// # fusuma::doc::picture::<(), _>("grid", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["a", "b", "c", "d"]);
/// ```
#[must_use]
pub const fn grid<C>(cols: u8, children: C) -> Row<C> {
    Container {
        shape: Shape::Grid(cols),
        style: Style::DEFAULT,
        lines: 0,
        select_fx: None,
        children,
    }
}

/// A grid whose columns have the widths given (at most eight): [`Track::fixed`], [`Track::AUTO`] (as wide as the widest cell) or
/// [`Track::fill`] (a share of what is left). A child with `.span(n)` covers `n` columns; give the grid a width.
///
/// # Example
///
/// ```
/// use fusuma::{Length, Track, grid_tracks, text};
/// let view = grid_tracks(
///     &[Track::fixed(80), Track::fill(1)],
///     (text("Name"), text("Ada"), text("Role"), text("Engineer")),
/// )
/// .width(Length::Fixed(300));
/// # fusuma::doc::picture::<(), _>("grid_tracks", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Name", "Ada", "Role", "Engineer"]);
/// ```
#[must_use]
pub const fn grid_tracks<C>(tracks: &[Track], children: C) -> Row<C> {
    let mut t = [Track::AUTO; 8];
    let mut n = 0;
    while n < tracks.len() && n < 8 {
        t[n] = tracks[n];
        n += 1;
    }
    Container {
        shape: Shape::Tracks(t, if n == 0 { 1 } else { n as u8 }),
        style: Style::DEFAULT,
        lines: 0,
        select_fx: None,
        children,
    }
}

/// A grid laid out by a template of named areas, `"header header / nav main"`: rows are separated by `/`, cells by spaces. Its children
/// are [`area`]s, one for each name, in reading order of the names (first cell, row by row) and the template has no `.` holes (for
/// holes build the grid by hand with `fusuma_ui::Areas`). Give it a width. A template that does not parse gives a grid of one column.
///
/// # Example
///
/// ```
/// use fusuma::{Length, area, grid_areas, text};
/// const PAGE: &str = "head head / nav main";
/// let view = grid_areas(
///     PAGE,
///     (
///         area(PAGE, "head", (text("Title"),)),
///         area(PAGE, "nav", (text("Menu"),)),
///         area(PAGE, "main", (text("Content"),)),
///     ),
/// )
/// .width(Length::Fixed(300));
/// # fusuma::doc::picture::<(), _>("grid_areas", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Title", "Menu", "Content"]);
/// ```
#[cfg(feature = "box-model")]
#[must_use]
pub fn grid_areas<C>(template: &'static str, children: C) -> Row<C> {
    let cols = fusuma_ui::Areas::new(template).map_or(1, |a| a.columns());
    grid(cols, children)
}

/// A column that fills the area `name` of the template `template` (the same string as the [`grid_areas`] it is in): it spans as many
/// columns and rows as the area covers. A name that the template does not have gives a cell of one.
///
/// # Example
///
/// ```
/// use fusuma::{area, text};
/// let view = area("a b", "b", (text("Right half"),));
/// # fusuma::doc::picture::<(), _>("area", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Right half"]);
/// ```
#[cfg(feature = "box-model")]
#[must_use]
pub fn area<C>(template: &'static str, name: &str, children: C) -> Column<C> {
    let (cols, rows) = fusuma_ui::Areas::new(template)
        .ok()
        .and_then(|a| a.size_of(name))
        .unwrap_or((1, 1));
    Container {
        shape: Shape::Column,
        style: Style::DEFAULT.span(cols).row_span(rows),
        lines: 0,
        select_fx: None,
        children,
    }
}

/// A column on the raised, rounded card surface.
///
/// The card is the theme's raised surface: its colour, radius and shadow come from the design, so a card looks right in every one.
///
/// # Example
///
/// ```
/// use fusuma::{card, text};
/// let view = card((text("Steps"), text("8412").title())).padding(1);
/// # fusuma::doc::picture::<(), _>("card", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Steps", "8412"]);
/// ```
#[must_use]
pub const fn card<C>(children: C) -> Container<C> {
    Container {
        shape: Shape::Card,
        style: Style::DEFAULT,
        lines: 0,
        select_fx: None,
        children,
    }
}

/// Children on a sheet that sits `level` above the page: a column on the card surface, rounded, with room inside and room
/// around it for what the theme draws under it (stacked sheets of paper or a blurred shadow, by the theme's
/// [`ElevationStyle`](fusuma_ui::ElevationStyle)).
///
/// # Example
///
/// ```
/// use fusuma::{Elevation, elevated, text};
/// let view = elevated(Elevation::Lifted, (text("Floating"),));
/// # fusuma::doc::picture::<(), _>("elevated", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Floating"]);
/// ```
#[must_use]
pub fn elevated<C>(level: fusuma_ui::Elevation, children: C) -> Container<C> {
    Container {
        shape: Shape::Column,
        style: Style::DEFAULT
            .background(Surface::Surface)
            .round(fusuma_ui::Round::Medium)
            .elevation(level)
            .padding(12),
        lines: 0,
        select_fx: None,
        children,
    }
}

impl<C> Container<C> {
    /// What happens to a tab or list row chosen inside this, whatever the design says: `SelectFx::None` is still. Left
    /// out, the design decides.
    #[must_use]
    pub const fn select_fx(mut self, fx: fusuma_ui::SelectFx) -> Self {
        self.select_fx = Some(fx);
        self
    }

    /// How far this lifts off the page (see [`elevated`]).
    #[must_use]
    pub fn elevation(mut self, level: fusuma_ui::Elevation) -> Self {
        self.style = self.style.elevation(level);
        self
    }

    /// Room around the children, in pixels.
    #[must_use]
    pub fn padding(mut self, px: u32) -> Self {
        self.style = self.style.padding(px);
        self
    }

    /// Room between the children, in pixels.
    #[must_use]
    pub fn gap(mut self, px: u32) -> Self {
        self.style = self.style.gap(px);
        self
    }

    /// The width.
    #[must_use]
    pub fn width(mut self, length: Length) -> Self {
        self.style = self.style.width(length);
        self
    }

    /// The height.
    #[must_use]
    pub fn height(mut self, length: Length) -> Self {
        self.style = self.style.height(length);
        self
    }

    /// How the children line up across the axis.
    #[must_use]
    pub fn align(mut self, align: CrossAlign) -> Self {
        self.style = self.style.align(align);
        self
    }

    /// The least width and height (0 for none).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn min_size(mut self, w: u16, h: u16) -> Self {
        self.style = self.style.min_size(w, h);
        self
    }

    /// The most width and height (0 for none).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn max_size(mut self, w: u16, h: u16) -> Self {
        self.style = self.style.max_size(w, h);
        self
    }

    /// Room around this container, outside its box.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn margin(mut self, px: u8) -> Self {
        self.style = self.style.margin(px);
        self
    }

    /// How the children spread along the axis when there is room left over.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn justify(mut self, justify: fusuma_ui::Justify) -> Self {
        self.style = self.style.justify(justify);
        self
    }

    /// Padding on each side instead of the same on all: left, top, right and bottom.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn padding_sides(mut self, left: u8, top: u8, right: u8, bottom: u8) -> Self {
        self.style = self.style.padding_sides(left, top, right, bottom);
        self
    }

    /// `auto` margins on the sides that are true (left, top, right, bottom): along the flow they take the room left over, across it
    /// they centre the child or put it at the far edge.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn margin_auto(mut self, left: bool, top: bool, right: bool, bottom: bool) -> Self {
        self.style = self.style.margin_auto(left, top, right, bottom);
        self
    }

    /// Rows of a grid that are all `rows` tall: `Track::fixed(px)`, or `Track::fill(1)` to share the height of the grid equally.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn rows(mut self, rows: Track) -> Self {
        self.style = self.style.rows(rows);
        self
    }

    /// A least width and height that are a percent of the room inside the parent (0 leaves a side as it is): CSS `min-width: 30%`.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn min_percent(mut self, w: u8, h: u8) -> Self {
        self.style = self.style.min_percent(w, h);
        self
    }

    /// A most width and height that are a percent of the room inside the parent (0 leaves a side as it is): CSS `max-width: 80%`.
    /// With `Length::Percent` and `min_size` it is CSS `clamp()`.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn max_percent(mut self, w: u8, h: u8) -> Self {
        self.style = self.style.max_percent(w, h);
        self
    }

    /// This child does not shrink below what its content asks for along the flow of its container (CSS `min-width: auto`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn min_content(mut self) -> Self {
        self.style = self.style.min_content(true);
        self
    }

    /// Where the lines of a wrapping flow sit when it is taller than they are (CSS `align-content`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn align_content(mut self, how: fusuma_ui::Justify) -> Self {
        self.style = self.style.align_content(how);
        self
    }

    /// A wrapping row shows at most `lines` lines (0: all): the children on later lines get no room (CSS `-webkit-line-clamp`, for a row
    /// of tags that should not grow past two lines). A grid ignores it.
    ///
    /// # Example
    ///
    /// ```
    /// use fusuma::{Length, text, wrap};
    /// let view = wrap((text("one"), text("two"), text("three"))).width(Length::Fixed(60)).lines(1);
    /// # fusuma::doc::picture::<(), _>("wrap_lines", &view);
    /// let built = fusuma::doc::built::<(), _>(&view);
    /// assert_eq!(built.texts().len(), 3);
    /// ```
    #[must_use]
    pub const fn lines(mut self, lines: u8) -> Self {
        self.lines = lines;
        self
    }

    /// A scroll area that comes to rest with the top of a child at its top (CSS `scroll-snap-type: y mandatory`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn snap(mut self) -> Self {
        self.style = self.style.snap(true);
        self
    }

    /// A grid whose children each take the first place from the top left where they fit (CSS `grid-auto-flow: row dense`): a small one
    /// fills a hole an earlier row left. Needs the `alloc` feature and 2 to 8 columns; otherwise the flow is the plain one.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn dense(mut self) -> Self {
        self.style = self.style.dense(true);
        self
    }

    /// Stays at the bottom of the scroll area it is in (CSS `position: sticky; bottom: 0`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn sticky_bottom(mut self) -> Self {
        self.style = self.style.sticky_bottom(true);
        self
    }

    /// Stays at the top of the scroll area it is in (CSS `position: sticky; top: 0`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn sticky(mut self) -> Self {
        self.style = self.style.sticky(true);
        self
    }

    /// The children run from the end (CSS `row-reverse` / `column-reverse`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn reverse(mut self) -> Self {
        self.style = self.style.reverse(true);
        self
    }

    /// A paragraph or flow with no width of its own is as narrow as it can be (CSS `width: min-content`): a paragraph is as wide
    /// as its longest word.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn width_min_content(mut self) -> Self {
        self.style = self.style.wrap_to(fusuma_ui::Intrinsic::MinContent);
        self
    }

    /// A paragraph or flow with no width of its own is as wide as it can be (CSS `width: max-content`): not wrapped.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn width_max_content(mut self) -> Self {
        self.style = self.style.wrap_to(fusuma_ui::Intrinsic::MaxContent);
        self
    }

    /// CSS `width: fit-content(limit)`: wrapped at `limit` pixels or the room it is given, whichever is less.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn width_fit_content(mut self, limit: u16) -> Self {
        self.style = self.style.fit_content(limit);
        self
    }

    /// `Center` and `End` across the flow never go past the start edge when the children do not fit (CSS `safe center`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn safe(mut self) -> Self {
        self.style = self.style.safe(true);
        self
    }

    /// A first row of its own in a grid (a header): `Track::fixed(px)`. The rows after it follow `rows`.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn first_row(mut self, first_row: Track) -> Self {
        self.style = self.style.first_row(first_row);
        self
    }

    /// A gap between the lines of a wrap or the rows of a grid that differs from the one between the children in a line.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn row_gap(mut self, gap: u32) -> Self {
        self.style = self.style.row_gap(gap);
        self
    }

    /// The size this container starts from, along its parent's axis, before it takes its share of the room left (when it fills).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn basis(mut self, basis: u16) -> Self {
        self.style = self.style.basis(basis);
        self
    }

    /// How many rows of a grid this container covers.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn row_span(mut self, rspan: u8) -> Self {
        self.style = self.style.row_span(rspan);
        self
    }

    /// How many columns of a grid this container covers.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn span(mut self, span: u8) -> Self {
        self.style = self.style.span(span);
        self
    }

    /// Takes this container out of its parent's flow and pins it `x` across and `y` down from `corner` of the parent.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn pin(mut self, corner: fusuma_ui::Pin, x: i16, y: i16) -> Self {
        self.style = self.style.pin(corner, x, y);
        self
    }

    /// How much this container gives up when its parent's children do not fit (0: nothing).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn shrink(mut self, shrink: u8) -> Self {
        self.style = self.style.shrink(shrink);
        self
    }

    /// A width-to-height ratio: the side without a length of its own follows the other.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn aspect(mut self, w: u16, h: u16) -> Self {
        self.style = self.style.aspect(w, h);
        self
    }

    /// Where this container sits across its parent's axis, if not where the parent puts its children.
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn align_self(mut self, align: fusuma_ui::SelfAlign) -> Self {
        self.style = self.style.align_self(align);
        self
    }

    /// Where this container sits across its grid cell, if not where the grid puts its children (CSS `justify-self`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn justify_self(mut self, align: fusuma_ui::SelfAlign) -> Self {
        self.style = self.style.justify_self(align);
        self
    }

    /// Where the children of this grid sit in their cells (CSS `justify-items`).
    #[cfg(feature = "box-model")]
    #[must_use]
    pub fn justify_items(mut self, align: fusuma_ui::SelfAlign) -> Self {
        self.style = self.style.justify_items(align);
        self
    }

    /// A background.
    #[must_use]
    pub fn background(mut self, surface: Surface) -> Self {
        self.style = self.style.background(surface);
        self
    }

    /// How round the corners of the background are.
    #[must_use]
    pub fn round(mut self, round: fusuma_ui::Round) -> Self {
        self.style = self.style.round(round);
        self
    }

    /// The style a card has: its own, with the card's surface and corners.
    fn style(&self) -> Style {
        match self.shape {
            Shape::Card => self
                .style
                .background(Surface::Raised)
                .round(fusuma_ui::Round::Medium),
            _ => self.style,
        }
    }
}

impl<M: Clone, C: Children<M>> View<M> for Container<C> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = match self.shape {
            Shape::Row => cx.tree.row(parent, self.style())?,
            Shape::Wrap => {
                let node = cx.tree.flow(parent, self.style())?;
                cx.tree.set_flow_lines(node, self.lines);
                node
            }
            Shape::Grid(cols) => cx.tree.grid(parent, cols, self.style())?,
            Shape::Tracks(t, n) => {
                cx.tree
                    .grid_tracks(parent, &t[..usize::from(n)], self.style())?
            }
            Shape::Column | Shape::Card => cx.tree.column(parent, self.style())?,
        };
        cx.tree.set_select_fx(node, self.select_fx);
        self.children.build_all(cx, node)?;
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        cx.tree.set_style(node, self.style());
        cx.tree.set_select_fx(node, self.select_fx);
        if self.shape == Shape::Wrap {
            cx.tree.set_flow_lines(node, self.lines);
        }
        self.children.rebuild_all(cx, node);
    }
}

/// A view that is there or not: the node always exists (so the places of the others never move in the tree) and is
/// [hidden](fusuma_ui::Tree::set_hidden) while `when` is false, keeping what it holds.
#[derive(Clone, Copy, Debug)]
pub struct Show<V> {
    when: bool,
    view: V,
}

/// `view` while `when` is true, nothing (and no room) while it is false.
///
/// While `when` is false the view is still in the tree but hidden: it takes no room and is not drawn, and what is in it keeps its
/// state (its text, its scroll, its focus) for when it comes back.
///
/// # Example
///
/// ```
/// use fusuma::{column, show, text};
/// let signed_in = false;
/// let view = column((text("Welcome"), show(signed_in, text("Log out"))));
/// # fusuma::doc::picture::<(), _>("show", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Welcome", "Log out"]);
/// let page = built.tree().children(built.tree().root().unwrap()).next().unwrap();
/// let last = built.tree().children(page).last().unwrap();
/// assert!(built.tree().is_hidden(last));
/// ```
#[must_use]
pub const fn show<V>(when: bool, view: V) -> Show<V> {
    Show { when, view }
}

impl<M: Clone, V: View<M>> View<M> for Show<V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        cx.tree.set_hidden(node, !self.when);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let now = cx.rebuild(&self.view, node);
        cx.tree.set_hidden(now, !self.when);
        cx.publish(node, now);
    }
}

/// A view whose node has a name the app chose (see [`fusuma_ui::Tree::set_id`]), for focus, scroll and tests.
#[derive(Clone, Copy, Debug)]
pub struct Named<V> {
    id: Id,
    view: V,
}

/// `view`, called `id`.
///
/// A name (an [`Id`](fusuma_ui::Id)) is how a menu finds its button, a hover card its anchor, a task the field to focus, and a test the node it wants.
///
/// # Example
///
/// ```
/// use fusuma::{Id, button, named};
/// const SAVE: Id = Id::new(1);
/// let view = named(SAVE, button("Save"));
/// # fusuma::doc::picture::<(), _>("named", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Save"]);
/// ```
#[must_use]
pub const fn named<V>(id: Id, view: V) -> Named<V> {
    Named { id, view }
}

impl<M: Clone, V: View<M>> View<M> for Named<V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        cx.tree.set_id(node, self.id);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let now = cx.rebuild(&self.view, node);
        // A node that replaced the one called this is called this now, and so is a node the view before called
        // something else (a row of a list that shows another thing).
        cx.tree.set_id(now, self.id);
        cx.publish(node, now);
    }
}

/// A view whose node has a style the app chose (see [`styled`]).
#[derive(Clone, Copy, Debug)]
pub struct Styled<V> {
    style: Style,
    view: V,
}

/// `view` with `style` on its node: a size, a margin or a place in a grid for a widget that has no setters of its own
/// (a button as wide as its row, a spring of a fixed size, a row of a list that fills). Not for a container, a scrolling
/// view, a dialog or a menu: those set their own style on every pass, and the two would undo each other.
///
/// The layout style of the node, in one value, for what the container's own words do not cover.
///
/// # Example
///
/// ```
/// use fusuma::{Length, Style, styled, text};
/// let view = styled(Style::new().width(Length::Fixed(100)), text("Narrow"));
/// # fusuma::doc::picture::<(), _>("styled", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Narrow"]);
/// ```
#[must_use]
pub const fn styled<V>(style: Style, view: V) -> Styled<V> {
    Styled { style, view }
}

impl<M: Clone, V: View<M>> View<M> for Styled<V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        cx.tree.set_style(node, self.style);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let now = cx.rebuild(&self.view, node);
        // Nothing happens when it is the style the node has.
        cx.tree.set_style(now, self.style);
        cx.publish(node, now);
    }
}

impl<V> ViewMarker for Styled<V> {}
impl<C> ViewMarker for Container<C> {}
impl<V> ViewMarker for Show<V> {}
impl<V> ViewMarker for Named<V> {}

/// A view whose node sits `to` pixels from where its parent puts it, getting there on a spring. When the target changes the
/// toolkit carries the node there with physics, from wherever it is, keeping its speed: the app's `view` runs once for the
/// new target, not every frame. A node that is just built starts at its target.
#[derive(Clone, Copy, Debug)]
pub struct Animated<V> {
    view: V,
    to: (i32, i32),
    spring: fusuma_anim::SpringConfig,
}

/// `view`, moved by `to` on a spring (see [`fusuma_anim::SpringConfig`] for the presets).
///
/// The move is drawn by the tree on every frame and costs the view nothing: when `to` changes, the node glides to its new place instead of jumping.
///
/// # Example
///
/// ```
/// use fusuma::anim::SpringConfig;
/// use fusuma::{animate, text};
/// let view = animate(text("Slide"), (0, 4), SpringConfig::SPATIAL);
/// # fusuma::doc::picture::<(), _>("animate", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Slide"]);
/// ```
#[must_use]
pub const fn animate<V>(view: V, to: (i32, i32), spring: fusuma_anim::SpringConfig) -> Animated<V> {
    Animated { view, to, spring }
}

impl<M: Clone, V: View<M>> View<M> for Animated<V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        cx.tree.set_offset(node, self.to);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let now = cx.rebuild(&self.view, node);
        if now == node {
            cx.tree.animate_to(now, self.to, self.spring);
        } else {
            // A new node starts at its target, as a built one does.
            cx.tree.set_offset(now, self.to);
        }
        cx.publish(node, now);
    }
}

impl<V> ViewMarker for Animated<V> {}

/// A container whose children slide to their new places when a change moves them (a row that is reordered, a list that gains
/// or loses an item, a size that grows): see [`fusuma_ui::Tree::flip_arm`]. At most the first
/// [`MAX_SPRINGS`](fusuma_ui::MAX_SPRINGS) children are carried.
#[derive(Clone, Copy, Debug)]
pub struct Flipping<V> {
    view: V,
    spring: fusuma_anim::SpringConfig,
}

/// `view` (a container), with its children carried to their new places on a spring when they move.
///
/// Children that are added, removed or reordered between two views move to their new places on the spring, instead of jumping (the FLIP technique).
///
/// # Example
///
/// ```
/// use fusuma::anim::SpringConfig;
/// use fusuma::{column, flipping, text};
/// let view = flipping(SpringConfig::SPATIAL, column((text("a"), text("b"))));
/// # fusuma::doc::picture::<(), _>("flipping", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["a", "b"]);
/// ```
#[must_use]
pub const fn flipping<V>(spring: fusuma_anim::SpringConfig, view: V) -> Flipping<V> {
    Flipping { view, spring }
}

impl<M: Clone, V: View<M>> View<M> for Flipping<V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        self.view.build(cx, parent)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        // Where the children are now; the next layout, which comes after the rebuild, slides the ones that moved.
        cx.tree.flip_arm(node, self.spring);
        let now = cx.rebuild(&self.view, node);
        cx.publish(node, now);
    }
}

impl<V> ViewMarker for Flipping<V> {}

/// A view that comes and goes with a slide and a fade, instead of at once: [`show`] with an animation. The node always exists
/// (it keeps what it holds); when `when` changes it slides in from, or out to, `offset` pixels away, and is hidden once it has gone.
#[derive(Clone, Copy, Debug)]
pub struct Presence<V> {
    when: bool,
    offset: (i32, i32),
    spring: fusuma_anim::SpringConfig,
    view: V,
}

/// `view` while `when` is true; coming in from `offset`, and leaving to it, on a spring. Built the way it is at the start,
/// shown or hidden, without a move.
///
/// # Example
///
/// ```
/// use fusuma::anim::SpringConfig;
/// use fusuma::{present, text};
/// let open = true;
/// let view = present(open, (0, 6), SpringConfig::SPATIAL, text("Sliding panel"));
/// # fusuma::doc::picture::<(), _>("present", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Sliding panel"]);
/// ```
#[must_use]
pub const fn present<V>(
    when: bool,
    offset: (i32, i32),
    spring: fusuma_anim::SpringConfig,
    view: V,
) -> Presence<V> {
    Presence {
        when,
        offset,
        spring,
        view,
    }
}

impl<M: Clone, V: View<M>> View<M> for Presence<V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        cx.tree.set_hidden(node, !self.when);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let now = cx.rebuild(&self.view, node);
        if now != node {
            cx.tree.set_hidden(now, !self.when);
        } else {
            // It is leaving when it is on its way out, so a node that is still sliding out is not "shown".
            let shown = !cx.tree.is_hidden(now) && !cx.tree.is_leaving(now);
            if self.when && !shown {
                cx.tree.animate_in(now, self.offset, self.spring);
            } else if !self.when && shown {
                cx.tree.animate_out(now, self.offset, self.spring);
            }
        }
        cx.publish(node, now);
    }
}

impl<V> ViewMarker for Presence<V> {}

/// A view whose node has a style class: a number the theme's hooks map to a look, so a design system restyles a widget by
/// name (`class(button("Delete"), DANGER)`) and the widget itself does not change.
#[derive(Clone, Copy, Debug)]
pub struct Classed<V> {
    class: u8,
    view: V,
}

/// `view`, in style class `class` (0 is the default look).
///
/// A design system maps a class number to a look (a card variant, a danger button), so a widget is restyled by name without changing the widget.
///
/// # Example
///
/// ```
/// use fusuma::{button, class};
/// let view = class(2, button("Delete"));
/// # fusuma::doc::picture::<(), _>("class", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Delete"]);
/// ```
#[must_use]
pub const fn class<V>(class: u8, view: V) -> Classed<V> {
    Classed { class, view }
}

impl<M: Clone, V: View<M>> View<M> for Classed<V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        cx.tree.set_class(node, self.class);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        let now = cx.rebuild(&self.view, node);
        cx.tree.set_class(now, self.class);
        cx.publish(node, now);
    }
}

impl<V> ViewMarker for Classed<V> {}
