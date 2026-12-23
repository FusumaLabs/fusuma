//! The widgets as text: a terminal, a serial console and a character panel draw the same tree. Each widget has a
//! cell form (`[x] Wi-Fi`, `(•) Medium`, `███░░░`, `[ OK ]`, a box around a dialog), drawn from the same layout the
//! pixel renderers use, measured in cells ([`CellMeasure`] and [`Theme::CELLS`]) so nothing about layout is forked.
//!
//! What a widget looks like is data: a [`CellTheme`] holds its glyphs (a Unicode set, an ASCII-only one) and the
//! emphasis each state gets (bold, underline, reverse), so a monochrome output still shows hover, focus and the chosen
//! row. Colours come from the pixel theme's palette and are cut down by whatever writes them (see
//! `fusuma_cells::Depth`).

use fusuma_cells::{Attrs, Cell, Color as CColor, Grid, Style, char_width};
use fusuma_icons::Icon;
use fusuma_render::{Color, Measure, Point, Rect, Size, TextStyle};

use crate::paragraph::Lines;
use crate::theme::{ButtonState, ButtonVariant, TextRole, Theme};
use crate::tree::{Kind, Tree};

/// Measures text in cells: a column for each column of a character, one row for any text.
#[derive(Clone, Copy, Debug, Default)]
pub struct CellMeasure;

impl Measure for CellMeasure {
    fn measure_text(&self, text: &str, _style: &TextStyle) -> Size {
        let w = fusuma_cells::str_width(text);
        let w = u32::try_from(w).unwrap_or(u32::MAX);
        Size::new(w, u32::from(w > 0))
    }
}

/// Where cells are drawn.
pub trait CellSink {
    /// Puts `cell` at column `x`, row `y`; outside the sink it does nothing.
    fn put(&mut self, x: i32, y: i32, cell: Cell);

    /// Dims everything drawn so far (what lies behind a dialog).
    fn dim(&mut self);
}

impl<S: AsRef<[Cell]> + AsMut<[Cell]>> CellSink for Grid<S> {
    fn put(&mut self, x: i32, y: i32, cell: Cell) {
        if let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) {
            self.set(x, y, cell);
        }
    }

    fn dim(&mut self) {
        let (w, h) = (self.width(), self.height());
        for y in 0..h {
            for x in 0..w {
                if let Some(mut c) = self.get(x, y) {
                    c.style = c.style.attrs(Attrs::DIM);
                    self.set(x, y, c);
                }
            }
        }
    }
}

/// The characters a text UI draws widgets with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyphs {
    /// A checked box (3 columns).
    pub check_on: &'static str,
    /// An unchecked box (3 columns).
    pub check_off: &'static str,
    /// A chosen radio button (3 columns).
    pub radio_on: &'static str,
    /// A radio button not chosen (3 columns).
    pub radio_off: &'static str,
    /// A switch that is on (6 columns).
    pub switch_on: &'static str,
    /// A switch that is off (6 columns).
    pub switch_off: &'static str,
    /// The filled part of a progress bar.
    pub bar_full: char,
    /// The empty part of a progress bar.
    pub bar_empty: char,
    /// The part of a slider's track before the thumb.
    pub slider_fill: char,
    /// The part of a slider's track after the thumb.
    pub slider_track: char,
    /// A slider's thumb.
    pub slider_thumb: char,
    /// A scrollbar's thumb.
    pub scroll_thumb: char,
    /// A scrollbar's track.
    pub scroll_track: char,
    /// The corners of a box: top left, top right, bottom left, bottom right.
    pub corners: [char; 4],
    /// The horizontal side of a box.
    pub horizontal: char,
    /// The vertical side of a box.
    pub vertical: char,
    /// In front of the chosen row of a list (2 columns); the others get as many spaces.
    pub marker: &'static str,
    /// The brackets of a button.
    pub button: [char; 2],
    /// The brackets of a button that has the focus.
    pub button_focus: [char; 2],
    /// In place of an icon of the icon font, which a terminal does not have.
    pub icon: char,
    /// After the part of a label that fits, where the label is too long for its box.
    pub ellipsis: char,
}

/// What each state adds to a widget's look, as attributes: they show on an output with no colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emphasis {
    /// The pointer is over it.
    pub hover: Attrs,
    /// It is being pressed.
    pub pressed: Attrs,
    /// The keyboard acts on it.
    pub focus: Attrs,
    /// It is chosen (a list row, a tab) or on.
    pub selected: Attrs,
    /// It cannot be used.
    pub disabled: Attrs,
    /// A heading.
    pub title: Attrs,
    /// A caption.
    pub caption: Attrs,
}

/// How a text UI looks: its glyphs and its emphasis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellTheme {
    /// What it draws with.
    pub glyphs: Glyphs,
    /// What states add.
    pub emphasis: Emphasis,
    /// Whether it uses the palette's colours; false shows everything with attributes alone.
    pub colors: bool,
}

impl CellTheme {
    /// Unicode: box drawing, blocks, bullets.
    pub const UNICODE: Self = Self {
        glyphs: Glyphs {
            check_on: "[x]",
            check_off: "[ ]",
            radio_on: "(•)",
            radio_off: "( )",
            switch_on: "[ ON ]",
            switch_off: "[OFF ]",
            bar_full: '█',
            bar_empty: '░',
            slider_fill: '━',
            slider_track: '─',
            slider_thumb: '●',
            scroll_thumb: '█',
            scroll_track: '│',
            corners: ['┌', '┐', '└', '┘'],
            horizontal: '─',
            vertical: '│',
            marker: "▸ ",
            button: ['[', ']'],
            button_focus: ['❮', '❯'],
            icon: '◆',
            ellipsis: '\u{2026}',
        },
        emphasis: Self::EMPHASIS,
        colors: true,
    };

    /// ASCII only: for a terminal or a console that has no box drawing, or a font that lacks it.
    pub const ASCII: Self = Self {
        glyphs: Glyphs {
            check_on: "[x]",
            check_off: "[ ]",
            radio_on: "(*)",
            radio_off: "( )",
            switch_on: "[ ON ]",
            switch_off: "[OFF ]",
            bar_full: '#',
            bar_empty: '.',
            slider_fill: '=',
            slider_track: '-',
            slider_thumb: 'o',
            scroll_thumb: '#',
            scroll_track: '|',
            corners: ['+', '+', '+', '+'],
            horizontal: '-',
            vertical: '|',
            marker: "> ",
            button: ['[', ']'],
            button_focus: ['<', '>'],
            icon: '*',
            ellipsis: '~',
        },
        emphasis: Self::EMPHASIS,
        colors: true,
    };

    /// Unicode glyphs, no colour: every state shows by attributes.
    pub const MONO: Self = Self {
        colors: false,
        ..Self::UNICODE
    };

    const EMPHASIS: Emphasis = Emphasis {
        hover: Attrs::UNDERLINE,
        pressed: Attrs::REVERSE,
        focus: Attrs::BOLD,
        selected: Attrs::BOLD,
        disabled: Attrs::DIM,
        title: Attrs::BOLD,
        caption: Attrs::DIM,
    };
}

/// Why a name or a value in a cell theme's settings was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellThemeError {
    /// No preset has that name.
    UnknownPreset,
    /// No glyph has that name.
    UnknownGlyph,
    /// No state has that name.
    UnknownState,
    /// No attribute has that name.
    UnknownAttr,
    /// The glyph is not this many columns wide (the layout counts on it), or not this many characters.
    WrongSize(usize),
}

impl CellTheme {
    /// The preset called `name`: `unicode`, `ascii` or `mono`.
    #[must_use]
    pub fn choose(name: &str) -> Option<Self> {
        match name {
            "unicode" => Some(Self::UNICODE),
            "ascii" => Some(Self::ASCII),
            "mono" => Some(Self::MONO),
            _ => None,
        }
    }

