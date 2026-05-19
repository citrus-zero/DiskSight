use crate::treemap::TreemapItem;
use crate::utils::path_util::{preferred_path_separator, same_path_text};
use crate::utils::scan_util::{ALL_FILES_ROOT_LABEL, ScanTarget};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BreadcrumbTarget {
    Root,
    Path(String),
    AggregateDepth(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BreadcrumbSegmentKind {
    Normal,
    Aggregate,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BreadcrumbSegment {
    pub(crate) label: String,
    pub(crate) target: Option<BreadcrumbTarget>,
    pub(crate) kind: BreadcrumbSegmentKind,
}

impl BreadcrumbSegment {
    pub(crate) fn new(label: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            target: Some(BreadcrumbTarget::Path(path.into())),
            kind: BreadcrumbSegmentKind::Normal,
        }
    }

    pub(crate) fn aggregate(label: impl Into<String>, depth: usize) -> Self {
        Self {
            label: label.into(),
            target: Some(BreadcrumbTarget::AggregateDepth(depth)),
            kind: BreadcrumbSegmentKind::Aggregate,
        }
    }

    pub(crate) fn root(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            target: Some(BreadcrumbTarget::Root),
            kind: BreadcrumbSegmentKind::Normal,
        }
    }

    pub(crate) fn disabled(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            target: None,
            kind: BreadcrumbSegmentKind::Disabled,
        }
    }
}

pub(crate) fn breadcrumb_segments(
    root_path: Option<&str>,
    current_path: Option<&str>,
    scan_target: Option<&ScanTarget>,
    aggregate_chain: &[TreemapItem],
) -> Vec<BreadcrumbSegment> {
    let root_path = root_path.filter(|path| !path.trim().is_empty());
    let mut segments =
        if let Some(current_path) = current_path.filter(|path| !path.trim().is_empty()) {
            let segments = path_breadcrumb_segments(current_path);
            if segments.is_empty() {
                vec![BreadcrumbSegment::new(current_path, current_path)]
            } else if let Some(root_path) = root_path
                && let Some(root_index) =
                    segments
                        .iter()
                        .position(|segment| match segment.target.as_ref() {
                            Some(BreadcrumbTarget::Path(path)) => same_path_text(path, root_path),
                            _ => false,
                        })
            {
                segments.into_iter().skip(root_index).collect()
            } else if matches!(scan_target, Some(ScanTarget::AllFiles))
                && root_path.is_some_and(|path| same_path_text(path, ALL_FILES_ROOT_LABEL))
            {
                let mut rooted_segments = Vec::with_capacity(segments.len().saturating_add(1));
                rooted_segments.push(BreadcrumbSegment::new(
                    ALL_FILES_ROOT_LABEL,
                    ALL_FILES_ROOT_LABEL,
                ));
                rooted_segments.extend(segments);
                rooted_segments
            } else {
                segments
            }
        } else {
            scan_target
                .map(|target| vec![BreadcrumbSegment::disabled(target.title())])
                .unwrap_or_else(|| vec![BreadcrumbSegment::disabled("未选择文件夹")])
        };

    for (index, aggregate) in aggregate_chain.iter().enumerate() {
        segments.push(BreadcrumbSegment::aggregate(
            aggregate_breadcrumb_label(aggregate),
            index + 1,
        ));
    }

    segments
}

pub(crate) fn aggregate_breadcrumb_label(item: &TreemapItem) -> String {
    format!("聚合: {}", item.name)
}

fn path_breadcrumb_segments(path: &str) -> Vec<BreadcrumbSegment> {
    let separator = preferred_path_separator(path);
    let parts: Vec<&str> = path
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    let mut segments = Vec::with_capacity(parts.len());
    let mut prefix = String::new();

    for (index, part) in parts.into_iter().enumerate() {
        let label;
        if index == 0 {
            if part.ends_with(':') {
                prefix = part.to_string();
                label = part.to_string();
            } else {
                prefix = part.to_string();
                label = part.to_string();
            }
        } else {
            if !prefix.ends_with(separator) {
                prefix.push(separator);
            }
            prefix.push_str(part);
            label = part.to_string();
        }

        segments.push(BreadcrumbSegment::new(label, prefix.clone()));
    }

    segments
}

/// 选择路径分隔符

#[cfg(test)]
mod tests {
    use super::*;
    use crate::treemap::{TreemapConfig, TreemapDataset, TreemapItem};
    use std::path::PathBuf;

    #[test]
    fn breadcrumb_segments_show_placeholder_without_selection() {
        assert_eq!(
            breadcrumb_segments(None, None, None, &[]),
            vec![BreadcrumbSegment::disabled("未选择文件夹")]
        );
    }

