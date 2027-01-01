// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! plenka-filmscan: hardware-independent film scan processing.
//!
//! - [`color`]: output color spaces (sRGB, Adobe RGB, ProPhoto).
//! - [`demosaic`]: a camera's mosaic made a picture.
//! - [`curve`]: the point curve on the positive's luminance.
//! - [`deskew`]: straightening a frame scanned askew.
//! - [`filter`]: shared filters (box mean, guided, min/max, masks).
//! - [`frames`]: find strips and frames in a holder preview.
//! - [`crop`]: where the picture is in a frame scan (film and holder
//!   around it trimmed).
//! - [`negative`]: B&W and color negative to positive conversion in density
//!   space.
//! - [`orient`]: which way up a positive goes.
//! - [`tone`]: local tone, large bright and dark areas towards grey.
//! - [`grain`]: grain and color noise reduction on the positive.
//! - [`border`]: a border and a thin line around the positive.
//! - [`overlay`]: a mark (signature, watermark) laid over the positive.
//! - [`perspective`]: converging lines put right, by one bicubic resampling.
//! - [`print`]: the exposure and the contrast as stops under an enlarger
//!   and paper grades.
//! - [`resize`]: reduced outputs, Lanczos on linear values.
//! - [`sharpen`]: unsharp mask on the positive's luminance.
//! - [`deblur`]: the scanner's blur undone (Richardson-Lucy) on the scan.
//! - [`dust`]: dust and speck removal for film without an infrared channel.
//! - [`ice`]: dust and scratch removal from the infrared pass (color film).
//! - [`simd`]: the processor's vector instructions (AVX2, AVX-512), when
//!   it has them.
//! - [`stop`]: stopping the slow operations midway.
//! - [`toning`]: a black and white positive colored as by a toner.
//! - [`zone`]: masks (circle, gradient, brush) and what they change.
//! - `gpu` (cargo feature `gpu`): the slow filters on the graphics card.

pub mod align;
mod bilinear;
pub mod border;
pub mod color;
pub mod crop;
pub mod curve;
pub mod deblur;
pub mod demosaic;
pub mod deskew;
pub mod filter;
pub mod focus;
pub mod frames;
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod grain;
pub mod ice;
pub mod dust;
pub mod join;
pub mod negative;
pub mod orient;
pub mod overlay;
pub mod perspective;
pub mod print;
mod quick;
pub mod resize;
pub mod retouch;
pub mod samples;
pub mod sharpen;
pub mod simd;
pub mod stop;
pub mod tone;
pub mod toning;
pub mod upright;
pub mod zone;
#[cfg(test)]
mod speed;

pub use stop::{Accel, Stop, Stopped};
