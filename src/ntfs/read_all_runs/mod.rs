//! Fast NTFS MFT run reader used by the FileNode scan path.

mod buffer;
mod iocp;
mod pipeline;
mod strategy;

use crate::ntfs::extract_run_list::{DataRun, extract_run_list};
use crate::ntfs::file_index::{FileIndex, FileIndexBuilder};
use crate::ntfs::parse_record::record::MftRecord;
use crate::ntfs::read_mft_record0::read_mft_record0;
use crate::ntfs::volume::NtfsLayout;
use std::fs::File;
use std::io;
use std::io::ErrorKind;

pub(super) struct PipelinedReadResult<T> {
    state: T,
}

#[inline(always)]
fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

#[inline(always)]
fn invalid_input(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message)
}

fn last_os_error_with_context(context: &str) -> io::Error {
    let error = io::Error::last_os_error();
    io::Error::new(error.kind(), format!("{context}: {error}"))
}

fn captured_os_error_with_context(error: io::Error, context: &str) -> io::Error {
    io::Error::new(error.kind(), format!("{context}: {error}"))
}

fn checked_add_usize(lhs: usize, rhs: usize, message: &'static str) -> io::Result<usize> {
    lhs.checked_add(rhs).ok_or_else(|| invalid_data(message))
}

fn checked_add_u64(lhs: u64, rhs: u64, message: &'static str) -> io::Result<u64> {
    lhs.checked_add(rhs).ok_or_else(|| invalid_data(message))
}

fn checked_add_u64_usize(lhs: u64, rhs: usize, message: &'static str) -> io::Result<u64> {
    let rhs = u64::try_from(rhs).map_err(|_| invalid_data(message))?;
    checked_add_u64(lhs, rhs, message)
}

fn checked_mul_u64(lhs: u64, rhs: u64, message: &'static str) -> io::Result<u64> {
    lhs.checked_mul(rhs).ok_or_else(|| invalid_data(message))
}

fn checked_mul_u64_to_usize(lhs: u64, rhs: u64, message: &'static str) -> io::Result<usize> {
    let value = checked_mul_u64(lhs, rhs, message)?;
    usize::try_from(value).map_err(|_| invalid_data(message))
}

fn sector_size(bytes_per_sector: u32) -> io::Result<usize> {
    if bytes_per_sector == 0 || !bytes_per_sector.is_power_of_two() {
        return Err(invalid_input(
            "bytes_per_sector must be a non-zero power of two for aggressive reads",
        ));
    }

    Ok(bytes_per_sector as usize)
}

fn allocation_alignment(bytes_per_sector: u32) -> io::Result<usize> {
    let sector = sector_size(bytes_per_sector)?;
    Ok(sector.max(4096).next_power_of_two())
}

fn read_and_parse_mft_runs_pipelined_with_consumer<T, F>(
    volume: &File,
    layout: &NtfsLayout,
    runs: &[DataRun],
    shared_device_scan_count: usize,
    state: T,
    consume_batch: F,
) -> io::Result<PipelinedReadResult<T>>
where
    F: FnMut(&mut T, Vec<MftRecord>) -> io::Result<()>,
{
    let (segments, total_size) =
        strategy::build_continuous_segments(runs, layout.cluster_size as u64)?;
    if total_size == 0 {
        return Ok(PipelinedReadResult { state });
    }

    let record_size = layout.mft_record_size as usize;
    let max_segment_size = strategy::largest_segment_size(&segments);
    let request_size = strategy::shared_device_request_size(
        strategy::aggressive_request_size(total_size, max_segment_size),
        shared_device_scan_count,
    );
    let plans = strategy::build_direct_read_plans(
        &segments,
        layout.bytes_per_sector,
        record_size,
        request_size,
    )?;
    let (queue_depth, _) =
        strategy::aggressive_queue_depth(request_size, plans.len(), shared_device_scan_count);

    let buffer_alignment = allocation_alignment(layout.bytes_per_sector)?;
    let mut slab = buffer::AlignedSlab::new(total_size, buffer_alignment)?;
    let direct_buffer = buffer::DirectIoBuffer::new(slab.as_mut_ptr(), total_size);

    pipeline::read_plans_overlapped_pipelined_with_consumer(
        volume,
        direct_buffer,
        &plans,
        record_size,
        queue_depth,
        state,
        consume_batch,
    )
}

pub(crate) fn load_mft_runs_for_scan(
    volume: &File,
    layout: &NtfsLayout,
) -> io::Result<Vec<DataRun>> {
    let record0 = read_mft_record0(volume, layout)
        .map_err(|e| io::Error::new(ErrorKind::InvalidData, e.to_string()))?;

    extract_run_list(&record0).ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidData,
            "failed to extract MFT run list from record 0",
        )
    })
}

pub(crate) fn scan_mft_to_index_from_runs(
    volume: &File,
    layout: &NtfsLayout,
    runs: &[DataRun],
    shared_device_scan_count: usize,
) -> io::Result<FileIndex> {
    let estimated_records = strategy::estimate_active_records(
        runs,
        layout.cluster_size as u64,
        layout.mft_record_size as usize,
    );

    let parsed = read_and_parse_mft_runs_pipelined_with_consumer(
        volume,
        layout,
        runs,
        shared_device_scan_count,
        FileIndexBuilder::with_capacity(estimated_records),
        |builder, batch| {
            builder.extend_records(batch);
            Ok(())
        },
    )?;

    let mut index = parsed.state.finish();
    index.set_volume_root_display_size(
        layout
            .volume_used_bytes
            .saturating_add(layout.total_reserved_bytes),
    );
    Ok(index)
}
