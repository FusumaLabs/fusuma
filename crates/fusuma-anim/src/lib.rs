#![doc = include_str!("../README.md")]
#![no_std]

mod animator;
mod bounce;
mod chain;
mod clip;
mod decay;
mod drag;
mod easing;
mod fixed;
mod keyframes;
mod smooth;
mod spring;
mod stretch;
mod touch;
mod tween;
mod wander;

pub use animator::{Animator, Full, Id};
pub use bounce::Bounce;
pub use chain::Chain;
pub use clip::{Clip, MAX_SEGMENTS};
pub use decay::Decay;
pub use drag::{rubber_band, snap_page};
pub use easing::{Bezier, Easing};
pub use fixed::Fx;
pub use keyframes::{Keyframe, Keyframes};
pub use smooth::{Shake, damp};
pub use spring::{Spring, SpringConfig};
pub use stretch::Stretch;
pub use touch::Touch;
pub use tween::{Tween, stagger};
pub use wander::{drift, wander, wander_between};
