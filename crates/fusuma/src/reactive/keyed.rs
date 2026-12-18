//! Lists that change, views that are skipped when what they are made from did not change, and a way in for code that
//! builds nodes by hand.

use fusuma_ui::{BuildError, NodeId};

use super::{Cx, Part, View, ViewMarker};

/// A keyed list: one view per item, found again by a key the app chooses, so rows that stay keep their node (their text,
/// focus and scroll), rows that arrive are made, rows that leave are removed and rows that move are moved.
///
/// An `each` can sit anywhere among the parts of its container (a header before it, a footer after it): its rows are the run
/// of keyed children it starts at. Two `each`s must have another part between them, or they are one list. Keys must differ
/// within one list (a debug build stops at a repeated one). A list that did not change costs one step per row; each row that
/// came, went or moved costs a look through the rest of the list.
#[derive(Clone, Copy, Debug)]
pub struct Each<'a, T, F> {
    items: &'a [T],
    key: fn(&T) -> u32,
    row: F,
}

/// A keyed list of `items`, each shown by `row(item)`, identified by `key(item)`.
///
/// Rows keep their node (their text, focus, scroll) while their key stays, even if the list is reordered; a row that has no key in the new list is removed.
///
/// # Example
///
/// ```
/// use fusuma::{column, each, item};
/// struct Mail { id: u32, subject: &'static str }
/// let mails = [Mail { id: 7, subject: "Lunch" }, Mail { id: 9, subject: "Invoice" }];
/// let view = column((each(&mails, |m| m.id, |m| item(m.subject, false).on_select(m.id)),));
/// # fusuma::doc::picture::<u32, _>("each", &view);
/// let built = fusuma::doc::built::<u32, _>(&view);
/// assert_eq!(built.texts(), ["Lunch", "Invoice"]);
/// ```
#[must_use]
pub const fn each<T, V, F: Fn(&T) -> V>(items: &[T], key: fn(&T) -> u32, row: F) -> Each<'_, T, F> {
    Each { items, key, row }
}

impl<M: Clone, T, V: View<M>, F: Fn(&T) -> V> Part<M> for Each<'_, T, F> {
    fn build_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
    ) -> Result<(), BuildError> {
        for item in self.items {
            let node = (self.row)(item).build(cx, Some(parent))?;
            cx.tree.set_key(node, (self.key)(item));
        }
        Ok(())
    }

    fn rebuild_part<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: NodeId,
        cursor: &mut Option<NodeId>,
    ) {
        #[cfg(debug_assertions)]
        for (n, a) in self.items.iter().enumerate() {
            debug_assert!(
                !self.items[..n]
                    .iter()
                    .any(|b| (self.key)(b) == (self.key)(a)),
                "two items of one keyed list have the same key"
            );
        }
        // The rows are the run of keyed nodes the cursor stands at; what follows the run (a footer, another part) is not
        // ours, and is where a new row goes when the run is used up.
        let mut at = *cursor;
        for (i, item) in self.items.iter().enumerate() {
            let key = (self.key)(item);
            let view = (self.row)(item);
            loop {
                let row = at.filter(|&n| cx.tree.is_keyed(n));
                match row {
                    Some(n) if cx.tree.key_of(n) == key => {
                        // The usual case, and all it costs: the row is where it was.
                        let next = cx.tree.next_sibling(n);
                        let now = cx.rebuild(&view, n);
                        if now != n {
                            cx.tree.set_key(now, key);
                        }
                        at = next;
                    }
                    Some(n)
                        if !self.items[i..]
                            .iter()
                            .any(|x| (self.key)(x) == cx.tree.key_of(n)) =>
                    {
                        // The row in the way is no longer in the list: it goes, and the item is tried again.
                        at = cx.tree.next_sibling(n);
                        cx.tree.remove(n);
                        continue;
                    }
                    _ => {
                        // The row is further on (it moved up), or there is none (it is new).
                        let mut found = row;
                        while let Some(n) = found {
                            if cx.tree.key_of(n) == key {
                                break;
                            }
                            found = cx.tree.next_sibling(n).filter(|&n| cx.tree.is_keyed(n));
                        }
                        if let Some(n) = found {
                            cx.tree.move_before(n, at);
                            let now = cx.rebuild(&view, n);
                            if now != n {
                                cx.tree.set_key(now, key);
                            }
                        } else if let Ok(n) = view.build(cx, Some(parent)) {
                            cx.tree.set_key(n, key);
                            cx.tree.move_before(n, at);
                        }
                    }
                }
                break;
            }
        }
        // Rows left over are not in the list.
        while let Some(n) = at.filter(|&n| cx.tree.is_keyed(n)) {
            at = cx.tree.next_sibling(n);
            cx.tree.remove(n);
        }
        *cursor = at;
    }
}

