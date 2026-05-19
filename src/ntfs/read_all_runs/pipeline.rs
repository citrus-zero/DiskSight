//! Direct read + parse pipeline.

use super::buffer::DirectIoBuffer;
use super::iocp::{
    CompletionPort, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, INFINITE, OverlappedEntry,
    RawOverlapped, cancel_all_async_reads,
};
use super::strategy::{DirectReadPlan, should_parse_requests_sequentially};
use crate::ntfs::parse_record::core::{parse_records_chunk, parse_records_chunk_sequential};
use crate::ntfs::parse_record::record::MftRecord;
use std::cmp;
use std::ffi::c_void;
use std::io;
use std::io::ErrorKind;
use std::os::windows::io::RawHandle;
use std::ptr;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetQueuedCompletionStatusEx(
        completion_port: RawHandle,
        completion_port_entries: *mut OverlappedEntry,
        entry_count: u32,
        num_entries_removed: *mut u32,
        milliseconds: u32,
        alertable: i32,
    ) -> i32;
    fn ReadFile(
        file_handle: RawHandle,
        buffer: *mut c_void,
        number_of_bytes_to_read: u32,
        number_of_bytes_read: *mut u32,
        overlapped: *mut RawOverlapped,
    ) -> i32;
}

#[repr(C)]
struct DirectReadRequest {
    overlapped: RawOverlapped,
    slot_id: usize,
    plan_index: usize,
    request_offset: u64,
    request_length: usize,
    buffer_start: usize,
    in_flight: bool,
}

impl DirectReadRequest {
    fn new(slot_id: usize) -> Self {
        Self {
            overlapped: RawOverlapped::new(0),
            slot_id,
            plan_index: 0,
            request_offset: 0,
            request_length: 0,
            buffer_start: 0,
            in_flight: false,
        }
    }

    fn prepare(&mut self, plan: &DirectReadPlan, plan_index: usize) {
        self.overlapped = RawOverlapped::new(plan.request_offset);
        self.plan_index = plan_index;
        self.request_offset = plan.request_offset;
        self.request_length = plan.request_length;
        self.buffer_start = plan.buffer_start;
        self.in_flight = true;
    }
}

struct ParseBatchResult {
    plan_index: usize,
    entries: Vec<MftRecord>,
}

fn submit_direct_async_request(
    file_handle: RawHandle,
    request: &mut DirectReadRequest,
    plan: &DirectReadPlan,
    plan_index: usize,
    buffer: DirectIoBuffer,
) -> io::Result<()> {
    let request_length = u32::try_from(plan.request_length)
        .map_err(|_| super::invalid_data("direct async request length overflowed u32"))?;
    let buffer_end = super::checked_add_usize(
        plan.buffer_start,
        plan.request_length,
        "direct read buffer range overflowed while submitting an async request",
    )?;
    if buffer_end > buffer.len {
        return Err(super::invalid_data(
            "direct async request exceeded the aligned output buffer",
        ));
    }

    request.prepare(plan, plan_index);

    let status = unsafe {
        ReadFile(
            file_handle,
            buffer.ptr_at(plan.buffer_start) as *mut c_void,
            request_length,
            ptr::null_mut(),
            &mut request.overlapped,
        )
    };

    if status != 0 {
        return Ok(());
    }

    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_IO_PENDING) {
        Ok(())
    } else {
        request.in_flight = false;
        Err(super::captured_os_error_with_context(
            error,
            &format!(
                "ReadFile failed for direct slot {} at offset {} len {}",
                request.slot_id, request.request_offset, request.request_length
            ),
        ))
    }
}

fn drain_completed_parse_batches(
    parse_rx: &std::sync::mpsc::Receiver<ParseBatchResult>,
    parsed_batches: &mut [Option<Vec<MftRecord>>],
    pending_parses: &mut usize,
) -> io::Result<()> {
    while *pending_parses > 0 {
        match parse_rx.try_recv() {
            Ok(batch) => {
                if parsed_batches[batch.plan_index]
                    .replace(batch.entries)
                    .is_some()
                {
                    return Err(super::invalid_data(
                        "duplicate parse batch received in the direct read pipeline",
                    ));
                }
                *pending_parses -= 1;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => break,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err(io::Error::other(
                    "parse worker channel closed unexpectedly in the direct read pipeline",
                ));
            }
        }
    }

    Ok(())
}

