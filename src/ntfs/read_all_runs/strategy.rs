//! I/O 策略常量 + ContinuousSegment + 所有规划函数（纯计算，无 I/O 副作用）

use crate::ntfs::extract_run_list::DataRun;
use std::cmp;
use std::io;
// 异步I/O配置常量

/// 默认异步请求大小（16MB）
const ASYNC_DEFAULT_REQUEST_SIZE: usize = 16 * 1024 * 1024;
/// 大文件异步请求大小（32MB）
const ASYNC_LARGE_REQUEST_SIZE: usize = 32 * 1024 * 1024;
/// 超大文件异步请求大小（64MB）
const ASYNC_HUGE_REQUEST_SIZE: usize = 64 * 1024 * 1024;
/// 极大文件异步请求大小（128MB）
const ASYNC_EXTREME_REQUEST_SIZE: usize = 128 * 1024 * 1024;

/// 大段阈值（256MB）
const ASYNC_LARGE_SEGMENT_THRESHOLD: usize = 256 * 1024 * 1024;
/// 超大段阈值（1GB）
const ASYNC_HUGE_SEGMENT_THRESHOLD: usize = 1024 * 1024 * 1024;
/// 极大段阈值（2GB）
const ASYNC_EXTREME_SEGMENT_THRESHOLD: usize = 2 * 1024 * 1024 * 1024;

// 系统资源自适应配置

/// 高核心数系统的目标在途字节数（512MB）
const HIGH_CORE_TARGET_IN_FLIGHT_BYTES: usize = 512 * 1024 * 1024;
/// 默认目标在途字节数（384MB）
const DEFAULT_TARGET_IN_FLIGHT_BYTES: usize = 384 * 1024 * 1024;
/// 低核心数系统的目标在途字节数（256MB）
const LOW_CORE_TARGET_IN_FLIGHT_BYTES: usize = 256 * 1024 * 1024;

/// 高核心数系统的最大队列深度
const HIGH_CORE_MAX_QUEUE_DEPTH: usize = 64;
/// 默认异步队列深度
const DEFAULT_ASYNC_QUEUE_DEPTH: usize = 32;
/// 低核心数系统的队列深度
const LOW_CORE_QUEUE_DEPTH: usize = 16;

/// 高核心数阈值（16核心）
const HIGH_CORE_THRESHOLD: usize = 16;
/// 低核心数阈值（8核心）
const LOW_CORE_THRESHOLD: usize = 8;
/// 最小异步队列深度
const MIN_ASYNC_QUEUE_DEPTH: usize = 16;
/// 最小在途字节预算（128MB）
const MIN_ASYNC_IN_FLIGHT_BYTES: usize = 128 * 1024 * 1024;

/// 连续磁盘段描述符（合并相邻运行后）
///
/// 表示磁盘上连续的数据区域，用于优化读取操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ContinuousSegment {
    /// 磁盘偏移量（64位）
    pub(super) disk_offset: u64,
    /// 磁盘长度（字节）
    pub(super) byte_length: usize,
    /// 缓冲区起始位置（字节）
    pub(super) buffer_start: usize,
}

/// 直接读取计划单元
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DirectReadPlan {
    /// 读取请求偏移量（字节）
    pub(super) request_offset: u64,
    /// 读取请求长度（字节）
    pub(super) request_length: usize,
    /// 缓冲区起始位置（字节）
    pub(super) buffer_start: usize,
}

/// 获取最大段大小
pub(super) fn largest_segment_size(segments: &[ContinuousSegment]) -> usize {
    segments
        .iter()
        .map(|segment| segment.byte_length)
        .max()
        .unwrap_or(0)
}

/// 根据数据特征决定异步请求大小
///
/// 提档依据为 **总 MFT 体量（total_size）** 而非单段最大值。
/// 理由：`build_direct_read_plans` 会自动把请求截断到段末尾，
/// 因此请求大小不必与段大小对齐；总量更能反映"值不值得发更大请求"的判断。
///
/// 档位：
/// | 条件 | 请求大小 | 说明 |
/// |---|---|---|
/// | 单段 ≥ 2GB 且总量 ≥ 1GB | 128MB | 极罕见的巨型连续 MFT |
/// | 总量 ≥ 1GB | 64MB | 超大 MFT|
/// | 总量 ≥ 256MB | 32MB | 中等 MFT|
/// | 其他 | 16MB | 小 MFT|
pub(super) fn aggressive_request_size(total_size: usize, max_segment_size: usize) -> usize {
    if max_segment_size >= ASYNC_EXTREME_SEGMENT_THRESHOLD
        && total_size >= HIGH_CORE_TARGET_IN_FLIGHT_BYTES
    {
        ASYNC_EXTREME_REQUEST_SIZE
    } else if total_size >= ASYNC_HUGE_SEGMENT_THRESHOLD {
        ASYNC_HUGE_REQUEST_SIZE
    } else if total_size >= ASYNC_LARGE_SEGMENT_THRESHOLD {
        ASYNC_LARGE_REQUEST_SIZE
    } else {
        ASYNC_DEFAULT_REQUEST_SIZE
    }
}