/// A view that is made again only when `value` (a 16-bit version or hash the app computes from what the view shows; two
/// different values that collide are not told apart) or the active theme changes. While both stay the same the whole
/// subtree is skipped and its messages are kept. A theme change revisits it once.
#[derive(Clone, Copy, Debug)]
pub struct Memo<V> {
    value: u32,
    view: V,
}

/// `view`, skipped while `value` and the active theme stay the same.
///
/// `value` stands for what the view is made from: when it and the active theme are the same as last time the whole subtree is left alone. Pick a value that changes whenever the view would (a counter you bump, a hash with [`stamp`]).
///
/// # Example
///
/// ```
/// use fusuma::{memo, text};
/// let version = 3;
/// let view = memo(version, text("An expensive part"));
/// # fusuma::doc::picture::<(), _>("memo", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["An expensive part"]);
/// ```
#[must_use]
pub const fn memo<V>(value: u16, view: V) -> Memo<V> {
    Memo {
        value: value as u32,
        view,
    }
}

impl<M: Clone, V: View<M>> View<M> for Memo<V> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = self.view.build(cx, parent)?;
        cx.tree.set_memo(node, self.value);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.theme_changed && cx.tree.memo_of(node) == self.value {
            cx.msgs.carry_over(cx.tree, node);
        } else {
            let now = cx.rebuild(&self.view, node);
            cx.tree.set_memo(now, self.value);
            cx.publish(node, now);
        }
    }
}

impl<V> ViewMarker for Memo<V> {}

/// FNV-1a over 32 bits: the same bytes give the same number on every machine and in every build, and it needs no
/// allocation and no `std`.
struct Fnv(u32);

impl core::hash::Hasher for Fnv {
    fn finish(&self) -> u64 {
        u64::from(self.0)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u32::from(b)).wrapping_mul(0x0100_0193);
        }
    }
}

/// The 32-bit hash [`lazy`] compares.
///
/// The same key gives the same stamp in every run of the program.
///
/// # Example
///
/// ```
/// use fusuma::stamp;
/// assert_eq!(stamp("Ada"), stamp("Ada"));
/// assert_ne!(stamp("Ada"), stamp("Grace"));
/// assert_eq!(stamp(&(1, 2)), stamp(&(1, 2)));
/// ```
#[must_use]
pub fn stamp<K: core::hash::Hash + ?Sized>(key: &K) -> u32 {
    let mut h = Fnv(0x811c_9dc5);
    key.hash(&mut h);
    h.0
}

/// A view made from `key` by `build`. While the key and active theme stay the same the closure is not called, the
/// subtree is not visited and its messages are kept. A theme change revisits it once. `key` is everything the subtree shows or reads: what the state holds
/// for it and what it takes from the [`Env`](crate::Env) ([`Env::stamp`](crate::Env::stamp)). A key that leaves something
/// out leaves the old picture in place.
///
/// The key is hashed to 32 bits, so two different keys are told apart except by a 1 in 4 billion chance per change (use
/// [`memo`] with a value you control when that is too much). A float is not `Hash`: use `f32::to_bits` or whole units.
///
/// ```
/// use fusuma::{Lazy, lazy, text_fmt};
///
/// let (price, qty) = (10_025u32, 300u32);
/// let _row: Lazy<_> = lazy(&(price, qty), || text_fmt(format_args!("{price} x {qty}")));
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Lazy<F> {
    stamp: u32,
    build: F,
}

