//! What the examples in the documentation of the views build them on: a tree of 128 nodes, the view put in it and laid out
//! in 60 by 20 character cells. Not part of the API; it is here so an example can show what a view builds, and be run.

use alloc::vec::Vec;

use fusuma_render::Rect;
use fusuma_ui::{CellMeasure, NodeId, Style, Theme, Tree};

use crate::{Host, View};

/// A view built in a tree.
#[derive(Debug)]
pub struct Built {
    tree: Tree<128>,
    root: NodeId,
}

/// Puts `view` in a tree and lays it out.
///
/// # Panics
/// When the view does not build (no room in 128 nodes, a bad image).
#[must_use]
pub fn built<M: Clone, V: View<M>>(view: &V) -> Built {
    let mut tree = Tree::<128>::new();
    let mut host = Host::<M, 32>::new();
    let root = tree
        .column(None, Style::new())
        .expect("a tree with room for a root");
    host.sync(&mut tree, Some(root), view)
        .expect("the view builds");
    tree.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, 60, 20));
    Built { tree, root }
}

impl Built {
    /// The tree, for what an example looks at.
    #[must_use]
    pub fn tree(&self) -> &Tree<128> {
        &self.tree
    }

    /// How many nodes the view made (not counting the root it sits under).
    #[must_use]
    pub fn nodes(&self) -> usize {
        self.tree.len() - 1
    }

    /// The text of every node that has some, in tree order.
    #[must_use]
    pub fn texts(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.walk(self.root, &mut out);
        out
    }

    fn walk<'a>(&'a self, id: NodeId, out: &mut Vec<&'a str>) {
        if let Some(text) = self.tree.text(id).filter(|t| !t.is_empty()) {
            out.push(text);
        }
        for child in self.tree.children(id) {
            self.walk(child, out);
        }
    }
}

/// With `FUSUMA_DOC_PNG=<dir>` set (and the `png` feature), draws `view` as `<dir>/<name>-dark.png` and `<name>-light.png`:
/// the picture of a component beside its page on the website. Without the variable, or the feature, it does nothing, so an
/// example that calls it costs a test nothing.
#[cfg(all(feature = "png", feature = "std"))]
pub fn picture<M: Clone, V: View<M>>(name: &str, view: &V) {
    let Some(dir) = std::env::var_os("FUSUMA_DOC_PNG") else {
        return;
    };
    for (look, theme) in [("dark", look(true)), ("light", look(false))] {
        let mut tree = Tree::<128>::new();
        let mut host = Host::<M, 32>::new();
        let root = tree
            .column(
                None,
                Style::new()
                    .padding(12)
                    .width(fusuma_ui::Length::Fixed(PICTURE_W)),
            )
            .expect("a tree with room for a root");
        host.sync(&mut tree, Some(root), view)
            .expect("the view builds");
        // Laid out tall, to see how tall it wants to be; then drawn on a surface of that height.
        let probe = fusuma_render_vello_cpu::new(PICTURE_W, 900).expect("a surface");
        tree.update(&probe, &theme, Rect::new(0, 0, PICTURE_W, 900));
        let height = tree
            .children(root)
            .filter_map(|c| tree.rect(c))
            .map(|r| u32::try_from(r.bottom()).unwrap_or(0))
            .max()
            .unwrap_or(40)
            + 12;
        // A dialog or a sheet fills the whole probe: show it on a small screen instead of a tall one.
        let height = if height >= 900 { 300 } else { height };
        let mut surface =
            fusuma_render_vello_cpu::new(PICTURE_W, height.clamp(120, 900)).expect("a surface");
        tree.update(
            &surface,
            &theme,
            Rect::new(0, 0, PICTURE_W, height.clamp(120, 900)),
        );
        fusuma_render::Renderer::clear(&mut surface, theme.colors.background).expect("clear");
        tree.paint(&mut surface, &theme).expect("paint");
        let png = fusuma_render_vello_cpu::png(&surface).expect("a PNG");
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}-{look}.png")),
            png,
        )
        .expect("write the picture");
    }
}

/// Without the `png` feature there is no picture to draw.
#[cfg(not(all(feature = "png", feature = "std")))]
pub fn picture<M: Clone, V: View<M>>(_name: &str, _view: &V) {}

/// The Fusuma design in washi colours, dark or light: what the gallery shows by default.
#[cfg(all(feature = "png", feature = "std"))]
fn look(dark: bool) -> Theme {
    Theme::FUSUMA.with_colors(fusuma_ui::Palette::WASHI.colors(dark))
}

/// How wide a component's picture is, in pixels.
#[cfg(all(feature = "png", feature = "std"))]
const PICTURE_W: u32 = 360;