fn emit_ready_parse_batches<T, F>(
    parsed_batches: &mut [Option<Vec<MftRecord>>],
    next_emit: &mut usize,
    state: &mut T,
    consume_batch: &mut F,
) -> io::Result<()>
where
    F: FnMut(&mut T, Vec<MftRecord>) -> io::Result<()>,
{
    while *next_emit < parsed_batches.len() {
        let Some(entries) = parsed_batches[*next_emit].take() else {
            break;
        };
        consume_batch(state, entries)?;
        *next_emit += 1;
    }

    Ok(())
}

fn wait_for_remaining_parse_batches(
    parse_rx: &std::sync::mpsc::Receiver<ParseBatchResult>,
    parsed_batches: &mut [Option<Vec<MftRecord>>],
    pending_parses: &mut usize,
) -> io::Result<()> {
    while *pending_parses > 0 {
        let batch = parse_rx.recv().map_err(|_| {
            io::Error::other(
                "parse worker channel closed before all direct read parse jobs completed",
            )
        })?;
        if parsed_batches[batch.plan_index]
            .replace(batch.entries)
            .is_some()
        {
            return Err(super::invalid_data(
                "duplicate parse batch received while waiting for the direct read pipeline",
            ));
        }
        *pending_parses -= 1;
    }

    Ok(())
}