    /// Sets the glyph called `name` (see the `[cells]` table of the settings for the names). A box or a switch
    /// takes a text of the width the layout counts on (3 columns, a switch 6, a marker 2); the others one
    /// character; `button` and `button_focus` two, `corners` four.
    ///
    /// # Errors
    /// [`CellThemeError`] for a name that is not a glyph, or a value of the wrong width.
    pub fn set_glyph(&mut self, name: &str, value: &'static str) -> Result<(), CellThemeError> {
        let width = fusuma_cells::str_width(value);
        let chars = value.chars().count();
        let g = &mut self.glyphs;
        let text = |slot: &mut &'static str, want: usize| {
            if width == want {
                *slot = value;
                Ok(())
            } else {
                Err(CellThemeError::WrongSize(want))
            }
        };
        let one = |slot: &mut char| {
            let mut it = value.chars();
            match (it.next(), it.next()) {
                (Some(c), None) => {
                    *slot = c;
                    Ok(())
                }
                _ => Err(CellThemeError::WrongSize(1)),
            }
        };
        let many = |slots: &mut [char]| {
            if chars == slots.len() {
                for (s, c) in slots.iter_mut().zip(value.chars()) {
                    *s = c;
                }
                Ok(())
            } else {
                Err(CellThemeError::WrongSize(slots.len()))
            }
        };
        match name {
            "check_on" => text(&mut g.check_on, 3),
            "check_off" => text(&mut g.check_off, 3),
            "radio_on" => text(&mut g.radio_on, 3),
            "radio_off" => text(&mut g.radio_off, 3),
            "switch_on" => text(&mut g.switch_on, 6),
            "switch_off" => text(&mut g.switch_off, 6),
            "marker" => text(&mut g.marker, 2),
            "bar_full" => one(&mut g.bar_full),
            "bar_empty" => one(&mut g.bar_empty),
            "slider_fill" => one(&mut g.slider_fill),
            "slider_track" => one(&mut g.slider_track),
            "slider_thumb" => one(&mut g.slider_thumb),
            "scroll_thumb" => one(&mut g.scroll_thumb),
            "scroll_track" => one(&mut g.scroll_track),
            "horizontal" => one(&mut g.horizontal),
            "vertical" => one(&mut g.vertical),
            "icon" => one(&mut g.icon),
            "ellipsis" => one(&mut g.ellipsis),
            "button" => many(&mut g.button),
            "button_focus" => many(&mut g.button_focus),
            "corners" => many(&mut g.corners),
            _ => Err(CellThemeError::UnknownGlyph),
        }
    }

    /// Sets what the state called `state` adds to a widget (`hover`, `pressed`, `focus`, `selected`, `disabled`,
    /// `title`, `caption`) to the attributes named in `attrs` (`bold`, `dim`, `italic`, `underline`, `reverse`; none
    /// at all clears it).
    ///
    /// # Errors
    /// [`CellThemeError`] for a state or an attribute that has no such name.
    pub fn set_emphasis<'a>(
        &mut self,
        state: &str,
        attrs: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), CellThemeError> {
        let mut set = Attrs::NONE;
        for a in attrs {
            set = set.with(match a {
                "bold" => Attrs::BOLD,
                "dim" => Attrs::DIM,
                "italic" => Attrs::ITALIC,
                "underline" => Attrs::UNDERLINE,
                "reverse" => Attrs::REVERSE,
                _ => return Err(CellThemeError::UnknownAttr),
            });
        }
        let e = &mut self.emphasis;
        let slot = match state {
            "hover" => &mut e.hover,
            "pressed" => &mut e.pressed,
            "focus" => &mut e.focus,
            "selected" => &mut e.selected,
            "disabled" => &mut e.disabled,
            "title" => &mut e.title,
            "caption" => &mut e.caption,
            _ => return Err(CellThemeError::UnknownState),
        };
        *slot = set;
        Ok(())
    }
}

impl Default for CellTheme {
    fn default() -> Self {
        Self::UNICODE
    }
}

fn rgb(c: Color) -> CColor {
    CColor::Rgb(c.r, c.g, c.b)
}

/// Draws into a sink, cut to a rectangle.
struct Pen<'a, S: CellSink> {
    sink: &'a mut S,
    clip: Rect,
}

impl<S: CellSink> Pen<'_, S> {
    fn put(&mut self, x: i32, y: i32, ch: char, style: Style) {
        if self.clip.contains(Point::new(x, y)) {
            self.sink.put(x, y, Cell::new(ch, style));
        }
    }

    /// Writes `text` from column `x` of row `y`; returns the column after it.
    fn text(&mut self, x: i32, y: i32, text: &str, style: Style) -> i32 {
        let mut at = x;
        for ch in text.chars() {
            match char_width(ch) {
                0 => {}
                1 => {
                    self.put(at, y, ch, style);
                    at = at.saturating_add(1);
                }
                _ => {
                    // Both columns or a space: half a wide character is not drawn.
                    if self.clip.contains(Point::new(at, y))
                        && self.clip.contains(Point::new(at.saturating_add(1), y))
                    {
                        self.sink.put(at, y, Cell::new(ch, style));
                        self.sink.put(at.saturating_add(1), y, Cell::tail(style));
                    } else {
                        self.put(at, y, ' ', style);
                    }
                    at = at.saturating_add(2);
                }
            }
        }
        at
    }

    fn fill(&mut self, r: Rect, ch: char, style: Style) {
        let r = r.intersect(&self.clip);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                self.sink.put(x, y, Cell::new(ch, style));
            }
        }
    }
}

/// What a custom widget draws cells with: the pen, moved to the widget's corner and cut to its rectangle.
struct CellBrush<'p, 'a, S: CellSink> {
    pen: &'p mut Pen<'a, S>,
    look: &'p Look<'p>,
    origin: Rect,
}

impl<S: CellSink> CellBrush<'_, '_, S> {
    fn style(&self, ink: crate::custom::Ink) -> Style {
        self.look.style(ink.fg, ink.bg, ink.attrs)
    }
}

impl<S: CellSink> crate::custom::CellCanvas for CellBrush<'_, '_, S> {
    fn size(&self) -> Size {
        Size::new(self.origin.w, self.origin.h)
    }

    fn put(&mut self, x: i32, y: i32, ch: char, ink: crate::custom::Ink) {
        let style = self.style(ink);
        self.pen.put(
            self.origin.x.saturating_add(x),
            self.origin.y.saturating_add(y),
            ch,
            style,
        );
    }

    fn text(&mut self, x: i32, y: i32, text: &str, ink: crate::custom::Ink) -> i32 {
        let style = self.style(ink);
        let at = self.pen.text(
            self.origin.x.saturating_add(x),
            self.origin.y.saturating_add(y),
            text,
            style,
        );
        at.saturating_sub(self.origin.x)
    }

    fn fill(&mut self, rect: Rect, ch: char, ink: crate::custom::Ink) {
        let style = self.style(ink);
        let at = Rect::new(
            self.origin.x.saturating_add(rect.x),
            self.origin.y.saturating_add(rect.y),
            rect.w,
            rect.h,
        );
        self.pen.fill(at, ch, style);
    }
}

/// The colours and attributes a widget is drawn with, from the theme and the state.
struct Look<'a> {
    theme: &'a Theme,
    cells: &'a CellTheme,
}

impl Look<'_> {
    fn style(&self, fg: Color, bg: Option<Color>, attrs: Attrs) -> Style {
        if self.cells.colors {
            Style {
                fg: rgb(fg),
                bg: bg.map_or(CColor::Default, rgb),
                attrs,
            }
        } else {
            Style {
                fg: CColor::Default,
                bg: CColor::Default,
                attrs,
            }
        }
    }

    fn text(&self, attrs: Attrs) -> Style {
        self.style(self.theme.colors.text, None, attrs)
    }

    fn state_attrs(&self, state: ButtonState, focused: bool) -> Attrs {
        let e = &self.cells.emphasis;
        let mut a = match state {
            ButtonState::Hovered => e.hover,
            ButtonState::Pressed => e.pressed,
            ButtonState::Disabled => e.disabled,
            ButtonState::Idle => Attrs::NONE,
        };
        if focused {
            a = a.with(e.focus);
        }
        a
    }
}

impl<const N: usize> Tree<N> {
    /// Draws the tree as cells into `sink`, laid out in `Theme::CELLS` (call [`update`](Self::update) with a
    /// [`CellMeasure`] first). The page first, then the open dialogs and menus over it (the page dimmed behind a
    /// dialog), then the toasts.
    pub fn paint_cells<S: CellSink>(&self, sink: &mut S, theme: &Theme, cells: &CellTheme) {
        let Some(root) = self.root.map(usize::from) else {
            return;
        };
        let look = Look { theme, cells };
        let screen = self.nodes[root].rect;
        let mut pen = Pen { sink, clip: screen };
        let page = look.style(
            theme.colors.text,
            Some(theme.colors.background),
            Attrs::NONE,
        );
        pen.fill(screen, ' ', page);
        self.cells_node(root, &mut pen, &look);
        // Dialogs and menus, in tree order, on top.
        let mut cur = Some(root);
        while let Some(i) = cur {
            if self.nodes[i].hidden() {
                cur = self.after_subtree(i, root);
                continue;
            }
            match self.nodes[i].kind {
                Kind::Dialog {
                    open,
                    popover,
                    shown,
                    ..
                } if open || (popover.is_none() && shown > 0) => {
                    if popover.is_none() {
                        pen.sink.dim();
                    }
                    pen.clip = screen;
                    self.cells_dialog(i, &mut pen, &look);
                    cur = self.preorder_next(i, root);
                }
                Kind::Dialog { .. } => cur = self.after_subtree(i, root),
                _ => cur = self.preorder_next(i, root),
            }
        }
        for i in 0..self.nodes.len() {
            if self.nodes[i].alive() && !self.in_hidden(i) {
                pen.clip = screen;
                self.cells_toast(i, &mut pen, &look);
            }
        }
    }

