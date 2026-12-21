//! What the terminal sends, as Fusuma input.

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use fusuma::render::Point;
use fusuma::{App, Edit, Input, InputText, Key, Pointer, Role, wheel_pixels};

/// Rows a wheel notch scrolls: a layout in cells is one row a line.
pub const WHEEL_ROWS: i32 = 3;

/// `event` as a Fusuma input, or `None` for what Fusuma does not use (a key release, a focus change, a paste: not
/// handled yet). `wants_text` is the app's [`fusuma::App::wants_text`]: with a text field focused the edit keys
/// edit, otherwise the arrows move the focus. Mouse positions are in cells.
#[must_use]
pub fn map_event(event: &Event, wants_text: bool) -> Option<Input> {
    match event {
        Event::Key(k) => map_key(k, wants_text),
        Event::Mouse(m) => map_mouse(m),
        Event::Resize(w, h) => Some(Input::Resize {
            width: u32::from(*w),
            height: u32::from(*h),
            scale_percent: 100,
        }),
        _ => None,
    }
}

/// Maps a terminal event with focused application context. Modified navigation/activation
/// chords are not downgraded to bare keys while a hierarchy row owns focus. The caller can
/// still inspect the original event for shortcuts. [`map_event`] preserves its legacy contract.
#[must_use]
pub fn map_event_for<A: App>(event: &Event, app: &A) -> Option<Input> {
    let wants_text = app.wants_text();
    if let Event::Key(k) = event
        && !wants_text
        && k.modifiers.intersects(
            KeyModifiers::SHIFT | KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
        )
        && matches!(
            k.code,
            KeyCode::Up
                | KeyCode::Down
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::Enter
                | KeyCode::Char(' ')
        )
    {
        let mut focused_tree_item = false;
        app.semantics(&mut |s| focused_tree_item |= s.focused && s.role == Role::TreeItem);
        if focused_tree_item
            || (matches!(
                k.code,
                KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End
            ) && fusuma::focused_tab_group(app))
        {
            return None;
        }
    }
    map_event(event, wants_text)
}

fn map_key(k: &KeyEvent, wants_text: bool) -> Option<Input> {
    if k.kind == KeyEventKind::Release {
        return None;
    }
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    let command = k
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER);
    let edit = |e: Edit| wants_text.then_some(Input::Edit(e));
    let word = k
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    match k.code {
        KeyCode::Char(c) if command => {
            if !wants_text {
                return None;
            }
            match c.to_ascii_lowercase() {
                'a' => Some(Input::Edit(Edit::SelectAll)),
                'z' => Some(Input::Edit(if shift { Edit::Redo } else { Edit::Undo })),
                'y' => Some(Input::Edit(Edit::Redo)),
                _ => None,
            }
        }
        KeyCode::Left if wants_text && word => Some(Input::Edit(Edit::WordLeft(shift))),
        KeyCode::Right if wants_text && word => Some(Input::Edit(Edit::WordRight(shift))),
        KeyCode::Char(c) => {
            let mut buf = [0u8; 4];
            Some(Input::Text(InputText::new(c.encode_utf8(&mut buf))))
        }
        KeyCode::Enter => Some(Input::Key(Key::Activate)),
        KeyCode::Tab if shift => Some(Input::Key(Key::Prev)),
        KeyCode::Tab => Some(Input::Key(Key::Next)),
        KeyCode::BackTab => Some(Input::Key(Key::Prev)),
        KeyCode::Esc => Some(Input::Key(Key::Cancel)),
        KeyCode::Up => Some(Input::Key(Key::Up)),
        KeyCode::Down => Some(Input::Key(Key::Down)),
        KeyCode::Left if wants_text => Some(Input::Edit(Edit::Left(shift))),
        KeyCode::Right if wants_text => Some(Input::Edit(Edit::Right(shift))),
        KeyCode::Left => Some(Input::Key(Key::Left)),
        KeyCode::Right => Some(Input::Key(Key::Right)),
        KeyCode::Backspace => edit(Edit::Backspace),
        KeyCode::Delete => edit(Edit::Delete),
        KeyCode::Home if wants_text => edit(Edit::Home(shift)),
        KeyCode::End if wants_text => edit(Edit::End(shift)),
        KeyCode::Home => Some(Input::Key(Key::Home)),
        KeyCode::End => Some(Input::Key(Key::End)),
        _ => None,
    }
}

fn map_mouse(m: &MouseEvent) -> Option<Input> {
    let at = Point::new(i32::from(m.column), i32::from(m.row));
    let p = match m.kind {
        MouseEventKind::Down(MouseButton::Left) => Pointer::Down(at),
        MouseEventKind::Up(MouseButton::Left) => Pointer::Up(at),
        MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved => Pointer::Move(at),
        // Towards the user: the content moves up, which Fusuma counts as positive.
        MouseEventKind::ScrollDown => Pointer::Wheel(at, wheel_pixels(WHEEL_ROWS, 1)),
        MouseEventKind::ScrollUp => Pointer::Wheel(at, wheel_pixels(-WHEEL_ROWS, 1)),
        _ => return None,
    };
    Some(Input::Pointer(p))
}

#[cfg(test)]
#[path = "../tests/support/input.rs"]
mod tests;
