use super::record::MftRecord;
use super::utf16::utf16_to_string_simd;
use crate::ntfs::fixup::apply_fixup_slice;
use rayon::iter::IndexedParallelIterator;
use rayon::iter::ParallelIterator;
use rayon::prelude::ParallelSliceMut;
// ==================== NTFS 常量定义 ====================

/// MFT记录签名标识（"FILE"）
const MFT_RECORD_SIGNATURE: &[u8; 4] = b"FILE";

// MFT记录头部偏移量
const FIXUP_OFFSET_OFFSET: usize = 4;
const FIXUP_COUNT_OFFSET: usize = 6;
const RECORD_FLAGS_OFFSET: usize = 22;
const ATTRIBUTE_OFFSET_OFFSET: usize = 20;
const BASE_FILE_REFERENCE_OFFSET: usize = 0x20;

// NTFS属性类型
const ATTRIBUTE_END_MARKER: u32 = 0xFFFFFFFF;
/// $STANDARD_INFORMATION 属性类型（0x10）
const STANDARD_INFORMATION_ATTRIBUTE: u32 = 0x10;
/// 文件名属性类型（0x30）
const FILE_NAME_ATTRIBUTE: u32 = 0x30;
/// 数据属性类型（0x80）
const DATA_ATTRIBUTE: u32 = 0x80;
const RESIDENT_DATA_SIZE_OFFSET: usize = 0x10;
const RESIDENT_CONTENT_OFFSET_OFFSET: usize = 0x14;
const NON_RESIDENT_LOWEST_VCN_OFFSET: usize = 0x10;
const NON_RESIDENT_REAL_SIZE_OFFSET: usize = 0x30;

// FILE_NAME 属性结构偏移量（相对于 FILE_NAME 内容起始）
const FILE_NAME_STRUCT_SIZE: usize = 0x42;
const PARENT_MFT_ID_OFFSET: usize = 0x00;
const FN_CREATED_OFFSET: usize = 0x08;
const FN_MODIFIED_OFFSET: usize = 0x10;
const FN_ACCESSED_OFFSET: usize = 0x20;
const FN_REAL_SIZE_OFFSET: usize = 0x30;
const FN_FILE_ATTRIBUTES_OFFSET: usize = 0x38;
const NAME_LENGTH_OFFSET: usize = 0x40;
const NAMESPACE_OFFSET: usize = 0x41;
const NAME_DATA_OFFSET: usize = 0x42;

// $STANDARD_INFORMATION 属性内容偏移（相对于属性内容起始）
const SI_CREATED_OFFSET: usize = 0x00;
const SI_MODIFIED_OFFSET: usize = 0x08;
const SI_ACCESSED_OFFSET: usize = 0x18;
const SI_FILE_ATTRIBUTES_OFFSET: usize = 0x20;

// 标志位
const RECORD_IN_USE_FLAG: u16 = 0x01;
const RECORD_IS_DIRECTORY: u16 = 0x02;
const NAMESPACE_DOS: u8 = 2;

/// NTFS 文件名最大长度（字符数）
const MAX_NTFS_NAME_CHARS: usize = 255;

/// 文件名候选结构体
#[derive(Clone, Copy)]
struct FileNameCandidate {
    parent_mft_id: u64,
    name_offset: usize,
    name_len: usize,
    data_size: u64,
    created: u64,
    modified: u64,
    accessed: u64,
    file_attributes: u32,
}

// ==================== 公开 API ====================

/// 并行解析一个带全局记录基准索引的数据块
#[inline(always)]
pub fn parse_records_chunk(
    data: &mut [u8],
    record_size: usize,
    base_record_index: u64,
) -> Vec<MftRecord> {
    data.par_chunks_exact_mut(record_size)
        .enumerate()
        .flat_map_iter(|(i, record)| parse_mft_records(record, base_record_index + i as u64))
        .collect()
}