    fn cells_dialog<S: CellSink>(&self, i: usize, pen: &mut Pen<'_, S>, look: &Look<'_>) {
        let n = &self.nodes[i];
        let g = &look.cells.glyphs;
        let c = &look.theme.colors;
        let fill = look.style(c.text, Some(c.surface_raised), Attrs::NONE);
        pen.fill(n.rect, ' ', fill);
        let edge = look.style(c.border_strong, Some(c.surface_raised), Attrs::NONE);
        let r = n.rect;
        if r.w >= 2 && r.h >= 2 {
            let (x1, y1) = (r.right() - 1, r.bottom() - 1);
            for x in r.x + 1..x1 {
                pen.put(x, r.y, g.horizontal, edge);
                pen.put(x, y1, g.horizontal, edge);
            }
            for y in r.y + 1..y1 {
                pen.put(r.x, y, g.vertical, edge);
                pen.put(x1, y, g.vertical, edge);
            }
            pen.put(r.x, r.y, g.corners[0], edge);
            pen.put(x1, r.y, g.corners[1], edge);
            pen.put(r.x, y1, g.corners[2], edge);
            pen.put(x1, y1, g.corners[3], edge);
        }
        self.cells_children(i, pen, look);
    }

    fn cells_toast<S: CellSink>(&self, i: usize, pen: &mut Pen<'_, S>, look: &Look<'_>) {
        let Kind::Toast { text, phase, .. } = self.nodes[i].kind else {
            return;
        };
        if phase == crate::toast::Phase::Hidden {
            return;
        }
        let c = &look.theme.colors;
        let st = look.style(c.background, Some(c.text), Attrs::BOLD.with(Attrs::REVERSE));
        let r = self.nodes[i].rect;
        pen.fill(r, ' ', st);
        let w = u32::try_from(fusuma_cells::str_width(text.as_str())).unwrap_or(0);
        let at = Point::new(
            r.x + (r.w.saturating_sub(w) / 2) as i32,
            r.y + (r.h.saturating_sub(1) / 2) as i32,
        );
        pen.text(at.x, at.y, text.as_str(), st);
    }

    /// The children of `i` that are in its flow, each drawn.
    fn cells_children<S: CellSink>(&self, i: usize, pen: &mut Pen<'_, S>, look: &Look<'_>) {
        let mut c = self.nodes[i].first.map(usize::from);
        while let Some(ci) = c {
            if !self.nodes[ci].skipped() {
                self.cells_node(ci, pen, look);
            }
            c = self.nodes[ci].next.map(usize::from);
        }
    }

