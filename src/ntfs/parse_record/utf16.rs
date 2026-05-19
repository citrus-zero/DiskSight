/// SIMD 能力级别缓存，避免每次调用 `is_x86_feature_detected!()` 的运行时开销
#[cfg(target_arch = "x86_64")]
static SIMD_LEVEL: std::sync::OnceLock<u8> = std::sync::OnceLock::new();

/// 检测一次 SIMD 能力并返回级别：2=AVX2, 1=SSE2, 0=无
#[cfg(target_arch = "x86_64")]
fn detect_simd_level() -> u8 {
    if is_x86_feature_detected!("avx2") {
        2
    } else if is_x86_feature_detected!("sse2") {
        1
    } else {
        0
    }
}

/// SIMD优化的UTF-16到字符串转换（分段回退，CJK友好）
///
/// 策略：
/// - 小数据量（<8字符）：直接标量
/// - ASCII 段使用 SIMD 批量打包
/// - 非 ASCII 段逐字符编码到 UTF-8（处理 BMP 和代理对）
/// - 不再因单个非 ASCII 字符丢弃已有的 SIMD 结果
#[inline(always)]
pub(super) fn utf16_to_string_simd(utf16: &[u16]) -> String {
    if utf16.len() < 8 {
        return String::from_utf16_lossy(utf16);
    }

    #[cfg(target_arch = "x86_64")]
    {
        let level = *SIMD_LEVEL.get_or_init(detect_simd_level);
        match level {
            2 => return unsafe { utf16_to_string_avx2(utf16) },
            1 => return unsafe { utf16_to_string_sse2(utf16) },
            _ => {}
        }
    }

    String::from_utf16_lossy(utf16)
}

/// 将单个 UTF-16 码元（或代理对）编码到 UTF-8 输出缓冲区
///
/// 返回消耗的 UTF-16 码元数量（1 或 2）
#[inline(always)]
fn encode_utf16_scalar(utf16: &[u16], pos: usize, out: &mut Vec<u8>) -> usize {
    let c = utf16[pos];
    if c < 0x80 {
        out.push(c as u8);
        1
    } else if c < 0x800 {
        out.push(0xC0 | (c >> 6) as u8);
        out.push(0x80 | (c & 0x3F) as u8);
        1
    } else if (0xD800..=0xDBFF).contains(&c) {
        // 高代理：尝试配对
        if pos + 1 < utf16.len() {
            let low = utf16[pos + 1];
            if (0xDC00..=0xDFFF).contains(&low) {
                let cp = 0x10000 + ((c as u32 - 0xD800) << 10) + (low as u32 - 0xDC00);
                out.push(0xF0 | (cp >> 18) as u8);
                out.push(0x80 | ((cp >> 12) & 0x3F) as u8);
                out.push(0x80 | ((cp >> 6) & 0x3F) as u8);
                out.push(0x80 | (cp & 0x3F) as u8);
                return 2;
            }
        }
        // 孤立代理：替换字符
        out.extend_from_slice("\u{FFFD}".as_bytes());
        1
    } else if (0xDC00..=0xDFFF).contains(&c) {
        // 孤立低代理：替换字符
        out.extend_from_slice("\u{FFFD}".as_bytes());
        1
    } else {
        // BMP 字符（含 CJK）
        out.push(0xE0 | (c >> 12) as u8);
        out.push(0x80 | ((c >> 6) & 0x3F) as u8);
        out.push(0x80 | (c & 0x3F) as u8);
        1
    }
}

