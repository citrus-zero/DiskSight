//! MFT记录0读取模块
//!
//! 本模块专门用于读取NTFS文件系统的MFT（主文件表）记录0，即$MFT文件自身的元数据记录。
//! MFT记录0包含了NTFS文件系统的关键元数据，是解析整个文件系统的基础。

use crate::ntfs::error::Error;
use crate::ntfs::fixup::apply_fixup_slice;
use crate::ntfs::volume::NtfsLayout;
use std::fs::File;
use std::os::windows::fs::FileExt;

/// MFT记录0的标准大小（1024字节）
const MFT_RECORD0_SIZE: usize = 1024;

/// 临时缓冲区的对齐要求（4KB对齐，用于无缓冲I/O）
const SCRATCH_ALIGNMENT: usize = 4096;

/// 临时缓冲区的容量（4KB）
const SCRATCH_CAPACITY: usize = 4096;

/// NTFS修复机制使用的标准扇区大小（512字节）
const NTFS_FIXUP_SECTOR_SIZE: usize = 512;

/// MFT记录0的期望修复计数（1024字节记录跨越3个扇区）
const EXPECTED_FIXUP_COUNT: usize = MFT_RECORD0_SIZE / NTFS_FIXUP_SECTOR_SIZE + 1;

/// MFT记录头的最小大小（标准NTFS记录头大小）
const MIN_FIXUP_OFFSET: usize = 0x30;

/// MFT记录的有效签名（"FILE"）
const MFT_RECORD_SIGNATURE: &[u8; 4] = b"FILE";

/// 4KB对齐的临时缓冲区结构体
#[repr(align(4096))]
struct AlignedScratch([u8; SCRATCH_CAPACITY]);

/// 安全的乘法运算，防止整数溢出
#[inline(always)]
fn checked_mul_u64(lhs: u64, rhs: u64, message: &'static str) -> Result<u64, Error> {
    lhs.checked_mul(rhs)
        .ok_or_else(|| Error::invalid_data(message))
}

/// 将数值向上对齐到指定的边界
#[inline(always)]
fn round_up(value: usize, alignment: usize) -> Result<usize, Error> {
    if alignment == 0 || !alignment.is_power_of_two() {
        return Err(Error::invalid_data("扇区大小必须为非零且是2的幂次方"));
    }

    let remainder = value % alignment;
    if remainder == 0 {
        Ok(value)
    } else {
        value
            .checked_add(alignment - remainder)
            .ok_or_else(|| Error::invalid_data("对齐后的MFT读取大小溢出"))
    }
}

/// 从指定偏移量精确读取指定长度的数据
#[inline(always)]
fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> Result<(), Error> {
    while !buf.is_empty() {
        let read = file.seek_read(buf, offset).map_err(Error::Io)?;
        if read == 0 {
            return Err(Error::invalid_data("无法填充完整的MFT记录缓冲区"));
        }

        let (_, rest) = buf.split_at_mut(read);
        buf = rest;
        offset = offset
            .checked_add(read as u64)
            .ok_or_else(|| Error::invalid_data("MFT记录读取偏移量溢出"))?;
    }

    Ok(())
}

/// 验证MFT记录签名
#[inline(always)]
fn validate_mft_signature(buf: &[u8]) -> Result<(), Error> {
    if &buf[0..4] != MFT_RECORD_SIGNATURE {
        Err(Error::invalid_data("MFT记录0具有无效的魔术签名"))
    } else {
        Ok(())
    }
}

/// 提取并验证修复信息
#[inline(always)]
fn extract_fixup_info(buf: &[u8]) -> Result<(usize, usize), Error> {
    let fixup_offset = u16::from_le_bytes([buf[4], buf[5]]) as usize;
    let fixup_count = u16::from_le_bytes([buf[6], buf[7]]) as usize;

    if fixup_offset < MIN_FIXUP_OFFSET {
        return Err(Error::invalid_data("MFT记录0修复偏移量低于最小头部大小"));
    }

    if fixup_count != EXPECTED_FIXUP_COUNT {
        return Err(Error::invalid_data(
            "MFT记录0修复计数与期望的扇区计数不匹配",
        ));
    }

    Ok((fixup_offset, fixup_count))
}

/// 验证缓冲区对齐要求
#[inline(always)]
fn validate_buffer_alignment(bytes_per_sector: usize, read_len: usize) -> Result<(), Error> {
    if SCRATCH_ALIGNMENT % bytes_per_sector != 0 || read_len > SCRATCH_CAPACITY {
        Err(Error::invalid_data("MFT记录0读取需要更大的对齐临时缓冲区"))
    } else {
        Ok(())
    }
}

/// 验证偏移量对齐
#[inline(always)]
fn validate_offset_alignment(offset: u64, bytes_per_sector: u16) -> Result<(), Error> {
    if offset % bytes_per_sector as u64 != 0 {
        Err(Error::invalid_data(
            "MFT记录0偏移量未按扇区对齐，无法进行无缓冲I/O",
        ))
    } else {
        Ok(())
    }
}

/// 读取MFT记录0（$MFT文件自身的元数据记录）
pub fn read_mft_record0(
    volume: &File,
    layout: &NtfsLayout,
) -> Result<[u8; MFT_RECORD0_SIZE], Error> {
    // 验证MFT记录大小
    if layout.mft_record_size as usize != MFT_RECORD0_SIZE {
        return Err(Error::invalid_data(
            "read_mft_record0 当前仅支持 1024 字节的 MFT 记录",
        ));
    }

    let bytes_per_sector = layout.bytes_per_sector as usize;

    // 计算对齐后的读取长度
    let read_len = round_up(MFT_RECORD0_SIZE, bytes_per_sector)?;

    // 验证缓冲区对齐要求
    validate_buffer_alignment(bytes_per_sector, read_len)?;

    // 计算磁盘偏移量
    let offset = checked_mul_u64(
        layout.mft_start_lcn,
        layout.cluster_size as u64,
        "MFT 记录 0 磁盘偏移量溢出",
    )?;

    // 验证偏移量对齐
    validate_offset_alignment(offset, layout.bytes_per_sector as u16)?;

    // 读取数据到临时缓冲区
    let mut scratch = AlignedScratch([0u8; SCRATCH_CAPACITY]);
    read_exact_at(volume, &mut scratch.0[..read_len], offset)?;

    // 提取MFT记录数据
    let mut buf = [0u8; MFT_RECORD0_SIZE];
    buf.copy_from_slice(&scratch.0[..MFT_RECORD0_SIZE]);

    // 验证记录签名
    validate_mft_signature(&buf)?;

    // 提取并验证修复信息
    let (fixup_offset, fixup_count) = extract_fixup_info(&buf)?;

    // 应用修复机制
    if !apply_fixup_slice(&mut buf, fixup_offset, fixup_count) {
        return Err(Error::invalid_data("无法为MFT记录0应用修复机制"));
    }

    Ok(buf)
}
