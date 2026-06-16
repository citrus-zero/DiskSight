#![allow(dead_code)]

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CategoryId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CategoryLevel {
    Root,
    Category,
    Group,
    Family,
    Extension,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrimaryClass {
    Media,
    Document,
    Code,
    Archive,
    Executable,
    System,
    Cache,
    Database,
    DataScience,
    Model,
    Font,
    Design,
    Game,
    DiskImage,
    Virtualization,
    Security,
    Mail,
    Backup,
    Log,
    Unknown,
    NoExtension,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UsageClass {
    Normal,
    UserDocument,
    SystemFile,
    TemporaryFile,
    BrowserCache,
    AppCache,
    DevDependency,
    BuildArtifact,
    GameData,
    VirtualMachineData,
    WslData,
    DockerData,
    RecycleBin,
    BackupData,
    MailData,
    Cleanable,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct CategoryNode {
    pub id: CategoryId,
    pub parent: Option<CategoryId>,
    pub level: CategoryLevel,
    pub name: &'static str,
    pub key: &'static str,
    pub icon: &'static str,
    pub color_group: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClass {
    pub category: CategoryId,
    pub group: CategoryId,
    pub family: CategoryId,
    pub extension: CategoryId,
    pub primary: PrimaryClass,
    pub usage: UsageClass,
    pub category_name: &'static str,
    pub group_name: &'static str,
    pub family_name: &'static str,
    pub extension_name: String,
    pub confidence: u8,
    pub path_adjusted: bool,
    pub filename_matched: bool,
    pub compound_ext_matched: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct ExtensionRule {
    pub ext: &'static str,
    pub category: CategoryId,
    pub group: CategoryId,
    pub family: CategoryId,
    pub extension: CategoryId,
    pub category_name: &'static str,
    pub group_name: &'static str,
    pub family_name: &'static str,
    pub primary: PrimaryClass,
    pub confidence: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct FileNameRule {
    pub category: CategoryId,
    pub group: CategoryId,
    pub family: CategoryId,
    pub extension: CategoryId,
    pub category_name: &'static str,
    pub group_name: &'static str,
    pub family_name: &'static str,
    pub extension_name: &'static str,
    pub primary: PrimaryClass,
    pub confidence: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct PathRule {
    pub pattern: &'static str,
    pub usage: UsageClass,
    pub primary_override: Option<PrimaryClass>,
    pub category_override: Option<(&'static str, CategoryId)>,
    pub confidence_boost: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct ContextRule {
    pub ext: &'static str,
    pub patterns: &'static [&'static str],
    pub category: CategoryId,
    pub group: CategoryId,
    pub family: CategoryId,
    pub category_name: &'static str,
    pub group_name: &'static str,
    pub family_name: &'static str,
    pub primary: PrimaryClass,
    pub confidence: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SafetyLevel {
    Safe,
    Ask,
    Warn,
    Block,
}

#[derive(Debug, Clone, Copy)]
pub struct SafetyRule {
    pub pattern: &'static str,
    pub level: SafetyLevel,
    pub description: &'static str,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CategoryStats {
    pub file_count: u64,
    pub dir_count: u64,
    pub total_size: u64,
    pub created_min: Option<u32>,
    pub created_max: Option<u32>,
    pub modified_min: Option<u32>,
    pub modified_max: Option<u32>,
    pub largest_file_path: Option<String>,
    pub largest_file_size: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UnknownExtensionStats {
    pub ext: String,
    pub file_count: u64,
    pub total_size: u64,
    pub example_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VizNode {
    pub id: String,
    pub name: String,
    pub value: u64,
    pub file_count: u64,
    pub children: Vec<VizNode>,
}

impl VizNode {
    pub fn root() -> Self {
        Self {
            id: "classification://root".to_string(),
            name: "全部分类".to_string(),
            value: 0,
            file_count: 0,
            children: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClassificationIndex {
    pub tree: VizNode,
    pub by_usage: HashMap<UsageClass, CategoryStats>,
    pub unknown_extensions: Vec<UnknownExtensionStats>,
}

impl Default for ClassificationIndex {
    fn default() -> Self {
        Self {
            tree: VizNode::root(),
            by_usage: HashMap::new(),
            unknown_extensions: Vec::new(),
        }
    }
}

impl ExtensionRule {
    pub fn to_class(self, extension_name: impl Into<String>, compound: bool) -> FileClass {
        FileClass {
            category: self.category,
            group: self.group,
            family: self.family,
            extension: self.extension,
            primary: self.primary,
            usage: UsageClass::Normal,
            category_name: self.category_name,
            group_name: self.group_name,
            family_name: self.family_name,
            extension_name: extension_name.into(),
            confidence: self.confidence,
            path_adjusted: false,
            filename_matched: false,
            compound_ext_matched: compound,
        }
    }
}

impl FileNameRule {
    pub fn to_class(self) -> FileClass {
        FileClass {
            category: self.category,
            group: self.group,
            family: self.family,
            extension: self.extension,
            primary: self.primary,
            usage: UsageClass::Normal,
            category_name: self.category_name,
            group_name: self.group_name,
            family_name: self.family_name,
            extension_name: self.extension_name.to_string(),
            confidence: self.confidence,
            path_adjusted: false,
            filename_matched: true,
            compound_ext_matched: false,
        }
    }
}
