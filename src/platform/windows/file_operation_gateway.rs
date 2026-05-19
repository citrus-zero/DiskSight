#![allow(dead_code)]

use crate::file_safety::{FileSafetyFacts, FileSafetyInfo, SafetyClass, classify_file_facts};
use crate::ntfs::engine::FileNode;
use crate::platform::windows::file_identity::FileIdentity;
use std::io;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileOperation {
    Open,
    RevealInExplorer,
    Copy,
    Move,
    Rename,
    DeleteToRecycleBin,
    PermanentlyDelete,
}

#[derive(Debug, Error)]
pub enum OperationError {
    #[error("访问被拒绝")]
    AccessDenied,
    #[error("文件身份已变化")]
    IdentityChanged,
    #[error("文件身份缺失")]
    IdentityMissing,
    #[error("操作被安全策略阻止: {0:?}")]
    BlockedBySafetyPolicy(FileSafetyInfo),
    #[error("第一阶段未启用破坏性文件操作")]
    UnsupportedDestructiveOperation,
    #[error("文件操作失败: {0}")]
    Io(#[from] io::Error),
}

pub struct OperationGateway;

impl OperationGateway {
    pub fn validate_before_operation(
        &self,
        node: &FileNode,
        operation: FileOperation,
    ) -> Result<FileSafetyInfo, OperationError> {
        let attrs = refreshed_file_attributes(&node.path)?;
        let safety = classify_file_facts(FileSafetyFacts {
            path: &node.path,
            file_attributes: attrs,
            is_metadata: node.is_metadata,
            mft_record_number: node.mft_record_number,
            parent_record_valid: node.parent_record_valid,
        });

        if !operation_allowed(safety, operation) {
            return Err(OperationError::BlockedBySafetyPolicy(safety));
        }

        if let Some(expected_identity) = node.file_identity {
            let actual_identity = refreshed_file_identity(&node.path).map_err(map_io_error)?;
            if expected_identity != actual_identity {
                return Err(OperationError::IdentityChanged);
            }
        } else if operation_requires_stored_identity(operation) {
            return Err(OperationError::IdentityMissing);
        }

        Ok(safety)
    }

    pub fn delete_to_recycle_bin(&self, node: &FileNode) -> Result<(), OperationError> {
        let safety = self.validate_before_operation(node, FileOperation::DeleteToRecycleBin)?;
        if !safety.operation_policy.can_delete_to_recycle_bin {
            return Err(OperationError::BlockedBySafetyPolicy(safety));
        }
        Err(OperationError::UnsupportedDestructiveOperation)
    }

    pub fn permanently_delete(&self, node: &FileNode) -> Result<(), OperationError> {
        let safety = self.validate_before_operation(node, FileOperation::PermanentlyDelete)?;
        Err(OperationError::BlockedBySafetyPolicy(safety))
    }

    pub fn copy(&self, node: &FileNode) -> Result<(), OperationError> {
        self.validate_before_operation(node, FileOperation::Copy)?;
        Err(OperationError::UnsupportedDestructiveOperation)
    }

    pub fn move_path(&self, node: &FileNode) -> Result<(), OperationError> {
        self.validate_before_operation(node, FileOperation::Move)?;
        Err(OperationError::UnsupportedDestructiveOperation)
    }

