//! Synchronization used by `work`; the isolated Shuttle harness substitutes
//! these types while compiling the same production implementation.

pub(super) use core::sync::atomic::AtomicBool;
pub(super) use std::sync::{Mutex, MutexGuard};
#[cfg(not(target_arch = "wasm32"))]
pub(super) use std::thread::spawn;