/// 顺序解析一个带全局记录基准索引的数据块
///
/// 用于外层已经具备足够请求级并行度的流水线，
/// 避免在 Rayon 任务内部再次创建并行迭代。
#[inline(always)]
pub fn parse_records_chunk_sequential(
    data: &mut [u8],
    record_size: usize,
    base_record_index: u64,
) -> Vec<MftRecord> {
    let mut entries = Vec::with_capacity(data.len() / record_size);

    for (i, record) in data.chunks_exact_mut(record_size).enumerate() {
        entries.extend(parse_mft_records(record, base_record_index + i as u64));
    }

    entries
}

/// 解析MFT记录数据块并提取所有记录
#[inline(always)]
fn parse_mft_records(record: &mut [u8], record_index: u64) -> Vec<MftRecord> {
    // 基本验证：记录长度和签名检查
    if record.len() < 24 || &record[0..4] != MFT_RECORD_SIGNATURE {
        return Vec::new();
    }

    // ------------------- NTFS修复机制 -------------------
    let fixup_offset = u16::from_le_bytes(
        record[FIXUP_OFFSET_OFFSET..FIXUP_OFFSET_OFFSET + 2]
            .try_into()
            .unwrap(),
    ) as usize;
    let fixup_count = u16::from_le_bytes(
        record[FIXUP_COUNT_OFFSET..FIXUP_COUNT_OFFSET + 2]
            .try_into()
            .unwrap(),
    ) as usize;

    if !apply_fixup_slice(record, fixup_offset, fixup_count) {
        return Vec::new();
    }

    // ------------------- 记录状态检查 -------------------
    let record_flags = u16::from_le_bytes(
        record[RECORD_FLAGS_OFFSET..RECORD_FLAGS_OFFSET + 2]
            .try_into()
            .unwrap(),
    );
    let base_mft_id = u64::from_le_bytes(
        record[BASE_FILE_REFERENCE_OFFSET..BASE_FILE_REFERENCE_OFFSET + 8]
            .try_into()
            .unwrap(),
    ) & 0x0000FFFFFFFFFFFF;
    let logical_mft_id = if base_mft_id == 0 {
        record_index
    } else {
        base_mft_id
    };
    if record_flags & RECORD_IN_USE_FLAG == 0 {
        return Vec::new();
    }

    // ------------------- 快速路径：目录无需 $DATA 属性 -------------------
    let is_directory = record_flags & RECORD_IS_DIRECTORY != 0;

    // ------------------- 属性遍历 -------------------
    let mut attr_offset = u16::from_le_bytes(
        record[ATTRIBUTE_OFFSET_OFFSET..ATTRIBUTE_OFFSET_OFFSET + 2]
            .try_into()
            .unwrap(),
    ) as usize;

    let mut file_name_candidates = Vec::with_capacity(2);
    let mut fallback_parent_mft_id = 0u64;
    let mut data_size = 0u64;
    let mut found_unnamed_data = false;
    let mut named_data_sizes = std::collections::HashMap::<Box<str>, u64>::new();

    // $STANDARD_INFORMATION 字段
    let mut si_created = 0u64;
    let mut si_modified = 0u64;
    let mut si_accessed = 0u64;
    let mut si_file_attributes = 0u32;

    // 早期终止标志：跟踪已找到的必需属性
    let mut found_si = false;
    let mut found_name = false;
    // 目录不需要 $DATA，直接标记为已找到以启用早期终止
    let mut found_data = is_directory;

    while attr_offset + 8 <= record.len() {
        let attr_type =
            u32::from_le_bytes(record[attr_offset..attr_offset + 4].try_into().unwrap());

        if attr_type == ATTRIBUTE_END_MARKER {
            break;
        }

        let attr_len =
            u32::from_le_bytes(record[attr_offset + 4..attr_offset + 8].try_into().unwrap())
                as usize;

        if attr_len < 8 || attr_offset + attr_len > record.len() {
            break;
        }

        // 早期终止：NTFS 属性按类型升序排列
        // 0x10(SI) → 0x30(NAME) → 0x80(DATA) → ...
        // 如果已找到所有三个必需属性且当前属性类型超过 $DATA，无需继续
        if attr_type > DATA_ATTRIBUTE && found_si && found_name && found_data {
            break;
        }

        match attr_type {
            STANDARD_INFORMATION_ATTRIBUTE => {
                // $STANDARD_INFORMATION：resident 属性。真实内容偏移来自属性头，
                // 不能假设固定 0x18，否则非常规 resident 头会读错时间/属性。
                if let Some(content_start) =
                    resident_content_start(record, attr_offset, attr_len, 0x24)
                {
                    let c = &record[content_start..];
                    si_created = read_u64_le(c, SI_CREATED_OFFSET).unwrap_or(0);
                    si_modified = read_u64_le(c, SI_MODIFIED_OFFSET).unwrap_or(0);
                    si_accessed = read_u64_le(c, SI_ACCESSED_OFFSET).unwrap_or(0);
                    si_file_attributes = read_u32_le(c, SI_FILE_ATTRIBUTES_OFFSET).unwrap_or(0);
                }
                found_si = true;
            }
            FILE_NAME_ATTRIBUTE => {
                if let Some(base) =
                    resident_content_start(record, attr_offset, attr_len, FILE_NAME_STRUCT_SIZE)
                {
                    let fna = &record[base..];
                    let namespace = fna[NAMESPACE_OFFSET];

                    if namespace != NAMESPACE_DOS {
                        let parent_mft_id = read_u64_le(fna, PARENT_MFT_ID_OFFSET).unwrap_or(0)
                            & 0x0000FFFFFFFFFFFF;
                        fallback_parent_mft_id = parent_mft_id;

                        let name_len = fna[NAME_LENGTH_OFFSET] as usize;
                        if name_len > 0 && name_len <= MAX_NTFS_NAME_CHARS {
                            push_file_name_candidate(
                                record,
                                &mut file_name_candidates,
                                FileNameCandidate {
                                    parent_mft_id,
                                    name_offset: base + NAME_DATA_OFFSET,
                                    name_len,
                                    data_size: read_u64_le(fna, FN_REAL_SIZE_OFFSET).unwrap_or(0),
                                    created: read_u64_le(fna, FN_CREATED_OFFSET).unwrap_or(0),
                                    modified: read_u64_le(fna, FN_MODIFIED_OFFSET).unwrap_or(0),
                                    accessed: read_u64_le(fna, FN_ACCESSED_OFFSET).unwrap_or(0),
                                    file_attributes: read_u32_le(fna, FN_FILE_ATTRIBUTES_OFFSET)
                                        .unwrap_or(0),
                                },
                            );
                        }
                        found_name = true;
                    }
                }
            }
            DATA_ATTRIBUTE => {
                if attr_len >= 10 {
                    let non_resident = record[attr_offset + 8];
                    let name_len = record[attr_offset + 9] as usize;
                    let attr_data_size =
                        parse_data_attribute_size(record, attr_offset, attr_len, non_resident);

                    if name_len == 0 {
                        data_size = data_size.max(attr_data_size);
                        found_unnamed_data = true;
                        found_data = true;
                    } else if let Some(stream_name) =
                        decode_attribute_name(record, attr_offset, name_len)
                    {
                        let entry = named_data_sizes.entry(stream_name).or_insert(0);
                        *entry = (*entry).max(attr_data_size);
                    }
                }
            }
            _ => {}
        }

        attr_offset += attr_len;
    }

    let mut records = Vec::with_capacity(file_name_candidates.len().max(1));
    let named_data_total = named_data_sizes
        .values()
        .copied()
        .fold(0u64, u64::saturating_add);

    if file_name_candidates.is_empty() {
        if base_mft_id != 0 {
            if data_size != 0 {
                records.push(MftRecord {
                    mft_id: logical_mft_id,
                    is_extension: true,
                    parent_mft_id: 0,
                    name: Box::<str>::from(""),
                    is_dir: false,
                    file_attributes: si_file_attributes,
                    size: data_size,
                    created: si_created,
                    modified: si_modified,
                    accessed: si_accessed,
                });
            }

            return records;
        }

        if should_skip_reserved_system_fallback_record(record_index) {
            return records;
        }

        let name = fallback_name(record_index);
        let effective_size = effective_record_data_size(&name, data_size, named_data_total);
        records.push(MftRecord {
            mft_id: logical_mft_id,
            is_extension: false,
            parent_mft_id: fallback_parent_mft_id,
            name,
            is_dir: is_directory,
            file_attributes: si_file_attributes,
            size: effective_size,
            created: si_created,
            modified: si_modified,
            accessed: si_accessed,
        });
    } else {
        for candidate in file_name_candidates.iter().copied() {
            let name = decode_file_name(record, candidate, record_index);
            let effective_size = resolved_record_size(
                &name,
                is_directory,
                found_unnamed_data,
                data_size,
                named_data_total,
                candidate.data_size,
            );
            records.push(MftRecord {
                mft_id: logical_mft_id,
                is_extension: false,
                parent_mft_id: candidate.parent_mft_id,
                name,
                is_dir: is_directory,
                file_attributes: prefer_nonzero_u32(si_file_attributes, candidate.file_attributes),
                size: effective_size,
                created: prefer_nonzero_u64(si_created, candidate.created),
                modified: prefer_nonzero_u64(si_modified, candidate.modified),
                accessed: prefer_nonzero_u64(si_accessed, candidate.accessed),
            });
        }
    }

    records
}

