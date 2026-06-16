#![allow(dead_code)]

use crate::ntfs::engine::FileNode;

pub const FILE_ATTRIBUTE_READONLY: u32 = 0x0000_0001;
pub const FILE_ATTRIBUTE_HIDDEN: u32 = 0x0000_0002;
pub const FILE_ATTRIBUTE_SYSTEM: u32 = 0x0000_0004;
pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0000_0010;
pub const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x0000_0020;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
pub const FILE_ATTRIBUTE_TEMPORARY: u32 = 0x0000_0100;
pub const FILE_ATTRIBUTE_SPARSE_FILE: u32 = 0x0000_0200;
pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
pub const FILE_ATTRIBUTE_COMPRESSED: u32 = 0x0000_0800;
pub const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
pub const FILE_ATTRIBUTE_NOT_CONTENT_INDEXED: u32 = 0x0000_2000;
pub const FILE_ATTRIBUTE_ENCRYPTED: u32 = 0x0000_4000;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SafetyClass {
    Normal,
    SystemProtected,
    NtfsMetadata,
    ReparsePoint,
    AccessDenied,
    OfflineOrCloudPlaceholder,
    InvalidOrOrphan,
    UnknownUnsafe,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SafetyReason {
    NormalUserFile,
    MftReservedRecord,
    ExplicitNtfsMetadataPath,
    ScannerMarkedMetadata,
    InvalidPath,
    OrphanRecord,
    DeletedMftRecord,
    ReparsePoint,
    OfflineOrCloudPlaceholder,
    AccessDenied,
    SystemAttribute,
    ProtectedSystemPath,
    UnknownUnsafe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationPolicy {
    pub can_open: bool,
    pub can_reveal_in_explorer: bool,
    pub can_copy: bool,
    pub can_move: bool,
    pub can_delete_to_recycle_bin: bool,
    pub can_permanently_delete: bool,
    pub can_rename: bool,
    pub require_confirmation: bool,
    pub show_warning_badge: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedSafety(u16);

impl PackedSafety {
    pub const fn new(class: SafetyClass, reason: SafetyReason) -> Self {
        Self(((class as u16) << 8) | reason as u16)
    }

    pub fn class(self) -> SafetyClass {
        safety_class_from_u8((self.0 >> 8) as u8)
    }

    pub fn reason(self) -> SafetyReason {
        safety_reason_from_u8((self.0 & 0xff) as u8)
    }

    pub const fn raw(self) -> u16 {
        self.0
    }

    pub fn operation_policy(self) -> OperationPolicy {
        policy_for(self.class())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSafetyInfo {
    pub packed: PackedSafety,
}

impl FileSafetyInfo {
    pub fn normal() -> Self {
        Self {
            packed: PackedSafety::new(SafetyClass::Normal, SafetyReason::NormalUserFile),
        }
    }

    pub fn new(class: SafetyClass, reason: SafetyReason) -> Self {
        Self {
            packed: PackedSafety::new(class, reason),
        }
    }

    pub fn class(self) -> SafetyClass {
        self.packed.class()
    }

    pub fn reason(self) -> SafetyReason {
        self.packed.reason()
    }

    pub fn operation_policy(self) -> OperationPolicy {
        self.packed.operation_policy()
    }
}

impl Default for FileSafetyInfo {
    fn default() -> Self {
        Self::normal()
    }
}

pub fn policy_for(class: SafetyClass) -> OperationPolicy {
    match class {
        SafetyClass::Normal => OperationPolicy {
            can_open: true,
            can_reveal_in_explorer: true,
            can_copy: true,
            can_move: true,
            can_delete_to_recycle_bin: true,
            can_permanently_delete: false,
            can_rename: true,
            require_confirmation: false,
            show_warning_badge: false,
        },
        SafetyClass::SystemProtected => OperationPolicy {
            can_open: true,
            can_reveal_in_explorer: true,
            can_copy: true,
            can_move: false,
            can_delete_to_recycle_bin: false,
            can_permanently_delete: false,
            can_rename: false,
            require_confirmation: true,
            show_warning_badge: true,
        },
        SafetyClass::ReparsePoint => OperationPolicy {
            can_open: false,
            can_reveal_in_explorer: true,
            can_copy: false,
            can_move: false,
            can_delete_to_recycle_bin: false,
            can_permanently_delete: false,
            can_rename: false,
            require_confirmation: true,
            show_warning_badge: true,
        },
        SafetyClass::NtfsMetadata
        | SafetyClass::AccessDenied
        | SafetyClass::OfflineOrCloudPlaceholder
        | SafetyClass::InvalidOrOrphan
        | SafetyClass::UnknownUnsafe => OperationPolicy {
            can_open: false,
            can_reveal_in_explorer: false,
            can_copy: false,
            can_move: false,
            can_delete_to_recycle_bin: false,
            can_permanently_delete: false,
            can_rename: false,
            require_confirmation: true,
            show_warning_badge: true,
        },
    }
}

pub fn operation_policy_for(safety: PackedSafety) -> OperationPolicy {
    safety.operation_policy()
}

fn safety_class_from_u8(value: u8) -> SafetyClass {
    match value {
        0 => SafetyClass::Normal,
        1 => SafetyClass::SystemProtected,
        2 => SafetyClass::NtfsMetadata,
        3 => SafetyClass::ReparsePoint,
        4 => SafetyClass::AccessDenied,
        5 => SafetyClass::OfflineOrCloudPlaceholder,
        6 => SafetyClass::InvalidOrOrphan,
        _ => SafetyClass::UnknownUnsafe,
    }
}

fn safety_reason_from_u8(value: u8) -> SafetyReason {
    match value {
        0 => SafetyReason::NormalUserFile,
        1 => SafetyReason::MftReservedRecord,
        2 => SafetyReason::ExplicitNtfsMetadataPath,
        3 => SafetyReason::ScannerMarkedMetadata,
        4 => SafetyReason::InvalidPath,
        5 => SafetyReason::OrphanRecord,
        6 => SafetyReason::DeletedMftRecord,
        7 => SafetyReason::ReparsePoint,
        8 => SafetyReason::OfflineOrCloudPlaceholder,
        9 => SafetyReason::AccessDenied,
        10 => SafetyReason::SystemAttribute,
        11 => SafetyReason::ProtectedSystemPath,
        _ => SafetyReason::UnknownUnsafe,
    }
}

pub fn classify_file_node(node: &FileNode) -> FileSafetyInfo {
    classify_file_facts(FileSafetyFacts {
        path: &node.path,
        file_attributes: node.file_attributes,
        is_metadata: node.is_metadata,
        mft_record_number: node.mft_record_number,
        parent_record_valid: node.parent_record_valid,
    })
}

pub struct FileSafetyFacts<'a> {
    pub path: &'a str,
    pub file_attributes: u32,
    pub is_metadata: bool,
    pub mft_record_number: u64,
    pub parent_record_valid: bool,
}

pub fn classify_file_facts(facts: FileSafetyFacts<'_>) -> FileSafetyInfo {
    let (class, reason) = if is_windows_drive_root_path(facts.path) {
        (SafetyClass::Normal, SafetyReason::NormalUserFile)
    } else if facts.is_metadata {
        (
            SafetyClass::NtfsMetadata,
            SafetyReason::ScannerMarkedMetadata,
        )
    } else if facts.mft_record_number < 16 {
        (SafetyClass::NtfsMetadata, SafetyReason::MftReservedRecord)
    } else if is_known_ntfs_metadata_path(facts.path) {
        (
            SafetyClass::NtfsMetadata,
            SafetyReason::ExplicitNtfsMetadataPath,
        )
    } else if facts.path.trim().is_empty() {
        (SafetyClass::InvalidOrOrphan, SafetyReason::InvalidPath)
    } else if !facts.parent_record_valid {
        (SafetyClass::InvalidOrOrphan, SafetyReason::OrphanRecord)
    } else if has_attr(facts.file_attributes, FILE_ATTRIBUTE_REPARSE_POINT) {
        (SafetyClass::ReparsePoint, SafetyReason::ReparsePoint)
    } else if has_attr(facts.file_attributes, FILE_ATTRIBUTE_OFFLINE) {
        (
            SafetyClass::OfflineOrCloudPlaceholder,
            SafetyReason::OfflineOrCloudPlaceholder,
        )
    } else if has_attr(facts.file_attributes, FILE_ATTRIBUTE_SYSTEM) {
        (SafetyClass::SystemProtected, SafetyReason::SystemAttribute)
    } else if is_protected_system_path(facts.path) {
        (
            SafetyClass::SystemProtected,
            SafetyReason::ProtectedSystemPath,
        )
    } else {
        (SafetyClass::Normal, SafetyReason::NormalUserFile)
    };

    FileSafetyInfo::new(class, reason)
}

pub fn has_attr(attrs: u32, attr: u32) -> bool {
    attrs & attr != 0
}

pub fn is_known_ntfs_metadata_path(path: &str) -> bool {
    let Some(rest) = drive_relative_path(path) else {
        return false;
    };
    let mut parts = path_parts(rest);
    let Some(first) = parts.next() else {
        return false;
    };

    let is_single_part = parts.next().is_none();
    if is_single_part && first.eq_ignore_ascii_case(".") {
        return true;
    }
    if first.eq_ignore_ascii_case("$extend") {
        return true;
    }

    is_single_part
        && eq_any_ignore_ascii_case(
            first,
            &[
                "$mft", "$mftmirr", "$logfile", "$volume", "$attrdef", "$bitmap", "$boot",
                "$badclus", "$secure", "$upcase",
            ],
        )
}

pub fn is_protected_system_path(path: &str) -> bool {
    let Some(rest) = drive_relative_path(path) else {
        return false;
    };
    let mut parts = path_parts(rest);
    let Some(first) = parts.next() else {
        return false;
    };

    if eq_any_ignore_ascii_case(
        first,
        &[
            "windows",
            "program files",
            "program files (x86)",
            "system volume information",
            "recovery",
            "boot",
            "efi",
        ],
    ) {
        return true;
    }

    if first.eq_ignore_ascii_case("programdata") {
        return parts
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case("microsoft"));
    }

    let is_single_part = parts.next().is_none();
    is_single_part
        && eq_any_ignore_ascii_case(
            first,
            &[
                "pagefile.sys",
                "hiberfil.sys",
                "swapfile.sys",
                "dumpstack.log.tmp",
            ],
        )
}

pub fn is_windows_drive_root_path(path: &str) -> bool {
    drive_relative_path(path).is_some_and(str::is_empty)
}

fn drive_relative_path(path: &str) -> Option<&str> {
    let path = trim_windows_path(path);
    let bytes = path.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None;
    }
    Some(trim_start_path_separators(&path[2..]))
}

fn trim_windows_path(path: &str) -> &str {
    let mut path = path.trim();
    if starts_with_long_path_prefix(path) {
        path = &path[4..];
    }
    while path.len() > 3 && ends_with_path_separator(path) {
        path = &path[..path.len() - 1];
    }
    path
}

fn starts_with_long_path_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 4
        && is_path_separator(bytes[0])
        && is_path_separator(bytes[1])
        && bytes[2] == b'?'
        && is_path_separator(bytes[3])
}

fn trim_start_path_separators(path: &str) -> &str {
    let mut offset = 0usize;
    for byte in path.as_bytes() {
        if !is_path_separator(*byte) {
            break;
        }
        offset += 1;
    }
    &path[offset..]
}

fn ends_with_path_separator(path: &str) -> bool {
    path.as_bytes()
        .last()
        .is_some_and(|byte| is_path_separator(*byte))
}

fn path_parts(path: &str) -> impl Iterator<Item = &str> {
    path.split(['\\', '/']).filter(|part| !part.is_empty())
}

fn is_path_separator(byte: u8) -> bool {
    matches!(byte, b'\\' | b'/')
}

fn eq_any_ignore_ascii_case(value: &str, candidates: &[&str]) -> bool {
    candidates
        .iter()
        .any(|candidate| value.eq_ignore_ascii_case(candidate))
}

pub fn safety_badge_text(class: SafetyClass) -> Option<&'static str> {
    match class {
        SafetyClass::Normal => None,
        SafetyClass::SystemProtected => Some("系统保护"),
        SafetyClass::NtfsMetadata => Some("NTFS 元数据"),
        SafetyClass::ReparsePoint => Some("重解析点"),
        SafetyClass::AccessDenied => Some("无权限"),
        SafetyClass::OfflineOrCloudPlaceholder => Some("离线/云占位"),
        SafetyClass::InvalidOrOrphan => Some("无效/孤立"),
        SafetyClass::UnknownUnsafe => Some("未知风险"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_root_ntfs_metadata_files() {
        assert!(is_known_ntfs_metadata_path(r"C:\$MFT"));
        assert!(is_known_ntfs_metadata_path(r"D:\$Bitmap"));
        assert!(is_known_ntfs_metadata_path(r"E:\$Extend"));
        assert!(is_known_ntfs_metadata_path(r"E:\$Extend\$UsnJrnl"));
    }

    #[test]
    fn does_not_classify_recycle_bin_as_ntfs_metadata() {
        assert!(!is_known_ntfs_metadata_path(r"C:\$Recycle.Bin"));
        assert!(!is_known_ntfs_metadata_path(r"C:\$WINDOWS.~BT"));
        assert!(!is_known_ntfs_metadata_path(r"C:\$SysReset"));
    }

    #[test]
    fn drive_roots_are_normal_user_entry_points_even_with_reserved_mft_ids() {
        let info = classify_file_facts(FileSafetyFacts {
            path: r"C:\",
            file_attributes: FILE_ATTRIBUTE_DIRECTORY,
            is_metadata: false,
            mft_record_number: 5,
            parent_record_valid: true,
        });

        assert_eq!(info.class(), SafetyClass::Normal);
        assert!(info.operation_policy().can_open);
        assert!(info.operation_policy().can_reveal_in_explorer);

        let label_only = classify_file_facts(FileSafetyFacts {
            path: "D:",
            file_attributes: FILE_ATTRIBUTE_DIRECTORY,
            is_metadata: true,
            mft_record_number: 5,
            parent_record_valid: true,
        });

        assert_eq!(label_only.class(), SafetyClass::Normal);
        assert!(label_only.operation_policy().can_reveal_in_explorer);
    }

    #[test]
    fn reparse_point_is_not_deletable() {
        let info = FileSafetyInfo::new(SafetyClass::ReparsePoint, SafetyReason::ReparsePoint);

        assert!(!info.operation_policy().can_delete_to_recycle_bin);
        assert!(!info.operation_policy().can_move);
        assert!(!info.operation_policy().can_copy);
    }

    #[test]
    fn packed_safety_round_trips_class_reason_and_policy() {
        let safety = PackedSafety::new(SafetyClass::InvalidOrOrphan, SafetyReason::OrphanRecord);

        assert_eq!(safety.raw(), 0x0605);
        assert_eq!(safety.class(), SafetyClass::InvalidOrOrphan);
        assert_eq!(safety.reason(), SafetyReason::OrphanRecord);
        assert!(!operation_policy_for(safety).can_delete_to_recycle_bin);
        assert_eq!(std::mem::size_of::<PackedSafety>(), 2);
        assert_eq!(std::mem::size_of::<FileSafetyInfo>(), 2);
    }

    #[test]
    fn system_protected_is_not_deletable_or_movable() {
        let policy = policy_for(SafetyClass::SystemProtected);
        assert!(policy.can_open);
        assert!(policy.can_copy);
        assert!(!policy.can_move);
        assert!(!policy.can_delete_to_recycle_bin);
    }

    #[test]
    fn normal_file_allows_safe_operations() {
        let policy = policy_for(SafetyClass::Normal);
        assert!(policy.can_open);
        assert!(policy.can_copy);
        assert!(policy.can_move);
        assert!(policy.can_delete_to_recycle_bin);
        assert!(!policy.can_permanently_delete);
    }

    #[test]
    fn unknown_unsafe_blocks_dangerous_operations() {
        let policy = policy_for(SafetyClass::UnknownUnsafe);
        assert!(!policy.can_open);
        assert!(!policy.can_copy);
        assert!(!policy.can_move);
        assert!(!policy.can_delete_to_recycle_bin);
    }

    #[test]
    fn protected_system_paths_match_components_only() {
        assert!(is_protected_system_path(r"\\?\C:\Windows\System32"));
        assert!(is_protected_system_path(r"C:/ProgramData/Microsoft"));
        assert!(is_protected_system_path(r"C:\pagefile.sys"));
        assert!(!is_protected_system_path(r"D:\WindowsBackup\foo.txt"));
    }
}
