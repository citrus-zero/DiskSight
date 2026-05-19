use crate::ntfs::engine::FileNode;
use std::path::PathBuf;

pub(crate) const ALL_FILES_ROOT_LABEL: &str = "此电脑";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScanTarget {
    Folder(PathBuf),
    AllFiles,
}

impl ScanTarget {
    pub(crate) fn title(&self) -> String {
        match self {
            Self::Folder(path) => path.display().to_string(),
            Self::AllFiles => ALL_FILES_ROOT_LABEL.to_string(),
        }
    }

    pub(crate) fn scanning_message(&self) -> String {
        match self {
            Self::Folder(path) => format!("正在扫描 {}", path.display()),
            Self::AllFiles => "正在扫描全部文件".to_string(),
        }
    }

    pub(crate) fn footer_scanning_message(&self) -> String {
        match self {
            Self::Folder(path) => format!("正在扫描: {}", path.display()),
            Self::AllFiles => "正在扫描: 全部文件".to_string(),
        }
    }
}

pub(crate) fn scan_result_roots(target: &ScanTarget, nodes: Vec<FileNode>) -> Vec<FileNode> {
    match target {
        ScanTarget::Folder(_) => nodes,
        ScanTarget::AllFiles => vec![all_files_root_node(nodes)],
    }
}

fn all_files_root_node(children: Vec<FileNode>) -> FileNode {
    FileNode::synthetic_root(
        ALL_FILES_ROOT_LABEL.to_string(),
        ALL_FILES_ROOT_LABEL.to_string(),
        nodes_total_size(&children),
        children,
    )
}

fn nodes_total_size(nodes: &[FileNode]) -> u64 {
    nodes
        .iter()
        .fold(0u64, |total, node| total.saturating_add(node.size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_files_scan_target_has_scanning_copy() {
        let target = ScanTarget::AllFiles;

        assert_eq!(target.title(), "此电脑");
        assert_eq!(target.scanning_message(), "正在扫描全部文件");
        assert_eq!(target.footer_scanning_message(), "正在扫描: 全部文件");
    }
}