/// 根据共享盘扫描次数调整请求大小
pub(super) fn shared_device_request_size(
    base_request_size: usize,
    shared_device_scan_count: usize,
) -> usize {
    if shared_device_scan_count <= 1 {
        return base_request_size;
    }

    let mut adjusted = base_request_size;
    let mut remaining_reductions = shared_device_scan_count - 1;
    while remaining_reductions > 0 && adjusted > ASYNC_DEFAULT_REQUEST_SIZE {
        adjusted /= 2;
        remaining_reductions -= 1;
    }
    adjusted.max(ASYNC_DEFAULT_REQUEST_SIZE)
}

/// 根据系统资源计算最优的异步队列深度
///
/// 自适应策略基于CPU核心数：
/// - 低核心数（<8）：保守配置，目标256MB在途数据
/// - 中等核心数（8-16）：平衡配置，目标384MB在途数据
/// - 高核心数（>16）：激进配置，目标512MB在途数据
pub(super) fn minimum_queue_depth(request_size: usize) -> usize {
    cmp::max(
        1,
        cmp::min(
            MIN_ASYNC_QUEUE_DEPTH,
            MIN_ASYNC_IN_FLIGHT_BYTES.div_ceil(request_size),
        ),
    )
}

/// 根据共享盘扫描次数调整队列深度
pub(super) fn aggressive_queue_depth(
    request_size: usize,
    plan_count: usize,
    shared_device_scan_count: usize,
) -> (usize, usize) {
    let available_parallelism = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1);

    let (target_in_flight_bytes, max_queue_depth) = if available_parallelism < LOW_CORE_THRESHOLD {
        (LOW_CORE_TARGET_IN_FLIGHT_BYTES, LOW_CORE_QUEUE_DEPTH)
    } else if available_parallelism < HIGH_CORE_THRESHOLD {
        (DEFAULT_TARGET_IN_FLIGHT_BYTES, DEFAULT_ASYNC_QUEUE_DEPTH)
    } else {
        (HIGH_CORE_TARGET_IN_FLIGHT_BYTES, HIGH_CORE_MAX_QUEUE_DEPTH)
    };

    let shared_device_scan_count = shared_device_scan_count.max(1);
    let base_adjusted_target = target_in_flight_bytes / shared_device_scan_count;
    let adjusted_target_in_flight_bytes = cmp::max(base_adjusted_target, request_size);
    let desired_queue_depth = adjusted_target_in_flight_bytes.div_ceil(request_size);
    let min_queue_depth = minimum_queue_depth(request_size);
    let adjusted_max_queue_depth = cmp::max(1, max_queue_depth.div_ceil(shared_device_scan_count));

    let queue_depth = cmp::min(
        cmp::max(desired_queue_depth, min_queue_depth),
        cmp::min(adjusted_max_queue_depth, plan_count),
    );
    (queue_depth, adjusted_target_in_flight_bytes)
}

/// 判断是否应按顺序处理请求
pub(super) fn should_parse_requests_sequentially(slot_count: usize, plan_count: usize) -> bool {
    if plan_count <= 1 {
        return false;
    }

    let available_parallelism = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1);

    slot_count.saturating_mul(2) >= available_parallelism
}

