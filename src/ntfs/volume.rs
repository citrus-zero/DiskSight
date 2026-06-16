//! NTFS卷操作模块
//!
//! 本模块提供Windows平台下NTFS卷的底层操作功能，包括：
//! - 打开NTFS卷设备
//! - 读取NTFS卷元数据
//! - 枚举逻辑驱动器和NTFS驱动器
//! - Windows API错误处理和资源管理

use std::fs::File;
use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
use windows::Win32::Foundation::{GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_NO_BUFFERING, FILE_FLAG_OVERLAPPED, FILE_FLAG_SEQUENTIAL_SCAN,
    FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetLogicalDrives, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    FSCTL_GET_NTFS_VOLUME_DATA, IOCTL_STORAGE_GET_DEVICE_NUMBER, NTFS_VOLUME_DATA_BUFFER,
    STORAGE_DEVICE_NUMBER,
};
use windows::core::PCWSTR;

/// 英文字母表长度（A-Z），用于驱动器枚举
const ALPHABET_LEN: u32 = 26;

/// NTFS卷布局信息
#[derive(Debug, Clone, Copy)]
pub struct NtfsLayout {
    /// 卷序列号，用于将 per-node file identity 中的重复卷信息提升到 FileTree 级别
    pub volume_serial_number: u64,
    /// 每簇字节数
    pub cluster_size: u32,
    /// 卷已用空间（不含保留空间）
    pub volume_used_bytes: u64,
    /// 卷保留空间
    pub total_reserved_bytes: u64,
    /// MFT 记录起始 LCN
    pub mft_start_lcn: u64,
    /// MFT 有效数据长度（字节），可用作扫描规模估计
    pub mft_valid_data_length: u64,
    /// MFT 记录大小
    pub mft_record_size: u32,
    /// 每扇区字节数（与 cluster_size 相同）
    pub bytes_per_sector: u32,
}

/// 物理设备编号。
///
/// 对于普通分区盘，同一物理磁盘上的多个卷通常共享同一个 `disk_number`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PhysicalDeviceId {
    pub disk_number: u32,
}

/// 将Windows API错误转换为Rust标准的`io::Error`
fn windows_err_to_io(e: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0)
}

/// 构造NTFS卷设备路径
fn volume_path(drive: &str) -> Vec<u16> {
    let path = format!("\\\\.\\{}:", drive);
    path.encode_utf16().chain(Some(0)).collect()
}

/// 计算卷打开标志
fn volume_open_flags(overlapped: bool) -> FILE_FLAGS_AND_ATTRIBUTES {
    let base = FILE_FLAG_NO_BUFFERING | FILE_FLAG_SEQUENTIAL_SCAN;
    if overlapped {
        base | FILE_FLAG_OVERLAPPED
    } else {
        base
    }
}

/// 读取NTFS卷的布局信息
fn read_ntfs_layout(handle: HANDLE) -> io::Result<NtfsLayout> {
    // 初始化NTFS卷数据缓冲区
    let mut ntfs_volume_data = NTFS_VOLUME_DATA_BUFFER::default();
    let mut bytes_returned: u32 = 0;

    // 使用DeviceIoControl获取NTFS卷数据
    unsafe {
        DeviceIoControl(
            handle,
            FSCTL_GET_NTFS_VOLUME_DATA, // 控制码：获取NTFS卷数据
            None,                       // 输入缓冲区（不需要）
            0,                          // 输入缓冲区大小
            Some(&mut ntfs_volume_data as *mut _ as *mut _), // 输出缓冲区
            size_of::<NTFS_VOLUME_DATA_BUFFER>() as u32, // 输出缓冲区大小
            Some(&mut bytes_returned),  // 返回的字节数
            None,                       // 重叠结构（同步操作）
        )
        .map_err(windows_err_to_io)?;
    }

    // 从NTFS卷数据构建布局信息
    let cluster_size = ntfs_volume_data.BytesPerCluster;
    let total_clusters = ntfs_volume_data.TotalClusters as u64;
    let free_clusters = ntfs_volume_data.FreeClusters as u64;
    let total_reserved = ntfs_volume_data.TotalReserved as u64;

    Ok(NtfsLayout {
        volume_serial_number: ntfs_volume_data.VolumeSerialNumber as u64,
        cluster_size, // 每簇字节数
        volume_used_bytes: total_clusters
            .saturating_sub(free_clusters)
            .saturating_mul(cluster_size as u64),
        total_reserved_bytes: total_reserved.saturating_mul(cluster_size as u64),
        mft_start_lcn: ntfs_volume_data.MftStartLcn as u64, // MFT起始逻辑簇号
        mft_valid_data_length: ntfs_volume_data.MftValidDataLength as u64, // MFT有效数据长度
        mft_record_size: ntfs_volume_data.BytesPerFileRecordSegment, // MFT记录大小
        bytes_per_sector: ntfs_volume_data.BytesPerSector,  // 每扇区字节数
    })
}

