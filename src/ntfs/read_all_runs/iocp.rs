//! Windows FFI 绑定 + I/O完成端口封装 + 异步读取取消

use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::ptr;

// Windows API常量

/// 无限等待超时
pub(super) const INFINITE: u32 = u32::MAX;
/// I/O挂起错误码
pub(super) const ERROR_IO_PENDING: i32 = 997;
/// 操作中止错误码
pub(super) const ERROR_OPERATION_ABORTED: i32 = 995;

/// 原始重叠I/O结构体（与Windows OVERLAPPED结构兼容）
///
/// 用于异步I/O操作，包含操作的状态和偏移量信息。
#[repr(C)]
pub(super) struct RawOverlapped {
    /// 内部状态信息
    pub(super) internal: usize,
    /// 内部高字节状态信息
    pub(super) internal_high: usize,
    /// 文件偏移量低32位
    pub(super) offset: u32,
    /// 文件偏移量高32位
    pub(super) offset_high: u32,
    /// 事件句柄（未使用，设为null）
    pub(super) h_event: RawHandle,
}

impl RawOverlapped {
    /// 创建新的重叠结构体
    ///
    /// # 参数
    /// * `offset` - 文件偏移量（64位）
    pub(super) fn new(offset: u64) -> Self {
        Self {
            internal: 0,
            internal_high: 0,
            offset: offset as u32,
            offset_high: (offset >> 32) as u32,
            h_event: ptr::null_mut(),
        }
    }
}

/// IOCP完成通知条目
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct OverlappedEntry {
    /// 完成键（用于关联完成操作）
    pub(super) completion_key: usize,
    /// 重叠结构体指针
    pub(super) overlapped: *mut RawOverlapped,
    /// 内部状态信息
    pub(super) internal: usize,
    /// 已传输字节数
    pub(super) bytes_transferred: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateIoCompletionPort(
        file_handle: RawHandle,
        existing_completion_port: RawHandle,
        completion_key: usize,
        number_of_concurrent_threads: u32,
    ) -> RawHandle;
    fn CancelIoEx(file_handle: RawHandle, overlapped: *mut RawOverlapped) -> i32;
    fn CloseHandle(handle: RawHandle) -> i32;
}

/// I/O完成端口包装器
///
/// 管理Windows I/O完成端口的生命周期，
/// 用于异步I/O操作的通知机制。
pub(super) struct CompletionPort {
    handle: RawHandle,
}

impl CompletionPort {
    /// 为文件句柄创建并附加完成端口
    ///
    /// # 参数
    /// * `file` - 文件句柄
    ///
    /// # 错误
    /// 如果创建失败，返回Windows错误
    pub(super) fn attach(file: &File) -> io::Result<Self> {
        let handle = unsafe { CreateIoCompletionPort(file.as_raw_handle(), ptr::null_mut(), 0, 0) };
        if handle.is_null() {
            return Err(super::last_os_error_with_context(
                "CreateIoCompletionPort failed while attaching the cloned overlapped handle",
            ));
        }

        Ok(Self { handle })
    }

    /// 获取原始句柄
    pub(super) fn raw(&self) -> RawHandle {
        self.handle
    }
}

/// 自动关闭完成端口
impl Drop for CompletionPort {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

/// 取消所有未完成的异步读取操作
///
/// 在错误情况下清理资源，防止悬挂的I/O操作。
/// 使用null指针表示取消所有关联的异步操作。
pub(super) fn cancel_all_async_reads(file_handle: RawHandle) {
    unsafe {
        let _ = CancelIoEx(file_handle, ptr::null_mut());
    }
}
