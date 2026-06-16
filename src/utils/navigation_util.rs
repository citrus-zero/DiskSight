use crate::file_classification::PrimaryClass;
use crate::file_tree::FileTreeRow;
use crate::ntfs::engine::FileNode;
use crate::treemap::{TreemapItem, TreemapSemanticClass, find_node_by_path};
use crate::utils::path_util::same_path_text;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ViewLocation {
    pub(crate) path: Option<String>,
    pub(crate) aggregate_chain: Vec<TreemapItem>,
}

impl ViewLocation {
    pub(crate) fn new(path: Option<String>) -> Self {
        Self {
            path,
            aggregate_chain: Vec::new(),
        }
    }
}

pub(crate) fn location_for_open_item(
    roots: &[FileNode],
    current_location: ViewLocation,
    item: &TreemapItem,
) -> Option<ViewLocation> {
    if item.is_aggregate {
        if item.aggregate_items().is_empty() {
            return None;
        }

        let current_path = current_location.path;
        let aggregate_path = item.path.trim();
        let next_path = if aggregate_path.is_empty() {
            current_path.clone()
        } else {
            Some(item.path.clone())
        };
        let mut aggregate_chain =
            if same_optional_path(next_path.as_deref(), current_path.as_deref()) {
                current_location.aggregate_chain
            } else {
                Vec::new()
            };
        if aggregate_chain
            .last()
            .is_some_and(|aggregate| aggregate.key == item.key)
        {
            return Some(ViewLocation {
                path: next_path,
                aggregate_chain,
            });
        }

        aggregate_chain.push(item.clone());
        return Some(ViewLocation {
            path: next_path,
            aggregate_chain,
        });
    }

    if !item.is_dir || find_node_by_path(roots, &item.path).is_none() {
        return None;
    }

    Some(ViewLocation::new(Some(item.path.clone())))
}

pub(crate) fn file_tree_row_hover_item(row: &FileTreeRow) -> TreemapItem {
    let key = row
        .node_ref
        .map(TreemapItem::key_for_node_ref)
        .unwrap_or_else(|| row.path.clone());
    let mut item = TreemapItem::new(key, row.name.clone(), row.size);
    item.node_ref = row.node_ref;
    item.path = row.path.clone();
    item.is_dir = row.is_dir;
    item.is_metadata = row.is_metadata;
    item.safety_class = row.safety_class;
    item.operation_policy = row.operation_policy;
    item.semantic_class = if row.is_metadata {
        TreemapSemanticClass::Metadata
    } else if row.is_dir {
        TreemapSemanticClass::Directory
    } else {
        TreemapSemanticClass::Primary(PrimaryClass::Unknown)
    };
    item
}

fn same_optional_path(lhs: Option<&str>, rhs: Option<&str>) -> bool {
    match (lhs, rhs) {
        (Some(lhs), Some(rhs)) => same_path_text(lhs, rhs),
        (None, None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::treemap::{TreemapConfig, TreemapDataset};

    #[test]
    fn opening_aggregate_item_pushes_virtual_location() {
        let aggregate = test_aggregate_item();
        let current = ViewLocation::new(Some("root".to_string()));

        let next = location_for_open_item(&[], current, &aggregate)
            .expect("aggregate item should open as virtual location");

        assert_eq!(next.path.as_deref(), Some("root"));
        assert_eq!(next.aggregate_chain.len(), 1);
        assert_eq!(
            next.aggregate_chain[0]
                .aggregate_items()
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["middle", "small"]
        );
    }

    #[test]
    fn opening_nested_aggregate_uses_aggregate_parent_path() {
        let aggregate = test_nested_aggregate_item();
        let current = ViewLocation::new(Some(r"C:\root".to_string()));

        let next = location_for_open_item(&[], current, &aggregate)
            .expect("nested aggregate item should open as a virtual location");

        assert_eq!(next.path.as_deref(), Some(r"C:\root\docs"));
        assert_eq!(next.aggregate_chain, vec![aggregate]);
    }

    #[test]
    fn opening_same_aggregate_item_does_not_duplicate_virtual_crumb() {
        let aggregate = test_aggregate_item();
        let current = ViewLocation {
            path: Some("root".to_string()),
            aggregate_chain: vec![aggregate.clone()],
        };

        let next = location_for_open_item(&[], current, &aggregate)
            .expect("aggregate item should remain openable");

        assert_eq!(next.path.as_deref(), Some("root"));
        assert_eq!(next.aggregate_chain, vec![aggregate]);
    }

    #[test]
    fn opening_real_directory_clears_aggregate_chain() {
        let roots = vec![test_dir(
            "root",
            r"C:\root",
            100,
            vec![test_dir("docs", r"C:\root\docs", 100, Vec::new())],
        )];
        let aggregate = test_aggregate_item();
        let current = ViewLocation {
            path: Some(r"C:\root".to_string()),
            aggregate_chain: vec![aggregate],
        };
        let item = TreemapItem::from_node(&roots[0].children[0]);

        let next = location_for_open_item(&roots, current, &item)
            .expect("real directory should open as path location");

        assert_eq!(next.path.as_deref(), Some(r"C:\root\docs"));
        assert!(next.aggregate_chain.is_empty());
    }

    #[test]
    fn file_tree_row_hover_item_matches_treemap_hover_fields() {
        let row = FileTreeRow {
            node_ref: None,
            name: "docs".to_string(),
            path: r"C:\root\docs".to_string(),
            size: 42,
            modified_time: 0,
            created_time: 0,
            accessed_time: 0,
            percent_of_parent: 50.0,
            items: 2,
            files: 1,
            folders: 1,
            depth: 0,
            is_dir: true,
            is_metadata: true,
            safety_class: crate::file_safety::SafetyClass::NtfsMetadata,
            operation_policy: crate::file_safety::policy_for(
                crate::file_safety::SafetyClass::NtfsMetadata,
            ),
            has_children: true,
            is_expanded: false,
        };

        let item = file_tree_row_hover_item(&row);

        assert_eq!(item.key, row.path);
        assert_eq!(item.name, row.name);
        assert_eq!(item.path, r"C:\root\docs");
        assert_eq!(item.size, 42);
        assert!(item.is_dir);
        assert!(item.is_metadata);
        assert!(!item.is_aggregate);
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
                TreemapItem::new(r"C:\root\docs\largest", "largest", 400),
                TreemapItem::new(r"C:\root\docs\small", "small", 20),
                TreemapItem::new(r"C:\root\docs\middle", "middle", 200),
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

    fn test_dir(name: &str, path: &str, size: u64, children: Vec<FileNode>) -> FileNode {
        FileNode::synthetic_root(name.to_string(), path.to_string(), size, children)
    }
}
