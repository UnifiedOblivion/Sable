//! The scalar and AVX2 paths use the same integer coefficients and truncate
//! the 2 × 2 chroma average before applying the matrix.

use std::mem::MaybeUninit;

/// BT.709 limited-range BGRA -> NV12. Both dimensions must be even.
pub fn bgra_to_nv12(src: &[u8], w: usize, h: usize, dst: &mut [u8]) {
    // The converter only ever writes initialized bytes into this slice.
    unsafe { convert(src, w, h, dst.as_mut_ptr(), dst.len(), true) }
}

/// `ptr` must be exclusively writable for `len` bytes. A freshly locked
/// Media Foundation buffer need not be initialized before conversion.
pub(super) unsafe fn convert(
    src: &[u8],
    w: usize,
    h: usize,
    ptr: *mut u8,
    len: usize,
    use_simd: bool,
) {
    assert!(w > 0 && w.is_multiple_of(2) && h.is_multiple_of(2));
    if h == 0 {
        return;
    }
    let pixels = w.checked_mul(h).unwrap();
    assert!(src.len() / 4 >= pixels && len >= pixels * 3 / 2);
    let dst = std::slice::from_raw_parts_mut(ptr.cast::<MaybeUninit<u8>>(), len);
    let (yp, uv) = dst.split_at_mut(pixels);
    #[cfg(target_arch = "x86_64")]
    let vectorize = use_simd && std::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    let _ = use_simd;
    for ((pair, ys), uvr) in src
        .chunks_exact(w * 8)
        .zip(yp.chunks_exact_mut(w * 2))
        .zip(uv.chunks_exact_mut(w))
    {
        let (top, bot) = pair.split_at(w * 4);
        let (y0, y1) = ys.split_at_mut(w);
        #[cfg(target_arch = "x86_64")]
        let x = if vectorize {
            // The slices cover two full rows and one row of interleaved UV.
            unsafe { avx2(top, bot, y0, y1, uvr) }
        } else {
            0
        };
        #[cfg(not(target_arch = "x86_64"))]
        let x = 0;
        scalar(top, bot, y0, y1, uvr, x);
    }
}