/// 将数据运行列表合并为连续段
///
/// 算法步骤：
/// 1. 跳过稀疏运行（LCN为None）
/// 2. 合并相邻的连续运行
/// 3. 计算每个段的磁盘偏移量和缓冲区位置
/// 4. 计算总数据大小
///
/// 合并连续段可以显著减少I/O操作次数。
pub(super) fn build_continuous_segments(
    runs: &[DataRun],
    cluster_size: u64,
) -> io::Result<(Vec<ContinuousSegment>, usize)> {
    if runs.is_empty() {
        return Ok((Vec::new(), 0));
    }

    let mut segments = Vec::with_capacity(runs.len());
    let mut total_size = 0usize;
    let mut i = 0usize;

    while i < runs.len() {
        let run = &runs[i];
        let lcn = match run.lcn {
            Some(value) => value,
            None => {
                i += 1;
                continue;
            }
        };

        let start_lcn = lcn;
        let mut seg_clusters = run.cluster_count;
        i += 1;

        while i < runs.len() {
            let next = &runs[i];
            let next_lcn = match next.lcn {
                Some(value) => value,
                None => break,
            };

            let expected_lcn = super::checked_add_u64(
                start_lcn,
                seg_clusters,
                "run list cluster offset overflowed while merging segments",
            )?;
            if next_lcn != expected_lcn {
                break;
            }

            seg_clusters = super::checked_add_u64(
                seg_clusters,
                next.cluster_count,
                "merged run cluster count overflowed",
            )?;
            i += 1;
        }

        let disk_offset = super::checked_mul_u64(
            start_lcn,
            cluster_size,
            "disk offset overflowed while building segments",
        )?;
        let byte_length = super::checked_mul_u64_to_usize(
            seg_clusters,
            cluster_size,
            "segment byte length overflowed while building segments",
        )?;

        let buffer_start = total_size;
        total_size = super::checked_add_usize(
            total_size,
            byte_length,
            "total read buffer size overflowed while building segments",
        )?;

        segments.push(ContinuousSegment {
            disk_offset,
            byte_length,
            buffer_start,
        });
    }

    Ok((segments, total_size))
}

/// 估计活动记录数
pub(super) fn estimate_active_records(
    runs: &[DataRun],
    cluster_size: u64,
    record_size: usize,
) -> usize {
    if record_size == 0 {
        return 0;
    }

    let total_clusters: u64 = runs
        .iter()
        .filter_map(|run| run.lcn.map(|_| run.cluster_count))
        .sum();
    let total_size = total_clusters.saturating_mul(cluster_size);
    (total_size as usize / record_size) * 7 / 10
}

/// 将连续段分割为直接读取计划
pub(super) fn build_direct_read_plans(
    segments: &[ContinuousSegment],
    bytes_per_sector: u32,
    record_size: usize,
    request_size: usize,
) -> io::Result<Vec<DirectReadPlan>> {
    let sector_size = super::sector_size(bytes_per_sector)?;
    let sector_size_u64 = u64::try_from(sector_size).map_err(|_| {
        super::invalid_data("sector size overflowed u64 while building direct reads")
    })?;

    if record_size == 0 {
        return Err(super::invalid_input(
            "mft_record_size must be non-zero for the direct read pipeline",
        ));
    }
    if request_size == 0 || request_size % sector_size != 0 {
        return Err(super::invalid_input(
            "direct request size must be a non-zero multiple of bytes_per_sector",
        ));
    }

    let mut plans = Vec::new();

    for segment in segments {
        let mut consumed = 0usize;

        while consumed < segment.byte_length {
            let remaining = segment.byte_length - consumed;
            let request_length = cmp::min(remaining, request_size);
            let buffer_start = super::checked_add_usize(
                segment.buffer_start,
                consumed,
                "buffer offset overflowed while building direct reads",
            )?;
            let request_offset = super::checked_add_u64_usize(
                segment.disk_offset,
                consumed,
                "disk offset overflowed while building direct reads",
            )?;

            if request_offset % sector_size_u64 != 0 {
                return Err(super::invalid_data(
                    "direct read offset was not aligned to bytes_per_sector",
                ));
            }
            if buffer_start % sector_size != 0 {
                return Err(super::invalid_data(
                    "direct read buffer offset was not aligned to bytes_per_sector",
                ));
            }
            if request_length % sector_size != 0 {
                return Err(super::invalid_data(
                    "direct read length was not aligned to bytes_per_sector",
                ));
            }
            if buffer_start % record_size != 0 || request_length % record_size != 0 {
                return Err(super::invalid_data(
                    "direct read plan did not align to MFT record boundaries",
                ));
            }

            plans.push(DirectReadPlan {
                request_offset,
                request_length,
                buffer_start,
            });

            consumed = super::checked_add_usize(
                consumed,
                request_length,
                "segment split overflowed while building direct reads",
            )?;
        }
    }

    Ok(plans)
}
