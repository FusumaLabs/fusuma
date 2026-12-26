//! The Elm architecture: `Program` (state, message, `update`, `view`, `subscription`), `Runner`, `Task`, `Sub`, and the
//! views that describe the screen. Re-exported at the top of `fusuma`.
//!
//! [`Host::sync_themed`] and [`Host::sync_children_themed`] pass the active theme to composed views. A change to that
//! theme, including density or scale, visits [`lazy`] and [`memo`] subtrees once; unchanged keys and themes still skip them.

mod blocks;
mod calendar;
mod component;
mod components;
mod container;
mod custom;
#[cfg(feature = "alloc")]
mod dynamic;
mod env;
mod extra;
mod hierarchy;
mod host;
mod keyed;
mod leaf;
mod lists;
mod more;
mod msgs;
mod navpane;
mod program;
mod property_grid;
mod task;
mod tiling;
#[cfg(feature = "ui-data")]
mod ui_data;
mod widgets;
#[cfg(feature = "async")]
mod work;
#[cfg(feature = "async")]
mod work_sync;

#[doc(inline)]
pub use property_grid::property_validated_text;

pub use blocks::{
    Avatar, Badge, Divider, Section, Stepper, avatar, badge, divider, section, stepper,
};
pub use calendar::{
    CALENDAR_CELLS, Calendar, MINUTE_STEP, MONTHS, TimePart, TimePicker, WEEKDAYS, calendar,
    days_in_month, first_cell, is_leap, shift_month, step_time, time_picker, weekday,
};
pub use component::{Component, Here, Lift, Then};
pub use components::{
    Breadcrumbs, Chart, Gauge, Image, Kbd, PAGE_SLOTS, PageDots, PageSlot, Pagination, STARS,
    SUGGESTIONS, Segmented, Segments, Select, Spinner, Splitter, Sprite, StepState, Steps, Table,
    Timeline, accordion, alert, area_chart, banner, bar_chart, breadcrumbs, carousel, chip,
    code_block, code_view, combobox, dismissible_alert, empty_state, gauge, image, kbd, line_chart,
    nav_row, page_dots, page_window, pagination, rating, scale_samples, segmented, segments,
    select, skeleton, snackbar, spinner, split_view, split_view_vertical, splitter, sprite,
    stat_card, step_state, steps, table, tag, tile, timeline, tree_item,
};
pub use container::{
    Animated, Classed, Column, Container, Flipping, Named, Presence, Row, Show, Styled, animate,
    card, class, column, elevated, flipping, grid, grid_tracks, named, present, row, show, styled,
    wrap,
};
#[cfg(feature = "box-model")]
pub use container::{area, grid_areas};
pub use custom::{Hosted, widget};
#[cfg(feature = "alloc")]
pub use dynamic::Ui;
pub use env::{Env, Locale};
pub use extra::{
    OTP_MAX, OtpInput, SWATCHES, command_palette, effect, file_drop, loading, markdown,
    navigation_drawer, number_stepper, otp_input, range_ordered, range_slider, rich_tooltip,
    stepped, swatch_picker, swatch_surface, tag_field, tooltip,
};
pub use hierarchy::{Hierarchy, HierarchyRow, hierarchy};
pub use host::Host;
pub use keyed::{
    Custom, Each, Either, Either3, Either4, Imperative, Lazy, Memo, each, imperative, lazy, memo,
    stamp,
};
pub use leaf::{
    Button, Checkbox, HostSurface, Progress, Spacer, Text, Toast, button, checkbox, host_surface,
    progress, spacer, text, text_fmt, toast,
};
pub use lists::{VirtualList, VirtualRows, virtual_list, virtual_rows};
pub use more::{
    AvatarGroup, Choices, IconBadge, avatar_group, button_group, chip_group, fab, form_field,
    icon_badge, key_value, marks, navigation_bar, navigation_rail, search_bar, split_button,
    toggle_group, toolbar, top_bar,
};
pub use msgs::{Handler, Msgs};
pub use navpane::{NavPane, NavSpan, nav_pane, nav_pane_push};
pub use program::{Lost, Preset, Program, QUEUE, Runner, TIMERS};
pub use property_grid::{
    CheckedEditError, PropertyBoolean, PropertyEdit, property_boolean, property_grid,
    property_read_only, property_row,
};
pub use task::{Effect, Recipe, SUB_CAP, Sub, TASK_CAP, Task};
pub use tiling::{Tiles, tiling};
#[cfg(feature = "ui-data")]
pub use ui_data::{Events, UiError};
pub use widgets::{
    Dnd, Gestures, IconView, Item, Paragraph, Radio, Slider, Special, Switch, Tab, TextField,
    bottom_sheet, dialog, draggable, drop_target, gestures, hover_card, icon, item, menu,
    paragraph, radio, scroll, scroll_x, side_sheet, slider, switch, tab, tab_bar, text_field,
    variant,
};
#[cfg(all(feature = "async", not(target_arch = "wasm32")))]
pub use work::blocking;
#[cfg(feature = "async")]
pub use work::{Inbox, JOB_POLL_MS, JOBS, Work, work};

