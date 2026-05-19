use super::rules::*;
use super::types::*;
use crate::file_safety::SafetyClass;
use crate::ntfs::engine::FileNode;

pub fn classify_file(node: &FileNode) -> FileClass {
    if node.is_metadata || node.safety.class == SafetyClass::NtfsMetadata {
        return FileNameRule {
            category: CAT_SYSTEM,
            group: GROUP_SYSTEM,
            family: FAMILY_SYSTEM,
            extension: EXT_DYNAMIC,
            category_name: "System",
            group_name: "Metadata",
            family_name: "NtfsMetadata",
            extension_name: "ntfs-metadata",
            primary: PrimaryClass::System,
            confidence: 100,
        }
        .to_class();
    }

    if node.is_dir {
        return apply_path_rule_if_needed(node, no_extension_class());
    }

    if let Some(class) = classify_by_file_name(&node.name) {
        return apply_path_rule_if_needed(node, class);
    }

    if let Some(ext) = compound_extension(&node.name)
        && let Some(class) = classify_by_extension(ext).map(|rule| rule.to_class(ext, true))
    {
        return apply_path_rule_if_needed(node, class);
    }

    if let Some(ext) = normal_extension(&node.name) {
        if let Some(class) = classify_by_extension_fast(ext).map(|(rule, extension_name)| {
            rule.to_class(extension_name.as_deref().unwrap_or(ext), false)
        }) {
            return apply_path_rule_if_needed(node, class);
        }

        if let Some(class) = classify_by_mime_guess(&node.name) {
            return apply_path_rule_if_needed(node, class);
        }

        if node.safety.class == SafetyClass::SystemProtected {
            return apply_path_rule_if_needed(node, system_file_class(format!(".{ext}")));
        }

        return apply_path_rule_if_needed(node, unknown_class(format!(".{ext}")));
    }

    if node.safety.class == SafetyClass::SystemProtected {
        return apply_path_rule_if_needed(node, system_file_class("[system file]"));
    }

    apply_path_rule_if_needed(node, no_extension_class())
}

pub fn classify_by_file_name(name: &str) -> Option<FileClass> {
    if let Some(rule) = FILE_NAME_RULES.get(name).copied() {
        return Some(rule.to_class());
    }

    contains_ascii_uppercase(name)
        .then(|| name.to_ascii_lowercase())
        .and_then(|lower| FILE_NAME_RULES.get(&lower).copied())
        .map(FileNameRule::to_class)
}

pub fn compound_extension(name: &str) -> Option<&'static str> {
    COMPOUND_EXTENSIONS
        .iter()
        .copied()
        .find(|ext| ends_with_extension_ignore_ascii_case(name, ext))
}

pub fn normal_extension(name: &str) -> Option<&str> {
    let name = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let (_, ext) = name.rsplit_once('.')?;
    if ext.is_empty() { None } else { Some(ext) }
}

pub fn classify_by_extension(ext: &str) -> Option<ExtensionRule> {
    EXT_RULES.get(ext).copied()
}

fn classify_by_extension_fast(ext: &str) -> Option<(ExtensionRule, Option<String>)> {
    if let Some(rule) = classify_by_extension(ext) {
        return Some((rule, None));
    }

    contains_ascii_uppercase(ext)
        .then(|| ext.to_ascii_lowercase())
        .and_then(|lower| classify_by_extension(&lower).map(|rule| (rule, Some(lower))))
}

