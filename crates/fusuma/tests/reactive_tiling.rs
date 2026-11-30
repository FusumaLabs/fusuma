#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Tiling: panes cut by bars. The state is a `Tiles`; a drag sends which split moved, the app answers with `resize`.

use fusuma::{Host, Tiles, View, text, tiling};
use fusuma_render::{Point, Rect};
use fusuma_render_integer::{Embedded, Frame};
use fusuma_ui::{NodeId, Pointer, Role, Style, Theme, Tree};

const BOUNDS: Rect = Rect::new(0, 0, 400, 300);
const THEME: Theme = Theme::DARK;

type Screen = Embedded<Frame<Vec<u16>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Msg {
    Resize(u16, u16),
}

fn pane(n: u16) -> impl View<Msg> {
    text(match n {
        0 => "Zero",
        1 => "One",
        2 => "Two",
        _ => "Many",
    })
}

struct Rig {
    tree: Tree<64>,
    host: Host<Msg, 16>,
    root: NodeId,
    scr: Screen,
    tiles: Tiles<7>,
}

impl Rig {
    fn new(tiles: Tiles<7>) -> Self {
        let mut tree = Tree::<64>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let scr = Embedded::new(Frame::new(400, 300, vec![0u16; 400 * 300]).unwrap());
        let mut r = Self {
            tree,
            host: Host::new(),
            root,
            scr,
            tiles,
        };
        r.show();
        r
    }

    fn show(&mut self) {
        let t = self.tiles;
        self.host
            .sync(
                &mut self.tree,
                Some(self.root),
                &tiling(&t, Msg::Resize, pane),
            )
            .unwrap();
        self.tree.update(&self.scr, &THEME, BOUNDS);
        self.tree
            .paint_frame(&mut self.scr, &THEME, BOUNDS)
            .unwrap();
    }

    /// The rectangle of the pane that shows `name`.
    fn pane_rect(&self, name: &str) -> Rect {
        let id = self.tree.semantics().find(|s| s.name == name).unwrap().id;
        self.tree.rect(self.tree.parent_of(id).unwrap()).unwrap()
    }

    fn bars(&self) -> Vec<NodeId> {
        self.tree
            .semantics()
            .filter(|s| s.role == Role::Slider)
            .map(|s| s.id)
            .collect()
    }

    fn drag(&mut self, from: Point, to: Point) {
        for e in [
            Pointer::Move(from),
            Pointer::Down(from),
            Pointer::Move(to),
            Pointer::Up(to),
            Pointer::Leave,
        ] {
            self.tree.pointer(e);
            while let Some(a) = self.tree.pop_action() {
                if let Some(Msg::Resize(split, at)) = self.host.message(&self.tree, a) {
                    self.tiles.resize(split, at);
                    self.show();
                }
            }
        }
    }
}

fn three() -> Tiles<7> {
    let mut t = Tiles::new(0);
    assert!(t.split(0, false, 1));
    assert!(t.split(1, true, 2));
    t
}

#[test]
fn panes_share_the_room_by_their_cuts() {
    let r = Rig::new(three());
    let (zero, one, two) = (r.pane_rect("Zero"), r.pane_rect("One"), r.pane_rect("Two"));
    assert_eq!(r.bars().len(), 2);
    // Zero on the left, One and Two stacked on the right and about the same height.
    assert!(zero.right() <= one.x && zero.right() <= two.x);
    assert!(one.bottom() <= two.y);
    assert!((one.h as i32 - two.h as i32).abs() <= 8, "{one:?} {two:?}");
    assert!(
        (zero.w as i32 - one.w as i32).abs() <= 8,
        "{zero:?} {one:?}"
    );
    assert_eq!(r.tiles.pane_ids().collect::<Vec<_>>(), [0, 1, 2]);
}

#[test]
fn dragging_a_bar_moves_that_cut_only() {
    let mut r = Rig::new(three());
    let before = r.pane_rect("Two");
    let bar = r.bars()[0];
    let b = r.tree.rect(bar).unwrap();
    let y = b.y + b.h as i32 / 2;
    r.drag(Point::new(b.x + 1, y), Point::new(100, y));
    let zero = r.pane_rect("Zero");
    assert!((zero.w as i32 - 100).abs() <= 6, "{zero:?}");
    // The cut on the right did not move.
    assert_eq!(r.pane_rect("Two").h, before.h);
    // A bar can't be dragged shut.
    let b = r.tree.rect(r.bars()[0]).unwrap();
    r.drag(Point::new(b.x + 1, y), Point::new(-200, y));
    assert!(r.pane_rect("Zero").w > 10);
}

#[test]
fn splitting_and_closing_change_the_tree_and_the_rest_keeps_going() {
    let mut r = Rig::new(Tiles::new(0));
    assert_eq!(r.bars().len(), 0);
    r.tiles.split(0, false, 1);
    r.show();
    assert_eq!(r.bars().len(), 1);
    r.tiles.split(1, true, 2);
    r.show();
    assert_eq!(r.bars().len(), 2);
    assert!(r.pane_rect("Two").y > r.pane_rect("One").y);
    // Close the middle one: Two takes its room, one bar is left.
    assert!(r.tiles.close(1));
    r.show();
    assert_eq!(r.bars().len(), 1);
    assert!(r.pane_rect("Two").h > 250);
    assert!(!r.tiles.close(7), "no such pane");
    assert!(r.tiles.close(0));
    r.show();
    assert_eq!(r.bars().len(), 0);
    assert!(!r.tiles.close(2), "the last pane stays");
    // A pane that is not the same one shows its own content, not the last one's.
    assert!(
        r.tree.semantics().any(|s| s.name == "Two")
            && !r.tree.semantics().any(|s| s.name == "Zero")
    );
}

#[test]
fn a_pass_with_nothing_changed_allocates_nothing() {
    let mut r = Rig::new(three());
    r.show();
    let t = r.tiles;
    let n = allocation_counter::measure(|| {
        r.host
            .sync(&mut r.tree, Some(r.root), &tiling(&t, Msg::Resize, pane))
            .unwrap();
    });
    assert_eq!(n.count_total, 0);
}

#[test]
fn tiles_refuse_what_does_not_fit() {
    let mut t = Tiles::<3>::new(0);
    assert!(t.split(0, false, 1));
    assert!(!t.split(0, false, 2), "no places left for two more");
    assert!(!t.split(0, false, 1), "a number is used once");
    assert!(!t.split(9, false, 5), "no such pane");
    assert!(t.resize(0, 1), "held at 50, which is a change");
    assert!(!t.resize(0, 0), "held at 50 again: nothing changed");
    assert!(!t.resize(2, 100), "a pane has no bar");
}
