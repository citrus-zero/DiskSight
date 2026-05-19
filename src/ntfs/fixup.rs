use std::arch::x86_64::{
    __m128i, _mm_cmpeq_epi16, _mm_loadu_si128, _mm_movemask_epi8, _mm_set1_epi16,
};
use std::ptr;

/// 应用扇区修复数据到记录缓冲区
#[inline(always)]
#[cfg(target_arch = "x86_64")]
pub fn apply_fixup_slice(record: &mut [u8], fixup_offset: usize, fixup_count: usize) -> bool {
    let fixup_end = fixup_offset + fixup_count.wrapping_mul(2);

    if fixup_end > record.len() || fixup_count == 0 {
        return fixup_count == 0;
    }

    let ptr = record.as_mut_ptr();
    let fixup_ptr = unsafe { ptr.add(fixup_offset) };
    let seq_num = unsafe { ptr::read_unaligned(fixup_ptr.cast::<u16>()).to_le() };

    const SECTOR_SIZE: usize = 512;

    let mut sector_ptr = unsafe { ptr.add(SECTOR_SIZE - 2) };
    let mut fix_ptr = unsafe { fixup_ptr.add(2) };
    let mut remaining = fixup_count - 1;

    let simd_seq_num = unsafe { _mm_set1_epi16(seq_num as i16) };

    while remaining >= 8 {
        unsafe {
            let mut gathered = [0u8; 16];
            for i in 0..8 {
                let src = sector_ptr.add(i * SECTOR_SIZE);
                ptr::copy_nonoverlapping(src, gathered.as_mut_ptr().add(i * 2), 2);
            }

            let sectors_data = _mm_loadu_si128(gathered.as_ptr().cast::<__m128i>());
            let cmp_result = _mm_cmpeq_epi16(sectors_data, simd_seq_num);
            let mask = _mm_movemask_epi8(cmp_result);
            if mask != 0xFFFF {
                return false;
            }

            for i in 0..8 {
                let dst = sector_ptr.add(i * SECTOR_SIZE);
                ptr::copy_nonoverlapping(fix_ptr.add(i * 2), dst, 2);
            }
        }

        sector_ptr = unsafe { sector_ptr.add(8 * SECTOR_SIZE) };
        fix_ptr = unsafe { fix_ptr.add(16) };
        remaining -= 8;
    }

    for _ in 0..remaining {
        let current = unsafe { sector_ptr.cast::<u16>().read_unaligned().to_le() };

        if current != seq_num {
            return false;
        }

        unsafe {
            ptr::copy_nonoverlapping(fix_ptr, sector_ptr, 2);
        }

        sector_ptr = unsafe { sector_ptr.add(SECTOR_SIZE) };
        fix_ptr = unsafe { fix_ptr.add(2) };
    }

    true
}