pub fn classify_by_mime_guess(name: &str) -> Option<FileClass> {
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let class = match mime.type_().as_str() {
        "image" => rule_class(
            "Media",
            "Image",
            "UnknownImage",
            CAT_MEDIA,
            GROUP_IMAGE,
            FAMILY_RASTER_IMAGE,
            PrimaryClass::Media,
        ),
        "video" => rule_class(
            "Media",
            "Video",
            "UnknownVideo",
            CAT_MEDIA,
            GROUP_VIDEO,
            FAMILY_COMMON_VIDEO,
            PrimaryClass::Media,
        ),
        "audio" => rule_class(
            "Media",
            "Audio",
            "UnknownAudio",
            CAT_MEDIA,
            GROUP_AUDIO,
            FAMILY_AUDIO,
            PrimaryClass::Media,
        ),
        "text" => rule_class(
            "Document",
            "Text",
            "Text",
            CAT_DOCUMENT,
            GROUP_DOCUMENT,
            FAMILY_DOCUMENT,
            PrimaryClass::Document,
        ),
        "font" => rule_class(
            "Font",
            "Font",
            "Font",
            CAT_FONT,
            GROUP_FONT,
            FAMILY_FONT,
            PrimaryClass::Font,
        ),
        "application" => match mime.subtype().as_str() {
            "pdf" => rule_class(
                "Document",
                "PDF",
                "PDF",
                CAT_DOCUMENT,
                GROUP_DOCUMENT,
                FAMILY_DOCUMENT,
                PrimaryClass::Document,
            ),
            "zip" | "gzip" | "x-7z-compressed" | "x-rar-compressed" | "x-tar" => rule_class(
                "Archive",
                "CommonArchive",
                "CommonArchive",
                CAT_ARCHIVE,
                GROUP_ARCHIVE,
                FAMILY_COMMON_ARCHIVE,
                PrimaryClass::Archive,
            ),
            _ => return None,
        },
        _ => return None,
    };
    Some(class)
}

pub fn apply_path_rule_if_needed(node: &FileNode, mut class: FileClass) -> FileClass {
    for rule in PATH_RULES {
        if path_contains_rule_pattern(&node.path, rule.pattern) {
            class.usage = rule.usage;
            class.confidence = class.confidence.saturating_add(rule.confidence_boost);
            class.path_adjusted = true;
            if let Some(primary) = rule.primary_override {
                class.primary = primary;
            }
            if let Some((category_name, category)) = rule.category_override {
                class.category_name = category_name;
                class.category = category;
            }
            break;
        }
    }
    class
}

fn path_contains_rule_pattern(path: &str, pattern: &str) -> bool {
    let path = path.as_bytes();
    let pattern = pattern.as_bytes();
    if pattern.is_empty() {
        return true;
    }
    if pattern.len() > path.len() {
        return false;
    }

    path.windows(pattern.len())
        .any(|window| normalized_ascii_bytes_equal(window, pattern))
}

fn normalized_ascii_bytes_equal(lhs: &[u8], rhs: &[u8]) -> bool {
    lhs.iter()
        .copied()
        .zip(rhs.iter().copied())
        .all(|(lhs, rhs)| normalized_path_byte(lhs) == rhs)
}

fn normalized_path_byte(byte: u8) -> u8 {
    match byte {
        b'\\' => b'/',
        b'A'..=b'Z' => byte + 32,
        _ => byte,
    }
}

fn ends_with_extension_ignore_ascii_case(name: &str, ext: &str) -> bool {
    let name = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let name_bytes = name.as_bytes();
    let ext_bytes = ext.as_bytes();
    if ext_bytes.is_empty() || name_bytes.len() <= ext_bytes.len() {
        return false;
    }

    let ext_start = name_bytes.len() - ext_bytes.len();
    name_bytes[ext_start - 1] == b'.' && name_bytes[ext_start..].eq_ignore_ascii_case(ext_bytes)
}

fn contains_ascii_uppercase(value: &str) -> bool {
    value.as_bytes().iter().any(u8::is_ascii_uppercase)
}

fn rule_class(
    category_name: &'static str,
    group_name: &'static str,
    family_name: &'static str,
    category: CategoryId,
    group: CategoryId,
    family: CategoryId,
    primary: PrimaryClass,
) -> FileClass {
    FileClass {
        category,
        group,
        family,
        extension: EXT_DYNAMIC,
        primary,
        usage: UsageClass::Normal,
        category_name,
        group_name,
        family_name,
        extension_name: "unknown".to_string(),
        confidence: 45,
        path_adjusted: false,
        filename_matched: false,
        compound_ext_matched: false,
    }
}

