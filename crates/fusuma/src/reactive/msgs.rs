//! The messages of the widgets: which node sends which message. Filled in every time the views are visited, so it is
//! always the table of what is on the screen now and a late event from a node that has gone finds nothing.

use fusuma_ui::{Action, ActionKind, NodeId, SwipeDir, Tree};

/// What a node sends when the user acts on it.
#[derive(Clone, Copy, Debug)]
pub enum Handler<M> {
    /// A press (or a choice made) sends this message.
    Press(M),
    /// A checkbox, radio button or switch sends a message made from its new state.
    Toggle(fn(bool) -> M),
    /// A slider sends a message made from its new value, in thousandths.
    Value(fn(u16) -> M),
    /// A text field sends a message made from its text.
    Text(fn(&str) -> M),
    /// Like `Toggle`, with a number the view gave the node (which field of a form built at run time): the message is made from
    /// the number and the new state.
    ToggleOf(u16, fn(u16, bool) -> M),
    /// A controlled toggle identified by an application-owned 32-bit key.
    ToggleKey(u32, fn(u32, bool) -> M),
    /// Like `Value`, with the node's number.
    ValueOf(u16, fn(u16, u16) -> M),
    /// Like `Text`, with the node's number.
    TextOf(u16, fn(u16, &str) -> M),
    /// A dialog or menu was dismissed (a press outside, Escape).
    Dismiss(M),
    /// A held press sends this message.
    LongPress(M),
    /// A swipe sends a message made from its direction.
    Swipe(fn(SwipeDir) -> M),
    /// The node was picked up for a drag.
    DragStart(M),
    /// A drag from this node ended without a drop (let go over nothing, Escape, the pointer left).
    DragCancel(M),
    /// Something was dropped on this node.
    Drop(M),
    /// A splitter was let go (or moved by a key): the hand is off the bar.
    Release(M),
    /// A virtual list. A row chosen sends a message made from its index in the list, if there is a function for it. The
    /// runner also asks every virtual list that is registered whether it has scrolled to another window, and runs the
    /// view again when it has.
    Virtual(Option<fn(usize) -> M>),
}

/// The places of the table: an array of `K`, or with `alloc` a vector that starts at `K` and grows.
#[cfg(not(feature = "alloc"))]
type Slots<M, const K: usize> = [Option<(NodeId, Handler<M>)>; K];
/// The places of the table: an array of `K`, or with `alloc` a vector that starts at `K` and grows.
#[cfg(feature = "alloc")]
type Slots<M, const K: usize> = alloc::vec::Vec<Option<(NodeId, Handler<M>)>>;

fn slots<M, const K: usize>() -> Slots<M, K> {
    #[cfg(not(feature = "alloc"))]
    {
        core::array::from_fn(|_| None)
    }
    #[cfg(feature = "alloc")]
    {
        let mut v = alloc::vec::Vec::with_capacity(K);
        v.resize_with(K, || None);
        v
    }
}

/// A table of `(node, handler)` with room for `K`. When it is full the extra handlers are dropped and counted; with `alloc` the
/// table grows instead (once, when a page needs more), and nothing is dropped.
#[derive(Clone, Debug)]
pub struct Msgs<M, const K: usize> {
    slots: Slots<M, K>,
    len: usize,
    dropped: u32,
    /// What the table held before the last [`clear`](Self::clear), so a memoised subtree that is not visited again can
    /// keep its handlers.
    before: Slots<M, K>,
    before_len: usize,
}

