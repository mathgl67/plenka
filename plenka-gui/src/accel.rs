// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The graphics card for the screen's renders (`plenka_filmscan::gpu`):
//! opened once, off the interface thread, when first allowed; used while
//! the setting allows it (the gear's menu, kept between runs) and
//! `PLENKA_GPU` is not `0`. Without a real graphics card, or built without
//! the `gpu` feature, the processor does the work, as the export always
//! does.

use plenka_roll::progress::Accel;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "gpu")]
use std::sync::OnceLock;

/// The setting: the graphics card may be used.
static ALLOWED: AtomicBool = AtomicBool::new(false);
/// Its opening has started.
#[cfg(all(feature = "gpu", not(test)))]
static OPENING: AtomicBool = AtomicBool::new(false);
/// The card, once looked for: None if there is no usable one.
#[cfg(feature = "gpu")]
static GPU: OnceLock<Option<plenka_filmscan::gpu::Gpu>> = OnceLock::new();

/// Where the screen's slow filters run, as the gear's menu says it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
pub enum State {
    /// Built without the `gpu` feature.
    NotBuilt,
    /// `PLENKA_GPU=0`.
    OffByEnvironment,
    /// Turned off in the gear's menu.
    Off,
    /// Being looked for.
    Looking,
    /// No real graphics card (none, or a software one).
    NoneFound,
    /// In use: its name, and the filters it runs faster than the processor
    /// (`plenka_filmscan::gpu::FILTERS`' names; none: the processor works).
    On(String, Vec<&'static str>),
}

/// `PLENKA_GPU=0` (or `off`, `false`) turns it off whatever the setting.
fn by_environment() -> bool {
    std::env::var("PLENKA_GPU").is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no"))
}

/// Allow the graphics card, or not; looked for the first time it is allowed
/// (never in the tests, whose renders stay the processor's).
pub fn allow(on: bool) {
    ALLOWED.store(on, Ordering::Relaxed);
    #[cfg(all(feature = "gpu", not(test)))]
    if on && !by_environment() && !OPENING.swap(true, Ordering::Relaxed) {
        std::thread::Builder::new()
            .name("plenka-gpu".into())
            .spawn(|| {
                // Warmed, then each filter kept on the card only where it
                // beats the processor here.
                let gpu = GPU.get_or_init(|| plenka_filmscan::gpu::Gpu::open().filter(|g| g.warm()).inspect(|g| g.choose()));
                if ALLOWED.load(Ordering::Relaxed) {
                    plenka_roll::perf::set_gpu(gpu.as_ref().map(|g| g.name().to_string()));
                }
            })
            .ok();
    }
    #[cfg(feature = "gpu")]
    plenka_roll::perf::set_gpu(if on { GPU.get().and_then(|g| g.as_ref()).map(|g| g.name().to_string()) } else { None });
}

/// The graphics card to render with now, if any.
pub fn accel() -> Option<&'static dyn Accel> {
    if !ALLOWED.load(Ordering::Relaxed) || by_environment() {
        return None;
    }
    #[cfg(feature = "gpu")]
    return GPU.get()?.as_ref().map(|g| g as &dyn Accel);
    #[cfg(not(feature = "gpu"))]
    None
}

/// Where the screen's slow filters run.
pub fn state() -> State {
    if cfg!(not(feature = "gpu")) {
        return State::NotBuilt;
    }
    if by_environment() {
        return State::OffByEnvironment;
    }
    if !ALLOWED.load(Ordering::Relaxed) {
        return State::Off;
    }
    #[cfg(feature = "gpu")]
    return match GPU.get() {
        None => State::Looking,
        Some(None) => State::NoneFound,
        Some(Some(g)) => State::On(g.name().to_string(), g.runs()),
    };
    #[cfg(not(feature = "gpu"))]
    State::NotBuilt
}
