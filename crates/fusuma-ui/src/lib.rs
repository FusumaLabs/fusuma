#![doc = include_str!("../README.md")]
#![cfg_attr(not(test), no_std)]
#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(feature = "q2-label-probe")]
extern crate std;

#[cfg(feature = "q2-label-probe")]
#[doc(hidden)]
pub mod q2_label_probe;

mod anchor;
mod anim;
mod app;
#[cfg(feature = "box-model")]
mod areas;
mod blocks;
mod cells;
mod custom;
mod cyberdeck;
#[cfg(test)]
mod damage;
mod decor;
mod dense;
mod dialog;
mod dnd;
mod elevation;
mod ellipsis;
mod event;
mod fade;
mod focus;
mod fusuma;
mod fx;
mod fx_tex;
mod gauge;
mod generated;
mod gesture;
mod glass;
mod hidden;
mod hierarchy;
mod iconed;
mod ids;
mod layers;
mod layout;
mod material3;
mod menu;
mod order;
/// Pure orientation-gizmo geometry, independent of the host camera.
pub mod orientation;
/// Canvas painting for host-controlled orientation geometry.
pub mod orientation_paint;
/// Composable native orientation controls for an application-owned camera.
pub mod orientation_widget;
mod paint;
mod palette_m3;
mod paragraph;
mod pieces;
mod responsive;
mod screen;
#[cfg(test)]
mod scroll;
mod scrollbar;
mod select_fx;
mod tab_group;
mod tab_navigation;
pub use scrollbar::{Cue, SnapAlign};
mod scrollphys;
mod scrollshift;
#[cfg(test)]
mod scrollx;
mod semantic;
mod shader_box;
mod shape;
mod shell;
mod springs;
mod textedit;
mod textinput;
mod theme;
mod toast;
mod transition;
mod tree;
/// Controlled, allocation-free navigation decisions for hierarchical views.
pub mod tree_navigation;
mod virtual_list;
mod wake;
mod widgets;

pub use anchor::{Align, MAX_HOVERS, Side};
pub use app::{App, EditorGuard, EditorState, Modifiers, ShortcutEvent, ShortcutKey};
#[cfg(feature = "box-model")]
pub use areas::{AreaError, Areas, MAX_AREAS, auto_fill, auto_fit};
pub use blocks::Stepper;
pub use cells::{CellMeasure, CellSink, CellTheme, CellThemeError, Emphasis, Glyphs};
pub use custom::{
    Canvas, CellCanvas, CellCx, Description, EventCx, Handle, Ink, MeasureCx, PROPS_WORDS, Pack,
    PaintCx, PointerEvent, STATE_WORDS, Widget,
};
pub use decor::{Backdrop, Decor};
pub use elevation::{Elevation, ElevationStyle, paint_elevation};
pub use event::Pointer;
pub use fade::MAX_FADES;
pub use focus::Key;
pub use fusuma_render::{Along, Anchor, CornerKind, CornerSet, CornerStyle, Corners, Fit};
pub use fx::{FX, Fx, FxKind, FxSpec, Light, Sweep, breathe, sweep_start};
pub use gesture::{LONG_PRESS_MS, SWIPE_PX, Swipe, SwipeDir};
pub use ids::Id;
pub use layers::{Layer, LayerKind, LayerPlan, MAX_SURFACES};
pub use material3::{
    M3Elevation, M3Shape, M3Sizes, M3States, M3Surface, M3Surfaces, M3Tokens, state_layer,
};
pub use palette_m3::{M3Pair, M3Roles};
pub use pieces::{MAX_PIECES, Pieces};
pub use responsive::{HeightClass, Nav, Responsive};
pub use screen::{
    Class, DisplayKind, FormFactor, Inputs, MICRO_BELOW, Metrics, PHONE_BELOW, PHONE_SHORT_SIDE_MM,
    Screen, SizeClass, TABLET_BELOW, WATCH_BELOW, WATCH_SHORT_SIDE_MM,
};
pub use select_fx::{BURST_MS, SelectFx};
pub use semantic::{Assist, Assisted, Role, Semantic};
pub use shader_box::{ShaderBox, ShaderProps};
pub use shape::{Edges, Insets, InsetsMode, Shape};
pub use shell::{Clock, Input, Shell, Stats, TouchTracker, deliver, text_inputs, wheel_pixels};
pub use springs::{Flip, MAX_SPRINGS};
pub use tab_group::focused_tab_group;
pub use textinput::{Edit, INPUT_CAP, InputText};
pub use theme::{
    Accent, AccentColors, ButtonState, ButtonStyle, ButtonVariant, Class as StyleClass, Colors,
    CompactDensity, Density, Design, Fade, Fonts, Hooks, ItemStyle, MotionBudget, MotionTimes,
    Palette, PanelKind, PanelStyle, Radii, RoleMetrics, Round, SEGMENT, Spacing, Surface, TabStyle,
    TextRole, TextSizes, Theme, ThemeError, Tone, mix,
};
pub use transition::Edge;
pub use tree::{
    Action, ActionKind, AutoFitError, BuildError, CHART_MAX, ChartStyle, NodeId, SmallText, Style,
    TEXT_CAP, Tree,
};
pub use tsubo::{Axis, CrossAlign, Intrinsic, Justify, Length, Pin, SelfAlign, Track, TrackSize};
pub use virtual_list::Window;
pub use wake::Wake;
