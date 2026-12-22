//! UIKit bridge: borrowed strings are valid only during the synchronous visitor call.
use crate::Host;
use fusuma::{App, Assist, Assisted, NodeId, Role};
use std::ffi::c_void;

#[repr(C)]
struct Item {
    id: u32,
    role: u32,
    flags: u32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    label: *const u8,
    label_len: usize,
    value: *const u8,
    value_len: usize,
}

type Visitor = unsafe extern "C" fn(*mut c_void, *const Item);

fn role(role: Role) -> u32 {
    match role {
        Role::Button => 1,
        Role::Checkbox | Role::Radio | Role::Switch => 2,
        Role::Tab => 3,
        Role::TextField => 4,
        Role::Heading => 5,
        Role::Slider => 6,
        Role::Image => 7,
        Role::Label | Role::Paragraph | Role::Toast | Role::ListItem | Role::TreeItem => 8,
        _ => 0,
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_accessibility_visit(
    host: *const Host,
    context: *mut c_void,
    visit: Option<Visitor>,
) {
    let (Some(host), Some(visit)) = (unsafe { host.as_ref() }, visit) else {
        return;
    };
    let Some(app) = &host.app else { return };
    let bounds = fusuma::render::Rect::new(0, 0, host.display.width, host.display.height);
    app.semantics(&mut |s| {
        let kind = role(s.role);
        let rect = s.rect.intersect(&bounds);
        if kind == 0 || rect.w == 0 || rect.h == 0 {
            return;
        }
        let label = if !s.accessible_label.is_empty() {
            s.accessible_label
        } else if s.role == Role::TextField {
            s.hint
        } else {
            s.name
        };
        let value = if s.role == Role::TextField {
            s.name
        } else if s.checked == Some(true) {
            "On"
        } else if s.checked == Some(false) {
            "Off"
        } else {
            ""
        };
        let flags = u32::from(s.disabled)
            | (u32::from(s.focused) << 1)
            | (u32::from(s.selected.unwrap_or(false)) << 2);
        let item = Item {
            id: s.id.to_raw(),
            role: kind,
            flags,
            x: rect.x,
            y: rect.y,
            width: rect.w,
            height: rect.h,
            label: label.as_ptr(),
            label_len: label.len(),
            value: value.as_ptr(),
            value_len: value.len(),
        };
        unsafe { visit(context, &item) };
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fusuma_ios_accessibility_action(host: *mut Host, id: u32, action: u8) -> bool {
    let Some(app) = (unsafe { host.as_mut() }).and_then(|host| host.app.as_mut()) else {
        return false;
    };
    let id = NodeId::from_raw(id);
    let request = match action {
        0 => Assist::Click(id),
        1 => Assist::Focus(id),
        _ => return false,
    };
    app.assist(request) == Assisted::Done
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_missing_host_unknown_action_and_uninitialised_app() {
        assert!(!unsafe { fusuma_ios_accessibility_action(std::ptr::null_mut(), 0, 0) });
        let mut host = Host::new();
        assert!(!unsafe { fusuma_ios_accessibility_action(&mut host, 0, 1) });
        assert!(!unsafe { fusuma_ios_accessibility_action(&mut host, 0, 42) });
        unsafe { fusuma_ios_accessibility_visit(&host, std::ptr::null_mut(), None) };
    }
    unsafe extern "C" fn collect(context: *mut c_void, item: *const Item) {
        let items = unsafe { &mut *context.cast::<Vec<(u32, u32, String)>>() };
        let item = unsafe { &*item };
        let label = unsafe { std::slice::from_raw_parts(item.label, item.label_len) };
        items.push((
            item.id,
            item.role,
            String::from_utf8_lossy(label).into_owned(),
        ));
    }

    #[test]
    fn rendered_gallery_exposes_live_nodes_and_refuses_invented_handles() {
        let mut host = Host::new();
        let display = fusuma_platform_mobile::ios::display(390.0, 844.0, 1.0, 0, 0);
        assert!(host.set_display(display));
        assert!(host.frame(0));
        let mut items: Vec<(u32, u32, String)> = Vec::new();
        unsafe {
            fusuma_ios_accessibility_visit(&host, (&mut items as *mut Vec<_>).cast(), Some(collect))
        };
        assert!(
            items
                .iter()
                .any(|(_, role, label)| *role == 1 && !label.is_empty())
        );
        assert!(!unsafe { fusuma_ios_accessibility_action(&mut host, u32::MAX, 0) });
        assert!(!unsafe { fusuma_ios_accessibility_action(&mut host, u32::MAX, 1) });
    }

    #[test]
    fn interactive_roles_are_distinct_and_containers_are_not_exposed() {
        assert_ne!(role(Role::Button), role(Role::TextField));
        assert_ne!(role(Role::Heading), 0);
        assert_eq!(role(Role::Group), 0);
    }
}
