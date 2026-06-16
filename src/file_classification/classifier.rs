use super::rules::*;
use super::types::*;
use crate::file_safety::SafetyClass;
use crate::ntfs::engine::FileNode;

#[derive(Debug, Clone, Copy)]
pub struct FileClassificationInput<'a> {
    pub name: &'a str,
    pub path: &'a str,
    pub is_dir: bool,
    pub is_metadata: bool,
    pub safety_class: SafetyClass,
}

pub fn classify_file(node: &FileNode) -> FileClass {
    classify_file_parts(FileClassificationInput {
        name: &node.name,
        path: &node.path,
        is_dir: node.is_dir,
        is_metadata: node.is_metadata,
        safety_class: node.safety.class(),
    })
}

pub fn classify_file_parts(input: FileClassificationInput<'_>) -> FileClass {
    if input.is_metadata || input.safety_class == SafetyClass::NtfsMetadata {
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

    if input.is_dir {
        return apply_path_rule_to_path(input.path, no_extension_class());
    }

    if let Some(class) = classify_by_file_name(input.name) {
        return apply_path_rule_to_path(input.path, class);
    }

    if let Some(ext) = compound_extension(input.name)
        && let Some(class) = classify_by_extension(ext).map(|rule| rule.to_class(ext, true))
    {
        return apply_path_rule_to_path(input.path, class);
    }

    if let Some(ext) = normal_extension(input.name) {
        if let Some(class) = classify_by_context_parts(input.name, input.path, ext) {
            return apply_path_rule_to_path(input.path, class);
        }
        if let Some(class) = classify_by_extension_fast(ext).map(|(rule, extension_name)| {
            rule.to_class(extension_name.as_deref().unwrap_or(ext), false)
        }) {
            return apply_path_rule_to_path(input.path, class);
        }

        if let Some(class) = classify_by_mime_guess(input.name) {
            return apply_path_rule_to_path(input.path, class);
        }

        if input.safety_class == SafetyClass::SystemProtected {
            return apply_path_rule_to_path(input.path, system_file_class(format!(".{ext}")));
        }

        return apply_path_rule_to_path(input.path, unknown_class(format!(".{ext}")));
    }

    if input.safety_class == SafetyClass::SystemProtected {
        return apply_path_rule_to_path(input.path, system_file_class("[system file]"));
    }

    apply_path_rule_to_path(input.path, no_extension_class())
}

#[allow(dead_code)]
pub fn classify_by_context(node: &FileNode, ext: &str) -> Option<FileClass> {
    classify_by_context_parts(&node.name, &node.path, ext)
}

pub fn classify_by_context_parts(name: &str, path: &str, ext: &str) -> Option<FileClass> {
    if !has_context_rules_for_extension(ext) {
        return None;
    }

    let mut ext_only_match: Option<FileClass> = None;
    for rule in CONTEXT_RULES {
        if !rule.ext.eq_ignore_ascii_case(ext) {
            continue;
        }

        for pattern in rule.patterns.iter().copied() {
            if is_extension_suffix_context_pattern(pattern) {
                if ext_only_match.is_none() && file_name_ends_with_ignore_ascii_case(name, pattern)
                {
                    ext_only_match = Some(context_rule_class(*rule, ext));
                }
                continue;
            }

            if path_contains_rule_pattern(path, pattern)
                || contains_ascii_ignore_case(name, pattern)
            {
                return Some(context_rule_class(*rule, ext));
            }
        }
    }
    ext_only_match
}

pub fn safety_level_for_path(path: &str) -> Option<SafetyLevel> {
    for rule in SAFETY_RULES {
        if rule.pattern.starts_with("*.") {
            let ext = &rule.pattern[2..];
            if path
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .ends_with(&ext.to_ascii_lowercase())
            {
                return Some(rule.level);
            }
        } else if path_contains_rule_pattern(path, rule.pattern) {
            return Some(rule.level);
        }
    }
    None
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
    let name = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let (stem, ext) = name.rsplit_once('.')?;
    if !stem.contains('.') && !is_single_segment_compound_alias(ext) {
        return None;
    }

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

#[allow(dead_code)]
pub fn apply_path_rule_if_needed(node: &FileNode, class: FileClass) -> FileClass {
    apply_path_rule_to_path(&node.path, class)
}

pub fn apply_path_rule_to_path(path: &str, mut class: FileClass) -> FileClass {
    for rule in PATH_RULES {
        if path_contains_rule_pattern(path, rule.pattern) {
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

    let first = pattern[0];
    let last_start = path.len() - pattern.len();
    for start in 0..=last_start {
        if normalized_path_byte(path[start]) == first
            && normalized_ascii_bytes_equal(&path[start..start + pattern.len()], pattern)
        {
            return true;
        }
    }
    false
}

fn normalized_ascii_bytes_equal(lhs: &[u8], rhs: &[u8]) -> bool {
    for idx in 0..rhs.len() {
        if normalized_path_byte(lhs[idx]) != rhs[idx] {
            return false;
        }
    }
    true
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

fn has_context_rules_for_extension(ext: &str) -> bool {
    (2..=4).contains(&ext.len())
        && (ext.eq_ignore_ascii_case("ts")
            || ext.eq_ignore_ascii_case("obj")
            || ext.eq_ignore_ascii_case("raw")
            || ext.eq_ignore_ascii_case("bin")
            || ext.eq_ignore_ascii_case("dat")
            || ext.eq_ignore_ascii_case("map")
            || ext.eq_ignore_ascii_case("dump")
            || ext.eq_ignore_ascii_case("dmp"))
}

fn is_extension_suffix_context_pattern(pattern: &str) -> bool {
    pattern.starts_with('.') && !pattern.contains('/')
}

fn file_name_ends_with_ignore_ascii_case(name: &str, suffix: &str) -> bool {
    let name = name.rsplit(['\\', '/']).next().unwrap_or(name);
    name.len() >= suffix.len()
        && name.as_bytes()[name.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
}

fn contains_ascii_ignore_case(value: &str, needle: &str) -> bool {
    let value = value.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return true;
    }
    if needle.len() > value.len() {
        return false;
    }
    value
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn is_single_segment_compound_alias(ext: &str) -> bool {
    ext.eq_ignore_ascii_case("tgz")
        || ext.eq_ignore_ascii_case("tbz2")
        || ext.eq_ignore_ascii_case("txz")
}

fn context_rule_class(rule: ContextRule, ext: &str) -> FileClass {
    FileClass {
        category: rule.category,
        group: rule.group,
        family: rule.family,
        extension: EXT_DYNAMIC,
        primary: rule.primary,
        usage: UsageClass::Normal,
        category_name: rule.category_name,
        group_name: rule.group_name,
        family_name: rule.family_name,
        extension_name: ext.to_string(),
        confidence: rule.confidence,
        path_adjusted: false,
        filename_matched: false,
        compound_ext_matched: false,
    }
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
            "libdisk_sight.rlib",
            PrimaryClass::Code,
            "BuildArtifact",
            "BuildArtifact",
            "rlib",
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

    fn assert_class_path(
        name: &str,
        path: &str,
        primary: PrimaryClass,
        group: &str,
        family: &str,
        extension: &str,
    ) {
        let class = classify_file(&test_file(name, path));
        assert_eq!(
            class.primary, primary,
            "primary mismatch for {} at {}",
            name, path
        );
        assert_eq!(
            class.group_name, group,
            "group mismatch for {} at {}",
            name, path
        );
        assert_eq!(
            class.family_name, family,
            "family mismatch for {} at {}",
            name, path
        );
        assert_eq!(
            class.extension_name, extension,
            "ext mismatch for {} at {}",
            name, path
        );
    }

    #[test]
    fn context_rules_disambiguate_extensions() {
        // ts: video vs typescript
        assert_class_path(
            "clip.ts",
            r"C:\Users\Me\Videos\clip.ts",
            PrimaryClass::Media,
            "Video",
            "CommonVideo",
            "ts",
        );
        assert_class_path(
            "app.ts",
            r"C:\project\src\app.ts",
            PrimaryClass::Code,
            "SourceCode",
            "JavaScript",
            "ts",
        );

        // obj: build artifact vs 3D model
        assert_class_path(
            "lib.obj",
            r"C:\project\target\debug\lib.obj",
            PrimaryClass::Code,
            "BuildArtifact",
            "BuildArtifact",
            "obj",
        );
        assert_class_path(
            "mesh.obj",
            r"C:\Users\Me\Models\mesh.obj",
            PrimaryClass::Design,
            "ThreeD",
            "ThreeD",
            "obj",
        );

        // raw: photo vs disk image
        assert_class_path(
            "photo.raw",
            r"C:\Users\Me\DCIM\100RAW\photo.raw",
            PrimaryClass::Media,
            "Image",
            "RasterImage",
            "raw",
        );
        assert_class_path(
            "disk.raw",
            r"C:\images\diskimages\disk.raw",
            PrimaryClass::DiskImage,
            "ContainerImage",
            "ContainerImage",
            "raw",
        );

        // dat: game save vs app data
        assert_class_path(
            "level.dat",
            r"C:\Games\MyGame\saves\level.dat",
            PrimaryClass::Game,
            "GameSave",
            "GameSave",
            "dat",
        );
        assert_class_path(
            "app.dat",
            r"C:\Users\Me\AppData\Local\App\app.dat",
            PrimaryClass::Cache,
            "CacheFile",
            "CacheFile",
            "dat",
        );

        // map: source map vs GIS
        assert_class_path(
            "bundle.map",
            r"C:\project\dist\bundle.map",
            PrimaryClass::Code,
            "SourceCode",
            "SourceCode",
            "map",
        );
        assert_class_path(
            "area.map",
            r"C:\data\gis\area.map",
            PrimaryClass::DataScience,
            "GIS",
            "GIS",
            "map",
        );

        // dump/dmp
        assert_class_path(
            "backup.dump",
            r"C:\backups\backup.dump",
            PrimaryClass::Database,
            "SqlDump",
            "SqlDump",
            "dump",
        );
        assert_class_path(
            "crash.dmp",
            r"C:\logs\crash.dmp",
            PrimaryClass::Log,
            "CrashDump",
            "CrashDump",
            "dmp",
        );
    }

    #[test]
    fn safety_rules_detect_levels() {
        use super::safety_level_for_path;
        use crate::file_classification::types::SafetyLevel;

        assert_eq!(
            safety_level_for_path(r"C:\System Volume Information\foo"),
            Some(SafetyLevel::Block)
        );
        assert_eq!(
            safety_level_for_path(r"C:\Windows\winsxs\amd64"),
            Some(SafetyLevel::Block)
        );
        assert_eq!(
            safety_level_for_path(r"C:\Windows.old\somefile"),
            Some(SafetyLevel::Warn)
        );
        assert_eq!(
            safety_level_for_path(
                r"C:\Users\Me\AppData\Local\Google\Chrome\User Data\Default\LocalStorage\leveldb"
            ),
            Some(SafetyLevel::Warn)
        );
        assert_eq!(
            safety_level_for_path(r"C:\models\my_model.safetensors"),
            Some(SafetyLevel::Warn)
        );
    }
}
