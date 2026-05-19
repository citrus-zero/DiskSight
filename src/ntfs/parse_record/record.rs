/// Minimal MFT parse result consumed by the FileNode scan path.
#[derive(Debug, Clone)]
pub struct MftRecord {
    pub mft_id: u64,
    /// Size contribution from an extension record without its own FILE_NAME.
    pub is_extension: bool,
    pub parent_mft_id: u64,
    pub name: Box<str>,
    pub is_dir: bool,
    pub file_attributes: u32,
    pub size: u64,
    pub created: u64,
    pub modified: u64,
    pub accessed: u64,
}