fn system_file_class(extension_name: impl Into<String>) -> FileClass {
    FileClass {
        category: CAT_SYSTEM,
        group: GROUP_SYSTEM,
        family: FAMILY_SYSTEM,
        extension: EXT_DYNAMIC,
        primary: PrimaryClass::System,
        usage: UsageClass::SystemFile,
        category_name: "System",
        group_name: "WindowsSystem",
        family_name: "WindowsSystem",
        extension_name: extension_name.into(),
        confidence: 80,
        path_adjusted: false,
        filename_matched: false,
        compound_ext_matched: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntfs::engine::FileNode;

    #[test]
    fn classifies_core_examples() {
        assert_class(
            "foo.png",
            PrimaryClass::Media,
            "Image",
            "RasterImage",
            "png",
        );
        assert_class(
            "movie.mkv",
            PrimaryClass::Media,
            "Video",
            "CommonVideo",
            "mkv",
        );
        assert_class("main.rs", PrimaryClass::Code, "SourceCode", "Rust", "rs");
        assert_class(
            "archive.tar.gz",
            PrimaryClass::Archive,
            "CommonArchive",
            "CombinedArchive",
            "tar.gz",
        );
        assert_class(
            "Dockerfile",
            PrimaryClass::Code,
            "Config",
            "Docker",
            "Dockerfile",
        );
        assert_class(
            "Makefile",
            PrimaryClass::Code,
            "BuildProject",
            "BuildProject",
            "Makefile",
        );
        assert_class(
            "Cargo.lock",
            PrimaryClass::Code,
            "BuildProject",
            "Rust",
            "Cargo.lock",
        );
        assert_class(
            "model.safetensors",
            PrimaryClass::Model,
            "MachineLearningModel",
            "MachineLearningModel",
            "safetensors",
        );
        assert_class(
            "ubuntu.ext4.vhdx",
            PrimaryClass::Virtualization,
            "Wsl",
            "Wsl",
            "ext4.vhdx",
        );
        assert_class(
            "driver.sys",
            PrimaryClass::System,
            "WindowsSystem",
            "WindowsSystem",
            "sys",
        );
        assert_class(
            "main.dart",
            PrimaryClass::Code,
            "SourceCode",
            "Dart",
            "dart",
        );
        assert_class(
            "backup.sql",
            PrimaryClass::Database,
            "SqlDump",
            "SqlDump",
            "sql",
        );
        assert_class(
            "vm.vmdk",
            PrimaryClass::DiskImage,
            "VirtualDisk",
            "VirtualDisk",
            "vmdk",
        );
    }

    #[test]
    fn path_rules_assign_usage_without_erasing_type() {
        let node = test_file("index.js", r"C:\project\node_modules\react\index.js");
        let class = classify_file(&node);

        assert_eq!(class.primary, PrimaryClass::Cache);
        assert_eq!(class.usage, UsageClass::DevDependency);
        assert_eq!(class.group_name, "SourceCode");
    }

    #[test]
    fn temp_path_is_cleanable_cache_usage() {
        let node = test_file("a.tmp", r"C:\Users\a\AppData\Local\Temp\a.tmp");
        let class = classify_file(&node);

        assert_eq!(class.category_name, "Cache");
        assert_eq!(class.usage, UsageClass::TemporaryFile);
    }

    #[test]
    fn no_extension_and_unknown_are_distinct() {
        assert_eq!(
            classify_file(&test_file("README", r"C:\README")).primary,
            PrimaryClass::Document
        );
        assert_eq!(
            classify_file(&test_file("file_without_ext", r"C:\file_without_ext")).primary,
            PrimaryClass::NoExtension
        );
        assert_eq!(
            classify_file(&test_file("weird.abcxyz", r"C:\weird.abcxyz")).primary,
            PrimaryClass::Unknown
        );
    }

    fn assert_class(name: &str, primary: PrimaryClass, group: &str, family: &str, extension: &str) {
        let class = classify_file(&test_file(name, name));
        assert_eq!(class.primary, primary);
        assert_eq!(class.group_name, group);
        assert_eq!(class.family_name, family);
        assert_eq!(class.extension_name, extension);
    }

    fn test_file(name: &str, path: &str) -> FileNode {
        let mut node = FileNode::synthetic_root(name.to_string(), path.to_string(), 1, Vec::new());
        node.is_dir = false;
        node
    }
}
