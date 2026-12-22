//! UIKit bridge: borrowed strings are valid only during the synchronous visitor call.
use crate::Host;
use fusuma::{App, Assist, Assisted, NodeId, Role, render::Rect};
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

// Semantics is pre-order with explicit depth. Only scroll areas clip descendants;
// other groups may paint children outside their own rect. The screen clips all nodes.
struct Viewports {
    screen: Rect,
    ancestors: Vec<(usize, Rect)>,
}

impl Viewports {
    fn new(screen: Rect) -> Self {
        Self {
            screen,
            ancestors: Vec::new(),
        }
    }

    fn visible(&mut self, depth: usize, role: Role, rect: Rect) -> Rect {
        while self.ancestors.last().is_some_and(|(d, _)| *d >= depth) {
            self.ancestors.pop();
        }
        let clip = self.ancestors.last().map_or(self.screen, |(_, r)| *r);
        let visible = rect.intersect(&clip);
        if role == Role::ScrollArea {
            self.ancestors.push((depth, visible));
        }
        visible
    }
}

fn permits_action(role: Role, disabled: bool, visible: Rect, action: u8) -> bool {
    !disabled
        && !visible.is_empty()
        && self::role(role) != 0
        && (action <= 1 || (matches!(action, 2 | 3) && role == Role::Slider))
}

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
    let bounds = Rect::new(0, 0, host.display.width, host.display.height);
    let mut viewports = Viewports::new(bounds);
    app.semantics(&mut |s| {
        let kind = role(s.role);
        let rect = viewports.visible(s.depth, s.role, s.rect);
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
        let slider_value = if s.role == Role::Slider {
            s.value.map(|v| format!("{}.{:01}%", v / 10, v.abs() % 10))
        } else {
            None
        };
        let value = if s.role == Role::TextField {
            s.name
        } else if s.checked == Some(true) {
            "On"
        } else if s.checked == Some(false) {
            "Off"
        } else {
            slider_value.as_deref().unwrap_or("")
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
    let Some(host) = (unsafe { host.as_mut() }) else {
        return false;
    };
    let Some(app) = host.app.as_mut() else {
        return false;
    };
    let id = NodeId::from_raw(id);
    let mut viewports = Viewports::new(Rect::new(0, 0, host.display.width, host.display.height));
    let mut allowed = false;
    app.semantics(&mut |s| {
        let rect = viewports.visible(s.depth, s.role, s.rect);
        if s.id == id {
            allowed = permits_action(s.role, s.disabled, rect, action);
        }
    });
    if !allowed {
        return false;
    }
    let request = match action {
        0 => Assist::Click(id),
        1 => Assist::Focus(id),
        2 => Assist::Step(id, 1),
        3 => Assist::Step(id, -1),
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
    fn nested_scroll_viewports_clip_and_pop_at_sibling_depth() {
        let mut v = Viewports::new(Rect::new(0, 0, 100, 100));
        assert_eq!(
            v.visible(0, Role::Group, Rect::new(0, 0, 100, 100)),
            Rect::new(0, 0, 100, 100)
        );
        assert_eq!(
            v.visible(1, Role::ScrollArea, Rect::new(10, 10, 60, 60)),
            Rect::new(10, 10, 60, 60)
        );
        assert_eq!(
            v.visible(2, Role::ScrollArea, Rect::new(50, 20, 40, 30)),
            Rect::new(50, 20, 20, 30)
        );
        assert_eq!(
            v.visible(3, Role::Button, Rect::new(40, 10, 50, 50)),
            Rect::new(50, 20, 20, 30)
        );
        assert!(
            v.visible(3, Role::Button, Rect::new(75, 20, 10, 10))
                .is_empty()
        );
        assert_eq!(
            v.visible(2, Role::Button, Rect::new(0, 20, 20, 20)),
            Rect::new(10, 20, 10, 20)
        );
        assert_eq!(
            v.visible(1, Role::Button, Rect::new(0, 20, 20, 20)),
            Rect::new(0, 20, 20, 20)
        );
    }

    #[test]
    fn ordinary_group_does_not_clip_children_and_screen_does() {
        let mut v = Viewports::new(Rect::new(0, 0, 100, 100));
        v.visible(0, Role::Group, Rect::new(40, 40, 5, 5));
        assert_eq!(
            v.visible(1, Role::Button, Rect::new(90, 90, 30, 30)),
            Rect::new(90, 90, 10, 10)
        );
        assert!(
            v.visible(1, Role::Button, Rect::new(110, 110, 10, 10))
                .is_empty()
        );
    }

    #[test]
    fn actions_refuse_disabled_offscreen_and_non_slider_adjustment() {
        let visible = Rect::new(1, 2, 10, 10);
        let empty = Rect::new(1, 2, 0, 0);
        assert!(permits_action(Role::Button, false, visible, 0));
        assert!(!permits_action(Role::Button, true, visible, 0));
        assert!(!permits_action(Role::Button, false, empty, 1));
        assert!(!permits_action(Role::Group, false, visible, 1));
        assert!(!permits_action(Role::Button, false, visible, 2));
        assert!(permits_action(Role::Slider, false, visible, 2));
        assert!(permits_action(Role::Slider, false, visible, 3));
        assert!(!permits_action(Role::Slider, false, visible, 4));
    }

    #[test]
    fn interactive_roles_are_distinct_and_containers_are_not_exposed() {
        assert_ne!(role(Role::Button), role(Role::TextField));
        assert_ne!(role(Role::Heading), 0);
        assert_eq!(role(Role::Group), 0);
    }
}
