//! Main-thread-only UIKit bridge for guarded UTF-16 snapshots.
use crate::{
    Host,
    editor::{Snapshot, byte_to_utf16, utf16_to_byte},
};
use fusuma::{
    App,
    render::{Point, Rect},
};
use std::{
    ffi::{CStr, c_char},
    ops::Range,
};

// Snapshot pointers are owned by UIKit. They never borrow from Host.
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document(host: *const Host) -> *mut Snapshot {
    let Some(app) = (unsafe { host.as_ref() }).and_then(|h| h.app.as_ref()) else {
        return std::ptr::null_mut();
    };
    Snapshot::capture(app.as_ref()).map_or(std::ptr::null_mut(), |s| Box::into_raw(Box::new(s)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_free(doc: *mut Snapshot) {
    if !doc.is_null() {
        drop(unsafe { Box::from_raw(doc) });
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_matches(host: *const Host, doc: *const Snapshot) -> bool {
    let Some(doc) = (unsafe { doc.as_ref() }) else {
        return false;
    };
    (unsafe { host.as_ref() })
        .and_then(|h| h.app.as_ref())
        .and_then(|a| Snapshot::capture(a.as_ref()))
        .as_ref()
        == Some(doc)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_bytes(
    doc: *const Snapshot,
    length: *mut usize,
) -> *const u8 {
    let (Some(doc), Some(length)) = (unsafe { doc.as_ref() }, unsafe { length.as_mut() }) else {
        return std::ptr::null();
    };
    *length = doc.document().len();
    doc.document().as_ptr()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_selection(
    doc: *const Snapshot,
    active: *mut usize,
    fixed: *mut usize,
) -> bool {
    let (Some(doc), Some(active), Some(fixed)) = (
        unsafe { doc.as_ref() },
        unsafe { active.as_mut() },
        unsafe { fixed.as_mut() },
    ) else {
        return false;
    };
    let Some((a, b)) = doc.selection() else {
        return false;
    };
    *active = a;
    *fixed = b;
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_marked(
    doc: *const Snapshot,
    start: *mut usize,
    end: *mut usize,
) -> bool {
    let (Some(doc), Some(start), Some(end)) =
        (unsafe { doc.as_ref() }, unsafe { start.as_mut() }, unsafe {
            end.as_mut()
        })
    else {
        return false;
    };
    let Some(range) = doc.marked_range() else {
        return false;
    };
    *start = range.start;
    *end = range.end;
    true
}
unsafe fn utf8(text: *const c_char) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // The string is used synchronously for the caller's lifetime and never stored.
    unsafe { CStr::from_ptr(text) }
        .to_str()
        .ok()
        .map(str::to_owned)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_select(
    host: *mut Host,
    doc: *const Snapshot,
    active: usize,
    fixed: usize,
) -> bool {
    let (Some(host), Some(doc)) = (unsafe { host.as_mut() }, unsafe { doc.as_ref() }) else {
        return false;
    };
    host.app
        .as_mut()
        .is_some_and(|app| doc.select(app.as_mut(), active, fixed))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_replace(
    host: *mut Host,
    doc: *const Snapshot,
    start: usize,
    end: usize,
    text: *const c_char,
) -> bool {
    let (Some(host), Some(doc), Some(text)) =
        (unsafe { host.as_mut() }, unsafe { doc.as_ref() }, unsafe {
            utf8(text)
        })
    else {
        return false;
    };
    host.app
        .as_mut()
        .is_some_and(|app| doc.replace(app.as_mut(), start..end, &text))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_preedit(
    host: *mut Host,
    doc: *const Snapshot,
    text: *const c_char,
    active: usize,
    fixed: usize,
) -> bool {
    let (Some(host), Some(doc), Some(text)) =
        (unsafe { host.as_mut() }, unsafe { doc.as_ref() }, unsafe {
            utf8(text)
        })
    else {
        return false;
    };
    host.app
        .as_mut()
        .is_some_and(|app| doc.set_marked(app.as_mut(), &text, active, fixed))
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Geometry {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}
impl From<Rect> for Geometry {
    fn from(r: Rect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        }
    }
}
fn byte_range(doc: &Snapshot, start: usize, end: usize) -> Option<Range<usize>> {
    let start = utf16_to_byte(doc.document(), start)?;
    let end = utf16_to_byte(doc.document(), end)?;
    (start <= end).then_some(start..end)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_caret(
    host: *const Host,
    doc: *const Snapshot,
    offset: usize,
    out: *mut Geometry,
) -> bool {
    let (Some(host), Some(doc), Some(out)) =
        (unsafe { host.as_ref() }, unsafe { doc.as_ref() }, unsafe {
            out.as_mut()
        })
    else {
        return false;
    };
    let Some((app, renderer, byte)) = host
        .app
        .as_ref()
        .zip(host.renderer.as_ref())
        .and_then(|(a, r)| Some((a, r, utf16_to_byte(doc.document(), offset)?)))
    else {
        return false;
    };
    let Some(rect) = app.editor_caret(renderer, doc.guard(), byte) else {
        return false;
    };
    *out = rect.into();
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_rects(
    host: *const Host,
    doc: *const Snapshot,
    start: usize,
    end: usize,
    out: *mut Geometry,
    capacity: usize,
) -> isize {
    let (Some(host), Some(doc)) = (unsafe { host.as_ref() }, unsafe { doc.as_ref() }) else {
        return -1;
    };
    if out.is_null() || capacity < 4 {
        return -1;
    }
    let Some((app, renderer, range)) = host
        .app
        .as_ref()
        .zip(host.renderer.as_ref())
        .and_then(|(a, r)| Some((a, r, byte_range(doc, start, end)?)))
    else {
        return -1;
    };
    let mut rects = [Rect::new(0, 0, 0, 0); 4];
    let Some(count) = app.editor_range_rects(renderer, doc.guard(), range, &mut rects) else {
        return -1;
    };
    if count > rects.len() {
        return -1;
    }
    for (i, rect) in rects.iter().take(count).enumerate() {
        unsafe { out.add(i).write((*rect).into()) };
    }
    count as isize
}
#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_document_hit(
    host: *const Host,
    doc: *const Snapshot,
    x: i32,
    y: i32,
    out: *mut usize,
) -> bool {
    let (Some(host), Some(doc), Some(out)) =
        (unsafe { host.as_ref() }, unsafe { doc.as_ref() }, unsafe {
            out.as_mut()
        })
    else {
        return false;
    };
    let Some((app, renderer)) = host.app.as_ref().zip(host.renderer.as_ref()) else {
        return false;
    };
    let Some(byte) = app.editor_hit_test(renderer, doc.guard(), Point::new(x, y)) else {
        return false;
    };
    let Some(offset) = byte_to_utf16(doc.document(), byte) else {
        return false;
    };
    *out = offset;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusuma::{EditorState, Key, NodeId, Pointer, render::Renderer};

    struct Fake;
    impl App for Fake {
        fn pointer(&mut self, _: Pointer) {}
        fn key(&mut self, _: Key) {}
        fn tick(&mut self, _: u32) -> bool {
            false
        }
        fn frame<R: Renderer>(&mut self, _: &mut R) -> Result<Option<Rect>, R::Error> {
            Ok(None)
        }
        fn editor_state(&self) -> Option<EditorState<'_>> {
            Some(EditorState {
                owner: NodeId::from_raw(1),
                epoch: 1,
                generation: 1,
                text: "A😀xyZ",
                cursor: 5,
                anchor: 7,
                preedit: "文",
                preedit_selection: (3, 3),
                preedit_rects: None,
                caret: None,
            })
        }
    }

    #[test]
    fn byte_ranges_preserve_surrogates_and_virtual_replacement() {
        let doc = Snapshot::capture(&Fake).expect("valid document");
        assert_eq!(doc.document(), "A😀文Z");
        assert_eq!(byte_range(&doc, 1, 3), Some(1..5));
        assert_eq!(byte_range(&doc, 2, 3), None);
        assert_eq!(byte_range(&doc, 4, 3), None);
        assert_eq!(byte_range(&doc, 4, 6), None);
    }

    #[test]
    fn snapshot_ffi_exposes_virtual_utf16_selection_and_marked_range() {
        let doc = Box::into_raw(Box::new(Snapshot::capture(&Fake).expect("valid document")));
        let (mut active, mut fixed) = (0, 0);
        let (mut start, mut end) = (0, 0);
        let mut bytes = 0;
        unsafe {
            assert!(fusuma_ios_document_selection(doc, &mut active, &mut fixed));
            assert_eq!((active, fixed), (4, 4));
            assert!(fusuma_ios_document_marked(doc, &mut start, &mut end));
            assert_eq!((start, end), (3, 4));
            let ptr = fusuma_ios_document_bytes(doc, &mut bytes);
            assert_eq!(std::slice::from_raw_parts(ptr, bytes), "A😀文Z".as_bytes());
            let mut host = Host::new();
            assert!(!fusuma_ios_document_matches(&host, doc));
            assert!(!fusuma_ios_document_select(&mut host, doc, 0, 0));
            fusuma_ios_document_free(doc);
        }
    }

    #[test]
    fn null_handles_do_not_expose_or_edit_a_document() {
        unsafe {
            assert!(fusuma_ios_document(std::ptr::null()).is_null());
            assert!(!fusuma_ios_document_matches(
                std::ptr::null(),
                std::ptr::null()
            ));
            assert!(!fusuma_ios_document_select(
                std::ptr::null_mut(),
                std::ptr::null(),
                0,
                0
            ));
            assert!(!fusuma_ios_document_replace(
                std::ptr::null_mut(),
                std::ptr::null(),
                0,
                0,
                std::ptr::null()
            ));
            assert!(!fusuma_ios_document_caret(
                std::ptr::null(),
                std::ptr::null(),
                0,
                std::ptr::null_mut()
            ));
            assert_eq!(
                fusuma_ios_document_rects(
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    0,
                    std::ptr::null_mut(),
                    0
                ),
                -1
            );
        }
    }
}