    fn cells_node<S: CellSink>(&self, i: usize, pen: &mut Pen<'_, S>, look: &Look<'_>) {
        let n = &self.nodes[i];
        let rect = n.rect;
        if rect.is_empty() {
            return;
        }
        let g = &look.cells.glyphs;
        let c = &look.theme.colors;
        let state = self.widget_state(i);
        let focused = self.focus_visible && self.focus == Some(self.id_of(i));
        let attrs = look.state_attrs(state, focused);
        // The row a one-line widget sits on.
        let row = rect.y.saturating_add((rect.h.saturating_sub(1) / 2) as i32);
        let disabled = state == ButtonState::Disabled;
        let ink = if disabled { c.text_disabled } else { c.text };
        match n.kind {
            Kind::Stack(_, _) | Kind::LabelledStack { .. } | Kind::Flow { .. } => {
                if let Some(bg) = look.theme.surface_in(n.class, n.style.background) {
                    pen.fill(rect, ' ', look.style(c.text, Some(bg), Attrs::NONE));
                }
                self.cells_children(i, pen, look);
            }
            Kind::Scroll {
                offset,
                content,
                x: sideways,
                ..
            } => {
                if let Some(bg) = look.theme.surface_in(n.class, n.style.background) {
                    pen.fill(rect, ' ', look.style(c.text, Some(bg), Attrs::NONE));
                }
                let outer = pen.clip;
                pen.clip = outer.intersect(&rect);
                self.cells_children(i, pen, look);
                // The scrollbar: always there when there is more than fits (nothing fades in a text UI).
                let inner = rect.inset(self.effective_style(n).pad());
                let view = if sideways { inner.w } else { inner.h };
                if sideways {
                    if content > view && rect.h > 0 && view > 0 {
                        let y = rect.bottom() - 1;
                        let track = look.style(c.border, None, Attrs::DIM);
                        let thumb = look.style(c.primary, None, Attrs::NONE);
                        let len = ((u64::from(view) * u64::from(view)) / u64::from(content))
                            .max(1)
                            .min(u64::from(view)) as u32;
                        let span = u64::from(content - view).max(1);
                        let left = (u64::from(view - len) * offset.max(0) as u64 / span) as i32;
                        for k in 0..rect.w as i32 {
                            let in_thumb = k >= left && k < left + len as i32;
                            pen.put(
                                rect.x + k,
                                y,
                                if in_thumb {
                                    g.scroll_thumb
                                } else {
                                    g.scroll_track
                                },
                                if in_thumb { thumb } else { track },
                            );
                        }
                    }
                } else if content > view && rect.w > 0 && view > 0 {
                    let x = rect.right() - 1;
                    let track = look.style(c.border, None, Attrs::DIM);
                    let thumb = look.style(c.primary, None, Attrs::NONE);
                    let len =
                        ((u64::from(view) * u64::from(view)) / u64::from(content)).max(1) as u32;
                    let len = len.min(view);
                    let span = u64::from(content - view).max(1);
                    let top = (u64::from(view - len) * offset.max(0) as u64 / span) as i32;
                    for k in 0..rect.h as i32 {
                        let in_thumb = k >= top && k < top + len as i32;
                        pen.put(
                            x,
                            rect.y + k,
                            if in_thumb {
                                g.scroll_thumb
                            } else {
                                g.scroll_track
                            },
                            if in_thumb { thumb } else { track },
                        );
                    }
                }
                pen.clip = outer;
            }
            Kind::Spacer | Kind::Surface { .. } | Kind::Dialog { .. } | Kind::Toast { .. } => {}
            Kind::Label { text, role } => {
                let (st, s) = match role {
                    TextRole::Title => (look.text(look.cells.emphasis.title), text.as_str()),
                    TextRole::Caption => (
                        look.style(c.text_muted, None, look.cells.emphasis.caption),
                        text.as_str(),
                    ),
                    _ => (look.text(Attrs::NONE), text.as_str()),
                };
                if role == TextRole::Icon {
                    for (k, ch) in s.chars().enumerate() {
                        let ch = if ('\u{e000}'..='\u{f8ff}').contains(&ch) {
                            g.icon
                        } else {
                            ch
                        };
                        pen.put(rect.x + k as i32, row, ch, st);
                    }
                } else {
                    // What does not fit ends in the ellipsis glyph.
                    let room = rect.inset(self.effective_style(n).pad()).w;
                    let mut dots = [0; 4];
                    let mut short = [0; crate::ellipsis::ROOM];
                    let s = crate::ellipsis::shortened(
                        s,
                        room,
                        g.ellipsis.encode_utf8(&mut dots),
                        |s| u32::try_from(fusuma_cells::str_width(s)).unwrap_or(u32::MAX),
                        &mut short,
                    );
                    pen.text(
                        rect.x.saturating_add(self.effective_style(n).pad() as i32),
                        row,
                        s,
                        st,
                    );
                }
            }
            Kind::Paragraph {
                text,
                role,
                max_lines,
                ..
            } => {
                let inner = rect.inset(self.effective_style(n).pad());
                let st = match role {
                    TextRole::Title => look.text(look.cells.emphasis.title),
                    TextRole::Caption => {
                        look.style(c.text_muted, None, look.cells.emphasis.caption)
                    }
                    _ => look.text(Attrs::NONE),
                };
                let text = text.as_str();
                let width = |s: &str| u32::try_from(fusuma_cells::str_width(s)).unwrap_or(u32::MAX);
                let mut lines = Lines::new(text, inner.w, width);
                let mut k = 0usize;
                while let Some((a, b)) = lines.next() {
                    let row = inner.y.saturating_add(k as i32);
                    k += 1;
                    if max_lines > 0 && k >= usize::from(max_lines) {
                        // The last line that may be shown: with more text after it, it ends in the mark.
                        let mut buf = [0u8; crate::ellipsis::ROOM];
                        let more = lines.at() <= text.len();
                        let line = if more {
                            crate::ellipsis::marked(&text[a..b], inner.w, "…", width, &mut buf)
                        } else {
                            &text[a..b]
                        };
                        pen.text(inner.x, row, line, st);
                        break;
                    }
                    pen.text(inner.x, row, &text[a..b], st);
                }
            }
            Kind::Button {
                text,
                variant,
                icon,
                ..
            } => {
                let (fg, bg) = match (variant, disabled) {
                    (_, true) => (c.text_disabled, c.surface),
                    (ButtonVariant::Primary, _) => (c.on_primary, c.primary),
                    (ButtonVariant::Secondary, _) => (c.text, c.surface_raised),
                    (ButtonVariant::Ghost, _) => (c.text, c.surface),
                    (ButtonVariant::Danger, _) => (c.on_primary, c.danger),
                    (ButtonVariant::Tonal, _) => (c.primary, c.surface_raised),
                };
                let st = look.style(
                    fg,
                    Some(bg),
                    attrs.with(if variant == ButtonVariant::Primary {
                        Attrs::BOLD
                    } else {
                        Attrs::NONE
                    }),
                );
                pen.fill(Rect::new(rect.x, row, rect.w, 1), ' ', st);
                let b = if focused { g.button_focus } else { g.button };
                pen.put(rect.x, row, b[0], st);
                pen.put(rect.right() - 1, row, b[1], st);
                self.cells_icon_text(pen, look, rect, row, icon, text.as_str(), st, true);
            }
            Kind::Checkbox { text, checked } | Kind::Radio { text, checked } => {
                let radio = matches!(n.kind, Kind::Radio { .. });
                let mark = match (radio, checked) {
                    (false, true) => g.check_on,
                    (false, false) => g.check_off,
                    (true, true) => g.radio_on,
                    (true, false) => g.radio_off,
                };
                let on = if checked && !disabled { c.primary } else { ink };
                let mk = look.style(
                    on,
                    None,
                    attrs.with(if checked {
                        look.cells.emphasis.selected
                    } else {
                        Attrs::NONE
                    }),
                );
                let x = pen.text(rect.x, row, mark, mk);
                pen.text(x + 1, row, text.as_str(), look.style(ink, None, attrs));
            }
            Kind::Switch { text, on } => {
                let mark = if on { g.switch_on } else { g.switch_off };
                let colour = if on && !disabled { c.primary } else { ink };
                let mk = look.style(
                    colour,
                    None,
                    attrs.with(if on {
                        look.cells.emphasis.selected
                    } else {
                        Attrs::NONE
                    }),
                );
                let x = pen.text(rect.x, row, mark, mk);
                pen.text(x + 1, row, text.as_str(), look.style(ink, None, attrs));
            }
            Kind::ListItem {
                text,
                selected,
                icon,
                hierarchy,
                ..
            } => {
                let (fg, bg) = if disabled {
                    (c.text_disabled, None)
                } else if selected {
                    (c.on_primary, Some(c.primary))
                } else if state == ButtonState::Pressed {
                    (c.text, Some(c.border))
                } else if state == ButtonState::Hovered {
                    (c.text, Some(c.surface_raised))
                } else {
                    (c.text, None)
                };
                let st = look.style(
                    fg,
                    bg,
                    attrs.with(if selected {
                        look.cells.emphasis.selected
                    } else {
                        Attrs::NONE
                    }),
                );
                pen.fill(Rect::new(rect.x, row, rect.w, 1), ' ', st);
                let indent = if let Some(meta) = hierarchy {
                    let (offset, _) = meta.slot(rect);
                    if let Some(expanded) = meta.expanded {
                        let x = rect
                            .x
                            .saturating_add(i32::try_from(offset).unwrap_or(i32::MAX));
                        pen.text(x, row, if expanded { "v" } else { ">" }, st);
                    }
                    offset.saturating_add(1)
                } else {
                    let marker = if selected { g.marker } else { "  " };
                    pen.text(rect.x, row, marker, st);
                    2
                };
                self.cells_icon_text(
                    pen,
                    look,
                    Rect::new(
                        rect.x
                            .saturating_add(i32::try_from(indent).unwrap_or(i32::MAX)),
                        rect.y,
                        rect.w.saturating_sub(indent),
                        rect.h,
                    ),
                    row,
                    icon,
                    text.as_str(),
                    st,
                    false,
                );
            }
            Kind::Tab {
                text,
                selected,
                icon,
            } => {
                let st = if selected {
                    look.style(
                        if disabled { c.text_disabled } else { c.primary },
                        None,
                        attrs
                            .with(look.cells.emphasis.selected)
                            .with(Attrs::UNDERLINE),
                    )
                } else {
                    look.style(
                        if disabled {
                            c.text_disabled
                        } else {
                            c.text_muted
                        },
                        None,
                        attrs,
                    )
                };
                let inner = Rect::new(rect.x + 1, rect.y, rect.w.saturating_sub(2), rect.h);
                if selected {
                    pen.put(rect.x, row, g.button[0], st);
                    pen.put(rect.right() - 1, row, g.button[1], st);
                }
                self.cells_icon_text(pen, look, inner, row, icon, text.as_str(), st, true);
            }
            Kind::Progress { permille } => {
                let full = (u64::from(rect.w) * u64::from(permille) / 1000) as i32;
                let on = look.style(
                    if disabled { c.border } else { c.primary },
                    None,
                    Attrs::NONE,
                );
                let off = look.style(c.border, None, Attrs::NONE);
                for k in 0..rect.w as i32 {
                    if k < full {
                        pen.put(rect.x + k, row, g.bar_full, on);
                    } else {
                        pen.put(rect.x + k, row, g.bar_empty, off);
                    }
                }
            }
            Kind::Segments { permille, count } => {
                let n = if count == 0 {
                    rect.w
                } else {
                    u32::from(count).min(rect.w)
                };
                let lit = (u64::from(n) * u64::from(permille)).div_ceil(1000) as u32;
                let on = look.style(
                    if disabled { c.border } else { c.primary },
                    None,
                    Attrs::NONE,
                );
                let off = look.style(c.border, None, Attrs::NONE);
                for k in 0..n {
                    let x = rect.x + (k * rect.w / n.max(1)) as i32;
                    if k < lit {
                        pen.put(x, row, g.bar_full, on);
                    } else {
                        pen.put(x, row, g.bar_empty, off);
                    }
                }
            }
            Kind::Sprite { art } => {
                // Two rows of art to a cell: the top pixel is the character's colour, the bottom its background.
                let at = |x: usize, y: usize| {
                    art.get(y)
                        .and_then(|r| r.as_bytes().get(x))
                        .and_then(|b| crate::widgets::sprite_color(c, char::from(*b)))
                };
                for cy in 0..rect.h as usize {
                    for cx in 0..rect.w as usize {
                        let (top, bottom) = (at(cx, cy * 2), at(cx, cy * 2 + 1));
                        let (ch, fg, bg) = match (top, bottom) {
                            (None, None) => continue,
                            (Some(t), None) => ('\u{2580}', t, None),
                            (None, Some(b)) => ('\u{2584}', b, None),
                            (Some(t), Some(b)) => ('\u{2580}', t, Some(b)),
                        };
                        pen.put(
                            rect.x + cx as i32,
                            rect.y + cy as i32,
                            ch,
                            look.style(fg, bg, Attrs::NONE),
                        );
                    }
                }
            }
            Kind::Custom { .. } => {
                let outer = pen.clip;
                pen.clip = outer.intersect(&rect);
                let mut canvas = CellBrush {
                    pen,
                    look,
                    origin: rect,
                };
                self.cells_custom(i, look.theme, look.cells, &mut canvas);
                pen.clip = outer;
            }
            Kind::Spinner { phase } => {
                // One cell: the four bars go round with the phase.
                let ch = ['|', '/', '-', '\\'][usize::from(phase / 900) % 4];
                let on = look.style(
                    if disabled { c.border } else { c.primary },
                    None,
                    Attrs::NONE,
                );
                pen.put(rect.x, row, ch, on);
            }
            Kind::Gauge { permille, .. } => {
                // A gauge in cells: the value as a short bar with its number after it, `[#### ] 40%`.
                let inner = rect.w.saturating_sub(2) as i32;
                let full = (i64::from(inner) * i64::from(permille) / 1000) as i32;
                let on = look.style(
                    if disabled { c.border } else { c.primary },
                    None,
                    Attrs::NONE,
                );
                let off = look.style(c.border, None, Attrs::NONE);
                pen.put(rect.x, row, '[', off);
                for k in 0..inner {
                    let (ch, st) = if k < full {
                        (g.bar_full, on)
                    } else {
                        (g.bar_empty, off)
                    };
                    pen.put(rect.x + 1 + k, row, ch, st);
                }
                pen.put(rect.x + 1 + inner, row, ']', off);
            }
            Kind::Chart { data, len, .. } => {
                // A sparkline: each column is the sample under it, drawn in eighths of a cell with the block characters.
                const EIGHTHS: [char; 9] = [
                    ' ', '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}',
                    '\u{2587}', '\u{2588}',
                ];
                let on = look.style(if disabled { c.border } else { c.primary }, None, attrs);
                let cnt = usize::from(len);
                if cnt == 0 || rect.w == 0 || rect.h == 0 {
                    return;
                }
                for cx in 0..rect.w as usize {
                    let k = if cnt == 1 {
                        0
                    } else {
                        cx * (cnt - 1) / (rect.w as usize - 1).max(1)
                    };
                    let total = (usize::from(data[k]) * rect.h as usize * 8) / 255;
                    for cy in 0..rect.h as usize {
                        // Rows are counted from the bottom.
                        let from_bottom = rect.h as usize - 1 - cy;
                        let left = total.saturating_sub(from_bottom * 8).min(8);
                        let ch = EIGHTHS[left];
                        if ch != ' ' {
                            pen.put(rect.x + cx as i32, rect.y + cy as i32, ch, on);
                        }
                    }
                }
            }
            Kind::Image {
                rgba,
                w,
                h,
                fit,
                at: anchor,
                ..
            } => {
                // A coarse picture: each cell takes the colour of the pixel at its middle (a background colour), or, with no
                // colours, a shade by how bright that pixel is.
                let Some(img) = fusuma_render::Image::new(u32::from(w), u32::from(h), rgba) else {
                    return;
                };
                // Where the picture lies in the box, counted in the pixels a cell stands for (8 across, 16 down).
                let to = (fit != fusuma_render::Fit::Own
                    || anchor != fusuma_render::Anchor::CENTER)
                    .then(|| {
                        let room =
                            Rect::new(0, 0, rect.w.saturating_mul(8), rect.h.saturating_mul(16));
                        fit.place_at(u32::from(w), u32::from(h), room, anchor)
                    });
                for cy in 0..rect.h as i32 {
                    for cx in 0..rect.w as i32 {
                        let (px, py) = (cx as u32 * 8 + 4, cy as u32 * 16 + 8);
                        let at = match to {
                            None => Some((px.min(u32::from(w) - 1), py.min(u32::from(h) - 1))),
                            Some(to) => {
                                let (dx, dy) = (
                                    i64::from(px) - i64::from(to.x),
                                    i64::from(py) - i64::from(to.y),
                                );
                                let inside = dx >= 0
                                    && dy >= 0
                                    && dx < i64::from(to.w)
                                    && dy < i64::from(to.h);
                                inside.then(|| {
                                    (
                                        fusuma_render::source_of(dx as u32, u32::from(w), to.w),
                                        fusuma_render::source_of(dy as u32, u32::from(h), to.h),
                                    )
                                })
                            }
                        };
                        let Some([r, g, b, a]) = at.and_then(|(x, y)| img.pixel(x, y)) else {
                            continue;
                        };
                        if a < 128 {
                            continue;
                        }
                        let color = Color::rgb(r, g, b);
                        if look.cells.colors {
                            pen.put(
                                rect.x + cx,
                                rect.y + cy,
                                ' ',
                                look.style(c.text, Some(color), Attrs::NONE),
                            );
                        } else {
                            let y =
                                (u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8;
                            let ch = [' ', '\u{2591}', '\u{2592}', '\u{2593}', '\u{2588}']
                                [(y * 4 / 255) as usize];
                            pen.put(
                                rect.x + cx,
                                rect.y + cy,
                                ch,
                                look.style(c.text, None, Attrs::NONE),
                            );
                        }
                    }
                }
            }
            Kind::Splitter { .. } => {
                let on = look.style(
                    if disabled { c.border } else { c.border_strong },
                    None,
                    attrs,
                );
                if rect.w >= rect.h {
                    for k in 0..rect.w as i32 {
                        pen.put(rect.x + k, row, '-', on);
                    }
                } else {
                    for k in 0..rect.h as i32 {
                        pen.put(rect.x, rect.y + k, '|', on);
                    }
                }
            }
            Kind::Slider { permille } => {
                let span = rect.w.saturating_sub(1);
                let at = (u64::from(span) * u64::from(permille) / 1000) as i32;
                let on = look.style(if disabled { c.border } else { c.primary }, None, attrs);
                let off = look.style(c.border_strong, None, Attrs::NONE);
                for k in 0..rect.w as i32 {
                    let (ch, st) = if k < at {
                        (g.slider_fill, on)
                    } else if k == at {
                        (g.slider_thumb, on)
                    } else {
                        (g.slider_track, off)
                    };
                    pen.put(rect.x + k, row, ch, st);
                }
            }
            Kind::TextInput {
                text,
                cursor,
                anchor,
                placeholder,
                rows,
            } if rows > 0 => {
                // A text area: its lines, one to a row, from the first that keeps the cursor's line in view.
                let focus = self.focus == Some(self.id_of(i));
                let bg = if disabled {
                    c.surface
                } else {
                    c.surface_raised
                };
                let base = look.style(ink, Some(bg), attrs);
                pen.fill(rect, ' ', base);
                let s = text.as_str();
                let cur = usize::from(cursor).min(s.len());
                let line_at = |at: usize| s[..at].bytes().filter(|b| *b == b'\n').count();
                let first = line_at(cur).saturating_sub(usize::from(rows) - 1);
                let (lo, hi) = (
                    usize::from(cursor.min(anchor)),
                    usize::from(cursor.max(anchor)),
                );
                let outer = pen.clip;
                pen.clip = outer.intersect(&rect);
                if s.is_empty() && !placeholder.is_empty() {
                    let muted = look.style(c.text_muted, Some(bg), attrs);
                    pen.text(rect.x + 1, rect.y, placeholder, muted);
                }
                let mut start = 0;
                for (k, line) in s.split('\n').enumerate() {
                    let end = start + line.len();
                    if k >= first && k < first + usize::from(rows) {
                        let y = rect.y + (k - first) as i32;
                        let sel = look.style(c.text, Some(c.primary), attrs);
                        let mut x = rect.x + 1;
                        for (b, ch) in line.char_indices() {
                            let at = start + b;
                            let st = if focus && lo != hi && at >= lo && at < hi {
                                sel
                            } else {
                                base
                            };
                            pen.text(x, y, ch.encode_utf8(&mut [0; 4]), st);
                            x +=
                                i32::try_from(fusuma_cells::str_width(ch.encode_utf8(&mut [0; 4])))
                                    .unwrap_or(1);
                        }
                        if focus && cur >= start && cur <= end {
                            let col =
                                i32::try_from(fusuma_cells::str_width(&s[start..cur])).unwrap_or(0);
                            pen.text(
                                rect.x + 1 + col,
                                y,
                                "\u{2588}",
                                look.style(c.primary, None, Attrs::NONE),
                            );
                        }
                    }
                    start = end + 1;
                }
                pen.clip = outer;
            }
            Kind::TextInput {
                text,
                cursor,
                anchor,
                placeholder,
                ..
            } => {
                let focus = self.focus == Some(self.id_of(i));
                let bg = if disabled {
                    c.surface
                } else {
                    c.surface_raised
                };
                let base = look.style(ink, Some(bg), attrs);
                pen.fill(Rect::new(rect.x, row, rect.w, 1), ' ', base);
                let s = text.as_str();
                let cur = usize::from(cursor).min(s.len());
                let before = u32::try_from(fusuma_cells::str_width(&s[..cur])).unwrap_or(0);
                let inner = rect.w.saturating_sub(2);
                // Scrolled so the cursor is in view.
                let shift = before.saturating_sub(inner.saturating_sub(1)) as i32;
                let origin = rect.x + 1 - shift;
                let outer = pen.clip;
                pen.clip = outer.intersect(&Rect::new(rect.x + 1, row, inner, 1));
                if s.is_empty() && !placeholder.is_empty() {
                    pen.text(
                        origin,
                        row,
                        placeholder,
                        look.style(c.text_muted, Some(bg), Attrs::DIM),
                    );
                } else {
                    pen.text(origin, row, s, base);
                }
                let (lo, hi) = (
                    usize::from(cursor.min(anchor)),
                    usize::from(cursor.max(anchor)),
                );
                if focus && lo != hi {
                    let x0 = origin + fusuma_cells::str_width(&s[..lo]) as i32;
                    let sel = look.style(c.on_primary, Some(c.primary), Attrs::NONE);
                    pen.text(x0, row, &s[lo..hi], sel);
                }
                if focus && !disabled {
                    let x = origin + before as i32;
                    let ch = s[cur..].chars().next().unwrap_or(' ');
                    pen.put(
                        x,
                        row,
                        ch,
                        look.style(c.background, Some(c.text), Attrs::REVERSE),
                    );
                }
                pen.clip = outer;
            }
        }
    }

    /// An icon, then the text, together in the middle of `area` on row `row`.
    #[allow(clippy::too_many_arguments)]
    fn cells_icon_text<S: CellSink>(
        &self,
        pen: &mut Pen<'_, S>,
        look: &Look<'_>,
        area: Rect,
        row: i32,
        icon: Option<Icon>,
        text: &str,
        st: Style,
        centered: bool,
    ) {
        let g = &look.cells.glyphs;
        let tw = u32::try_from(fusuma_cells::str_width(text)).unwrap_or(0);
        let iw = u32::from(icon.is_some());
        let gap = u32::from(icon.is_some() && tw > 0);
        let total = iw + gap + tw;
        let mut x = if centered {
            area.x + (area.w.saturating_sub(total) / 2) as i32
        } else {
            area.x
        };
        if icon.is_some() {
            // A text screen has no icon font: every icon is its one stand-in character.
            pen.put(x, row, g.icon, st);
            x += 1 + gap as i32;
        }
        pen.text(x, row, text, st);
    }
}

#[cfg(test)]
mod tests {
    use std::string::String;
    use std::vec::Vec;

