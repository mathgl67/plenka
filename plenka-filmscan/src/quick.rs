// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Functions of one value, close to the system's (about 1e-6), without a
//! branch nor a call: a loop over them is vectorized ([`crate::simd`]), and
//! gives the same bits at each level and on each system.

/// `2^s` for `s` within ±3, to about 1e-6 of it, 1
/// exactly at 0: the series of `2^(s/4)`, squared twice. Multiplications
/// and additions only, so a loop over it is vectorized; `powf` is a call
/// per pixel.
#[inline(always)]
pub(crate) fn exp2(s: f32) -> f32 {
    let x = s * (std::f32::consts::LN_2 / 4.0);
    let p = 1.0 / 5040.0 + x * (1.0 / 40320.0);
    let p = 1.0 / 720.0 + x * p;
    let p = 1.0 / 120.0 + x * p;
    let p = 1.0 / 24.0 + x * p;
    let p = 1.0 / 6.0 + x * p;
    let p = 0.5 + x * p;
    let p = 1.0 + x * p;
    let q = 1.0 + x * p;
    let q = q * q;
    q * q
}

/// The base 2 logarithm of a normal, positive `v`, to about 1e-6: a call per
/// pixel to the system's is what kept the contrast from being vectorized.
#[inline(always)]
pub(crate) fn log2(v: f32) -> f32 {
    // v = m 2^e, m within a factor of √2 of 1; then the series of atanh.
    let bits = v.to_bits() as i32;
    let e = (bits - std::f32::consts::FRAC_1_SQRT_2.to_bits() as i32) >> 23;
    let m = f32::from_bits((bits - (e << 23)) as u32);
    let s = (m - 1.0) / (m + 1.0);
    let q = s * s;
    e as f32 + s * (2.885_39 + q * (0.961_796_7 + q * (0.577_078 + q * (0.412_198_6 + q * 0.320_598_9))))
}

/// The cube root, to about 1e-6 of it: a first guess from the exponent, then
/// two of Halley's steps.
#[inline(always)]
pub(crate) fn cbrt(v: f32) -> f32 {
    let a = v.abs();
    let mut t = f32::from_bits(a.to_bits() / 3 + 709_921_077);
    for _ in 0..2 {
        let c = t * t * t;
        // The least of numbers: 0 is not divided by 0.
        t = t * (c + 2.0 * a) / (2.0 * c + a + f32::MIN_POSITIVE);
    }
    t.copysign(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powers_of_two() {
        assert_eq!(exp2(0.0), 1.0);
        for i in -3000..=3000 {
            let s = i as f32 / 1000.0;
            let want = 2f64.powf(s as f64);
            assert!((exp2(s) as f64 / want - 1.0).abs() < 1e-6, "2^{s}: {} for {want}", exp2(s));
        }
    }

    #[test]
    fn logarithms_and_roots() {
        for i in -260..200 {
            let v = 2f32.powf(i as f32 / 10.0) * 1.01;
            assert!((log2(v) - v.log2()).abs() <= 2e-6 * v.log2().abs().max(1.0), "log2 {v}");
            for v in [v, -v] {
                assert!((cbrt(v) / v.cbrt() - 1.0).abs() < 1e-6, "cbrt {v}");
            }
        }
        assert_eq!(cbrt(0.0), 0.0);
        assert_eq!(log2(1.0), 0.0);
    }
}