/// `build()`, called when `key` or the active theme changes.
///
/// # Example
///
/// ```
/// use fusuma::{lazy, text};
/// let user = "Ada";
/// let view = lazy(&user, || text("Hello, Ada"));
/// # fusuma::doc::picture::<(), _>("lazy", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Hello, Ada"]);
/// ```
#[must_use]
pub fn lazy<K: core::hash::Hash + ?Sized, F>(key: &K, build: F) -> Lazy<F> {
    Lazy {
        stamp: stamp(key),
        build,
    }
}

impl<M: Clone, V: View<M>, F: Fn() -> V> View<M> for Lazy<F> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        let node = (self.build)().build(cx, parent)?;
        cx.tree.set_memo(node, self.stamp);
        Ok(node)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        if !cx.theme_changed && cx.tree.memo_of(node) == self.stamp {
            cx.msgs.carry_over(cx.tree, node);
        } else {
            let now = cx.rebuild(&(self.build)(), node);
            cx.tree.set_memo(now, self.stamp);
            cx.publish(node, now);
        }
    }
}

impl<F> ViewMarker for Lazy<F> {}

/// Code that builds and updates a subtree by hand, for what the views do not cover (or for a page that has not been moved
/// over yet). It gets the tree and the table of messages; what it makes is part of the page like any other node.
pub trait Imperative<M: Clone> {
    /// Adds the subtree under `parent` and returns its root.
    ///
    /// # Errors
    /// [`BuildError`] when the tree has no room.
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError>;

    /// Brings the subtree at `node` up to date.
    fn update<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId);
}

/// A view made of hand-written code.
#[derive(Clone, Copy, Debug)]
pub struct Custom<T>(T);

/// `code` as a view.
///
/// For the rare part of a screen that is easier to build by hand than to describe: `code` implements [`Imperative`](crate::Imperative), which makes the node on a build and brings it up to date on the next.
///
/// # Example
///
/// ```
/// use fusuma::{BuildError, Cx, Imperative, NodeId, Style, column, imperative, text};
///
/// /// A gap of a fixed height, built by hand.
/// struct Gap;
///
/// impl Imperative<()> for Gap {
///     fn build<const N: usize, const K: usize>(
///         &self,
///         cx: &mut Cx<'_, (), N, K>,
///         parent: Option<NodeId>,
///     ) -> Result<NodeId, BuildError> {
///         cx.tree.spacer(parent, Style::new())
///     }
///
///     fn update<const N: usize, const K: usize>(&self, _: &mut Cx<'_, (), N, K>, _: NodeId) {}
/// }
///
/// let view = column((text("Above"), imperative(Gap), text("Below")));
/// # fusuma::doc::picture::<(), _>("imperative", &view);
/// let built = fusuma::doc::built::<(), _>(&view);
/// assert_eq!(built.texts(), ["Above", "Below"]);
/// ```
#[must_use]
pub const fn imperative<T>(code: T) -> Custom<T> {
    Custom(code)
}

impl<M: Clone, T: Imperative<M>> View<M> for Custom<T> {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut Cx<'_, M, N, K>,
        parent: Option<NodeId>,
    ) -> Result<NodeId, BuildError> {
        self.0.build(cx, parent)
    }

    fn rebuild<const N: usize, const K: usize>(&self, cx: &mut Cx<'_, M, N, K>, node: NodeId) {
        self.0.update(cx, node);
    }
}

impl<T> ViewMarker for Custom<T> {}

/// How many bits of a node's branch tag one [`Either`] takes (so up to seven variants).
const BRANCH_BITS: u8 = 3;