    use fusuma_cells::{Cell, Grid};

    use super::*;
    use crate::theme::ButtonVariant;
    use crate::tree::{CrossAlign, Style as LayoutStyle};

    fn grid(w: u16, h: u16) -> Grid<Vec<Cell>> {
        Grid::new(
            w,
            h,
            std::vec![Cell::BLANK; usize::from(w) * usize::from(h)],
        )
        .unwrap()
    }

    #[test]
    fn text_measures_in_columns_and_one_row() {
        let m = CellMeasure;
        let s = TextStyle::new(1, Color::BLACK);
        assert_eq!(Measure::measure_text(&m, "Wi-Fi", &s), Size::new(5, 1));
        assert_eq!(
            Measure::measure_text(&m, "日本", &s),
            Size::new(4, 1),
            "wide characters are two"
        );
        assert_eq!(Measure::measure_text(&m, "", &s), Size::new(0, 0));
    }

    /// Every widget in every state a text UI shows, in a 44 x 36 screen.
    fn gallery() -> Tree<64> {
        use crate::tree::Length;
        let mut t = Tree::<64>::new();
        let root = t
            .column(None, LayoutStyle::new().align(CrossAlign::Start).gap(0))
            .unwrap();
        t.label(Some(root), "Gallery", TextRole::Title).unwrap();
        t.label(Some(root), "a caption", TextRole::Caption).unwrap();
        t.label(Some(root), "wide: 日本語 and é", TextRole::Body)
            .unwrap();
        t.icon(Some(root), Icon::House).unwrap();
        let row = t.row(Some(root), LayoutStyle::new().gap(1)).unwrap();
        t.button(Some(row), "Save", ButtonVariant::Primary).unwrap();
        t.button(Some(row), "Cancel", ButtonVariant::Secondary)
            .unwrap();
        let off = t
            .button(Some(row), "Off", ButtonVariant::Secondary)
            .unwrap();
        t.set_enabled(off, false);
        t.button_with_icon(
            Some(root),
            Icon::Settings,
            "Settings",
            ButtonVariant::Secondary,
        )
        .unwrap();
        t.checkbox(Some(root), "Notify", true).unwrap();
        t.checkbox(Some(root), "Track", false).unwrap();
        let off = t.checkbox(Some(root), "Locked", true).unwrap();
        t.set_enabled(off, false);
        t.radio(Some(root), "Small", false).unwrap();
        t.radio(Some(root), "Large", true).unwrap();
        t.switch(Some(root), "Wi-Fi", true).unwrap();
        t.switch(Some(root), "Bluetooth", false).unwrap();
        let bar = t.progress_bar(Some(root), 350).unwrap();
        t.set_style(bar, LayoutStyle::new().width(Length::Fixed(20)));
        let slider = t.slider(Some(root), 700).unwrap();
        t.set_style(slider, LayoutStyle::new().width(Length::Fixed(20)));
        let field = t.text_input(Some(root), "Ana Maria").unwrap();
        let empty = t.text_input(Some(root), "").unwrap();
        t.set_placeholder(empty, "Search");
        let tabs = t.tab_bar(Some(root), LayoutStyle::new()).unwrap();
        t.tab(Some(tabs), None, "Home", true).unwrap();
        t.tab(Some(tabs), Some(Icon::Search), "Find", false)
            .unwrap();
        let list = t
            .scroll(
                Some(root),
                LayoutStyle::new()
                    .height(Length::Fixed(3))
                    .width(Length::Fixed(16))
                    .align(CrossAlign::Stretch),
            )
            .unwrap();
        for (k, name) in ["Aurora", "Birch", "Cedar", "Dune", "Ember"]
            .iter()
            .enumerate()
        {
            t.list_item(Some(list), name, k == 1).unwrap();
        }
        t.paragraph(
            Some(root),
            "A paragraph wraps to the room it has.",
            TextRole::Body,
        )
        .unwrap();
        let p = t.children(root).last().unwrap();
        t.set_style(p, LayoutStyle::new().width(Length::Fixed(18)));
        let _ = (field, empty);
        t
    }

