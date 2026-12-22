//! CPU backing surface for the confined Qt showcase, not a general mobile host.
use fusuma::render::Point;
use fusuma::sumie::{self, Rgba};
use fusuma::{App, Edit, FormFactor, Inputs, Pointer, Screen};
use fusuma_gallery::Showcase;
use std::ffi::{CStr, c_char};
use std::ptr;

const MAX_PIXELS: u64 = 16_777_216;

fn size(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= u16::MAX as u32
        && height <= u16::MAX as u32
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

struct Host {
    app: Option<Box<Showcase>>,
    renderer: Option<Rgba>,
    width: u32,
    height: u32,
    scale: u32,
    keyboard: bool,
}

impl Host {
    fn new() -> Self {
        Self {
            app: None,
            renderer: None,
            width: 0,
            height: 0,
            scale: 0,
            keyboard: false,
        }
    }
    fn display(&mut self, width: u32, height: u32, scale: u32) {
        if !size(width, height) || !(100..=100_000).contains(&scale) {
            return;
        }
        if (width, height, scale) == (self.width, self.height, self.scale) {
            return;
        }
        if (width, height) != (self.width, self.height) {
            let Some(renderer) = sumie::new(width, height) else {
                return;
            };
            self.renderer = Some(renderer);
        }
        let app = self
            .app
            .get_or_insert_with(|| Box::new(Showcase::new(width, height)));
        app.resized(width, height, scale);
        let mut screen = Screen::new(width, height)
            .with_form_factor(FormFactor::Phone)
            .with_inputs(Inputs::POINTER.with(Inputs::TOUCH).with(Inputs::KEYS));
        screen.scale_percent = scale;
        app.screen(screen);
        app.redraw_all();
        (self.width, self.height, self.scale) = (width, height, scale);
    }
}

// The Qt basic render loop calls these from the GUI thread only. The pixel
// pointer is borrowed until the next host mutation; Qt immediately deep-copies it.
#[unsafe(no_mangle)]
extern "C" fn fusuma_lomiri_new() -> *mut Host {
    Box::into_raw(Box::new(Host::new()))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_lomiri_free(host: *mut Host) {
    if !host.is_null() {
        drop(unsafe { Box::from_raw(host) });
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_lomiri_display(host: *mut Host, width: u32, height: u32, scale: u32) {
    if let Some(host) = unsafe { host.as_mut() } {
        host.display(width, height, scale);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_lomiri_touch(host: *mut Host, phase: u8, x: i32, y: i32) {
    let Some(app) = (unsafe { host.as_mut() }).and_then(|host| host.app.as_mut()) else {
        return;
    };
    let point = Point::new(x, y);
    match phase {
        0 => app.pointer(Pointer::Down(point)),
        1 => app.pointer(Pointer::Move(point)),
        3 => {
            app.pointer(Pointer::Up(point));
            app.pointer(Pointer::Leave);
        }
        4 => app.pointer(Pointer::Leave),
        _ => {}
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_lomiri_text(host: *mut Host, text: *const c_char) {
    if let Some(app) = (unsafe { host.as_mut() }).and_then(|host| host.app.as_mut())
        && !text.is_null()
        && let Ok(text) = unsafe { CStr::from_ptr(text) }.to_str()
    {
        app.text(text);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_lomiri_backspace(host: *mut Host) {
    if let Some(app) = (unsafe { host.as_mut() }).and_then(|host| host.app.as_mut()) {
        app.edit(Edit::Backspace);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_lomiri_keyboard(host: *mut Host) -> u8 {
    let Some(host) = (unsafe { host.as_mut() }) else {
        return 0;
    };
    let wanted = host.app.as_ref().is_some_and(|app| app.wants_text());
    if wanted == host.keyboard {
        return 0;
    }
    host.keyboard = wanted;
    if wanted { 1 } else { 2 }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_lomiri_frame(host: *mut Host, dt: u32) -> bool {
    let Some(host) = (unsafe { host.as_mut() }) else {
        return false;
    };
    let (Some(app), Some(renderer)) = (&mut host.app, &mut host.renderer) else {
        return false;
    };
    app.tick(dt);
    matches!(app.frame(renderer), Ok(Some(_)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_lomiri_pixels(
    host: *const Host,
    width: u32,
    height: u32,
) -> *const u32 {
    let Some(host) = (unsafe { host.as_ref() }) else {
        return ptr::null();
    };
    if (width, height) != (host.width, host.height) {
        return ptr::null();
    }
    host.renderer
        .as_ref()
        .map_or(ptr::null(), |r| r.framebuffer().pixels().as_ptr())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn size_and_null_handle_are_bounded() {
        assert!(!size(0, 1));
        assert!(!size(65536, 1));
        assert!(!size(4097, 4096));
        assert!(size(4096, 4096));
        unsafe {
            assert!(fusuma_lomiri_pixels(ptr::null(), 1, 1).is_null());
            assert!(!fusuma_lomiri_frame(ptr::null_mut(), 0));
        }
    }
    #[test]
    fn framebuffer_requires_matching_size() {
        let mut host = Host::new();
        host.display(120, 160, 100);
        assert!(unsafe { fusuma_lomiri_frame(&mut host, 0) });
        assert!(!unsafe { fusuma_lomiri_pixels(&host, 120, 160) }.is_null());
        assert!(unsafe { fusuma_lomiri_pixels(&host, 121, 160) }.is_null());
    }
}