/// Sets the branch of the `Either` that is `shift` bits in, keeping the tags of the ones inside it.
fn tag_branch<M, const N: usize, const K: usize>(
    cx: &mut Cx<'_, M, N, K>,
    node: NodeId,
    shift: u8,
    tag: u16,
) {
    let mask = 0b111u16 << shift;
    let now = (cx.tree.branch_of(node) & !mask) | (tag << shift);
    cx.tree.set_branch(node, now);
}

macro_rules! either {
    ($(#[$meta:meta])* $name:ident, $(($v:ident, $t:ident, $tag:expr)),+) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug)]
        pub enum $name<$($t),+> {
            $(
                #[doc = "This view."]
                $v($t),
            )+
        }

        impl<M: Clone, $($t: View<M>),+> View<M> for $name<$($t),+> {
            fn build<const N: usize, const K: usize>(
                &self,
                cx: &mut Cx<'_, M, N, K>,
                parent: Option<NodeId>,
            ) -> Result<NodeId, BuildError> {
                let shift = cx.branch_shift;
                debug_assert!(shift + BRANCH_BITS <= 16, "views with variants nested too deep");
                cx.branch_shift = shift + BRANCH_BITS;
                let built = match self {
                    $( Self::$v(v) => (v.build(cx, parent), $tag), )+
                };
                cx.branch_shift = shift;
                let (node, tag) = built;
                let node = node?;
                tag_branch(cx, node, shift, tag);
                Ok(node)
            }

            fn rebuild<const N: usize, const K: usize>(
                &self,
                cx: &mut Cx<'_, M, N, K>,
                node: NodeId,
            ) {
                let shift = cx.branch_shift;
                debug_assert!(shift + BRANCH_BITS <= 16, "views with variants nested too deep");
                let tag: u16 = match self {
                    $( Self::$v(_) => $tag, )+
                };
                if (cx.tree.branch_of(node) >> shift) & 0b111 == tag {
                    // The same branch: the node is changed, as any view changes its node.
                    cx.branch_shift = shift + BRANCH_BITS;
                    let now = match self {
                        $( Self::$v(v) => cx.rebuild(v, node), )+
                    };
                    cx.branch_shift = shift;
                    if now != node {
                        // A view inside this one replaced the node: the new one has not got this choice written on it yet.
                        tag_branch(cx, now, shift, tag);
                    }
                    cx.publish(node, now);
                    return;
                }
                // Another branch: what was there is torn down (the tree lets go of its focus, its hover and its press,
                // and draws what was under it) and the new branch is built in the same place among its siblings. There
                // is nothing else to stop: what a view asks the runtime for (a timer, a key, a frame) lives in the
                // subscription, which the state decides.
                let parent = cx.tree.parent_of(node);
                let next = cx.tree.next_sibling(node);
                cx.tree.remove(node);
                cx.branch_shift = shift + BRANCH_BITS;
                let built = match self {
                    $( Self::$v(v) => v.build(cx, parent), )+
                };
                cx.branch_shift = shift;
                // The tree is full: this place stays empty (the page is smaller, as when any view cannot be built).
                if let Ok(new) = built {
                    tag_branch(cx, new, shift, tag);
                    cx.tree.move_before(new, next);
                    cx.publish(node, new);
                }
            }
        }

        impl<$($t),+> ViewMarker for $name<$($t),+> {}
    };
}

either! {
    /// One of two views, chosen by the state: a login form or a profile, a list or an empty message. While the same branch is
    /// chosen its node is changed; when the other one is, the old node and everything under it is removed and the new one
    /// is built in the same place among its siblings. Use [`show`](super::show) instead when the node should stay (its
    /// scroll, its text, its focus) and only be hidden.
    Either, (First, A, 1), (Second, B, 2)
}

either! {
    /// One of three views (see [`Either`]).
    Either3, (First, A, 1), (Second, B, 2), (Third, C, 3)
}

either! {
    /// One of four views (see [`Either`]).
    Either4, (First, A, 1), (Second, B, 2), (Third, C, 3), (Fourth, D, 4)
}