/// 读取物理设备编号
fn read_physical_device_id(handle: HANDLE) -> io::Result<PhysicalDeviceId> {
    let mut storage_device_number = STORAGE_DEVICE_NUMBER::default();
    let mut bytes_returned: u32 = 0;

    unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            None,
            0,
            Some(&mut storage_device_number as *mut _ as *mut _),
            size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            Some(&mut bytes_returned),
            None,
        )
        .map_err(windows_err_to_io)?;
    }

    Ok(PhysicalDeviceId {
        disk_number: storage_device_number.DeviceNumber,
    })
}

/// 以指定模式打开NTFS卷
fn open_volume_with_mode(drive: &str, overlapped: bool) -> io::Result<(File, NtfsLayout)> {
    // 构造UTF-16编码的设备路径
    let wide = volume_path(drive);
    let flags = volume_open_flags(overlapped);

    // 使用Windows API打开卷设备
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),              // 设备路径
            GENERIC_READ.0,                     // 只读访问
            FILE_SHARE_READ | FILE_SHARE_WRITE, // 允许共享读写
            None,                               // 安全属性（默认）
            OPEN_EXISTING,                      // 打开现有设备
            flags,                              // 文件标志
            None,                               // 模板文件（无）
        )
    }
    .map_err(windows_err_to_io)?;

    // 立即将原始句柄包装为File对象以获得RAII语义
    // 若后续read_ntfs_layout失败，File的Drop会自动关闭句柄
    let volume = unsafe { File::from_raw_handle(handle.0 as RawHandle) };

    // 读取NTFS布局信息
    let layout = read_ntfs_layout(handle)?;

    Ok((volume, layout))
}

/// 以同步模式打开NTFS卷
pub fn open_volume(drive: &str) -> io::Result<(File, NtfsLayout)> {
    open_volume_with_mode(drive, false)
}

/// 以重叠I/O模式打开NTFS卷
pub fn open_volume_overlapped(drive: &str) -> io::Result<(File, NtfsLayout)> {
    open_volume_with_mode(drive, true)
}

/// 查询已打开卷句柄对应的物理设备编号。
pub fn physical_device_id(volume: &File) -> io::Result<PhysicalDeviceId> {
    let handle = HANDLE(volume.as_raw_handle());
    read_physical_device_id(handle)
}

/// 枚举系统中所有逻辑驱动器
pub fn list_logical_drives() -> io::Result<Vec<char>> {
    // 获取逻辑驱动器位掩码
    let bitmask = unsafe { GetLogicalDrives() };
    if bitmask == 0 {
        return Err(io::Error::last_os_error());
    }

    // 解析位掩码：每个位对应一个驱动器（A-Z）
    let drives = (0..ALPHABET_LEN)
        .filter(|&i| bitmask & (1u32 << i) != 0) // 检查对应位是否被设置
        .map(|i| (b'A' + i as u8) as char) // 转换为字母
        .collect();

    Ok(drives)
}

/// 枚举系统中所有NTFS格式的驱动器
pub fn list_ntfs_drives() -> io::Result<Vec<char>> {
    let mut drives = Vec::new();
    let mut buf = [0u8; 4]; // 用于UTF-8编码的小缓冲区

    // 遍历所有逻辑驱动器
    for drive in list_logical_drives()? {
        // 将字符编码为UTF-8字符串
        let drive_str = drive.encode_utf8(&mut buf);

        // 尝试打开驱动器，成功则说明是NTFS格式
        if open_volume(drive_str).is_ok() {
            drives.push(drive);
        }
    }

    Ok(drives)
}
