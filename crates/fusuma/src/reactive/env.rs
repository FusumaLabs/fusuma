//! What a view is made for besides the state: the screen, the person's text-size setting and the language. A view is a
//! function of `(state, env)`, so nothing is hidden: when the environment changes the runner makes the view again, and as
//! every setter compares first, only what differs is touched.
//!
//! On a chip the environment is a constant; on a desktop the host or the program changes it while it runs.

use core::ops::Deref;

use fusuma_ui::Screen;

/// A language: a tag and a table of texts, indexed by a number the program names (an `enum` cast to `usize` is the usual
/// key). Static, so a label made from it lives as long as the program and no allocation happens when the language
/// changes.
///
/// ```
/// use fusuma::Locale;
///
/// #[repr(usize)]
/// enum Text { Save, Cancel }
///
/// const EN: Locale = Locale::new("en", &["Save", "Cancel"]);
/// const RO: Locale = Locale::new("ro", &["Salvează", "Anulează"]);
///
/// assert_eq!(EN.get(Text::Save as usize), "Save");
/// assert_eq!(RO.get(Text::Cancel as usize), "Anulează");
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Locale {
    tag: &'static str,
    strings: &'static [&'static str],
}

impl Locale {
    /// No texts: every key is the empty string. What a program that does not translate has.
    pub const NONE: Self = Self::new("", &[]);

    /// A language called `tag` (`"en"`, `"ro"`) with these texts.
    #[must_use]
    pub const fn new(tag: &'static str, strings: &'static [&'static str]) -> Self {
        Self { tag, strings }
    }

    /// The language's tag.
    #[must_use]
    pub const fn tag(&self) -> &'static str {
        self.tag
    }

    /// The text for `key`, or the empty string for a key the table does not have (a missing translation shows as a gap
    /// in a test and does not bring the program down).
    #[must_use]
    pub const fn get(&self, key: usize) -> &'static str {
        if key < self.strings.len() {
            self.strings[key]
        } else {
            ""
        }
    }
}

/// Two locales are the same when they are the same table: a change of language is a change of table.
impl PartialEq for Locale {
    fn eq(&self, other: &Self) -> bool {
        self.tag == other.tag && core::ptr::eq(self.strings, other.strings)
    }
}

impl Eq for Locale {}

/// What a view is made for. It dereferences to its [`Screen`], so `env.width` and `env.class()` read as they did when a view
/// was given the screen alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Env {
    /// The size, scale, shape and class of the display.
    pub screen: Screen,
    /// The person's font-size setting in percent: 100 is the theme's own sizes (50 to 400). The tree already draws
    /// with it; a view reads it to choose a layout, such as one column instead of two when the text is large.
    pub text_scale: u16,
    /// The language.
    pub locale: Locale,
    /// Whether the dark appearance is on. The tree already paints with the matching theme; a view reads it to choose what
    /// a theme cannot, such as a light or a dark picture.
    pub dark: bool,
}

impl Env {
    /// The environment of a screen with the text at its normal size and no translations.
    #[must_use]
    pub const fn new(screen: Screen) -> Self {
        Self {
            screen,
            text_scale: 100,
            locale: Locale::NONE,
            dark: true,
        }
    }

    /// A number that changes when anything in the environment does: put it in the key of a [`lazy`](crate::lazy) view that
    /// reads the screen, the text size, the appearance or the language.
    #[must_use]
    pub fn stamp(&self) -> u32 {
        crate::stamp(&(
            self.screen.width,
            self.screen.height,
            self.text_scale,
            self.dark,
            self.locale.tag,
            self.locale.strings.as_ptr() as usize,
        ))
    }

    /// The text for `key` in the language ([`Locale::get`]).
    #[must_use]
    pub const fn t(&self, key: usize) -> &'static str {
        self.locale.get(key)
    }
}

impl Deref for Env {
    type Target = Screen;

    fn deref(&self) -> &Screen {
        &self.screen
    }
}
