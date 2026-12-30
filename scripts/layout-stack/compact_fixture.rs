#![no_std]
use tsubo::tree::{self, Nodes, Style};
use tsubo::{Rect, Size};
pub struct Fixture {
    pub styles: [Style; 6],
    pub measured: [Size; 6],
    pub rects: [Rect; 6],
    pub content: [Size; 6],
    pub cells: [Option<(u32, u32)>; 6],
    pub scratch: [u8; 64],
}
impl Nodes for Fixture {
    type Id = usize;
    fn style(&self, id: usize) -> Style {
        self.styles[id]
    }
    fn parent(&self, id: usize) -> Option<usize> {
        (id > 0).then_some(0)
    }
    fn first_child(&self, id: usize) -> Option<usize> {
        (id == 0).then_some(1)
    }
    fn next_sibling(&self, id: usize) -> Option<usize> {
        (id > 0 && id < 5).then_some(id + 1)
    }
    fn content(&self, id: usize) -> Size {
        self.content[id]
    }
    fn measured(&self, id: usize) -> Size {
        self.measured[id]
    }
    fn set_measured(&mut self, id: usize, v: Size) {
        self.measured[id] = v
    }
    fn rect(&self, id: usize) -> Rect {
        self.rects[id]
    }
    fn set_rect(&mut self, id: usize, v: Rect) {
        self.rects[id] = v
    }
    fn cell(&self, id: usize) -> Option<(u32, u32)> {
        self.cells[id]
    }
    fn set_cell(&mut self, id: usize, v: Option<(u32, u32)>) {
        self.cells[id] = v
    }
    fn scratch(&mut self) -> &mut [u8] {
        &mut self.scratch
    }
}
#[unsafe(no_mangle)]
pub fn compact_layout_fixture(tree: &mut Fixture, bounds: Rect) {
    tree::layout(tree, 0, bounds);
}