    /// Characters, then for each row that has any a line of attributes: B bold, D dim, U underline, R reverse.
    fn snapshot(g: &Grid<Vec<Cell>>) -> String {
        let mut out = String::new();
        for y in 0..g.height() {
            let cells = g.row(y).unwrap();
            let line: String = cells
                .iter()
                .filter(|c| !c.is_tail())
                .map(|c| c.ch)
                .collect();
            out.push_str(line.trim_end());
            out.push('\n');
            let marks: String = cells
                .iter()
                .filter(|c| !c.is_tail())
                .map(|c| {
                    let a = c.style.attrs;
                    if a.has(Attrs::REVERSE) {
                        'R'
                    } else if a.has(Attrs::UNDERLINE) {
                        'U'
                    } else if a.has(Attrs::BOLD) {
                        'B'
                    } else if a.has(Attrs::DIM) {
                        'D'
                    } else {
                        '.'
                    }
                })
                .collect();
            let marks = marks.trim_end_matches('.');
            if !marks.is_empty() {
                out.push_str("  ");
                out.push_str(marks);
                out.push('\n');
            }
        }
        out
    }

    /// Compare against an embedded fixture so the test binary can run outside its build host.
    fn golden(name: &str, want: &str, got: &str) {
        let path = std::format!("{}/tests/golden/{name}.txt", env!("CARGO_MANIFEST_DIR"));
        if std::env::var("FUSUMA_UPDATE_GOLDEN").is_ok() {
            std::fs::create_dir_all(std::format!("{}/tests/golden", env!("CARGO_MANIFEST_DIR")))
                .unwrap();
            std::fs::write(&path, got).unwrap();
            return;
        }
        assert!(
            want == got,
            "{name} changed (FUSUMA_UPDATE_GOLDEN=1 rewrites it):\n--- golden\n{want}\n--- now\n{got}"
        );
    }

    #[test]
    fn a_clamped_paragraph_in_cells_ends_its_last_line_in_the_mark() {
        let theme = Theme::CELLS;
        let mut t = Tree::<8>::new();
        let root = t.column(None, LayoutStyle::new()).unwrap();
        let p = t
            .paragraph_static(
                Some(root),
                "one two three four five six seven",
                TextRole::Body,
            )
            .unwrap();
        t.set_style(p, LayoutStyle::new().width(crate::Length::Fixed(10)));
        let text = |max: u8, t: &mut Tree<8>| {
            t.set_max_lines(p, max);
            t.update(&CellMeasure, &theme, Rect::new(0, 0, 20, 10));
            let mut g = grid(20, 10);
            t.paint_cells(&mut g, &theme, &CellTheme::UNICODE);
            snapshot(&g)
        };
        let all = text(0, &mut t);
        assert!(all.contains("seven") && !all.contains('\u{2026}'), "{all}");
        let two = text(2, &mut t);
        let lines: Vec<_> = two.lines().filter(|l| !l.is_empty()).collect();
        assert!(lines[0].starts_with("one two"), "{two}");
        assert!(lines[1].ends_with('\u{2026}'), "{two}");
        assert!(!two.contains("seven"), "{two}");
    }

