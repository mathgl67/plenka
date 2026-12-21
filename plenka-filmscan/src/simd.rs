// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The processor's vector instructions, used when it has them.
//!
//! The binaries are built for any x86-64 processor (SSE2). The hot loops
//! are written so that the compiler vectorizes them, and [`versions!`]
//! compiles each of them again for AVX2 and for AVX-512, chosen when the
//! program runs by what the processor says it has ([`level`]). Every
//! version computes the same thing in the same order: the outputs are the
//! same, bit for bit, whichever runs (no fused multiply-add, no sum taken
//! in another order). `PLENKA_SIMD=scalar|avx2|avx512` asks for a level (at
//! most what the processor has), to compare them.
//!
//! On other processors (aarch64: NEON is always there) the one version
//! the compiler made runs.

use std::sync::OnceLock;

/// The instructions a [`versions!`] function runs with. Only made from
/// what the processor has, so a version is never run without them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level(Kind);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Scalar,
    Avx2,
    Avx512,
}

impl Level {
    /// The baseline: SSE2 on x86-64, whatever the target has elsewhere.
    pub const SCALAR: Level = Level(Kind::Scalar);

    pub(crate) fn kind(self) -> Kind {
        self.0
    }

    /// Its name, as `PLENKA_SIMD` takes it.
    pub fn name(self) -> &'static str {
        match self.0 {
            Kind::Scalar => "scalar",
            Kind::Avx2 => "avx2",
            Kind::Avx512 => "avx512",
        }
    }
}

impl std::fmt::Display for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// The best level the processor has.
fn detected() -> Kind {
    #[cfg(target_arch = "x86_64")]
    {
        if std::is_x86_feature_detected!("avx512f") && std::is_x86_feature_detected!("avx512bw") && std::is_x86_feature_detected!("avx512vl") {
            return Kind::Avx512;
        }
        if std::is_x86_feature_detected!("avx2") {
            return Kind::Avx2;
        }
    }
    Kind::Scalar
}

/// Every level the processor has, the baseline first (for the tests and
/// the measures that compare them).
pub fn available() -> Vec<Level> {
    let best = detected();
    [Kind::Scalar, Kind::Avx2, Kind::Avx512].into_iter().filter(|&k| k <= best).map(Level).collect()
}

/// The level the processing runs with: the best the processor has, or
/// what `PLENKA_SIMD` asks if the processor has it.
pub fn level() -> Level {
    static LEVEL: OnceLock<Level> = OnceLock::new();
    *LEVEL.get_or_init(|| asked(std::env::var("PLENKA_SIMD").ok().as_deref(), detected()))
}

/// The level `PLENKA_SIMD` asks (`scalar`, `avx2`, else the best), at most
/// `best`.
fn asked(var: Option<&str>, best: Kind) -> Level {
    let asked = match var {
        Some("scalar") | Some("none") | Some("0") => Kind::Scalar,
        Some("avx2") => Kind::Avx2,
        _ => Kind::Avx512,
    };
    Level(asked.min(best))
}

/// A function compiled for each [`Level`], its first argument the level to
/// run with:
///
/// ```ignore
/// versions! {
///     fn add(out: &mut [f32], a: &[f32]) {
///         out.iter_mut().zip(a).for_each(|(o, a)| *o += a);
///     }
/// }
/// add(simd::level(), &mut out, &a);
/// ```
///
/// The body is inlined into each version, which the compiler vectorizes
/// with that level's instructions. The level is chosen once per call: give
/// such a function a row or a plane, not a pixel.
macro_rules! versions {
    ($(#[$m:meta])* $vis:vis fn $name:ident $(<$($lt:lifetime),+>)? ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)? $body:block) => {
        $(#[$m])*
        #[allow(clippy::too_many_arguments)]
        $vis fn $name $(<$($lt),+>)? (level: $crate::simd::Level, $($arg: $ty),*) $(-> $ret)? {
            #[inline(always)]
            #[allow(clippy::too_many_arguments)]
            fn imp $(<$($lt),+>)? ($($arg: $ty),*) $(-> $ret)? $body
            #[cfg(target_arch = "x86_64")]
            #[target_feature(enable = "avx2")]
            #[allow(clippy::too_many_arguments)]
            fn avx2 $(<$($lt),+>)? ($($arg: $ty),*) $(-> $ret)? {
                imp($($arg),*)
            }
            #[cfg(target_arch = "x86_64")]
            #[target_feature(enable = "avx512f,avx512bw,avx512vl")]
            #[allow(clippy::too_many_arguments)]
            fn avx512 $(<$($lt),+>)? ($($arg: $ty),*) $(-> $ret)? {
                imp($($arg),*)
            }
            match level.kind() {
                // SAFETY: a `Level` is only made with what the processor
                // has (`simd::level`, `simd::available`).
                #[cfg(target_arch = "x86_64")]
                $crate::simd::Kind::Avx512 => unsafe { avx512($($arg),*) },
                #[cfg(target_arch = "x86_64")]
                $crate::simd::Kind::Avx2 => unsafe { avx2($($arg),*) },
                _ => imp($($arg),*),
            }
        }
    };
}
pub(crate) use versions;

#[cfg(test)]
mod tests {
    use super::*;

    versions! {
        fn scaled(out: &mut [f32], a: &[f32], k: f32) {
            out.iter_mut().zip(a).for_each(|(o, a)| *o = a * k + 0.5);
        }
    }

    #[test]
    fn every_level_gives_the_same() {
        let a: Vec<f32> = (0..1001).map(|i| (i as f32 * 0.37).sin()).collect();
        let mut want = vec![0.0; a.len()];
        scaled(Level::SCALAR, &mut want, &a, 1.7);
        for l in available() {
            let mut got = vec![0.0; a.len()];
            scaled(l, &mut got, &a, 1.7);
            assert_eq!(got, want, "{l}");
        }
        assert_eq!(available()[0], Level::SCALAR);
        assert!(available().contains(&level()));
    }

    #[test]
    fn the_level_asked_is_at_most_the_processor_s() {
        let name = |v: Option<&str>, best| asked(v, best).to_string();
        assert_eq!(name(Some("scalar"), Kind::Avx512), "scalar");
        assert_eq!(name(Some("0"), Kind::Avx2), "scalar");
        assert_eq!(name(Some("avx2"), Kind::Avx512), "avx2");
        assert_eq!(name(Some("avx512"), Kind::Avx2), "avx2");
        assert_eq!(name(None, Kind::Avx512), "avx512");
        assert_eq!(name(Some("avx2"), Kind::Scalar), "scalar");
        assert_eq!(Level::SCALAR.name(), "scalar");
    }
}