/// SSE2优化的UTF-16到字符串转换（分段回退）
///
/// ASCII 段使用 SIMD 批量打包，非 ASCII 段逐字符编码。
#[cfg(target_arch = "x86_64")]
#[inline(always)]
unsafe fn utf16_to_string_sse2(utf16: &[u16]) -> String {
    use std::arch::x86_64::*;

    let len = utf16.len();
    // 按 UTF-16 字符数预分配：纯 ASCII（最常见）无需重分配；
    // 非 ASCII 时 Vec 按倍增扩容，`into_boxed_str()` 再缩容一次，
    // 比旧 `len*2` 方案对 ASCII 文件消除了必然发生的缩容 realloc。
    let mut out = Vec::with_capacity(len);
    let mut i = 0;

    let non_ascii_mask = unsafe { _mm_set1_epi16(0xFF80u16 as i16) };
    let zero = unsafe { _mm_setzero_si128() };

    while i + 8 <= len {
        let chunk = unsafe { _mm_loadu_si128(utf16.as_ptr().add(i) as *const __m128i) };
        let masked = unsafe { _mm_and_si128(chunk, non_ascii_mask) };

        if unsafe { _mm_movemask_epi8(_mm_cmpeq_epi16(masked, zero)) } == 0xFFFF {
            // 全 ASCII 段：SIMD 打包
            let packed = unsafe { _mm_packus_epi16(chunk, zero) };
            let mut buf = [0u8; 16];
            unsafe { _mm_storeu_si128(buf.as_mut_ptr() as *mut __m128i, packed) };
            out.extend_from_slice(&buf[..8]);
            i += 8;
        } else {
            // 非 ASCII 段：逐字符编码（不丢弃前面的结果）
            let end = (i + 8).min(len);
            while i < end {
                i += encode_utf16_scalar(utf16, i, &mut out);
            }
        }
    }

    // 处理剩余部分
    while i < len {
        i += encode_utf16_scalar(utf16, i, &mut out);
    }

    unsafe { String::from_utf8_unchecked(out) }
}

/// AVX2优化的UTF-16到字符串转换（分段回退）
///
/// ASCII 段使用 256 位向量批量打包，非 ASCII 段逐字符编码。
#[cfg(target_arch = "x86_64")]
#[inline(always)]
unsafe fn utf16_to_string_avx2(utf16: &[u16]) -> String {
    use std::arch::x86_64::*;

    let len = utf16.len();
    // 同 SSE2：按字符数预分配，ASCII 完全无 realloc
    let mut out = Vec::with_capacity(len);
    let mut i = 0;

    let non_ascii_mask = unsafe { _mm256_set1_epi16(0xFF80u16 as i16) };
    let zero256 = unsafe { _mm256_setzero_si256() };

    while i + 16 <= len {
        let chunk = unsafe { _mm256_loadu_si256(utf16.as_ptr().add(i) as *const __m256i) };
        let masked = unsafe { _mm256_and_si256(chunk, non_ascii_mask) };

        if unsafe { _mm256_movemask_epi8(_mm256_cmpeq_epi16(masked, zero256)) } == -1i32 {
            // 全 ASCII 段：AVX2 打包
            let packed = unsafe { _mm256_packus_epi16(chunk, zero256) };
            let permuted = unsafe { _mm256_permute4x64_epi64(packed, 0b_11_01_10_00) };
            let low = unsafe { _mm256_castsi256_si128(permuted) };
            let mut buf = [0u8; 16];
            unsafe { _mm_storeu_si128(buf.as_mut_ptr() as *mut __m128i, low) };
            out.extend_from_slice(&buf);
            i += 16;
        } else {
            // 非 ASCII 段：逐字符编码
            let end = (i + 16).min(len);
            while i < end {
                i += encode_utf16_scalar(utf16, i, &mut out);
            }
        }
    }

    // SSE2 处理 8 字符的尾块
    if i + 8 <= len {
        let non_ascii_mask_128 = unsafe { _mm_set1_epi16(0xFF80u16 as i16) };
        let zero = unsafe { _mm_setzero_si128() };
        let chunk = unsafe { _mm_loadu_si128(utf16.as_ptr().add(i) as *const __m128i) };
        let masked = unsafe { _mm_and_si128(chunk, non_ascii_mask_128) };

        if unsafe { _mm_movemask_epi8(_mm_cmpeq_epi16(masked, zero)) } == 0xFFFF {
            let packed = unsafe { _mm_packus_epi16(chunk, zero) };
            let mut buf = [0u8; 16];
            unsafe { _mm_storeu_si128(buf.as_mut_ptr() as *mut __m128i, packed) };
            out.extend_from_slice(&buf[..8]);
            i += 8;
        } else {
            let end = (i + 8).min(len);
            while i < end {
                i += encode_utf16_scalar(utf16, i, &mut out);
            }
        }
    }

    // 处理剩余部分
    while i < len {
        i += encode_utf16_scalar(utf16, i, &mut out);
    }

    unsafe { String::from_utf8_unchecked(out) }
}