    /// The gallery drawn in `cells`, with the states a pointer and a keyboard add.
    fn gallery_snapshot(cells: &CellTheme) -> String {
        let mut t = gallery();
        let theme = Theme::CELLS;
        let bounds = Rect::new(0, 0, 44, 34);
        t.update(&CellMeasure, &theme, bounds);
        let ids: Vec<_> = t.children(t.root_id().unwrap()).collect();
        // Hover the Cancel button, press nothing, focus the field with a selection.
        let row = t.children(ids[4]).collect::<Vec<_>>();
        let r = t.rect(row[1]).unwrap();
        t.pointer(crate::Pointer::Move(Point::new(r.x + 2, r.y)));
        let field = ids
            .iter()
            .copied()
            .find(|&i| {
                t.semantic(i)
                    .is_some_and(|s| s.role == crate::Role::TextField)
            })
            .unwrap();
        t.focus(field);
        t.key(crate::Key::Next);
        t.key(crate::Key::Prev);
        t.edit(crate::Edit::SelectAll);
        t.update(&CellMeasure, &theme, bounds);
        let mut g = grid(44, 34);
        t.paint_cells(&mut g, &theme, cells);
        snapshot(&g)
    }

    #[test]
    fn every_widget_in_each_cell_theme_is_the_text_the_golden_file_holds() {
        golden(
            "gallery-unicode",
            include_str!("../tests/golden/gallery-unicode.txt"),
            &gallery_snapshot(&CellTheme::UNICODE),
        );
        golden(
            "gallery-ascii",
            include_str!("../tests/golden/gallery-ascii.txt"),
            &gallery_snapshot(&CellTheme::ASCII),
        );
        golden(
            "gallery-mono",
            include_str!("../tests/golden/gallery-mono.txt"),
            &gallery_snapshot(&CellTheme::MONO),
        );
    }