use fusuma_ui::{BuildError, NodeId, Tree};

/// What a view works on while it builds or rebuilds: the tree, and the table of messages the widgets send.
#[derive(Debug)]
pub struct Cx<'a, M, const N: usize, const K: usize> {
    /// The tree the views make match themselves.
    pub tree: &'a mut Tree<N>,
    /// The messages of the widgets, filled in as the views are visited.
    pub msgs: &'a mut Msgs<M, K>,
    /// The theme used to build or rebuild the view.
    pub theme: &'a fusuma_ui::Theme,
    /// This pass crosses the host's theme epoch, so cached subtrees must be visited.
    pub(crate) theme_changed: bool,
    /// The node a view put in place of the one it was asked to rebuild (see [`Cx::rebuild`]).
    replaced: Option<NodeId>,
    /// Where in a node's branch tag the next [`Either`] writes: 0 for the first, 3 more for each one inside it, so two
    /// of them on one node do not overwrite each other. Back to 0 under a container, whose children are other nodes.
    pub(crate) branch_shift: u8,
    /// How many optional parts the children being visited have had so far (see [`Cx::next_part`]).
    pub(crate) parts: u8,
}

impl<'a, M, const N: usize, const K: usize> Cx<'a, M, N, K> {
    /// A context over `tree` and `msgs`, using [`fusuma_ui::Theme::DARK`].
    pub fn new(tree: &'a mut Tree<N>, msgs: &'a mut Msgs<M, K>) -> Self {
        Self::with_theme(tree, msgs, &fusuma_ui::Theme::DARK)
    }

    /// A context over `tree` and `msgs` using the active theme.
    pub fn with_theme(
        tree: &'a mut Tree<N>,
        msgs: &'a mut Msgs<M, K>,
        theme: &'a fusuma_ui::Theme,
    ) -> Self {
        Self {
            tree,
            msgs,
            theme,
            theme_changed: false,
            replaced: None,
            branch_shift: 0,
            parts: 0,
        }
    }

    /// The number of the next optional part among the children being visited: 1 for the first. Past 255 they share the
    /// last number, and one of those that comes or goes may cost the ones after it their node.
    pub(crate) fn next_part(&mut self) -> u8 {
        self.parts = self.parts.saturating_add(1);
        self.parts
    }

    /// Rebuilds `node` against `view` and returns the node that is there afterwards: `node` itself, or, when the view
    /// changed what it is (a [`Either`] that went from one branch to the other), the node that took its place, in the same
    /// spot among its siblings. A caller that goes on to use the node (to name it, to key it, to read its next sibling) must
    /// use the one returned, and a view that wraps another must [`publish`](Self::publish) it in turn.
    pub fn rebuild<V: View<M>>(&mut self, view: &V, node: NodeId) -> NodeId
    where
        M: Clone,
    {
        self.replaced = None;
        view.rebuild(self, node);
        self.replaced.take().unwrap_or(node)
    }

    /// For a view whose node is not the kind it makes (the app moved a view to a place that held another kind): removes `node`,
    /// builds `view` in the same spot among its siblings and publishes it. Returns whether it did.
    pub fn replace<V: View<M>>(&mut self, view: &V, node: NodeId) -> bool
    where
        M: Clone,
    {
        let parent = self.tree.parent_of(node);
        let next = self.tree.next_sibling(node);
        self.tree.remove(node);
        let Ok(new) = view.build(self, parent) else {
            return true;
        };
        self.tree.move_before(new, next);
        self.publish(node, new);
        true
    }

    /// Says that the view being rebuilt (which was given `old`) left `now` in its place. Does nothing when they are the same.
    pub fn publish(&mut self, old: NodeId, now: NodeId) {
        self.replaced = (old != now).then_some(now);
    }
}

/// A composed view made again with the theme on every build or rebuild.
struct Themed<F>(F);

impl<F> ViewMarker for Themed<F> {}