    #[test]
    fn breadcrumb_segments_show_selected_path_while_scanning() {
        let selected = PathBuf::from(r"C:\Users\me\Downloads");
        let target = ScanTarget::Folder(selected);

        assert_eq!(
            breadcrumb_segments(None, None, Some(&target), &[]),
            vec![BreadcrumbSegment::disabled(r"C:\Users\me\Downloads")]
        );
    }

    #[test]
    fn breadcrumb_segments_show_all_files_scan_target() {
        assert_eq!(
            breadcrumb_segments(None, None, Some(&ScanTarget::AllFiles), &[]),
            vec![BreadcrumbSegment::disabled("此电脑")]
        );
    }

    #[test]
    fn breadcrumb_segments_keep_this_pc_when_all_files_enters_drive() {
        assert_eq!(
            breadcrumb_segments(
                Some("此电脑"),
                Some(r"C:\Users"),
                Some(&ScanTarget::AllFiles),
                &[],
            ),
            vec![
                BreadcrumbSegment::new("此电脑", "此电脑"),
                BreadcrumbSegment::new("C:", "C:"),
                BreadcrumbSegment::new("Users", r"C:\Users"),
            ]
        );
    }

    #[test]
    fn breadcrumb_segments_show_drive_root_as_drive_label() {
        assert_eq!(
            breadcrumb_segments(Some("C:"), Some("C:"), None, &[]),
            vec![BreadcrumbSegment::new("C:", "C:")]
        );
    }

    #[test]
    fn breadcrumb_drive_segment_targets_drive_label() {
        assert_eq!(
            breadcrumb_segments(Some("C:"), Some(r"C:\Users"), None, &[]),
            vec![
                BreadcrumbSegment::new("C:", "C:"),
                BreadcrumbSegment::new("Users", r"C:\Users"),
            ]
        );
    }

    #[test]
    fn breadcrumb_segments_start_at_scanned_root() {
        assert_eq!(
            breadcrumb_segments(
                Some(r"C:\Users\me"),
                Some(r"C:\Users\me\Downloads\Images"),
                None,
                &[],
            ),
            vec![
                BreadcrumbSegment::new("me", r"C:\Users\me"),
                BreadcrumbSegment::new("Downloads", r"C:\Users\me\Downloads"),
                BreadcrumbSegment::new("Images", r"C:\Users\me\Downloads\Images"),
            ]
        );
    }

    #[test]
    fn breadcrumb_segments_append_aggregate_virtual_crumb() {
        let aggregate = test_aggregate_item();

        assert_eq!(
            breadcrumb_segments(
                Some(r"C:\Users\me"),
                Some(r"C:\Users\me\Downloads"),
                None,
                std::slice::from_ref(&aggregate),
            ),
            vec![
                BreadcrumbSegment::new("me", r"C:\Users\me"),
                BreadcrumbSegment::new("Downloads", r"C:\Users\me\Downloads"),
                BreadcrumbSegment::aggregate("聚合: 其他 2 项", 1),
            ]
        );
    }

    #[test]
    fn breadcrumb_segments_show_aggregate_parent_path() {
        let aggregate = test_nested_aggregate_item();

        assert_eq!(
            breadcrumb_segments(
                Some(r"C:\Users\me"),
                Some(aggregate.path.as_str()),
                None,
                std::slice::from_ref(&aggregate),
            ),
            vec![
                BreadcrumbSegment::new("me", r"C:\Users\me"),
                BreadcrumbSegment::new("Downloads", r"C:\Users\me\Downloads"),
                BreadcrumbSegment::aggregate("聚合: 其他 2 项", 1),
            ]
        );
    }

    fn test_aggregate_item() -> TreemapItem {
        let dataset = TreemapDataset::from_items(
            [
                TreemapItem::new("root\\largest", "largest", 400),
                TreemapItem::new("root\\small", "small", 20),
                TreemapItem::new("root\\middle", "middle", 200),
            ],
            TreemapConfig {
                max_rects: 1,
                ..TreemapConfig::default()
            },
        );

        dataset
            .items
            .into_iter()
            .find(|item| item.is_aggregate)
            .expect("test dataset should contain an aggregate item")
    }

    fn test_nested_aggregate_item() -> TreemapItem {
        let dataset = TreemapDataset::from_items(
            [
                TreemapItem::new(r"C:\Users\me\Downloads\largest", "largest", 400),
                TreemapItem::new(r"C:\Users\me\Downloads\small", "small", 20),
                TreemapItem::new(r"C:\Users\me\Downloads\middle", "middle", 200),
            ],
            TreemapConfig {
                max_rects: 1,
                ..TreemapConfig::default()
            },
        );

        dataset
            .items
            .into_iter()
            .find(|item| item.is_aggregate)
            .expect("test dataset should contain an aggregate item")
    }
}