    #[test]
    fn hierarchy_rows_paint_disclosure_and_depth_in_cells() {
        use crate::tree::Length;
        let mut t = Tree::<8>::new();
        let root = t.column(None, LayoutStyle::new()).unwrap();
        let group = t
            .hierarchy(
                Some(root),
                "Outline",
                LayoutStyle::new().width(Length::Fixed(20)),
            )
            .unwrap();
        let branch = t
            .hierarchy_item(Some(group), "Branch", 0, Some(false), false)
            .unwrap();
        let leaf = t
            .hierarchy_item(Some(group), "Leaf", 1, None, false)
            .unwrap();
        t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, 20, 6));
        let branch_rect = t.rect(branch).unwrap();
        let leaf_rect = t.rect(leaf).unwrap();
        let mut g = grid(20, 6);
        t.paint_cells(&mut g, &Theme::CELLS, &CellTheme::ASCII);
        let branch_line: String = g
            .row(branch_rect.y as u16)
            .unwrap()
            .iter()
            .map(|c| c.ch)
            .collect();
        let leaf_line: String = g
            .row(leaf_rect.y as u16)
            .unwrap()
            .iter()
            .map(|c| c.ch)
            .collect();
        assert_eq!(
            g.row(branch_rect.y as u16).unwrap()[branch_rect.x as usize].ch,
            '>'
        );
        assert!(branch_line.contains("Branch"), "{branch_line:?}");
        assert_eq!(
            g.row(leaf_rect.y as u16).unwrap()[leaf_rect.x as usize].ch,
            ' '
        );
        assert!(leaf_line.contains("Leaf"), "{leaf_line:?}");
    }

    #[test]
    fn the_ascii_theme_is_ascii_and_mono_has_no_colour() {
        let ascii = gallery_snapshot(&CellTheme::ASCII);
        for line in ascii.lines() {
            // The gallery's own text has a wide word and an accent; everything a widget draws is ASCII.
            if line.contains("wide:") {
                continue;
            }
            assert!(line.is_ascii(), "{line:?}");
        }
        let mut t = gallery();
        t.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, 44, 34));
        let mut g = grid(44, 34);
        t.paint_cells(&mut g, &Theme::CELLS, &CellTheme::MONO);
        assert!(
            g.cells()
                .iter()
                .all(|c| c.style.fg == CColor::Default && c.style.bg == CColor::Default)
        );
        let mut g = grid(44, 34);
        t.paint_cells(&mut g, &Theme::CELLS, &CellTheme::UNICODE);
        assert!(
            g.cells()
                .iter()
                .any(|c| matches!(c.style.fg, CColor::Rgb(..))),
            "colour is there"
        );
    }

    /// A page with a dialog open over it, a menu and a toast.
    fn overlays_snapshot(cells: &CellTheme) -> String {
        let mut t = Tree::<40>::new();
        let theme = Theme::CELLS;
        let root = t
            .column(None, LayoutStyle::new().align(CrossAlign::Start))
            .unwrap();
        t.label(Some(root), "Page behind", TextRole::Title).unwrap();
        let menu_button = t
            .button(Some(root), "Menu", ButtonVariant::Secondary)
            .unwrap();
        t.checkbox(Some(root), "Something", true).unwrap();
        let menu = t.menu(Some(root), LayoutStyle::new()).unwrap();
        for name in ["Copy", "Paste"] {
            t.list_item(Some(menu), name, false).unwrap();
        }
        let dialog = t
            .dialog(Some(root), LayoutStyle::new().padding(1).gap(1))
            .unwrap();
        t.label(Some(dialog), "Delete item?", TextRole::Title)
            .unwrap();
        let row = t.row(Some(dialog), LayoutStyle::new().gap(1)).unwrap();
        t.button(Some(row), "No", ButtonVariant::Secondary).unwrap();
        t.button(Some(row), "Yes", ButtonVariant::Primary).unwrap();
        let toast = t.toast(Some(root)).unwrap();
        let bounds = Rect::new(0, 0, 36, 14);
        t.update(&CellMeasure, &theme, bounds);
        t.open_menu(menu, menu_button);
        t.show_toast(toast, "Saved", 1000);
        t.advance(&theme, 100);
        t.update(&CellMeasure, &theme, bounds);
        let mut g = grid(36, 14);
        t.paint_cells(&mut g, &theme, cells);
        let with_menu = snapshot(&g);
        t.close_menu(menu);
        t.open_dialog(dialog);
        t.advance(&theme, 100);
        t.update(&CellMeasure, &theme, bounds);
        let mut g = grid(36, 14);
        t.paint_cells(&mut g, &theme, cells);
        std::format!("{with_menu}---\n{}", snapshot(&g))
    }

    #[test]
    fn menus_dialogs_and_toasts_are_boxes_over_a_dimmed_page() {
        golden(
            "overlays-unicode",
            include_str!("../tests/golden/overlays-unicode.txt"),
            &overlays_snapshot(&CellTheme::UNICODE),
        );
        golden(
            "overlays-ascii",
            include_str!("../tests/golden/overlays-ascii.txt"),
            &overlays_snapshot(&CellTheme::ASCII),
        );
    }

    #[test]
    fn a_cell_theme_is_chosen_and_changed_by_name() {
        assert_eq!(CellTheme::choose("ascii"), Some(CellTheme::ASCII));
        assert_eq!(CellTheme::choose("mono"), Some(CellTheme::MONO));
        assert_eq!(CellTheme::choose("unicode"), Some(CellTheme::UNICODE));
        assert_eq!(CellTheme::choose("fancy"), None);
        let mut t = CellTheme::UNICODE;
        t.set_glyph("check_on", "[X]").unwrap();
        t.set_glyph("bar_full", "=").unwrap();
        t.set_glyph("corners", "+++=").unwrap();
        t.set_glyph("button", "<>").unwrap();
        t.set_glyph("marker", "->").unwrap();
        assert_eq!(
            (t.glyphs.check_on, t.glyphs.bar_full, t.glyphs.corners[3]),
            ("[X]", '=', '=')
        );
        assert_eq!((t.glyphs.button, t.glyphs.marker), (['<', '>'], "->"));
        // What the layout counts on is checked: a wide box would not fit its place.
        assert_eq!(
            t.set_glyph("check_on", "[xx]"),
            Err(CellThemeError::WrongSize(3))
        );
        assert_eq!(
            t.set_glyph("switch_on", "ON"),
            Err(CellThemeError::WrongSize(6))
        );
        assert_eq!(
            t.set_glyph("bar_full", "=="),
            Err(CellThemeError::WrongSize(1))
        );
        assert_eq!(
            t.set_glyph("bar_full", ""),
            Err(CellThemeError::WrongSize(1))
        );
        assert_eq!(
            t.set_glyph("corners", "+++"),
            Err(CellThemeError::WrongSize(4))
        );
        assert_eq!(t.set_glyph("blob", "x"), Err(CellThemeError::UnknownGlyph));
        assert_eq!(t.glyphs.check_on, "[X]", "a refused value changes nothing");
        // Wide characters count by columns.
        t.set_glyph("radio_on", "日 ").unwrap();
        // Emphasis.
        t.set_emphasis("hover", ["underline", "bold"]).unwrap();
        assert!(t.emphasis.hover.has(Attrs::UNDERLINE) && t.emphasis.hover.has(Attrs::BOLD));
        t.set_emphasis("hover", []).unwrap();
        assert_eq!(t.emphasis.hover, Attrs::NONE);
        assert_eq!(
            t.set_emphasis("hover", ["blink"]),
            Err(CellThemeError::UnknownAttr)
        );
        assert_eq!(
            t.set_emphasis("angry", ["bold"]),
            Err(CellThemeError::UnknownState)
        );
        // And the change shows.
        let mut tree = Tree::<4>::new();
        let root = tree.column(None, LayoutStyle::new()).unwrap();
        tree.checkbox(Some(root), "A", true).unwrap();
        tree.update(&CellMeasure, &Theme::CELLS, Rect::new(0, 0, 10, 2));
        let mut g = grid(10, 2);
        tree.paint_cells(&mut g, &Theme::CELLS, &t);
        assert_eq!(g.get(1, 0).unwrap().ch, 'X');
    }

    static HALVES: [u8; 16 * 32 * 4] = {
        let mut p = [255u8; 16 * 32 * 4];
        let mut i = 0;
        while i < 16 * 32 {
            // Left half black, right half white.
            let x = i % 16;
            let v = if x < 8 { 0 } else { 255 };
            p[i * 4] = v;
            p[i * 4 + 1] = v;
            p[i * 4 + 2] = v;
            i += 1;
        }
        p
    };

    #[test]
    fn a_picture_in_cells_is_one_cell_for_eight_by_sixteen_pixels_shaded_or_coloured() {
        let mut t = Tree::<4>::new();
        let root = t.column(None, LayoutStyle::new()).unwrap();
        let img = t.image(Some(root), 16, 32, &HALVES).unwrap();
        let theme = Theme::CELLS;
        let bounds = Rect::new(0, 0, 10, 6);
        t.update(&CellMeasure, &theme, bounds);
        assert_eq!(t.rect(img).map(|r| (r.w, r.h)), Some((2, 2)));
        // With no colours: a space for black and a full block for white, by brightness.
        let mut g = grid(10, 6);
        t.paint_cells(&mut g, &theme, &CellTheme::MONO);
        let at = |g: &Grid<std::vec::Vec<Cell>>, x| g.get(x, 0).unwrap().ch;
        assert_eq!((at(&g, 0), at(&g, 1)), (' ', '\u{2588}'));
        // With colours: the cell's background is the pixel's colour.
        let mut g = grid(10, 6);
        t.paint_cells(&mut g, &theme, &CellTheme::UNICODE);
        let bg = |x| g.get(x, 1).unwrap().style.bg;
        assert_eq!(bg(0), CColor::Rgb(0, 0, 0));
        assert_eq!(bg(1), CColor::Rgb(255, 255, 255));
    }

    #[test]
    fn a_label_too_long_for_its_box_ends_in_the_ellipsis_glyph() {
        let mut t = Tree::<4>::new();
        let root = t
            .column(None, LayoutStyle::new().align(crate::CrossAlign::Start))
            .unwrap();
        let long = t
            .label(Some(root), "Temperature", crate::TextRole::Body)
            .unwrap();
        t.set_style(long, LayoutStyle::new().width(crate::Length::Fixed(6)));
        t.label(Some(root), "Short", crate::TextRole::Body).unwrap();
        let theme = Theme::CELLS;
        t.update(&CellMeasure, &theme, Rect::new(0, 0, 14, 4));
        let line = |t: &Tree<4>, cells: &CellTheme, y| {
            let mut g = grid(14, 4);
            t.paint_cells(&mut g, &theme, cells);
            (0..14)
                .map(|x| g.get(x, y).unwrap().ch)
                .collect::<std::string::String>()
        };
        assert_eq!(line(&t, &CellTheme::UNICODE, 0).trim_end(), "Tempe\u{2026}");
        assert_eq!(line(&t, &CellTheme::ASCII, 0).trim_end(), "Tempe~");
        // One that fits is as it was.
        assert_eq!(line(&t, &CellTheme::UNICODE, 1).trim_end(), "Short");
        // Padding takes room from both sides (and a row above): 8 wide, one cell each side, leaves 6.
        t.set_style(
            long,
            LayoutStyle::new().width(crate::Length::Fixed(8)).padding(1),
        );
        t.update(&CellMeasure, &theme, Rect::new(0, 0, 14, 4));
        assert_eq!(
            line(&t, &CellTheme::UNICODE, 1).trim_end(),
            " Tempe\u{2026}"
        );
    }

    #[test]
    fn a_row_that_scrolls_shows_its_cards_from_the_offset_and_a_bar_along_its_bottom() {
        let mut t = Tree::<8>::new();
        let root = t.column(None, LayoutStyle::new()).unwrap();
        let row = t
            .scroll_x(
                Some(root),
                LayoutStyle::new()
                    .width(crate::Length::Fixed(10))
                    .height(crate::Length::Fixed(3)),
            )
            .unwrap();
        for text in ["aaaaaa", "bbbbbb", "cccccc"] {
            t.label(Some(row), text, crate::TextRole::Body).unwrap();
        }
        let theme = Theme::CELLS;
        t.update(&CellMeasure, &theme, Rect::new(0, 0, 14, 5));
        let cells = &CellTheme::UNICODE;
        let text_row = |t: &Tree<8>, y| {
            let mut g = grid(14, 5);
            t.paint_cells(&mut g, &theme, cells);
            (0..14)
                .map(|x| g.get(x, y).unwrap().ch)
                .collect::<std::string::String>()
        };
        let before = text_row(&t, 0);
        assert!(before.starts_with("aaaaaabbbb"), "{before:?}");
        let bar = text_row(&t, 2);
        assert!(
            bar.starts_with(cells.glyphs.scroll_thumb) && bar.contains(cells.glyphs.scroll_track),
            "a thumb at the left, then the track: {bar:?}"
        );
        t.scroll_to(row, 8);
        t.update(&CellMeasure, &theme, Rect::new(0, 0, 14, 5));
        let after = text_row(&t, 0);
        assert!(after.starts_with("bbbbcccccc"), "{after:?}");
        let bar = text_row(&t, 2);
        assert!(
            bar.trim_end().chars().nth(9) == Some(cells.glyphs.scroll_thumb),
            "the thumb at the right now: {bar:?}"
        );
    }

    #[test]
    fn a_picture_in_cells_fills_its_box_as_its_fit_says() {
        use fusuma_render::Fit;
        let mut t = Tree::<4>::new();
        let root = t.column(None, LayoutStyle::new()).unwrap();
        let img = t.image(Some(root), 16, 32, &HALVES).unwrap();
        // 8 cells by 2: 64 by 32 in the pixels the cells stand for, a picture 16 by 32.
        t.set_style(
            img,
            LayoutStyle::new()
                .width(crate::Length::Fixed(8))
                .height(crate::Length::Fixed(2)),
        );
        let theme = Theme::CELLS;
        let row = |t: &mut Tree<4>, fit| {
            t.set_image_fit(img, fit);
            t.update(&CellMeasure, &theme, Rect::new(0, 0, 10, 6));
            let mut g = grid(10, 6);
            t.paint_cells(&mut g, &theme, &CellTheme::UNICODE);
            let cell = |x| match g.get(x, 1).unwrap().style.bg {
                CColor::Rgb(0, 0, 0) => 'k',
                CColor::Rgb(255, 255, 255) => 'w',
                _ => '.',
            };
            (0..8).map(cell).collect::<std::string::String>()
        };
        assert_eq!(row(&mut t, Fit::Fill), "kkkkwwww");
        assert_eq!(row(&mut t, Fit::Contain), "...kw...");
        assert_eq!(row(&mut t, Fit::Cover), "kkkkwwww");
        // At its own size it starts at the box's corner, as it did, and the last pixel goes on.
        assert_eq!(row(&mut t, Fit::Own), "kwwwwwww");
        // At a side: the bars are all at the other side.
        t.set_image_anchor(img, fusuma_render::Anchor::TOP_LEFT);
        assert_eq!(row(&mut t, Fit::Contain), "kw......");
        t.set_image_anchor(img, fusuma_render::Anchor::BOTTOM_RIGHT);
        assert_eq!(row(&mut t, Fit::Contain), "......kw");
    }
}