impl<M: Clone, F, V: View<M>> View<M> for Themed<F>
where
    F: Fn(&fusuma_ui::Theme) -> V,
{
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, fusuma_ui::BuildError> {
        (self.0)(cx.theme).build(cx, parent)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        (self.0)(cx.theme).rebuild(cx, node);
    }
}

/// Marks a type as a view. It exists so that `Option` and tuples can be given parts of their own without clashing with
/// the blanket implementation for views (a view is anything with this marker and a [`View`] implementation).
pub trait ViewMarker {}

/// A description of one node (and what is under it) as a function of the state. A view is a cheap value made on the
/// stack, used once and dropped: **the tree is the previous state**, so there is nothing to keep between passes.
pub trait View<M: Clone>: ViewMarker {
    /// Adds the nodes of this view under `parent` and returns the one at its root.
    ///
    /// # Errors
    /// [`BuildError`] when the tree has no room.
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError>;

    /// Makes the node `node` (which an earlier [`build`](Self::build) of the same view made) match this view: every
    /// setter compares first, so only what differs changes and asks for layout or drawing.
    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId);
}

/// A piece of a container's children: a view (one node) or an `Option` of one (a node, or none).
///
/// An `Option` may be `Some` on one pass and `None` on the next: its node, and what is under it, is built when it comes
/// and removed when it goes, and the parts around it keep their nodes. Use [`show`] instead when the node should stay
/// (its scroll, its text, its focus) and only be hidden.
pub trait Part<M: Clone> {
    /// Adds this part's node, if it has one, under `parent`.
    ///
    /// # Errors
    /// [`BuildError`] when the tree has no room.
    fn build_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) -> Result<(), BuildError>;

    /// Rebuilds this part against the node at `cursor`, and moves the cursor past the node it used (not at all when the
    /// part has none).
    fn rebuild_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
        cursor: &mut Option<NodeId>,
    );
}

impl<M: Clone, V: View<M>> Part<M> for V {
    fn build_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) -> Result<(), BuildError> {
        self.build(cx, Some(parent)).map(|_| ())
    }

    fn rebuild_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        _parent: NodeId,
        cursor: &mut Option<NodeId>,
    ) {
        if let Some(node) = *cursor {
            // Read before: a view that replaces its node leaves the next one where it was.
            let next = cx.tree.next_sibling(node);
            cx.rebuild(self, node);
            *cursor = next;
        }
    }
}

impl<M: Clone, V: View<M>> Part<M> for Option<V> {
    fn build_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) -> Result<(), BuildError> {
        let part = cx.next_part();
        if let Some(v) = self {
            let node = v.build(cx, Some(parent))?;
            cx.tree.set_part(node, part);
        }
        Ok(())
    }

    fn rebuild_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
        cursor: &mut Option<NodeId>,
    ) {
        let part = cx.next_part();
        // The node at the cursor is this part's when it says so; otherwise this part had none the last time, and the
        // node belongs to a part after it.
        let mine = cursor.filter(|n| cx.tree.part_of(*n) == part);
        match (self, mine) {
            (Some(v), Some(node)) => {
                // Read before: a view that replaces its node leaves the next one where it was.
                let next = cx.tree.next_sibling(node);
                let now = cx.rebuild(v, node);
                if now != node {
                    cx.tree.set_part(now, part);
                }
                *cursor = next;
            }
            // It came: built in its place, before the node the cursor is at. A full tree leaves the place empty.
            (Some(v), None) => {
                if let Ok(new) = v.build(cx, Some(parent)) {
                    cx.tree.set_part(new, part);
                    cx.tree.move_before(new, *cursor);
                }
            }
            // It went: the tree lets go of its focus, its hover and its press, as for a branch not chosen any more.
            (None, Some(node)) => {
                *cursor = cx.tree.next_sibling(node);
                cx.tree.remove(node);
            }
            (None, None) => {}
        }
    }
}

/// Parts side by side: a tuple of them is the children of a container, in order.
pub trait Children<M: Clone> {
    /// Adds every part's nodes under `parent`.
    ///
    /// # Errors
    /// [`BuildError`] when the tree has no room.
    fn build_all<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) -> Result<(), BuildError>;

    /// Rebuilds each part against the children of `parent`, in order.
    fn rebuild_all<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, parent: NodeId);
}

impl<M: Clone> Children<M> for () {
    fn build_all<const N: usize, const K: usize>(
        &self,
        _: &mut Cx<'_, M, N, K>,
        _: NodeId,
    ) -> Result<(), BuildError> {
        Ok(())
    }