impl<M: Clone, const K: usize> Msgs<M, K> {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: slots::<M, K>(),
            len: 0,
            dropped: 0,
            before: slots::<M, K>(),
            before_len: 0,
        }
    }

    /// Forgets every handler (the views are about to register the current ones).
    pub fn clear(&mut self) {
        core::mem::swap(&mut self.slots, &mut self.before);
        self.before_len = self.len;
        for s in &mut self.slots {
            *s = None;
        }
        self.len = 0;
    }

    /// Keeps the handlers the table had before the last [`clear`](Self::clear) for `node` and everything under it: a
    /// memoised subtree that was not visited this time still answers to the same messages.
    pub fn carry_over<const N: usize>(&mut self, tree: &Tree<N>, node: NodeId) {
        for i in 0..self.before_len {
            if let Some((n, h)) = self.before[i].clone()
                && tree.is_within(node, n)
            {
                self.on(n, h);
            }
        }
    }

    /// Registers `handler` for `node`.
    pub fn on(&mut self, node: NodeId, handler: Handler<M>) {
        #[cfg(feature = "alloc")]
        if self.len == self.slots.len() && self.len < usize::from(u16::MAX) {
            self.slots.push(None);
        }
        match self.slots.get_mut(self.len) {
            Some(slot) => {
                *slot = Some((node, handler));
                self.len += 1;
            }
            None => self.dropped = self.dropped.saturating_add(1),
        }
    }

    /// Discards registrations made after a failed subtree mount, retaining earlier handlers.
    pub(crate) fn truncate(&mut self, len: usize) {
        let len = len.min(self.len);
        for slot in &mut self.slots[len..self.len] {
            *slot = None;
        }
        self.len = len;
    }

    /// How many handlers there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether there are none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// How many handlers did not fit since the table was made (a sign `K` is too small).
    #[must_use]
    pub const fn dropped(&self) -> u32 {
        self.dropped
    }

    /// The virtual lists the views registered this time.
    pub fn virtual_lists(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.slots[..self.len]
            .iter()
            .flatten()
            .filter_map(|(n, h)| matches!(h, Handler::Virtual(_)).then_some(*n))
    }

    /// The message an action of the tree stands for, if its node has a handler of the right kind (a node may have
    /// several: a card that takes a swipe and a long press).
    #[must_use]
    pub fn resolve<const N: usize>(&self, tree: &Tree<N>, action: Action) -> Option<M> {
        // A drop is answered by the node it fell on, not the one that was carried.
        if let ActionKind::Dropped(target) = action.kind {
            return self.slots[..self.len]
                .iter()
                .flatten()
                .filter(|(n, _)| *n == target)
                .find_map(|(_, handler)| match handler {
                    Handler::Drop(m) => Some(m.clone()),
                    _ => None,
                });
        }
        // A row of a virtual list is a pool node: its handler is the list's, and its message is made from its index.
        if matches!(action.kind, ActionKind::Clicked | ActionKind::Selected)
            && let Some(list) = tree.parent(action.source)
            && let Some(f) = self.slots[..self.len]
                .iter()
                .flatten()
                .find_map(|(n, h)| match h {
                    Handler::Virtual(Some(f)) if *n == list => Some(*f),
                    _ => None,
                })
        {
            return tree.virtual_index(list, action.source).map(f);
        }
        self.slots[..self.len]
            .iter()
            .flatten()
            .filter(|(n, _)| *n == action.source)
            .find_map(|(_, handler)| match (handler, action.kind) {
                (Handler::Press(m), ActionKind::Clicked | ActionKind::Selected) => Some(m.clone()),
                (Handler::Toggle(f), ActionKind::Toggled(on)) => Some(f(on)),
                (Handler::ToggleOf(id, f), ActionKind::Toggled(on)) => Some(f(*id, on)),
                (Handler::ToggleKey(id, f), ActionKind::Toggled(on)) => Some(f(*id, on)),
                (Handler::ValueOf(id, f), ActionKind::Changed(v)) => Some(f(*id, v)),
                (Handler::TextOf(id, f), ActionKind::TextChanged) => {
                    Some(f(*id, tree.text(action.source)?))
                }
                (Handler::Value(f), ActionKind::Changed(v)) => Some(f(v)),
                (Handler::Text(f), ActionKind::TextChanged) => Some(f(tree.text(action.source)?)),
                (Handler::Dismiss(m), ActionKind::Dismissed) => Some(m.clone()),
                (Handler::LongPress(m), ActionKind::LongPressed) => Some(m.clone()),
                (Handler::Swipe(f), ActionKind::Swiped(d)) => Some(f(d)),
                (Handler::DragStart(m), ActionKind::DragStarted) => Some(m.clone()),
                (Handler::DragCancel(m), ActionKind::DragCancelled) => Some(m.clone()),
                (Handler::Release(m), ActionKind::Released) => Some(m.clone()),
                _ => None,
            })
    }
}

impl<M: Clone, const K: usize> Default for Msgs<M, K> {
    fn default() -> Self {
        Self::new()
    }
}
