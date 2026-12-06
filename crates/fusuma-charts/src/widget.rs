//! The chart as a widget: it measures, draws, takes a tap or a drag to read a value, and keys to step along the points.

use fusuma_render::Size;
use fusuma_ui::{
    Canvas, Description, EventCx, Key, MeasureCx, PaintCx, PointerEvent, Role, Widget,
};

use crate::draw::{Ink, draw};
use crate::geom::select_at;
use crate::model::{Chart, Kind};

/// Where charts come from. The widget asks for chart `id` each time it draws, so the data can live anywhere (a `static`, a
/// buffer a task fills) and a chart never has to be copied into the tree.
pub trait Source: Sync {
    /// Calls `f` with chart `id`, if there is one.
    fn with(&self, id: u16, f: &mut dyn FnMut(&Chart<'_>));
}

/// A list of charts that never changes: chart `id` is the `id`-th.
#[derive(Debug)]
pub struct Fixed(pub &'static [Chart<'static>]);

impl Source for Fixed {
    fn with(&self, id: u16, f: &mut dyn FnMut(&Chart<'_>)) {
        if let Some(c) = self.0.get(usize::from(id)) {
            f(c);
        }
    }
}

/// What a view says about a chart: which one, and a revision number. The widget draws again when either changes, so bump `rev`
/// when the data behind a [`Source`] changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Show {
    /// Which chart of the [`Source`].
    pub id: u16,
    /// A number that changes when the data does.
    pub rev: u16,
}

fusuma_ui::pack_struct!(Show { id: u16, rev: u16 });

impl Show {
    /// Chart `id`, first revision.
    #[must_use]
    pub const fn of(id: u16) -> Self {
        Self { id, rev: 0 }
    }

    /// The same chart after the data changed.
    #[must_use]
    pub const fn revised(self, rev: u16) -> Self {
        Self { rev, ..self }
    }
}

/// A widget that draws the charts of a [`Source`]. Keep it in a `static` and put it in a view with `widget(&BOX, Show::of(0))`.
///
/// A tap or a drag on it chooses the point, bar, slice or cell under the finger and shows its value; the left and right keys
/// move the choice, and Escape clears it. The choice is the widget's own state; what it reports through `on_change` is the index.
/// It is as big as its kind wants (a sparkline is small, a line chart is wide) unless the style says otherwise. It is not drawn in a
/// text UI.
///
/// ```
/// use fusuma_charts::{Chart, ChartBox, Fixed, Kind, Series};
///
/// static READINGS: [f32; 4] = [3.0, 5.0, 4.0, 8.0];
/// static SERIES: [Series<'static>; 1] = [Series::new("Power", &READINGS)];
/// static CHARTS: Fixed = Fixed(&[Chart::new(Kind::Line, &SERIES).title("Power")]);
/// static POWER: ChartBox = ChartBox::new(&CHARTS);
///
/// assert!(POWER.has(0));
/// assert!(!POWER.has(1));
/// ```
pub struct ChartBox {
    source: &'static dyn Source,
}

impl core::fmt::Debug for ChartBox {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ChartBox").finish_non_exhaustive()
    }
}

impl ChartBox {
    /// A widget that draws what `source` has.
    #[must_use]
    pub const fn new(source: &'static dyn Source) -> Self {
        Self { source }
    }

    /// Whether the source has chart `id`.
    #[must_use]
    pub fn has(&self, id: u16) -> bool {
        let mut found = false;
        self.source.with(id, &mut |_| found = true);
        found
    }

    fn chart<T>(&self, id: u16, mut f: impl FnMut(&Chart<'_>) -> T) -> Option<T> {
        let mut out = None;
        self.source.with(id, &mut |c| out = Some(f(c)));
        out
    }

    fn choose(&self, cx: &mut EventCx<'_, Show, u32>, x: i32, y: i32) {
        let (w, h) = (cx.size.w as f32, cx.size.h as f32);
        let hit = self
            .chart(cx.props.id, |c| select_at(c, w, h, x as f32, y as f32))
            .flatten();
        let now = hit.map_or(0, |i| i as u32 + 1);
        if *cx.state != now {
            *cx.state = now;
            if let Some(i) = hit {
                cx.changed(u16::try_from(i).unwrap_or(u16::MAX));
            }
        }
    }
}

impl Widget for ChartBox {
    type Props = Show;
    /// The choice: 0 for none, otherwise the index plus one.
    type State = u32;
    const INTERACTIVE: bool = true;

    fn measure(&self, cx: &MeasureCx<'_>, props: &Show, _: &u32) -> Size {
        if cx.cells() {
            return Size::new(24, 4);
        }
        self.chart(props.id, |c| match c.kind {
            Kind::Sparkline => Size::new(120, 36),
            Kind::Donut => Size::new(180, 180),
            Kind::Gauge => Size::new(160, 140),
            _ => Size::new(320, 180),
        })
        .unwrap_or(Size::new(120, 60))
    }

    fn paint(&self, cx: &PaintCx<'_, Show, u32>, canvas: &mut dyn Canvas) {
        let ink = Ink::of(cx.theme);
        let sel = (*cx.state > 0).then(|| (*cx.state - 1) as usize);
        self.chart(cx.props.id, |c| draw(canvas, c, &ink, sel));
        if cx.focused {
            let s = canvas.size();
            canvas.stroke_rect(
                fusuma_render::Rect::new(0, 0, s.w, s.h),
                6,
                2,
                cx.theme.colors.primary,
            );
        }
    }

    fn pointer(&self, cx: &mut EventCx<'_, Show, u32>, event: PointerEvent) {
        match event {
            PointerEvent::Down(p) | PointerEvent::Move(p) => self.choose(cx, p.x, p.y),
            PointerEvent::Up { .. } | PointerEvent::Cancel => {}
        }
    }

    fn key(&self, cx: &mut EventCx<'_, Show, u32>, key: Key) -> bool {
        let count = self.chart(cx.props.id, |c| c.selectable()).unwrap_or(0);
        let now = *cx.state as usize;
        let to = match key {
            Key::Right if count > 0 => Some(if now == 0 { 1 } else { (now % count) + 1 }),
            Key::Left if count > 0 => Some(if now <= 1 { count } else { now - 1 }),
            Key::Cancel if now > 0 => Some(0),
            _ => None,
        };
        let Some(to) = to else { return false };
        *cx.state = to as u32;
        if to > 0 {
            cx.changed(u16::try_from(to - 1).unwrap_or(u16::MAX));
        }
        true
    }

    fn describe(&self, props: &Show, state: &u32) -> Description {
        let title = self.chart(props.id, |c| c.title).unwrap_or("");
        let d = Description::new(Role::Image).label(title);
        if *state > 0 {
            d.value(*state as i32 - 1)
        } else {
            d
        }
    }
}
