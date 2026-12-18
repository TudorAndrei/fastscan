//! Row kernels with a WASM SIMD128 path and a scalar path.
//!
//! The SIMD path is compiled when the crate is built for `wasm32` with
//! `-C target-feature=+simd128`; every other build uses the scalar path.
//! Both paths do the same IEEE operations in the same order for each
//! element, so they give the same bits. The web tests compare the two WASM
//! builds byte for byte.

/// Converts bytes to `f32`, element by element. Extra elements in the longer slice are kept.
pub fn widen(src: &[u8], dst: &mut [f32]) {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    let (src, dst) = wasm::widen(src, dst);
    for (d, s) in dst.iter_mut().zip(src) {
        *d = f32::from(*s);
    }
}

/// Rounds each value to the nearest byte (ties to even) and clamps to `0..=255`; NaN gives 0.
///
/// This is [`f32_to_u8`](crate::num::f32_to_u8) for a whole row.
pub fn narrow(src: &[f32], dst: &mut [u8]) {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    let (src, dst) = wasm::narrow(src, dst);
    for (d, s) in dst.iter_mut().zip(src) {
        *d = crate::num::f32_to_u8(*s);
    }
}

/// Adds `weight * src` to `acc`, element by element.
///
/// Plain multiply and add: WASM has no fused multiply-add, and `mul_add`
/// would become a slow libm call.
pub fn add_scaled(acc: &mut [f32], src: &[f32], weight: f32) {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    let (acc, src) = wasm::add_scaled(acc, src, weight);
    for (a, s) in acc.iter_mut().zip(src) {
        *a += weight * s;
    }
}

/// Computes `value * scale / divisor` in place, element by element.
pub fn scale_divide(values: &mut [f32], divisors: &[f32], scale: f32) {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    let (values, divisors) = wasm::scale_divide(values, divisors, scale);
    for (v, d) in values.iter_mut().zip(divisors) {
        *v = *v * scale / d;
    }
}

/// Unsharp mask in place: `value + amount * (value - blurred)`, element by element.
#[expect(
    clippy::suboptimal_flops,
    reason = "WASM has no fused multiply-add; mul_add becomes a slow libm call"
)]
pub fn unsharp(values: &mut [f32], blurred: &[f32], amount: f32) {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    let (values, blurred) = wasm::unsharp(values, blurred, amount);
    for (v, b) in values.iter_mut().zip(blurred) {
        *v += amount * (*v - b);
    }
}

