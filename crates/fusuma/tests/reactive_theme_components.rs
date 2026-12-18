#![allow(clippy::unwrap_used)]
//! Composed views follow theme changes even when their input values have not changed.

use core::sync::atomic::{AtomicUsize, Ordering};
use fusuma::{
    Children, Density, Env, Program, Runner, Task, Theme, Tone, column, lazy, otp_input, stat_card,
};
use fusuma_ui::{App, CellMeasure};

static LAZY_VISITS: AtomicUsize = AtomicUsize::new(0);
static MEMO_VISITS: AtomicUsize = AtomicUsize::new(0);
static HOST_VISITS: AtomicUsize = AtomicUsize::new(0);

#[test]
fn regression_host_sync_themed_revisits_only_after_theme_changes() {
    HOST_VISITS.store(0, Ordering::SeqCst);
    let mut tree = fusuma_ui::Tree::<32>::new();
    let mut host = fusuma::Host::<(), 8>::new();
    let view = lazy(&0, || {
        HOST_VISITS.fetch_add(1, Ordering::SeqCst);
        stat_card("Metric", "42", "+1", Tone::Success)
    });
    let theme = Theme::FUSUMA;
    host.sync_themed(&mut tree, None, &view, &theme).unwrap();
    host.sync_themed(&mut tree, None, &view, &theme).unwrap();
    assert_eq!(HOST_VISITS.load(Ordering::SeqCst), 1);
    host.sync_themed(&mut tree, None, &view, &theme.scaled(200))
        .unwrap();
    assert_eq!(HOST_VISITS.load(Ordering::SeqCst), 2);
    host.sync_themed(&mut tree, None, &view, &theme.scaled(200))
        .unwrap();
    assert_eq!(HOST_VISITS.load(Ordering::SeqCst), 2);
}

struct Probe;
impl fusuma::ViewMarker for Probe {}
impl fusuma::View<()> for Probe {
    fn build<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, (), N, K>,
        parent: Option<fusuma_ui::NodeId>,
    ) -> Result<fusuma_ui::NodeId, fusuma_ui::BuildError> {
        fusuma::text("Probe").build(cx, parent)
    }
    fn rebuild<const N: usize, const K: usize>(
        &self,
        cx: &mut fusuma::Cx<'_, (), N, K>,
        node: fusuma_ui::NodeId,
    ) {
        MEMO_VISITS.fetch_add(1, Ordering::SeqCst);
        fusuma::text("Probe").rebuild(cx, node);
    }
}
struct Cached;
impl Program for Cached {
    type State = ();
    type Msg = ();
    fn init() {}
    fn update(_: &mut (), _: ()) -> Task<()> {
        Task::none()
    }
    fn view<'a>(_: &'a (), _: &Env) -> impl Children<()> + 'a {
        (lazy(&0, || {
            LAZY_VISITS.fetch_add(1, Ordering::SeqCst);
            column((fusuma::memo(0, Probe),))
        }),)
    }
}

#[test]
fn regression_cached_subtrees_visit_once_on_theme_change_only() {
    LAZY_VISITS.store(0, Ordering::SeqCst);
    MEMO_VISITS.store(0, Ordering::SeqCst);
    let mut run = Runner::<Cached, 32, 8, 0>::new(300, 300);
    run.settle();
    assert_eq!(
        (
            LAZY_VISITS.load(Ordering::SeqCst),
            MEMO_VISITS.load(Ordering::SeqCst)
        ),
        (1, 0)
    );
    run.send(());
    run.settle();
    assert_eq!(
        (
            LAZY_VISITS.load(Ordering::SeqCst),
            MEMO_VISITS.load(Ordering::SeqCst)
        ),
        (1, 0)
    );
    run.set_theme(Theme::FUSUMA.scaled(200));
    run.settle();
    assert_eq!(
        (
            LAZY_VISITS.load(Ordering::SeqCst),
            MEMO_VISITS.load(Ordering::SeqCst)
        ),
        (2, 1)
    );
    run.send(());
    run.settle();
    assert_eq!(
        (
            LAZY_VISITS.load(Ordering::SeqCst),
            MEMO_VISITS.load(Ordering::SeqCst)
        ),
        (2, 1)
    );
}

struct Demo;
impl Program for Demo {
    type State = ();
    type Msg = ();
    fn init() {}
    fn update(_: &mut (), _: ()) -> Task<()> {
        Task::none()
    }
    fn view<'a>(_: &'a (), _: &Env) -> impl Children<()> + 'a {
        (column((
            lazy(&0, || stat_card("Metric", "42", "+1", Tone::Success)),
            otp_input("7", 2, |_| ()),
            otp_input("9", 2, |_| ()).cell_size(17).gap(3),
        )),)
    }
}

#[test]
fn regression_composed_views_follow_the_active_theme_on_rebuild() {
    let mut run = Runner::<Demo, 64, 16, 0>::new(800, 600);
    for (theme, density) in [
        (Theme::FUSUMA, Density::Compact),
        (Theme::FUSUMA.scaled(200), Density::Comfortable),
        (Theme::FUSUMA, Density::Comfortable),
    ] {
        run.set_theme(theme);
        App::density(&mut run, density);
        run.settle();
        run.layout(&CellMeasure);
        let t = run.theme();
        let tree = run.tree();
        let id = |name| tree.semantics().find(|n| n.name == name).unwrap().id;
        let card = tree.parent(id("Metric")).unwrap();
        let card_rect = tree.rect(card).unwrap();
        let label_rect = tree.rect(id("Metric")).unwrap();
        let value_rect = tree.rect(id("42")).unwrap();
        assert_eq!(label_rect.x - card_rect.x, t.spacing.md as i32);
        assert_eq!(value_rect.y - label_rect.bottom(), t.spacing.sm as i32);
        let cell = tree.parent(id("7")).unwrap();
        let rect = tree.rect(cell).unwrap();
        assert_eq!((rect.w, rect.h), (t.control(), t.control()));
        let next = tree.rect(tree.next_sibling(cell).unwrap()).unwrap();
        assert_eq!(next.x - rect.right(), t.spacing.sm as i32);
        let cell = tree.parent(id("9")).unwrap();
        let rect = tree.rect(cell).unwrap();
        assert_eq!((rect.w, rect.h), (17, 17));
        let next = tree.rect(tree.next_sibling(cell).unwrap()).unwrap();
        assert_eq!(next.x - rect.right(), 3);
    }
}