pub(super) fn read_plans_overlapped_pipelined_with_consumer<T, F>(
    volume: &std::fs::File,
    buffer: DirectIoBuffer,
    plans: &[DirectReadPlan],
    record_size: usize,
    queue_depth: usize,
    mut state: T,
    mut consume_batch: F,
) -> io::Result<super::PipelinedReadResult<T>>
where
    F: FnMut(&mut T, Vec<MftRecord>) -> io::Result<()>,
{
    use std::os::windows::io::AsRawHandle;

    if plans.is_empty() {
        return Ok(super::PipelinedReadResult { state });
    }

    let completion_port = CompletionPort::attach(volume)?;
    let file_handle = volume.as_raw_handle();
    let slot_count = cmp::min(queue_depth.max(1), plans.len());
    let parse_requests_sequentially = should_parse_requests_sequentially(slot_count, plans.len());
    let mut requests = Vec::with_capacity(slot_count);
    for slot_id in 0..slot_count {
        requests.push(DirectReadRequest::new(slot_id));
    }

    let mut completion_entries = vec![OverlappedEntry::default(); slot_count];
    let mut available_slots: Vec<usize> = (0..slot_count).rev().collect();
    let (parse_tx, parse_rx) = std::sync::mpsc::channel::<ParseBatchResult>();
    let mut parsed_batches: Vec<Option<Vec<MftRecord>>> = vec![None; plans.len()];

    let mut next_plan = 0usize;
    let mut next_emit = 0usize;
    let mut in_flight = 0usize;
    let mut pending_parses = 0usize;
    let mut cancel_requested = false;
    let mut first_error: Option<io::Error> = None;

    while next_plan < plans.len() || in_flight > 0 {
        while first_error.is_none() && next_plan < plans.len() {
            let Some(slot_index) = available_slots.pop() else {
                break;
            };

            match submit_direct_async_request(
                file_handle,
                &mut requests[slot_index],
                &plans[next_plan],
                next_plan,
                buffer,
            ) {
                Ok(()) => {
                    next_plan += 1;
                    in_flight += 1;
                }
                Err(error) => {
                    first_error = Some(error);
                    available_slots.push(slot_index);
                    if !cancel_requested {
                        cancel_all_async_reads(file_handle);
                        cancel_requested = true;
                    }
                    break;
                }
            }
        }

        if let Err(error) =
            drain_completed_parse_batches(&parse_rx, &mut parsed_batches, &mut pending_parses)
        {
            if first_error.is_none() {
                first_error = Some(error);
            }
            if !cancel_requested {
                cancel_all_async_reads(file_handle);
                cancel_requested = true;
            }
        }

        if first_error.is_none() {
            if let Err(error) = emit_ready_parse_batches(
                &mut parsed_batches,
                &mut next_emit,
                &mut state,
                &mut consume_batch,
            ) {
                first_error = Some(error);
                if !cancel_requested {
                    cancel_all_async_reads(file_handle);
                    cancel_requested = true;
                }
            }
        }

        if in_flight == 0 {
            break;
        }

        let mut removed = 0u32;
        let status = unsafe {
            GetQueuedCompletionStatusEx(
                completion_port.raw(),
                completion_entries.as_mut_ptr(),
                completion_entries.len() as u32,
                &mut removed,
                INFINITE,
                0,
            )
        };
        let batch_error = if status == 0 {
            Some(io::Error::last_os_error())
        } else {
            None
        };

        if status == 0 && removed == 0 {
            if first_error.is_none() {
                let error = batch_error.unwrap_or_else(|| io::Error::other("unknown IOCP failure"));
                first_error = Some(super::captured_os_error_with_context(
                    error,
                    "GetQueuedCompletionStatusEx failed while waiting for the direct read pipeline",
                ));
            }
            if !cancel_requested {
                cancel_all_async_reads(file_handle);
                cancel_requested = true;
            }
            continue;
        }

        for entry in &completion_entries[..removed as usize] {
            if entry.overlapped.is_null() {
                if first_error.is_none() {
                    first_error = Some(super::last_os_error_with_context(
                        "GetQueuedCompletionStatusEx returned a null OVERLAPPED pointer",
                    ));
                }
                continue;
            }

            let request = unsafe { &mut *(entry.overlapped as *mut DirectReadRequest) };
            if request.in_flight {
                request.in_flight = false;
                in_flight -= 1;
            }
            available_slots.push(request.slot_id);

            if first_error.is_some() {
                continue;
            }
            if entry.internal != 0 {
                first_error = Some(io::Error::other(format!(
                    "completion for direct slot {} failed at offset {} len {} with internal status 0x{:X}",
                    request.slot_id,
                    request.request_offset,
                    request.request_length,
                    entry.internal as u64
                )));
                continue;
            }
            if entry.bytes_transferred as usize != request.request_length {
                first_error = Some(io::Error::new(
                    ErrorKind::UnexpectedEof,
                    format!(
                        "completion for direct slot {} transferred {} bytes at offset {} (expected {})",
                        request.slot_id,
                        entry.bytes_transferred,
                        request.request_offset,
                        request.request_length
                    ),
                ));
                continue;
            }
            if request.buffer_start % record_size != 0 || request.request_length % record_size != 0
            {
                first_error = Some(super::invalid_data(
                    "completed direct read request was not aligned to MFT record boundaries",
                ));
                continue;
            }

            let base_record_index = match u64::try_from(request.buffer_start / record_size) {
                Ok(value) => value,
                Err(_) => {
                    first_error = Some(super::invalid_data(
                        "record index overflowed while scheduling a parse job",
                    ));
                    continue;
                }
            };

            let parse_tx = parse_tx.clone();
            let mut parse_buffer = buffer;
            let plan_index = request.plan_index;
            let buffer_start = request.buffer_start;
            let request_length = request.request_length;
            pending_parses += 1;

            rayon::spawn(move || {
                let entries = unsafe {
                    let chunk = parse_buffer.slice_mut(buffer_start, request_length);
                    if parse_requests_sequentially {
                        parse_records_chunk_sequential(chunk, record_size, base_record_index)
                    } else {
                        parse_records_chunk(chunk, record_size, base_record_index)
                    }
                };
                let _ = parse_tx.send(ParseBatchResult {
                    plan_index,
                    entries,
                });
            });
        }

        if status == 0 && first_error.is_none() {
            if let Some(error) = batch_error {
                if error.raw_os_error() != Some(ERROR_OPERATION_ABORTED) {
                    first_error = Some(super::captured_os_error_with_context(
                        error,
                        "GetQueuedCompletionStatusEx reported a failed completion batch for the direct read pipeline",
                    ));
                }
            }
        }

        if first_error.is_some() && !cancel_requested {
            cancel_all_async_reads(file_handle);
            cancel_requested = true;
        }
    }

    drop(parse_tx);

    let wait_result =
        wait_for_remaining_parse_batches(&parse_rx, &mut parsed_batches, &mut pending_parses);

    if first_error.is_none() {
        if let Err(error) = wait_result {
            first_error = Some(error);
        }
    }

    if first_error.is_none() {
        if let Err(error) = emit_ready_parse_batches(
            &mut parsed_batches,
            &mut next_emit,
            &mut state,
            &mut consume_batch,
        ) {
            first_error = Some(error);
        }
    }

    if first_error.is_none() && next_emit != parsed_batches.len() {
        first_error = Some(super::invalid_data(
            "missing parse batch after completing the direct read pipeline",
        ));
    }

    if let Some(error) = first_error {
        return Err(error);
    }

    Ok(super::PipelinedReadResult { state })
}