fn scalar(
    top: &[u8],
    bot: &[u8],
    y0: &mut [MaybeUninit<u8>],
    y1: &mut [MaybeUninit<u8>],
    uv: &mut [MaybeUninit<u8>],
    mut x: usize,
) {
    let luma = |p: &[u8]| {
        (((47 * p[2] as u32 + 157 * p[1] as u32 + 16 * p[0] as u32 + 128) >> 8) + 16) as u8
    };
    while x < uv.len() {
        let t = &top[x * 4..x * 4 + 8];
        let b = &bot[x * 4..x * 4 + 8];
        y0[x].write(luma(t));
        y0[x + 1].write(luma(&t[4..]));
        y1[x].write(luma(b));
        y1[x + 1].write(luma(&b[4..]));
        let avg = |i: usize| (t[i] as i32 + t[i + 4] as i32 + b[i] as i32 + b[i + 4] as i32) / 4;
        let (sb, sg, sr) = (avg(0), avg(1), avg(2));
        uv[x].write((((-26 * sr - 87 * sg + 112 * sb + 128) >> 8) + 128).clamp(0, 255) as u8);
        uv[x + 1].write((((112 * sr - 102 * sg - 10 * sb + 128) >> 8) + 128).clamp(0, 255) as u8);
        x += 2;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn avx2(
    top: &[u8],
    bot: &[u8],
    y0: &mut [MaybeUninit<u8>],
    y1: &mut [MaybeUninit<u8>],
    uv: &mut [MaybeUninit<u8>],
) -> usize {
    use std::arch::x86_64::*;

    // Split BGRA into pairs of 16-bit components. Each multiply-add gives
    // one 32-bit dot product, so even the brightest pixels cannot saturate.
    let mask = _mm256_set1_epi16(255);
    let y_br = _mm256_set1_epi32((47 << 16) | 16);
    let y_ga = _mm256_set1_epi32(157);
    let uv_br = _mm256_setr_epi16(
        112, -26, -10, 112, 112, -26, -10, 112, 112, -26, -10, 112, 112, -26, -10, 112,
    );
    let uv_ga = _mm256_setr_epi16(
        -87, 0, -102, 0, -87, 0, -102, 0, -87, 0, -102, 0, -87, 0, -102, 0,
    );
    let groups = _mm256_setr_epi32(0, 4, 0, 4, 0, 4, 0, 4);
    let dot = |br, ga, a, b, offset| {
        let v = _mm256_add_epi32(_mm256_madd_epi16(br, a), _mm256_madd_epi16(ga, b));
        let v = _mm256_add_epi32(v, _mm256_set1_epi32(offset * 256 + 128));
        // All biased sums fit in 16 bits. Pick bits 8..15 of each sum
        // within a lane, then collect the two groups of four bytes.
        let bytes = _mm256_shuffle_epi8(v, _mm256_set1_epi32(0x0d09_0501));
        _mm256_castsi256_si128(_mm256_permutevar8x32_epi32(bytes, groups))
    };

    let mut x = 0;
    while x + 8 <= uv.len() {
        // Eight BGRA pixels (32 bytes) per row, eight bytes per output.
        let top = _mm256_loadu_si256(top.as_ptr().add(x * 4).cast());
        let bot = _mm256_loadu_si256(bot.as_ptr().add(x * 4).cast());
        let br0 = _mm256_and_si256(top, mask);
        let br1 = _mm256_and_si256(bot, mask);
        let ga0 = _mm256_srli_epi16::<8>(top);
        let ga1 = _mm256_srli_epi16::<8>(bot);
        _mm_storel_epi64(y0.as_mut_ptr().add(x).cast(), dot(br0, ga0, y_br, y_ga, 16));
        _mm_storel_epi64(y1.as_mut_ptr().add(x).cast(), dot(br1, ga1, y_br, y_ga, 16));

        // Each component sums to at most 1020, so a horizontal 32-bit add
        // cannot carry between its two 16-bit halves. Duplicate each block
        // for the alternating U and V coefficients.
        let sum = _mm256_hadd_epi32(_mm256_add_epi16(br0, br1), _mm256_add_epi16(ga0, ga1));
        let avg = _mm256_srli_epi16::<2>(sum);
        let br = _mm256_shuffle_epi32::<0b01_01_00_00>(avg);
        let ga = _mm256_shuffle_epi32::<0b11_11_10_10>(avg);
        _mm_storel_epi64(
            uv.as_mut_ptr().add(x).cast(),
            dot(br, ga, uv_br, uv_ga, 128),
        );
        x += 8;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(src: &[u8], w: usize, h: usize, dst: &mut [u8]) {
        unsafe { convert(src, w, h, dst.as_mut_ptr(), dst.len(), false) }
    }

    #[test]
    fn identical_to_scalar_for_unaligned_regions_and_all_even_tails() {
        let mut seed = 42u32;
        for w in (2..=34).step_by(2).chain([1918, 1920, 3840]) {
            let h = 12;
            let mut input = vec![0; w * h * 4 + 1];
            for v in &mut input {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *v = (seed >> 24) as u8;
            }
            let src = &input[1..];
            let mut expected = vec![0; w * h * 3 / 2];
            reference(src, w, h, &mut expected);
            let mut actual = vec![0xa5; expected.len() + 2];
            bgra_to_nv12(src, w, h, &mut actual[1..]);
            assert_eq!(actual[0], 0xa5);
            assert_eq!(&actual[1..=expected.len()], expected, "width {w}");
            assert_eq!(actual[expected.len() + 1], 0xa5);
        }
    }

    #[test]
    #[ignore = "offline conversion timings, run with optimizations"]
    fn full_frame_conversion() {
        use std::hint::black_box;
        use std::time::Instant;

        for (w, h) in [(1920, 1080), (3840, 2160)] {
            let src: Vec<_> = (0..w * h * 4).map(|i| (i ^ (i >> 13)) as u8).collect();
            let mut expected = vec![0; w * h * 3 / 2];
            let mut actual = expected.clone();
            let mut scalar_times = Vec::new();
            let mut selected_times = Vec::new();
            for _ in 0..9 {
                let start = Instant::now();
                reference(black_box(&src), w, h, &mut expected);
                scalar_times.push(start.elapsed());
                let start = Instant::now();
                bgra_to_nv12(black_box(&src), w, h, &mut actual);
                selected_times.push(start.elapsed());
                assert_eq!(actual, expected);
            }
            scalar_times.sort_unstable();
            selected_times.sort_unstable();
            eprintln!(
                "{w}x{h} median scalar {:?}, selected {:?}",
                scalar_times[4], selected_times[4]
            );
        }
    }
}