    pub fn rename(&self, node: &FileNode) -> Result<(), OperationError> {
        self.validate_before_operation(node, FileOperation::Rename)?;
        Err(OperationError::UnsupportedDestructiveOperation)
    }
}

fn operation_allowed(safety: FileSafetyInfo, operation: FileOperation) -> bool {
    let policy = safety.operation_policy;
    match operation {
        FileOperation::Open => policy.can_open,
        FileOperation::RevealInExplorer => policy.can_reveal_in_explorer,
        FileOperation::Copy => policy.can_copy,
        FileOperation::Move => policy.can_move,
        FileOperation::Rename => policy.can_rename,
        FileOperation::DeleteToRecycleBin => policy.can_delete_to_recycle_bin,
        FileOperation::PermanentlyDelete => policy.can_permanently_delete,
    }
}

fn operation_requires_stored_identity(operation: FileOperation) -> bool {
    !matches!(operation, FileOperation::RevealInExplorer)
}

#[cfg(target_os = "windows")]
fn refreshed_file_attributes(path: &str) -> Result<u32, OperationError> {
    use std::os::windows::fs::MetadataExt;

    std::fs::symlink_metadata(path)
        .map(|metadata| metadata.file_attributes())
        .map_err(map_io_error)
}

#[cfg(not(target_os = "windows"))]
fn refreshed_file_attributes(_path: &str) -> Result<u32, OperationError> {
    Ok(0)
}

#[cfg(target_os = "windows")]
fn refreshed_file_identity(path: &str) -> io::Result<FileIdentity> {
    use std::fs::File;
    use std::os::windows::io::{FromRawHandle, RawHandle};
    use windows::Win32::Foundation::{GENERIC_READ, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        GetFileInformationByHandle, OPEN_EXISTING,
    };
    use windows::core::PCWSTR;

    let wide = path.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            None,
        )
    }
    .map_err(windows_err_to_io)?;
    let _file = unsafe { File::from_raw_handle(handle.0 as RawHandle) };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        GetFileInformationByHandle(HANDLE(handle.0), &mut info).map_err(windows_err_to_io)?;
    }

    Ok(FileIdentity {
        volume_serial_number: u64::from(info.dwVolumeSerialNumber),
        file_index: (u128::from(info.nFileIndexHigh) << 32) | u128::from(info.nFileIndexLow),
    })
}

#[cfg(not(target_os = "windows"))]
fn refreshed_file_identity(_path: &str) -> io::Result<FileIdentity> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "file identity is Windows-only",
    ))
}

fn map_io_error(error: io::Error) -> OperationError {
    if error.kind() == io::ErrorKind::PermissionDenied {
        OperationError::AccessDenied
    } else {
        OperationError::Io(error)
    }
}

#[cfg(target_os = "windows")]
fn windows_err_to_io(e: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_safety::{SafetyReason, policy_for};
    use std::path::PathBuf;

    #[test]
    fn policy_blocks_destructive_metadata_operation() {
        let safety = FileSafetyInfo {
            class: SafetyClass::NtfsMetadata,
            reason: SafetyReason::ExplicitNtfsMetadataPath,
            operation_policy: policy_for(SafetyClass::NtfsMetadata),
        };

        assert!(!operation_allowed(
            safety,
            FileOperation::DeleteToRecycleBin
        ));
        assert!(!operation_allowed(safety, FileOperation::Move));
    }

    #[test]
    fn validate_allows_reveal_when_stored_identity_is_missing() {
        let path = temp_file_path("missing-identity");
        std::fs::write(&path, b"identity").unwrap();

        let mut node = FileNode::synthetic_root(
            "identity.tmp".to_string(),
            path.to_string_lossy().into_owned(),
            1,
            Vec::new(),
        );
        node.is_dir = false;

        let gateway = OperationGateway;
        let result = gateway.validate_before_operation(&node, FileOperation::RevealInExplorer);
        std::fs::remove_file(&path).ok();

        assert!(result.is_ok());
    }

    #[test]
    fn validate_blocks_write_operations_when_stored_identity_is_missing() {
        let path = temp_file_path("missing-identity-write");
        std::fs::write(&path, b"identity").unwrap();

        let mut node = FileNode::synthetic_root(
            "identity.tmp".to_string(),
            path.to_string_lossy().into_owned(),
            1,
            Vec::new(),
        );
        node.is_dir = false;

        let gateway = OperationGateway;
        let result = gateway.validate_before_operation(&node, FileOperation::Move);
        std::fs::remove_file(&path).ok();

        assert!(matches!(result, Err(OperationError::IdentityMissing)));
    }

    #[test]
    fn validate_blocks_when_identity_changed() {
        let path = temp_file_path("changed-identity");
        std::fs::write(&path, b"identity").unwrap();

        let mut node = FileNode::synthetic_root(
            "identity.tmp".to_string(),
            path.to_string_lossy().into_owned(),
            1,
            Vec::new(),
        );
        node.is_dir = false;
        node.file_identity = Some(FileIdentity {
            volume_serial_number: u64::MAX,
            file_index: u128::MAX,
        });

        let gateway = OperationGateway;
        let result = gateway.validate_before_operation(&node, FileOperation::RevealInExplorer);
        std::fs::remove_file(&path).ok();

        assert!(matches!(result, Err(OperationError::IdentityChanged)));
    }

    fn temp_file_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "disksight-gateway-{label}-{}-{:?}.tmp",
            std::process::id(),
            std::thread::current().id()
        ))
    }
}
