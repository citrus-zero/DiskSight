//! 对齐内存缓冲区：AlignedSlab（RAII对齐内存）和 DirectIoBuffer（裸指针封装）

use std::alloc::{Layout, alloc, dealloc};
use std::io;
use std::ptr::NonNull;

/// 对齐的内存块（slab）
///
/// 用于异步I/O的临时缓冲区，确保内存对齐以获得最佳性能。
/// 使用RAII模式自动管理内存生命周期。
pub(super) struct AlignedSlab {
    /// 内存块指针
    ptr: NonNull<u8>,
    /// 内存块布局信息
    layout: Layout,
}

impl AlignedSlab {
    /// 创建新的对齐内存块
    ///
    /// # 参数
    /// * `length` - 内存块长度
    /// * `alignment` - 对齐要求（必须是2的幂次方）
    ///
    /// # 错误
    /// 如果分配失败或对齐要求无效，返回错误
    pub(super) fn new(length: usize, alignment: usize) -> io::Result<Self> {
        let layout = Layout::from_size_align(length, alignment).map_err(|_| {
            super::invalid_input("invalid aligned slab layout for aggressive reads")
        })?;

        let ptr = unsafe { alloc(layout) };
        let ptr = NonNull::new(ptr).ok_or_else(|| {
            io::Error::other(format!(
                "failed to allocate {length} bytes for the aggressive read scratch slab"
            ))
        })?;

        Ok(Self { ptr, layout })
    }

    /// 获取可变指针
    pub(super) fn as_mut_ptr(&mut self) -> *mut u8 {
        self.ptr.as_ptr()
    }
}

/// 自动内存释放
impl Drop for AlignedSlab {
    fn drop(&mut self) {
        unsafe {
            dealloc(self.ptr.as_ptr(), self.layout);
        }
    }
}

/// 直接I/O缓冲区（裸指针的安全包装）
#[derive(Clone, Copy)]
pub(super) struct DirectIoBuffer {
    /// 缓冲区指针
    pub(super) ptr: *mut u8,
    /// 缓冲区长度（字节）
    pub(super) len: usize,
}

// SAFETY: DirectIoBuffer only carries a raw pointer and length. Callers are responsible for
// scheduling non-overlapping mutable access to the pointed-to slab.
unsafe impl Send for DirectIoBuffer {}
// SAFETY: Shared references to the handle do not by themselves create references to the buffer.
// Mutable slices are only produced by unsafe methods with explicit caller-side aliasing rules.
unsafe impl Sync for DirectIoBuffer {}

impl DirectIoBuffer {
    /// 创建新的直接I/O缓冲区
    pub(super) fn new(ptr: *mut u8, len: usize) -> Self {
        Self { ptr, len }
    }

    /// 获取缓冲区指针偏移量
    pub(super) unsafe fn ptr_at(&self, offset: usize) -> *mut u8 {
        debug_assert!(offset <= self.len);
        unsafe { self.ptr.add(offset) }
    }

    /// 获取缓冲区可变切片
    ///
    /// # Safety
    /// 调用方必须保证返回切片在其生命周期内是该范围唯一的可变访问，
    /// 并且 `[offset, offset + len)` 位于缓冲区范围内。
    pub(super) unsafe fn slice_mut(&mut self, offset: usize, len: usize) -> &mut [u8] {
        debug_assert!(offset + len <= self.len);
        unsafe { std::slice::from_raw_parts_mut(self.ptr.add(offset), len) }
    }
}
