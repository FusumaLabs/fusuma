//! The Elm architecture: `Program` (state, message, `update`, `view`, `subscription`), `Runner`, `Task`, `Sub`, and the
//! views that describe the screen. Re-exported at the top of `fusuma`.

mod blocks;
mod calendar;
mod component;
mod components;
mod container;
mod custom;
#[cfg(feature = "alloc")]
mod dynamic;
mod env;
mod host;
mod keyed;
mod leaf;
mod lists;
mod more;
mod msgs;
mod program;
mod task;
mod tiling;
#[cfg(feature = "ui-data")]
mod ui_data;
mod widgets;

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
    combobox, dismissible_alert, empty_state, gauge, image, kbd, line_chart, page_dots,
    page_window, pagination, rating, scale_samples, segmented, segments, select, skeleton,
    snackbar, spinner, split_view, split_view_vertical, splitter, sprite, stat_card, step_state,
    steps, table, tag, tile, timeline, tree_item,
};
pub use container::{
    Animated, Classed, Column, Container, Named, Row, Show, animate, card, class, column, elevated,
    grid, grid_tracks, named, row, show, wrap,
};
#[cfg(feature = "box-model")]
pub use container::{area, grid_areas};
pub use custom::{Hosted, widget};
#[cfg(feature = "alloc")]
pub use dynamic::Ui;
pub use env::{Env, Locale};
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
pub use program::{Lost, Preset, Program, QUEUE, Runner, TIMERS};
pub use task::{Effect, Recipe, SUB_CAP, Sub, TASK_CAP, Task};
pub use tiling::{Tiles, tiling};
#[cfg(feature = "ui-data")]
pub use ui_data::{Events, UiError};
pub use widgets::{
    Dnd, Gestures, IconView, Item, Paragraph, Radio, Slider, Special, Switch, Tab, TextField,
    bottom_sheet, dialog, draggable, drop_target, gestures, hover_card, icon, item, menu,
    paragraph, radio, scroll, slider, switch, tab, tab_bar, text_field, variant,
};

use fusuma_ui::{BuildError, NodeId, Tree};

/// What a view works on while it builds or rebuilds: the tree, and the table of messages the widgets send.
#[derive(Debug)]
pub struct Cx<'a, M, const N: usize, const K: usize> {
    /// The tree the views make match themselves.
    pub tree: &'a mut Tree<N>,
    /// The messages of the widgets, filled in as the views are visited.
    pub msgs: &'a mut Msgs<M, K>,
    /// The node a view put in place of the one it was asked to rebuild (see [`Cx::rebuild`]).
    replaced: Option<NodeId>,
    /// Where in a node's branch tag the next [`Either`] writes: 0 for the first, 3 more for each one inside it, so two
    /// of them on one node do not overwrite each other. Back to 0 under a container, whose children are other nodes.
    pub(crate) branch_shift: u8,
}

impl<'a, M, const N: usize, const K: usize> Cx<'a, M, N, K> {
    /// A context over `tree` and `msgs`.
    pub fn new(tree: &'a mut Tree<N>, msgs: &'a mut Msgs<M, K>) -> Self {
        Self {
            tree,
            msgs,
            replaced: None,
            branch_shift: 0,
        }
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
/// An `Option` has to stay `Some` or stay `None` for as long as its [`Host`] lives: it chooses the *shape* of the page
/// (a title on a big screen and none on a watch), not what is on show now. For that, use [`show`], which keeps the node
/// and hides it.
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
        match self {
            Some(v) => v.build(cx, Some(parent)).map(|_| ()),
            None => Ok(()),
        }
    }

    fn rebuild_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
        cursor: &mut Option<NodeId>,
    ) {
        if let Some(v) = self {
            v.rebuild_part(cx, parent, cursor);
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
        for v in *self {
            v.build_part(cx, parent)?;
        }
        cx.branch_shift = shift;
        Ok(())
    }

    fn rebuild_all<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) {
        let shift = core::mem::take(&mut cx.branch_shift);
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
                $( self.$i.build_part(cx, parent)?; )+
                cx.branch_shift = shift;
                Ok(())
            }

            fn rebuild_all<const N: usize, const K: usize>(
                &self,
                cx: &mut Cx<'_, M, N, K>,
                parent: NodeId,
            ) {
                let shift = core::mem::take(&mut cx.branch_shift);
                let mut at = cx.tree.first_child(parent);
                $( self.$i.rebuild_part(cx, parent, &mut at); )+
                let _ = at;
                cx.branch_shift = shift;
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
