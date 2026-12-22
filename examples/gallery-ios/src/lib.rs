//! A small, CPU-only UIKit host for the shared gallery.
use fusuma::sumie::{self, Rgba};
use fusuma::{App, FormFactor, Insets, InsetsMode};
use fusuma_gallery::Showcase;
use fusuma_platform_mobile::{Display, KeyboardChange, ios};

mod accessibility;
mod text_input;

/// Guarded UTF-16 document adaptation for the UIKit text-input host.
pub mod editor;

// Bound allocations even if UIKit supplies a bad geometry.
const MAX_PIXELS: u64 = 16_777_216;

fn valid_size(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && u16::try_from(width).is_ok()
        && u16::try_from(height).is_ok()
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// The platform-independent state used by UIKit and native tests.
#[derive(Debug)]
pub struct Host {
    display: Display,
    app: Option<Box<Showcase>>,
    renderer: Option<Rgba>,
}

impl Default for Host {
    fn default() -> Self {
        Self::new()
    }
}

impl Host {
    /// A host before UIKit has supplied a nonempty view.
    #[must_use]
    pub fn new() -> Self {
        Self {
            display: Display::default(),
            app: None,
            renderer: None,
        }
    }

    /// The last accepted physical-pixel display.
    #[must_use]
    pub const fn display(&self) -> Display {
        self.display
    }

    /// Applies a display and returns whether it changed. Invalid sizes are ignored.
    pub fn set_display(&mut self, display: Display) -> bool {
        if !valid_size(display.width, display.height) || self.display == display {
            return false;
        }
        let resized = self.display.width != display.width || self.display.height != display.height;
        if resized {
            let Some(renderer) = sumie::new(display.width, display.height) else {
                return false;
            };
            self.renderer = Some(renderer);
        }
        let app = self
            .app
            .get_or_insert_with(|| Box::new(Showcase::new(display.width, display.height)));
        if resized || self.display.scale() != display.scale() {
            app.resized(display.width, display.height, display.scale());
        }
        let insets = Insets {
            top: display.inset_top,
            right: display.inset_right,
            bottom: display.inset_bottom.max(display.keyboard),
            left: display.inset_left,
        };
        app.screen(
            display
                .screen()
                .with_form_factor(FormFactor::Phone)
                .with_system_insets(insets)
                .with_insets_mode(InsetsMode::Respect),
        );
        app.redraw_all();
        self.display = display;
        true
    }

    /// Feeds an iOS touch phase and coordinates in physical pixels.
    pub fn touch(&mut self, phase: u8, x: f32, y: f32) {
        if let (Some(app), Some(pointer)) = (self.app.as_mut(), ios::pointer(phase, x, y)) {
            app.pointer(pointer);
        }
    }

    /// Inserts committed keyboard text.
    pub fn text(&mut self, text: &str) {
        if let Some(app) = &mut self.app {
            app.text(text);
        }
    }

    /// Deletes the character before the insertion point.
    pub fn backspace(&mut self) {
        if let (Some(app), Some(edit)) = (&mut self.app, ios::edit("\u{7f}", false)) {
            app.edit(edit);
        }
    }

    /// Reconcile the focused editor with UIKit's observed first-responder state.
    /// A refused responder transition is retried when the host next calls this.
    #[must_use]
    pub fn keyboard_change(&self, first_responder: bool) -> KeyboardChange {
        match (
            self.app.as_ref().is_some_and(|app| app.wants_text()),
            first_responder,
        ) {
            (true, false) => KeyboardChange::Show,
            (false, true) => KeyboardChange::Hide,
            _ => KeyboardChange::None,
        }
    }

    /// Whether the focused editor's current virtual document has any text.
    #[must_use]
    pub fn has_text(&self) -> bool {
        self.app
            .as_ref()
            .and_then(|app| editor::Snapshot::capture(app.as_ref()))
            .is_some_and(|snapshot| !snapshot.document().is_empty())
    }

    /// Ticks and paints; returns true when the framebuffer was updated.
    pub fn frame(&mut self, dt: u32) -> bool {
        let (Some(app), Some(renderer)) = (&mut self.app, &mut self.renderer) else {
            return false;
        };
        app.tick(dt);
        matches!(app.frame(renderer), Ok(Some(_)))
    }

    /// Premultiplied 0xAARRGGBB pixels, valid until the next mutation of the host.
    #[must_use]
    pub fn pixels(&self) -> &[u32] {
        self.renderer
            .as_ref()
            .map_or(&[], |r| r.framebuffer().pixels())
    }
}

// The C ABI is used on UIKit's main thread only. UIKit owns the handle and does
// not keep the framebuffer pointer across a host call.
mod ffi {
    use super::*;
    use std::{
        ffi::{CStr, c_char},
        ptr,
    };

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn fusuma_ios_new() -> *mut Host {
        Box::into_raw(Box::new(Host::new()))
    }

    #[unsafe(no_mangle)]
    pub(super) unsafe extern "C" fn fusuma_ios_free(host: *mut Host) {
        if !host.is_null() {
            drop(unsafe { Box::from_raw(host) });
        }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn fusuma_ios_display(
        host: *mut Host,
        width: f32,
        height: f32,
        scale: f32,
        top: f32,
        right: f32,
        bottom: f32,
        left: f32,
        keyboard: f32,
    ) {
        let Some(host) = (unsafe { host.as_mut() }) else {
            return;
        };
        let mut d = ios::display(width, height, scale, 0, 0);
        let px = |v: f32| fusuma_platform_mobile::pixel(v * scale).max(0) as u32;
        d.inset_top = px(top);
        d.inset_right = px(right);
        d.inset_bottom = px(bottom);
        d.inset_left = px(left);
        d.keyboard = px(keyboard);
        host.set_display(d);
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn fusuma_ios_touch(host: *mut Host, phase: u8, x: f32, y: f32) {
        if let Some(host) = unsafe { host.as_mut() } {
            host.touch(phase, x, y);
        }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn fusuma_ios_text(host: *mut Host, text: *const c_char) {
        if let Some(host) = unsafe { host.as_mut() }
            && !text.is_null()
            && let Ok(text) = unsafe { CStr::from_ptr(text) }.to_str()
        {
            host.text(text);
        }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn fusuma_ios_backspace(host: *mut Host) {
        if let Some(host) = unsafe { host.as_mut() } {
            host.backspace();
        }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn fusuma_ios_keyboard(host: *mut Host, first_responder: bool) -> u8 {
        let Some(host) = (unsafe { host.as_mut() }) else {
            return 0;
        };
        match host.keyboard_change(first_responder) {
            KeyboardChange::None => 0,
            KeyboardChange::Show => 1,
            KeyboardChange::Hide => 2,
        }
    }

    #[unsafe(no_mangle)]
    pub(super) unsafe extern "C" fn fusuma_ios_has_text(host: *const Host) -> bool {
        unsafe { host.as_ref() }.is_some_and(Host::has_text)
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn fusuma_ios_frame(host: *mut Host, dt: u32) -> bool {
        unsafe { host.as_mut() }.is_some_and(|host| host.frame(dt))
    }

    #[unsafe(no_mangle)]
    pub(super) unsafe extern "C" fn fusuma_ios_pixels(
        host: *const Host,
        width: u32,
        height: u32,
    ) -> *const u32 {
        let Some(host) = (unsafe { host.as_ref() }) else {
            return ptr::null();
        };
        let display = host.display();
        if display.width != width || display.height != height || host.pixels().is_empty() {
            return ptr::null();
        }
        host.pixels().as_ptr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma_gallery::Page;

    #[test]
    fn regression_size_boundaries_and_single_axis_resize() {
        assert!(!valid_size(0, 10));
        assert!(!valid_size(10, 0));
        assert!(valid_size(65_535, 1));
        assert!(valid_size(1, 65_535));
        assert!(!valid_size(65_536, 1));
        assert!(!valid_size(1, 65_536));
        assert!(valid_size(4096, 4096));
        assert!(!valid_size(4097, 4096));
        let mut host = Host::new();
        let mut display = ios::display(200.0, 300.0, 1.0, 0, 0);
        assert!(host.set_display(display));
        assert!(host.frame(0));
        display.width = 201;
        assert!(host.set_display(display));
        assert_eq!(host.pixels().len(), 201 * 300);
        assert!(host.frame(0));
        display.height = 301;
        assert!(host.set_display(display));
        assert_eq!(host.pixels().len(), 201 * 301);
        assert!(host.frame(0));
    }

    #[test]
    fn regression_ffi_allocates_and_releases_a_host() {
        let host = super::ffi::fusuma_ios_new();
        assert!(!host.is_null());
        assert!(!unsafe { super::ffi::fusuma_ios_has_text(std::ptr::null()) });
        assert!(!unsafe { super::ffi::fusuma_ios_has_text(host) });
        assert!(unsafe { super::ffi::fusuma_ios_pixels(host, 10, 10) }.is_null());
        let display = ios::display(10.0, 20.0, 1.0, 0, 0);
        assert!(unsafe { &mut *host }.set_display(display));
        assert!(!unsafe { super::ffi::fusuma_ios_pixels(host, 10, 20) }.is_null());
        assert!(unsafe { super::ffi::fusuma_ios_pixels(host, 11, 20) }.is_null());
        assert!(unsafe { super::ffi::fusuma_ios_pixels(host, 10, 21) }.is_null());
        assert!(unsafe { super::ffi::fusuma_ios_pixels(std::ptr::null(), 10, 20) }.is_null());
        unsafe { super::ffi::fusuma_ios_free(host) };
    }

    #[test]
    fn regression_touch_text_keyboard_and_insets_reach_the_gallery() {
        let mut host = Host::new();
        assert!(
            !host.has_text(),
            "no focused editor exists before display setup"
        );
        let mut display = ios::display(1024.0, 1000.0, 1.0, 0, 0);
        display.inset_top = 30;
        display.inset_bottom = 20;
        assert!(host.set_display(display));
        let app = host.app.as_mut().unwrap();
        assert_eq!(app.device().safe_bounds().y, 30);
        assert_eq!(app.device().scale(), 100);
        app.set_page(Page::Text);
        assert!(host.frame(0));
        let app = host.app.as_ref().unwrap();
        let field = app.widgets().field.unwrap();
        let rect = app.rect_of(field).unwrap();
        let x = (rect.x + (rect.w / 2) as i32) as f32;
        let y = (rect.y + (rect.h / 2) as i32) as f32;
        host.touch(ios::PHASE_BEGAN, x, y);
        host.touch(ios::PHASE_ENDED, x, y);
        assert_eq!(host.keyboard_change(false), KeyboardChange::Show);
        // If UIKit refuses to become first responder, the request is not lost.
        assert_eq!(host.keyboard_change(false), KeyboardChange::Show);
        assert_eq!(host.keyboard_change(true), KeyboardChange::None);
        host.text("XYZ");
        assert!(
            host.has_text(),
            "UIKit must see the focused virtual document"
        );
        let text = host
            .app
            .as_ref()
            .unwrap()
            .tree()
            .text(field)
            .unwrap()
            .to_owned();
        assert!(text.contains("XYZ"), "{text}");
        host.backspace();
        let text = host.app.as_ref().unwrap().tree().text(field).unwrap();
        assert!(!text.contains("XYZ"));
        let snapshot = editor::Snapshot::capture(host.app.as_ref().unwrap().as_ref()).unwrap();
        let end = snapshot.document().encode_utf16().count();
        assert!(snapshot.replace(host.app.as_mut().unwrap().as_mut(), 0..end, ""));
        assert!(!host.has_text(), "the focused empty document has no text");
        display.keyboard = 300;
        assert!(host.set_display(display));
        assert_eq!(host.app.as_ref().unwrap().device().safe_bounds().h, 670);
        display.scale_percent = 200;
        assert!(host.set_display(display));
        assert_eq!(host.app.as_ref().unwrap().device().scale(), 200);
        host.app.as_mut().unwrap().set_page(Page::Buttons);
        assert!(
            !host.has_text(),
            "a previously focused editor must not leak"
        );
        assert_eq!(host.keyboard_change(true), KeyboardChange::Hide);
        // If UIKit refuses to resign, keep requesting the transition.
        assert_eq!(host.keyboard_change(true), KeyboardChange::Hide);
        assert_eq!(host.keyboard_change(false), KeyboardChange::None);
    }
}
