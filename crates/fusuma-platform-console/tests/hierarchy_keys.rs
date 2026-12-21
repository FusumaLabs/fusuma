//! Text fields keep editing Home/End; elsewhere the hierarchy can receive them.
use fusuma_cells::{CellKey, KeyModifiers, ModifiedKey};
use fusuma_platform_console::input_of;
use fusuma_ui::{Edit, Input, Key};

fn plain(key: CellKey) -> ModifiedKey {
    ModifiedKey {
        key,
        modifiers: KeyModifiers::default(),
        modifiers_known: true,
        compatibility: Some(key),
    }
}

struct TextApp(bool);
impl fusuma_ui::App for TextApp {
    fn pointer(&mut self, _: fusuma_ui::Pointer) {}
    fn key(&mut self, _: Key) {}
    fn wants_text(&self) -> bool {
        self.0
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
fn home_end_follow_text_focus() {
    assert_eq!(
        input_of(plain(CellKey::Home), &TextApp(false)),
        Some(Input::Key(Key::Home))
    );
    assert_eq!(
        input_of(plain(CellKey::End), &TextApp(false)),
        Some(Input::Key(Key::End))
    );
    assert_eq!(
        input_of(plain(CellKey::Home), &TextApp(true)),
        Some(Input::Edit(Edit::Home(false)))
    );
    assert_eq!(
        input_of(plain(CellKey::End), &TextApp(true)),
        Some(Input::Edit(Edit::End(false)))
    );
}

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
        self.tree.semantics().for_each(|semantic| visit(&semantic));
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
fn decoder_rejects_modified_tree_nav_and_preserves_other_focus() {
    use fusuma_cells::{Cell, Depth, Grid};
    use fusuma_platform_console::Console;
    let mut tree = fusuma_ui::Tree::<12>::new();
    let root = tree.column(None, fusuma_ui::Style::new()).unwrap();
    let group = tree
        .hierarchy(Some(root), "Outline", fusuma_ui::Style::new())
        .unwrap();
    let row = tree
        .hierarchy_item(Some(group), "Room", 0, None, true)
        .unwrap();
    let list = tree.list_item(Some(root), "Ordinary", false).unwrap();
    let field = tree.text_input(Some(root), "abc").unwrap();
    assert!(tree.focus(row));
    let mut app = FocusApp { tree };
    let grid = Grid::new(2, 2, [Cell::BLANK; 4]).unwrap();
    let mut console = Console::new(String::new(), grid, Depth::TrueColor);
    let feed = |console: &mut Console<String, [Cell; 4]>, bytes: &[u8], app: &FocusApp| {
        bytes
            .iter()
            .filter_map(|&b| console.feed(b, app))
            .collect::<Vec<_>>()
    };
    for seq in [
        b"\x1b[1;5A".as_slice(),
        b"\x1b[1;3C",
        b"\x1b[1;9H",
        b"\x1b[4;2~",
        b"\x1b[1;99A",
    ] {
        assert!(feed(&mut console, seq, &app).is_empty());
    }
    let chord = b"\x1b[1;5C"
        .iter()
        .filter_map(|&b| console.decode(b))
        .next()
        .unwrap();
    assert!(chord.modifiers.control);
    assert_eq!(chord.key, CellKey::Right);
    assert_eq!(input_of(chord, &app), None);
    assert_eq!(feed(&mut console, b"\x1b[A", &app), [Input::Key(Key::Up)]);
    assert_eq!(feed(&mut console, b"\x1b[Z", &app), [Input::Key(Key::Prev)]);
    assert!(feed(&mut console, b"\x1b[1;5C", &app).is_empty());
    assert!(app.tree.focus(list));
    assert_eq!(
        feed(&mut console, b"\x1b[1;99A", &app),
        [Input::Key(Key::Up)]
    );
    assert_eq!(
        feed(&mut console, b"\x1b[1;5C", &app),
        [Input::Key(Key::Right)]
    );
    assert!(
        feed(&mut console, b"\x1b[4;2~", &app).is_empty(),
        "legacy tilde form remains unhandled outside the tree"
    );
    assert!(app.tree.focus(field));
    let decoded = console.decode(b'x').unwrap();
    assert_eq!(
        input_of(decoded, &app),
        Some(Input::Text(fusuma_ui::InputText::new("x")))
    );
    assert!(
        feed(&mut console, b"\x1b[4;2~", &app).is_empty(),
        "legacy text route remains unchanged"
    );
    assert_eq!(
        feed(&mut console, b"\x1b[1;5C", &app),
        [Input::Edit(Edit::Right(false))]
    );
    assert_eq!(
        feed(&mut console, b"\x1b[1;2H", &app),
        [Input::Edit(Edit::Home(false))]
    );
    assert!(console.feed(0x1b, &app).is_none());
    assert_eq!(console.flush(&app), Some(Input::Key(Key::Cancel)));
}
