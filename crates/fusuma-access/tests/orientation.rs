#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Accessible orientation targets use real Button roles and route AccessKit clicks to the host.
use std::sync::Mutex;

use accesskit::{Action as AkAction, ActionRequest, Role, TreeId};
use fusuma_access::{Outcome, ak_id, perform, tree_update};
use fusuma_render::Point;
use fusuma_render::Rect;
use fusuma_ui::orientation::{Action, Axis, Basis, Hit};
use fusuma_ui::orientation_widget::{OrbitButton, OrientationBox, Parts, Snapshot, Source};
use fusuma_ui::{Key, Length, Pin, Pointer, Style, Theme, Tree};

static ACTIONS: Mutex<Vec<Action>> = Mutex::new(Vec::new());
struct Host;
static HOST: Host = Host;
static WIDGET: OrientationBox = OrientationBox::new(&HOST);
static BUTTON: OrbitButton = OrbitButton::new(&HOST);
const CAMERA: Snapshot = Snapshot {
    basis: Basis {
        right: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
        back: [1.0, 0.0, 0.0],
    },
    axes: 0x3f,
    zoom: true,
};
impl Source for Host {
    fn snapshot(&self, id: u16, revision: u16) -> Option<Snapshot> {
        (id == 1 && revision == 1).then_some(CAMERA)
    }
    fn action(&self, _: u16, action: Action) {
        ACTIONS.lock().unwrap().push(action);
    }
}

#[test]
fn all_axes_home_orbit_and_zoom_are_accesskit_buttons_with_working_clicks() {
    ACTIONS.lock().unwrap().clear();
    let mut tree = Tree::<24>::new();
    let root = tree.column(None, Style::new()).unwrap();
    let parts = Parts::new(1, 1, 130, CAMERA).unwrap();
    let mut nodes = Vec::new();
    for p in parts.as_slice() {
        let r = p.bounds();
        let style = Style::new()
            .width(Length::Fixed(r.w))
            .height(Length::Fixed(r.h))
            .pin(Pin::TopLeft, r.x as i16, r.y as i16);
        let node = tree.custom(Some(root), &WIDGET, *p, style).unwrap();
        if p.target() != Hit::Body {
            nodes.push(node);
        }
    }
    for p in parts.buttons().as_slice() {
        let r = p.bounds;
        let style = Style::new()
            .width(Length::Fixed(r.w))
            .height(Length::Fixed(r.h))
            .pin(Pin::TopLeft, r.x as i16, r.y as i16);
        nodes.push(tree.custom(Some(root), &BUTTON, p.props, style).unwrap());
    }
    let screen = sumie::new(400, 800).unwrap();
    tree.update(&screen, &Theme::DARK, Rect::new(0, 0, 400, 800));
    // +X and -X project to the same point. Tree::pointer resolves the
    // front axis; this does not assert how macOS resolves coincident semantic bounds.
    let front = tree.rect(nodes[0]).unwrap();
    let back = tree.rect(nodes[3]).unwrap();
    let centre = |r: Rect| Point::new(r.x + (r.w / 2) as i32, r.y + (r.h / 2) as i32);
    assert_eq!(centre(front), centre(back));
    tree.pointer(Pointer::Down(centre(back)));
    tree.pointer(Pointer::Up(centre(back)));
    assert_eq!(&*ACTIONS.lock().unwrap(), &[Action::Select(Axis::PosX)]);
    ACTIONS.lock().unwrap().clear();
    // Keyboard focus order remains stable and can activate each named child.
    assert!(tree.focus(nodes[0]));
    tree.key(Key::Activate);
    for _ in 0..3 {
        tree.key(Key::Next);
    }
    assert_eq!(tree.focused(), Some(nodes[3]));
    tree.key(Key::Activate);
    assert_eq!(
        &*ACTIONS.lock().unwrap(),
        &[Action::Select(Axis::PosX), Action::Select(Axis::NegX)]
    );
    ACTIONS.lock().unwrap().clear();
    let update = tree_update(&tree, "Viewport");
    let labels = [
        "View positive X",
        "View positive Y",
        "View positive Z",
        "View negative X",
        "View negative Y",
        "View negative Z",
        "Home view",
        "Orbit camera left",
        "Orbit camera right",
        "Tilt camera up",
        "Tilt camera down",
        "Zoom out",
        "Zoom in",
    ];
    for (node, label) in nodes.iter().zip(labels) {
        let ak = update
            .nodes
            .iter()
            .find(|(id, _)| *id == ak_id(*node))
            .unwrap();
        assert_eq!(ak.1.role(), Role::Button);
        assert_eq!(ak.1.label(), Some(label));
        assert!(ak.1.supports_action(AkAction::Click));
        assert!(ak.1.supports_action(AkAction::Focus));
        let request = ActionRequest {
            action: AkAction::Click,
            target_tree: TreeId::ROOT,
            target_node: ak_id(*node),
            data: None,
        };
        assert_eq!(perform(&mut tree, &request), Outcome::Done);
    }
    assert_eq!(
        &*ACTIONS.lock().unwrap(),
        &[
            Action::Select(Axis::PosX),
            Action::Select(Axis::PosY),
            Action::Select(Axis::PosZ),
            Action::Select(Axis::NegX),
            Action::Select(Axis::NegY),
            Action::Select(Axis::NegZ),
            Action::Home,
            Action::Drag { dx: -5, dy: 0 },
            Action::Drag { dx: 5, dy: 0 },
            Action::Drag { dx: 0, dy: -5 },
            Action::Drag { dx: 0, dy: 5 },
            Action::ZoomOut,
            Action::ZoomIn,
        ]
    );
}