    fn rebuild_all<const N: usize, const K: usize>(&self, _: &mut Cx<'_, M, N, K>, _: NodeId) {}
}

/// Children from a slice: as many as it has, one after the other. When it has more or fewer than the last time the extra
/// nodes are removed and the new ones added at the end, so the first ones keep their node, text and focus.
impl<M: Clone, V: Part<M>> Children<M> for &[V] {
    fn build_all<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) -> Result<(), BuildError> {
        let shift = core::mem::take(&mut cx.branch_shift);
        let parts = core::mem::take(&mut cx.parts);
        for v in *self {
            v.build_part(cx, parent)?;
        }
        cx.branch_shift = shift;
        cx.parts = parts;
        Ok(())
    }

    fn rebuild_all<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) {
        let shift = core::mem::take(&mut cx.branch_shift);
        let parts = core::mem::take(&mut cx.parts);
        let mut at = cx.tree.first_child(parent);
        for v in *self {
            if at.is_some() {
                v.rebuild_part(cx, parent, &mut at);
            } else {
                // More than there were: the tree being full leaves the page smaller, as for any view that does not fit.
                let _ = v.build_part(cx, parent);
            }
        }
        // Fewer than there were: the rest goes.
        while let Some(extra) = at {
            at = cx.tree.next_sibling(extra);
            cx.tree.remove(extra);
        }
        cx.branch_shift = shift;
        cx.parts = parts;
    }
}

/// A fixed number of parts of one kind, where there is no allocator to hold a `Vec`: the rows of a menu, the tiles of a
/// grid (`core::array::from_fn`), each of them a view or an `Option` of one.
impl<M: Clone, V: Part<M>, const LEN: usize> Children<M> for [V; LEN] {
    fn build_all<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) -> Result<(), BuildError> {
        let shift = core::mem::take(&mut cx.branch_shift);
        let parts = core::mem::take(&mut cx.parts);
        for v in self {
            v.build_part(cx, parent)?;
        }
        cx.branch_shift = shift;
        cx.parts = parts;
        Ok(())
    }

    fn rebuild_all<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) {
        let shift = core::mem::take(&mut cx.branch_shift);
        let parts = core::mem::take(&mut cx.parts);
        let mut at = cx.tree.first_child(parent);
        for v in self {
            if at.is_some() {
                v.rebuild_part(cx, parent, &mut at);
            } else {
                // More than there were: the tree being full leaves the page smaller, as for any view that does not fit.
                let _ = v.build_part(cx, parent);
            }
        }
        // Fewer than there were: the rest goes.
        while let Some(extra) = at {
            at = cx.tree.next_sibling(extra);
            cx.tree.remove(extra);
        }
        cx.branch_shift = shift;
        cx.parts = parts;
    }
}

#[cfg(feature = "alloc")]
impl<M: Clone, V: Part<M>> Children<M> for alloc::vec::Vec<V> {
    fn build_all<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) -> Result<(), BuildError> {
        self.as_slice().build_all(cx, parent)
    }

    fn rebuild_all<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) {
        self.as_slice().rebuild_all(cx, parent);
    }
}

macro_rules! tuple_children {
    ($(($($v:ident $i:tt),+))+) => {$(
        impl<M: Clone, $($v: Part<M>),+> Children<M> for ($($v,)+) {
            fn build_all<const N: usize, const K: usize>(
                &self,
                cx: &mut Cx<'_, M, N, K>,
                parent: NodeId,
            ) -> Result<(), BuildError> {
                // The children are other nodes than the one the views around this container wrote their tags on.
                let shift = core::mem::take(&mut cx.branch_shift);
                let parts = core::mem::take(&mut cx.parts);
                $( self.$i.build_part(cx, parent)?; )+
                cx.branch_shift = shift;
                cx.parts = parts;
                Ok(())
            }

            fn rebuild_all<const N: usize, const K: usize>(
                &self,
                cx: &mut Cx<'_, M, N, K>,
                parent: NodeId,
            ) {
                let shift = core::mem::take(&mut cx.branch_shift);
                let parts = core::mem::take(&mut cx.parts);
                let mut at = cx.tree.first_child(parent);
                $( self.$i.rebuild_part(cx, parent, &mut at); )+
                let _ = at;
                cx.branch_shift = shift;
                cx.parts = parts;
            }
        }
    )+};
}

tuple_children! {
    (A 0)
    (A 0, B 1)
    (A 0, B 1, C 2)
    (A 0, B 1, C 2, D 3)
    (A 0, B 1, C 2, D 3, E 4)
    (A 0, B 1, C 2, D 3, E 4, F 5)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, T10 10)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, T10 10, T11 11)
}
