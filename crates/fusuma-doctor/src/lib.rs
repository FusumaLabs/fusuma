//! `fusuma-doctor`: does this machine build and run Fusuma apps for the target you have in mind?
//!
//! The checks are data (`checks.toml`, one area per target: desktop, web, Android, iOS, Linux phones, ESP32, other
//! microcontrollers); [`examine`] asks a [`Probe`] about each and a [`Report`] says what is missing and what to run. A test
//! gives it a made-up machine, so every rule is checked without the real one.

mod android_device;
mod model;
mod probe;
mod report;
mod targets;

pub use android_device::{AndroidDevice, android_device_snapshot};
pub use model::{Area, Check, Checks, Kind, Level, SYSTEMS, builtin, parse};
pub use probe::{
    Os, Probe, System, at_least, expand, parse_version, phone_host_fact, target_listed,
    toolchain_listed,
};
pub use report::{
    AreaReport, Finding, Found, Report, Verdict, examine, fixes, json, kind_words, render, summary,
};

pub use targets::{read_target_layer, select_targets, user_targets_path};