#[test]
fn embedded_zoom_buttons_are_named_focusable_and_clickable() {
    struct EmbeddedHost;
    static HOST: EmbeddedHost = EmbeddedHost;
    static BUTTON: OrbitButton = OrbitButton::new(&HOST);
    static ACTIONS: Mutex<Vec<Action>> = Mutex::new(Vec::new());
    impl Source for EmbeddedHost {
        fn snapshot(&self, _: u16, _: u16) -> Option<Snapshot> {
            Some(CAMERA)
        }
        fn action(&self, _: u16, action: Action) {
            ACTIONS.lock().unwrap().push(action);
        }
    }
    for scale in [1u16, 2] {
        ACTIONS.lock().unwrap().clear();
        let size = 130 * scale;
        let mut tree = Tree::<8>::new();
        let root = tree.column(None, Style::new()).unwrap();
        let parts = Parts::new(1, 1, size, CAMERA).unwrap();
        let mut nodes = Vec::new();
        for part in parts.embedded_zoom().as_slice() {
            let r = part.bounds;
            let style = Style::new()
                .width(Length::Fixed(r.w))
                .height(Length::Fixed(r.h))
                .pin(Pin::TopLeft, r.x as i16, r.y as i16);
            nodes.push(tree.custom(Some(root), &BUTTON, part.props, style).unwrap());
        }
        let screen = sumie::new(u32::from(size), u32::from(size)).unwrap();
        tree.update(
            &screen,
            &Theme::DARK,
            Rect::new(0, 0, u32::from(size), u32::from(size)),
        );
        let update = tree_update(&tree, "Viewport");
        for (i, node) in nodes.iter().enumerate() {
            let ak = update
                .nodes
                .iter()
                .find(|(id, _)| *id == ak_id(*node))
                .unwrap();
            assert_eq!(ak.1.role(), Role::Button);
            assert_eq!(
                ak.1.label(),
                Some(if i == 0 { "Zoom out" } else { "Zoom in" })
            );
            assert!(ak.1.supports_action(AkAction::Focus));
            assert!(ak.1.supports_action(AkAction::Click));
            let request = ActionRequest {
                action: AkAction::Click,
                target_tree: TreeId::ROOT,
                target_node: ak_id(*node),
                data: None,
            };
            assert_eq!(perform(&mut tree, &request), Outcome::Done);
        }
        assert_eq!(
            &*ACTIONS.lock().unwrap(),
            &[Action::ZoomOut, Action::ZoomIn]
        );
        let off = Parts::new(
            1,
            1,
            size,
            Snapshot {
                zoom: false,
                ..CAMERA
            },
        )
        .unwrap();
        assert!(off.embedded_zoom().as_slice().is_empty());
    }
}