/// SIMD128 bodies. Each handles whole 16-byte vectors and returns the
/// unprocessed tails for the scalar loop.
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wasm {
    use core::arch::wasm32::{
        f32x4_add, f32x4_convert_u32x4, f32x4_div, f32x4_mul, f32x4_nearest, f32x4_splat,
        f32x4_sub, i16x8_narrow_i32x4, i32x4_trunc_sat_f32x4, u8x16_narrow_i16x8,
        u16x8_extend_high_u8x16, u16x8_extend_low_u8x16, u32x4_extend_high_u16x8,
        u32x4_extend_low_u16x8, v128, v128_load, v128_store,
    };

    /// Lanes of `f32` in one vector.
    const F32_LANES: usize = 4;

    fn load_f32(lanes: &[f32; F32_LANES]) -> v128 {
        // SAFETY: `lanes` is 16 readable bytes; `v128_load` has no alignment requirement.
        unsafe { v128_load(lanes.as_ptr().cast()) }
    }

    fn store_f32(lanes: &mut [f32; F32_LANES], value: v128) {
        // SAFETY: `lanes` is 16 writable bytes; `v128_store` has no alignment requirement.
        unsafe { v128_store(lanes.as_mut_ptr().cast(), value) }
    }

    /// Whole `N`-element chunks of both slices, then the remaining tails.
    type Split<'a, 'b, A, B, const N: usize> =
        ((&'a mut [[A; N]], &'b [[B; N]]), (&'a mut [A], &'b [B]));

    /// Splits both slices at the longest common length that is a multiple of `N`.
    fn split<'a, 'b, A, B, const N: usize>(a: &'a mut [A], b: &'b [B]) -> Split<'a, 'b, A, B, N> {
        let len = a.len().min(b.len());
        let whole = len.saturating_sub(len.checked_rem(N).unwrap_or(0));
        let (a_head, a_tail) = a.split_at_mut(whole);
        let (b_head, b_tail) = b.split_at(whole.min(b.len()));
        (
            (a_head.as_chunks_mut::<N>().0, b_head.as_chunks::<N>().0),
            (a_tail, b_tail),
        )
    }

    pub(super) fn widen<'a, 'b>(src: &'a [u8], dst: &'b mut [f32]) -> (&'a [u8], &'b mut [f32]) {
        let ((dst_head, src_head), (dst_tail, src_tail)) = split::<_, _, 16>(dst, src);
        for (d, s) in dst_head.iter_mut().zip(src_head) {
            // SAFETY: `s` is 16 readable bytes; `v128_load` has no alignment requirement.
            let bytes = unsafe { v128_load(s.as_ptr().cast()) };
            let (lo, hi) = (
                u16x8_extend_low_u8x16(bytes),
                u16x8_extend_high_u8x16(bytes),
            );
            let quads = [
                u32x4_extend_low_u16x8(lo),
                u32x4_extend_high_u16x8(lo),
                u32x4_extend_low_u16x8(hi),
                u32x4_extend_high_u16x8(hi),
            ];
            for (out, quad) in d.as_chunks_mut::<F32_LANES>().0.iter_mut().zip(quads) {
                store_f32(out, f32x4_convert_u32x4(quad));
            }
        }
        (src_tail, dst_tail)
    }

    pub(super) fn narrow<'a, 'b>(src: &'a [f32], dst: &'b mut [u8]) -> (&'a [f32], &'b mut [u8]) {
        let ((dst_head, src_head), (dst_tail, src_tail)) = split::<_, _, 16>(dst, src);
        for (d, s) in dst_head.iter_mut().zip(src_head) {
            let [a, b, c, e] = s.as_chunks::<F32_LANES>().0 else {
                continue;
            };
            let [a, b, c, e] = [a, b, c, e].map(load_f32);
            // Round ties to even, saturate to i32 (NaN gives 0), then saturate to u8.
            let int = |v| i32x4_trunc_sat_f32x4(f32x4_nearest(v));
            let words = (
                i16x8_narrow_i32x4(int(a), int(b)),
                i16x8_narrow_i32x4(int(c), int(e)),
            );
            // SAFETY: `d` is 16 writable bytes; `v128_store` has no alignment requirement.
            unsafe { v128_store(d.as_mut_ptr().cast(), u8x16_narrow_i16x8(words.0, words.1)) };
        }
        (src_tail, dst_tail)
    }

    pub(super) fn add_scaled<'a, 'b>(
        acc: &'a mut [f32],
        src: &'b [f32],
        weight: f32,
    ) -> (&'a mut [f32], &'b [f32]) {
        let w = f32x4_splat(weight);
        let ((acc_head, src_head), tails) = split::<_, _, F32_LANES>(acc, src);
        for (a, s) in acc_head.iter_mut().zip(src_head) {
            store_f32(a, f32x4_add(load_f32(a), f32x4_mul(w, load_f32(s))));
        }
        tails
    }

    pub(super) fn scale_divide<'a, 'b>(
        values: &'a mut [f32],
        divisors: &'b [f32],
        scale: f32,
    ) -> (&'a mut [f32], &'b [f32]) {
        let k = f32x4_splat(scale);
        let ((v_head, d_head), tails) = split::<_, _, F32_LANES>(values, divisors);
        for (v, d) in v_head.iter_mut().zip(d_head) {
            store_f32(v, f32x4_div(f32x4_mul(load_f32(v), k), load_f32(d)));
        }
        tails
    }

    pub(super) fn unsharp<'a, 'b>(
        values: &'a mut [f32],
        blurred: &'b [f32],
        amount: f32,
    ) -> (&'a mut [f32], &'b [f32]) {
        let k = f32x4_splat(amount);
        let ((v_head, b_head), tails) = split::<_, _, F32_LANES>(values, blurred);
        for (v, b) in v_head.iter_mut().zip(b_head) {
            let x = load_f32(v);
            store_f32(v, f32x4_add(x, f32x4_mul(k, f32x4_sub(x, load_f32(b)))));
        }
        tails
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widen_then_narrow_round_trips() {
        let bytes: Vec<u8> = (0..=255).chain(0..37).collect();
        let mut floats = vec![0.0; bytes.len()];
        widen(&bytes, &mut floats);
        let mut back = vec![0; bytes.len()];
        narrow(&floats, &mut back);
        assert_eq!(back, bytes);
    }

    #[test]
    fn narrow_matches_the_scalar_conversion() {
        let values = [
            -1.0,
            0.5,
            1.5,
            2.5,
            254.5,
            255.49,
            300.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -0.0,
            127.5,
            3.499,
            128.5,
            0.49,
            99.0,
            12.5,
        ];
        let mut out = [0; 17];
        narrow(&values, &mut out);
        let expected = values.map(crate::num::f32_to_u8);
        assert_eq!(out, expected);
    }

    #[test]
    fn row_arithmetic() {
        let mut acc = vec![1.0; 9];
        add_scaled(&mut acc, &[2.0; 9], 0.5);
        assert_eq!(acc, [2.0; 9]);
        let mut values = vec![100.0; 6];
        scale_divide(&mut values, &[200.0; 6], 255.0);
        assert_eq!(values, [127.5; 6]);
        let mut sharp = vec![100.0; 5];
        unsharp(&mut sharp, &[90.0; 5], 1.0);
        assert_eq!(sharp, [110.0; 5]);
    }
}