#[inline(always)]
fn resident_content_start(
    record: &[u8],
    attr_offset: usize,
    attr_len: usize,
    min_content_len: usize,
) -> Option<usize> {
    if attr_len < RESIDENT_CONTENT_OFFSET_OFFSET + 2 {
        return None;
    }

    let content_offset = u16::from_le_bytes(
        record
            .get(
                attr_offset + RESIDENT_CONTENT_OFFSET_OFFSET
                    ..attr_offset + RESIDENT_CONTENT_OFFSET_OFFSET + 2,
            )?
            .try_into()
            .ok()?,
    ) as usize;
    let attr_end = attr_offset.checked_add(attr_len)?;
    let content_start = attr_offset.checked_add(content_offset)?;
    let content_end = content_start.checked_add(min_content_len)?;

    if content_offset < 0x18 || content_offset > attr_len || content_end > attr_end {
        return None;
    }

    (content_end <= record.len()).then_some(content_start)
}

#[inline(always)]
fn resolved_record_size(
    name: &str,
    is_directory: bool,
    found_unnamed_data: bool,
    unnamed_data_size: u64,
    named_data_total: u64,
    file_name_size: u64,
) -> u64 {
    if is_directory {
        return 0;
    }

    if found_unnamed_data || named_data_total != 0 {
        effective_record_data_size(name, unnamed_data_size, named_data_total)
    } else {
        file_name_size
    }
}

