//! Grouped tab keyboard routing in the console host.
use fusuma_cells::CellKey;
use fusuma_platform_console::input_of;
use fusuma_ui::{Edit, Input, Key};

struct FocusApp {
    tree: fusuma_ui::Tree<12>,
}
impl fusuma_ui::App for FocusApp {
    fn pointer(&mut self, _: fusuma_ui::Pointer) {}
    fn key(&mut self, _: Key) {}
    fn wants_text(&self) -> bool {
        self.tree.wants_text()
    }
    fn semantics(&self, visit: &mut dyn FnMut(&fusuma_ui::Semantic<'_>)) {
        self.tree.semantics().for_each(|node| visit(&node));
    }
    fn tick(&mut self, _: u32) -> bool {
        false
    }
    fn frame<R: fusuma_render::Renderer>(
        &mut self,
        _: &mut R,
    ) -> Result<Option<fusuma_render::Rect>, R::Error> {
        Ok(None)
    }
}

#[test]
fn regression_grouped_tab_modified_keys_do_not_change_legacy_mapping() {
    use fusuma_cells::{Cell, Depth, Grid};
    use fusuma_platform_console::Console;
    let mut tree = fusuma_ui::Tree::<12>::new();
    let root = tree.column(None, fusuma_ui::Style::new()).unwrap();
    let group = tree.tab_bar(Some(root), fusuma_ui::Style::new()).unwrap();
    let tab = tree.tab(Some(group), None, "Plan", true).unwrap();
    let row = tree.row(Some(root), fusuma_ui::Style::new()).unwrap();
    let standalone = tree.tab(Some(row), None, "Legacy", false).unwrap();
    let field = tree.text_input(Some(root), "abc").unwrap();
    assert!(tree.focus(tab));
    let mut app = FocusApp { tree };
    let grid = Grid::new(2, 2, [Cell::BLANK; 4]).unwrap();
    let mut console = Console::new(String::new(), grid, Depth::TrueColor);
    let feed = |console: &mut Console<String, [Cell; 4]>, bytes: &[u8], app: &FocusApp| {
        bytes
            .iter()
            .filter_map(|&b| console.feed_for(b, app))
            .collect::<Vec<_>>()
    };
    for seq in [
        b"\x1b[1;5C".as_slice(),
        b"\x1b[1;3D",
        b"\x1b[1;9H",
        b"\x1b[1;99C",
    ] {
        assert!(feed(&mut console, seq, &app).is_empty());
    }
    assert_eq!(
        feed(&mut console, b"\x1b[C", &app),
        [Input::Key(Key::Right)]
    );
    assert_eq!(feed(&mut console, b"\x1b[Z", &app), [Input::Key(Key::Prev)]);
    assert_eq!(
        input_of(CellKey::Right, false),
        Some(Input::Key(Key::Right))
    );
    assert!(app.tree.focus(standalone));
    assert_eq!(
        feed(&mut console, b"\x1b[1;5C", &app),
        [Input::Key(Key::Right)]
    );
    assert!(app.tree.focus(field));
    assert_eq!(
        feed(&mut console, b"\x1b[1;5C", &app),
        [Input::Edit(Edit::Right(false))]
    );
}
