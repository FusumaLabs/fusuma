//! Consumer imports are through `fusuma`, not internal crates.
#![allow(clippy::unwrap_used)]

use fusuma::orientation::{Action, Axis, Basis, Hit};
use fusuma::orientation_widget::{OrbitButton, OrientationBox, Parts, Snapshot, Source};

struct Host;
impl Source for Host {
    fn snapshot(&self, _: u16, _: u16) -> Option<Snapshot> {
        None
    }
    fn action(&self, _: u16, _: Action) {}
}
static HOST: Host = Host;
static ORIENTATION: OrientationBox = OrientationBox::new(&HOST);
static BUTTON: OrbitButton = OrbitButton::new(&HOST);

#[test]
fn public_import_exposes_all_signed_axes_home_and_optional_zoom() {
    let _widgets = (&ORIENTATION, &BUTTON);
    let snapshot = Snapshot {
        basis: Basis {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
            back: [0.0, -1.0, 0.0],
        },
        axes: 0x3f,
        zoom: true,
    };
    let parts = Parts::new(1, 1, 130, snapshot).unwrap();
    let targets: Vec<_> = parts.as_slice().iter().map(|p| p.target()).collect();
    assert_eq!(targets.first(), Some(&Hit::Body));
    for axis in Axis::ALL {
        assert!(targets.contains(&Hit::Axis(axis)));
    }
    assert_eq!(targets.last(), Some(&Hit::Home));
    assert_eq!(parts.buttons().as_slice().len(), 6);
    let without_zoom = Parts::new(
        1,
        2,
        130,
        Snapshot {
            zoom: false,
            ..snapshot
        },
    )
    .unwrap();
    assert_eq!(without_zoom.buttons().as_slice().len(), 4);
    assert_eq!(
        Parts::area_for(260, true).h,
        2 * Parts::area_for(130, true).h
    );
}