#[inline(always)]
fn prefer_nonzero_u64(primary: u64, fallback: u64) -> u64 {
    if primary != 0 { primary } else { fallback }
}

#[inline(always)]
fn prefer_nonzero_u32(primary: u32, fallback: u32) -> u32 {
    if primary != 0 { primary } else { fallback }
}

#[inline(always)]
fn read_u64_le(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        data.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

#[inline(always)]
fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

#[inline(always)]
fn parse_data_attribute_size(
    record: &[u8],
    attr_offset: usize,
    attr_len: usize,
    non_resident: u8,
) -> u64 {
    if non_resident == 0 {
        if attr_len >= RESIDENT_DATA_SIZE_OFFSET + 4 {
            read_u32_le(record, attr_offset + RESIDENT_DATA_SIZE_OFFSET).unwrap_or(0) as u64
        } else {
            0
        }
    } else if attr_len >= NON_RESIDENT_REAL_SIZE_OFFSET + 8 {
        let lowest_vcn =
            read_u64_le(record, attr_offset + NON_RESIDENT_LOWEST_VCN_OFFSET).unwrap_or(0);
        if lowest_vcn == 0 {
            read_u64_le(record, attr_offset + NON_RESIDENT_REAL_SIZE_OFFSET).unwrap_or(0)
        } else {
            0
        }
    } else {
        0
    }
}

#[inline(always)]
fn decode_attribute_name(record: &[u8], attr_offset: usize, name_len: usize) -> Option<Box<str>> {
    if name_len == 0 || name_len > MAX_NTFS_NAME_CHARS || attr_offset + 12 > record.len() {
        return None;
    }

    let name_offset =
        u16::from_le_bytes(record[attr_offset + 10..attr_offset + 12].try_into().ok()?) as usize;
    decode_utf16_name(record, attr_offset + name_offset, name_len)
}

#[inline(always)]
fn decode_utf16_name(record: &[u8], name_offset: usize, name_len: usize) -> Option<Box<str>> {
    let end = name_offset.checked_add(name_len.checked_mul(2)?)?;
    if end > record.len() {
        return None;
    }

    let raw_bytes = &record[name_offset..end];
    let mut stack_buf = [0u16; MAX_NTFS_NAME_CHARS];
    for (i, pair) in raw_bytes.chunks_exact(2).enumerate() {
        stack_buf[i] = u16::from_le_bytes([pair[0], pair[1]]);
    }
    let utf16_slice = &stack_buf[..name_len];

    let mut name = utf16_to_string_simd(utf16_slice);
    if name.as_bytes().contains(&0) {
        name.retain(|c| c != '\0');
    }

    if name.is_empty() {
        None
    } else {
        Some(name.into_boxed_str())
    }
}

#[inline(always)]
fn effective_record_data_size(name: &str, unnamed_data_size: u64, named_data_total: u64) -> u64 {
    if should_include_named_data_for_metadata(name) {
        unnamed_data_size.saturating_add(named_data_total)
    } else {
        unnamed_data_size
    }
}

#[inline(always)]
fn should_include_named_data_for_metadata(name: &str) -> bool {
    matches!(
        name,
        "$Secure" | "$ObjId" | "$Quota" | "$Reparse" | "$UsnJrnl"
    )
}

#[inline(always)]
fn should_skip_reserved_system_fallback_record(record_index: u64) -> bool {
    (12..=15).contains(&record_index)
}

/// 添加文件名候选
fn push_file_name_candidate(
    record: &[u8],
    candidates: &mut Vec<FileNameCandidate>,
    candidate: FileNameCandidate,
) {
    let candidate_end = candidate.name_offset + candidate.name_len * 2;
    if candidate_end > record.len() {
        return;
    }

    let candidate_bytes = &record[candidate.name_offset..candidate_end];
    let is_duplicate = candidates.iter().any(|existing| {
        if existing.parent_mft_id != candidate.parent_mft_id
            || existing.name_len != candidate.name_len
        {
            return false;
        }
        let existing_end = existing.name_offset + existing.name_len * 2;
        existing_end <= record.len()
            && record[existing.name_offset..existing_end] == *candidate_bytes
    });

    if !is_duplicate {
        candidates.push(candidate);
    }
}

/// 解码文件名（UTF-16 编码）
#[inline(always)]
fn decode_file_name(record: &[u8], candidate: FileNameCandidate, record_index: u64) -> Box<str> {
    let Some(name) = decode_utf16_name(record, candidate.name_offset, candidate.name_len) else {
        return fallback_name(record_index);
    };

    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_file_size_includes_named_streams() {
        assert_eq!(effective_record_data_size("$Secure", 0, 120), 120);
        assert_eq!(effective_record_data_size("$UsnJrnl", 32, 96), 128);
    }

    #[test]
    fn badclus_ignores_named_stream_virtual_volume_size() {
        assert_eq!(
            effective_record_data_size("$BadClus", 0, 487_320_452_608),
            0
        );
    }

    #[test]
    fn normal_file_size_ignores_named_streams() {
        assert_eq!(effective_record_data_size("normal.txt", 10, 100), 10);
        assert_eq!(effective_record_data_size("$IABCDEF", 10, 100), 10);
    }

    #[test]
    fn file_name_duplicate_info_fills_missing_size_and_times() {
        let mut record = test_record();
        let mut attr_offset = TEST_ATTR_OFFSET;
        append_file_name_attribute(
            &mut record,
            &mut attr_offset,
            "fallback.bin",
            FileNameDuplicateInfo {
                parent_mft_id: 5,
                size: 12_345,
                created: 132_000_000_000_000_001,
                modified: 132_000_000_000_000_002,
                accessed: 132_000_000_000_000_003,
                file_attributes: 0x20,
            },
        );
        write_u32(&mut record, attr_offset, ATTRIBUTE_END_MARKER);

        let records = parse_mft_records(&mut record, 42);

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].name.as_ref(), "fallback.bin");
        assert_eq!(records[0].parent_mft_id, 5);
        assert_eq!(records[0].size, 12_345);
        assert_eq!(records[0].created, 132_000_000_000_000_001);
        assert_eq!(records[0].modified, 132_000_000_000_000_002);
        assert_eq!(records[0].accessed, 132_000_000_000_000_003);
        assert_eq!(records[0].file_attributes, 0x20);
    }

    #[test]
    fn data_attribute_size_wins_over_file_name_duplicate_size() {
        let mut record = test_record();
        let mut attr_offset = TEST_ATTR_OFFSET;
        append_file_name_attribute(
            &mut record,
            &mut attr_offset,
            "current.bin",
            FileNameDuplicateInfo {
                parent_mft_id: 5,
                size: 99_999,
                created: 0,
                modified: 0,
                accessed: 0,
                file_attributes: 0,
            },
        );
        append_resident_data_attribute(&mut record, &mut attr_offset, 4_096);
        write_u32(&mut record, attr_offset, ATTRIBUTE_END_MARKER);

        let records = parse_mft_records(&mut record, 42);

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].size, 4_096);
    }

    #[test]
    fn non_resident_continuation_extent_does_not_contribute_logical_size() {
        let mut attribute = vec![0u8; 64];
        attribute[16..24].copy_from_slice(&1u64.to_le_bytes());
        attribute[48..56].copy_from_slice(&4096u64.to_le_bytes());

        assert_eq!(
            parse_data_attribute_size(&attribute, 0, attribute.len(), 1),
            0
        );
    }

    #[test]
    fn non_resident_initial_extent_reports_logical_size() {
        let mut attribute = vec![0u8; 64];
        attribute[16..24].copy_from_slice(&0u64.to_le_bytes());
        attribute[48..56].copy_from_slice(&4096u64.to_le_bytes());

        assert_eq!(
            parse_data_attribute_size(&attribute, 0, attribute.len(), 1),
            4096
        );
    }

    #[test]
    fn reserved_system_records_do_not_emit_fallback_names() {
        assert!(should_skip_reserved_system_fallback_record(12));
        assert!(should_skip_reserved_system_fallback_record(15));
        assert!(!should_skip_reserved_system_fallback_record(11));
        assert!(!should_skip_reserved_system_fallback_record(16));
    }

    const TEST_RECORD_SIZE: usize = 1024;
    const TEST_ATTR_OFFSET: usize = 0x38;
    const TEST_FIXUP_OFFSET: usize = 0x30;
    const TEST_FIXUP_SEQUENCE: u16 = 0xBEEF;

    #[derive(Clone, Copy)]
    struct FileNameDuplicateInfo {
        parent_mft_id: u64,
        size: u64,
        created: u64,
        modified: u64,
        accessed: u64,
        file_attributes: u32,
    }

    fn test_record() -> Vec<u8> {
        let mut record = vec![0u8; TEST_RECORD_SIZE];
        record[0..4].copy_from_slice(MFT_RECORD_SIGNATURE);
        write_u16(&mut record, FIXUP_OFFSET_OFFSET, TEST_FIXUP_OFFSET as u16);
        write_u16(&mut record, FIXUP_COUNT_OFFSET, 3);
        write_u16(
            &mut record,
            ATTRIBUTE_OFFSET_OFFSET,
            TEST_ATTR_OFFSET as u16,
        );
        write_u16(&mut record, RECORD_FLAGS_OFFSET, RECORD_IN_USE_FLAG);
        write_u16(&mut record, TEST_FIXUP_OFFSET, TEST_FIXUP_SEQUENCE);
        write_u16(&mut record, 510, TEST_FIXUP_SEQUENCE);
        write_u16(&mut record, 1022, TEST_FIXUP_SEQUENCE);
        record
    }

    fn append_file_name_attribute(
        record: &mut [u8],
        attr_offset: &mut usize,
        name: &str,
        info: FileNameDuplicateInfo,
    ) {
        let name_utf16 = name.encode_utf16().collect::<Vec<_>>();
        let attr_len = 0x18 + FILE_NAME_STRUCT_SIZE + name_utf16.len() * 2;
        let base = *attr_offset;
        write_u32(record, base, FILE_NAME_ATTRIBUTE);
        write_u32(record, base + 4, attr_len as u32);
        write_u16(record, base + RESIDENT_CONTENT_OFFSET_OFFSET, 0x18);

        let content = base + 0x18;
        write_u64(record, content + PARENT_MFT_ID_OFFSET, info.parent_mft_id);
        write_u64(record, content + FN_CREATED_OFFSET, info.created);
        write_u64(record, content + FN_MODIFIED_OFFSET, info.modified);
        write_u64(record, content + FN_ACCESSED_OFFSET, info.accessed);
        write_u64(record, content + FN_REAL_SIZE_OFFSET, info.size);
        write_u32(
            record,
            content + FN_FILE_ATTRIBUTES_OFFSET,
            info.file_attributes,
        );
        record[content + NAME_LENGTH_OFFSET] = name_utf16.len() as u8;
        record[content + NAMESPACE_OFFSET] = 1;

        for (index, unit) in name_utf16.into_iter().enumerate() {
            write_u16(record, content + NAME_DATA_OFFSET + index * 2, unit);
        }

        *attr_offset += attr_len;
    }

    fn append_resident_data_attribute(record: &mut [u8], attr_offset: &mut usize, size: u32) {
        let attr_len = 0x18;
        let base = *attr_offset;
        write_u32(record, base, DATA_ATTRIBUTE);
        write_u32(record, base + 4, attr_len as u32);
        write_u32(record, base + RESIDENT_DATA_SIZE_OFFSET, size);
        write_u16(record, base + RESIDENT_CONTENT_OFFSET_OFFSET, 0x18);
        *attr_offset += attr_len;
    }

    fn write_u16(record: &mut [u8], offset: usize, value: u16) {
        record[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn write_u32(record: &mut [u8], offset: usize, value: u32) {
        record[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn write_u64(record: &mut [u8], offset: usize, value: u64) {
        record[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }
}

/// 生成回退文件名（"FILE_<index>"），使用栈缓冲避免 format! 堆分配
#[inline(always)]
fn fallback_name(record_index: u64) -> Box<str> {
    // "FILE_" = 5 字节，u64 最大 20 位 → 25 字节栈缓冲足够
    let mut buf = [0u8; 25];
    buf[..5].copy_from_slice(b"FILE_");
    let mut n = record_index;
    if n == 0 {
        buf[5] = b'0';
        return unsafe { std::str::from_utf8_unchecked(&buf[..6]) }.into();
    }
    // 先计算位数
    let mut tmp = [0u8; 20];
    let mut pos = 0;
    while n > 0 {
        tmp[pos] = b'0' + (n % 10) as u8;
        n /= 10;
        pos += 1;
    }
    // 反转写入 buf
    for i in 0..pos {
        buf[5 + i] = tmp[pos - 1 - i];
    }
    unsafe { std::str::from_utf8_unchecked(&buf[..5 + pos]) }.into()
}
