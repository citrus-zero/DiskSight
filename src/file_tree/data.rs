use crate::file_safety::{OperationPolicy, SafetyClass};
use crate::ntfs::engine::{FileNode, NodeRef};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileTreeColumn {
    Name,
    Percent,
    Size,
    Items,
    Files,
    Folders,
    Modified,
    Created,
    Accessed,
}

impl FileTreeColumn {
    fn default_sort_direction(self) -> FileTreeSortDirection {
        match self {
            Self::Name => FileTreeSortDirection::Ascending,
            Self::Percent
            | Self::Size
            | Self::Items
            | Self::Files
            | Self::Folders
            | Self::Modified
            | Self::Created
            | Self::Accessed => FileTreeSortDirection::Descending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileTreeSortDirection {
    Ascending,
    Descending,
}

impl FileTreeSortDirection {
    fn toggled(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileTreeSort {
    pub(crate) column: FileTreeColumn,
    pub(crate) direction: FileTreeSortDirection,
}

impl FileTreeSort {
    pub(crate) fn for_column_click(self, column: FileTreeColumn) -> Self {
        if self.column == column {
            return Self {
                column,
                direction: self.direction.toggled(),
            };
        }

        Self {
            column,
            direction: column.default_sort_direction(),
        }
    }
}

impl Default for FileTreeSort {
    fn default() -> Self {
        Self {
            column: FileTreeColumn::Size,
            direction: FileTreeSortDirection::Descending,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FileTreeNodeStats {
    pub(crate) items: usize,
    pub(crate) files: usize,
    pub(crate) folders: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FileTreeRow {
    pub(crate) node_ref: Option<NodeRef>,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) modified_time: u32,
    pub(crate) created_time: u32,
    pub(crate) accessed_time: u32,
    pub(crate) percent_of_parent: f64,
    pub(crate) items: usize,
    pub(crate) files: usize,
    pub(crate) folders: usize,
    pub(crate) depth: usize,
    pub(crate) is_dir: bool,
    pub(crate) is_metadata: bool,
    pub(crate) safety_class: SafetyClass,
    pub(crate) operation_policy: OperationPolicy,
    pub(crate) has_children: bool,
    pub(crate) is_expanded: bool,
}

pub(crate) fn build_file_tree_stats(nodes: &[FileNode]) -> HashMap<String, FileTreeNodeStats> {
    let mut stats = HashMap::new();
    let mut stack = Vec::with_capacity(nodes.len().max(1));
    for node in nodes.iter().rev() {
        stack.push((node, false));
    }

    while let Some((node, visited)) = stack.pop() {
        if !visited {
            stack.push((node, true));
            for child in node.children.iter().rev() {
                stack.push((child, false));
            }
            continue;
        }

        let mut node_stats = if node.is_dir {
            FileTreeNodeStats::default()
        } else {
            FileTreeNodeStats {
                items: 1,
                files: 1,
                folders: 0,
            }
        };

        for child in &node.children {
            if child.is_dir {
                node_stats.items += 1;
                node_stats.folders += 1;
            }
            node_stats += stats.get(&child.path).copied().unwrap_or_else(|| {
                if child.is_dir {
                    FileTreeNodeStats::default()
                } else {
                    FileTreeNodeStats {
                        items: 1,
                        files: 1,
                        folders: 0,
                    }
                }
            });
        }

        stats.insert(node.path.clone(), node_stats);
    }
    stats
}

pub(crate) fn build_visible_file_tree_rows(
    nodes: &[FileNode],
    stats: &HashMap<String, FileTreeNodeStats>,
    expanded_node_refs: &HashSet<NodeRef>,
    sort: FileTreeSort,
) -> Vec<FileTreeRow> {
    let mut rows = Vec::new();
    append_visible_rows(
        &mut rows,
        nodes,
        stats,
        expanded_node_refs,
        sort,
        total_size(nodes),
        0,
    );
    rows
}

pub(crate) fn build_flat_file_rows(nodes: &[FileNode], sort: FileTreeSort) -> Vec<FileTreeRow> {
    let mut rows = Vec::new();
    let total_size = total_size(nodes);
    for node in nodes {
        collect_flat_file_rows(node, &mut rows);
    }
    for row in &mut rows {
        row.percent_of_parent = percent_of_parent(row.size, total_size);
    }
    sort_file_tree_rows(&mut rows, sort);
    rows
}

pub(crate) fn sort_file_tree_rows(rows: &mut [FileTreeRow], sort: FileTreeSort) {
    rows.sort_by(|lhs, rhs| {
        compare_file_rows(lhs, rhs, sort)
            .then_with(|| lhs.name.cmp(&rhs.name))
            .then_with(|| lhs.path.cmp(&rhs.path))
    });
}

fn append_visible_rows(
    rows: &mut Vec<FileTreeRow>,
    nodes: &[FileNode],
    stats: &HashMap<String, FileTreeNodeStats>,
    expanded_node_refs: &HashSet<NodeRef>,
    sort: FileTreeSort,
    parent_size: u64,
    depth: usize,
) {
    for node in sorted_nodes(nodes, stats, parent_size, sort) {
        let node_stats = stats.get(&node.path).copied().unwrap_or_else(|| {
            if node.is_dir {
                FileTreeNodeStats::default()
            } else {
                FileTreeNodeStats {
                    items: 1,
                    files: 1,
                    folders: 0,
                }
            }
        });
        let has_children = node.is_dir && !node.children.is_empty();
        let is_expanded = has_children
            && node
                .node_ref
                .is_some_and(|node_ref| expanded_node_refs.contains(&node_ref));

        rows.push(FileTreeRow {
            node_ref: node.node_ref,
            name: display_name(node),
            path: node.path.clone(),
            size: node.size,
            modified_time: node.modified_time,
            created_time: node.created_time,
            accessed_time: node.accessed_time,
            percent_of_parent: percent_of_parent(node.size, parent_size),
            items: node_stats.items,
            files: node_stats.files,
            folders: node_stats.folders,
            depth,
            is_dir: node.is_dir,
            is_metadata: node.is_metadata,
            safety_class: node.safety.class(),
            operation_policy: node.safety.operation_policy(),
            has_children,
            is_expanded,
        });

        if is_expanded {
            append_visible_rows(
                rows,
                &node.children,
                stats,
                expanded_node_refs,
                sort,
                child_percent_parent_size(node),
                depth + 1,
            );
        }
    }
}

fn collect_flat_file_rows(node: &FileNode, rows: &mut Vec<FileTreeRow>) -> FileTreeNodeStats {
    let node_stats = if node.is_dir {
        let mut stats = FileTreeNodeStats::default();
        for child in &node.children {
            if child.is_dir {
                stats.items += 1;
                stats.folders += 1;
            }
            stats += collect_flat_file_rows(child, rows);
        }
        stats
    } else {
        FileTreeNodeStats {
            items: 1,
            files: 1,
            folders: 0,
        }
    };

    rows.push(FileTreeRow {
        node_ref: node.node_ref,
        name: display_name(node),
        path: node.path.clone(),
        size: node.size,
        modified_time: node.modified_time,
        created_time: node.created_time,
        accessed_time: node.accessed_time,
        percent_of_parent: 0.0,
        items: node_stats.items,
        files: node_stats.files,
        folders: node_stats.folders,
        depth: 0,
        is_dir: node.is_dir,
        is_metadata: node.is_metadata,
        safety_class: node.safety.class(),
        operation_policy: node.safety.operation_policy(),
        has_children: false,
        is_expanded: false,
    });

    node_stats
}

fn compare_file_rows(lhs: &FileTreeRow, rhs: &FileTreeRow, sort: FileTreeSort) -> Ordering {
    let ordering = match sort.column {
        FileTreeColumn::Name => lhs.name.cmp(&rhs.name),
        FileTreeColumn::Percent => lhs
            .percent_of_parent
            .partial_cmp(&rhs.percent_of_parent)
            .unwrap_or(Ordering::Equal),
        FileTreeColumn::Size => lhs.size.cmp(&rhs.size),
        FileTreeColumn::Items => lhs.items.cmp(&rhs.items),
        FileTreeColumn::Files => lhs.files.cmp(&rhs.files),
        FileTreeColumn::Folders => lhs.folders.cmp(&rhs.folders),
        FileTreeColumn::Modified => lhs.modified_time.cmp(&rhs.modified_time),
        FileTreeColumn::Created => lhs.created_time.cmp(&rhs.created_time),
        FileTreeColumn::Accessed => lhs.accessed_time.cmp(&rhs.accessed_time),
    };

    match sort.direction {
        FileTreeSortDirection::Ascending => ordering,
        FileTreeSortDirection::Descending => ordering.reverse(),
    }
}

fn sorted_nodes<'a>(
    nodes: &'a [FileNode],
    stats: &HashMap<String, FileTreeNodeStats>,
    parent_size: u64,
    sort: FileTreeSort,
) -> Vec<&'a FileNode> {
    let mut sorted: Vec<_> = nodes.iter().collect();
    sorted.sort_by(|lhs, rhs| {
        compare_nodes(lhs, rhs, stats, parent_size, sort)
            .then_with(|| rhs.is_dir.cmp(&lhs.is_dir))
            .then_with(|| display_name(lhs).cmp(&display_name(rhs)))
            .then_with(|| lhs.path.cmp(&rhs.path))
    });
    sorted
}

fn compare_nodes(
    lhs: &FileNode,
    rhs: &FileNode,
    stats: &HashMap<String, FileTreeNodeStats>,
    parent_size: u64,
    sort: FileTreeSort,
) -> Ordering {
    let ordering = match sort.column {
        FileTreeColumn::Name => display_name(lhs).cmp(&display_name(rhs)),
        FileTreeColumn::Percent => percent_of_parent(lhs.size, parent_size)
            .partial_cmp(&percent_of_parent(rhs.size, parent_size))
            .unwrap_or(Ordering::Equal),
        FileTreeColumn::Size => lhs.size.cmp(&rhs.size),
        FileTreeColumn::Items => node_stats(lhs, stats)
            .items
            .cmp(&node_stats(rhs, stats).items),
        FileTreeColumn::Files => node_stats(lhs, stats)
            .files
            .cmp(&node_stats(rhs, stats).files),
        FileTreeColumn::Folders => node_stats(lhs, stats)
            .folders
            .cmp(&node_stats(rhs, stats).folders),
        FileTreeColumn::Modified => lhs.modified_time.cmp(&rhs.modified_time),
        FileTreeColumn::Created => lhs.created_time.cmp(&rhs.created_time),
        FileTreeColumn::Accessed => lhs.accessed_time.cmp(&rhs.accessed_time),
    };

    match sort.direction {
        FileTreeSortDirection::Ascending => ordering,
        FileTreeSortDirection::Descending => ordering.reverse(),
    }
}

fn node_stats(node: &FileNode, stats: &HashMap<String, FileTreeNodeStats>) -> FileTreeNodeStats {
    stats.get(&node.path).copied().unwrap_or_else(|| {
        if node.is_dir {
            FileTreeNodeStats::default()
        } else {
            FileTreeNodeStats {
                items: 1,
                files: 1,
                folders: 0,
            }
        }
    })
}

fn total_size(nodes: &[FileNode]) -> u64 {
    nodes
        .iter()
        .fold(0u64, |total, node| total.saturating_add(node.size))
}

fn child_percent_parent_size(node: &FileNode) -> u64 {
    node.size.max(total_size(&node.children))
}

fn percent_of_parent(size: u64, parent_size: u64) -> f64 {
    if parent_size == 0 {
        0.0
    } else {
        (size as f64 / parent_size as f64 * 100.0).clamp(0.0, 100.0)
    }
}

fn display_name(node: &FileNode) -> String {
    if node.name.is_empty() {
        node.path.clone()
    } else {
        node.name.clone()
    }
}

impl std::ops::AddAssign for FileTreeNodeStats {
    fn add_assign(&mut self, rhs: Self) {
        self.items += rhs.items;
        self.files += rhs.files;
        self.folders += rhs.folders;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_tree_stats_count_files_and_folders_recursively() {
        let nodes = vec![test_dir(
            "root",
            r"C:\root",
            100,
            vec![
                test_dir(
                    "docs",
                    r"C:\root\docs",
                    70,
                    vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 40)],
                ),
                test_file("movie.mkv", r"C:\root\movie.mkv", 30),
            ],
        )];

        let stats = build_file_tree_stats(&nodes);

        assert_eq!(
            stats.get(r"C:\root"),
            Some(&FileTreeNodeStats {
                items: 3,
                files: 2,
                folders: 1,
            })
        );
        assert_eq!(
            stats.get(r"C:\root\docs"),
            Some(&FileTreeNodeStats {
                items: 1,
                files: 1,
                folders: 0,
            })
        );
    }

    #[test]
    fn visible_file_tree_rows_follow_expanded_node_refs_and_size_order() {
        let nodes = with_node_refs(vec![
            test_file("movie.mkv", r"C:\root\movie.mkv", 30),
            test_dir(
                "docs",
                r"C:\root\docs",
                70,
                vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 40)],
            ),
        ]);
        let stats = build_file_tree_stats(&nodes);
        let expanded_node_refs = HashSet::from([node_ref_for_path(&nodes, r"C:\root\docs")]);

        let rows = build_visible_file_tree_rows(
            &nodes,
            &stats,
            &expanded_node_refs,
            FileTreeSort::default(),
        );

        assert_eq!(
            rows.iter()
                .map(|row| (row.name.as_str(), row.depth, row.is_expanded))
                .collect::<Vec<_>>(),
            vec![
                ("docs", 0, true),
                ("notes.txt", 1, false),
                ("movie.mkv", 0, false)
            ]
        );
        assert_eq!(rows[0].percent_of_parent, 70.0);
        assert_eq!(rows[1].percent_of_parent, 57.14285714285714);
    }

    #[test]
    fn visible_file_tree_rows_sort_by_name_ascending_per_level() {
        let nodes = with_node_refs(vec![
            test_file("movie.mkv", r"C:\root\movie.mkv", 30),
            test_dir(
                "docs",
                r"C:\root\docs",
                70,
                vec![
                    test_file("zeta.txt", r"C:\root\docs\zeta.txt", 1),
                    test_file("alpha.txt", r"C:\root\docs\alpha.txt", 1),
                ],
            ),
        ]);
        let stats = build_file_tree_stats(&nodes);
        let expanded_node_refs = HashSet::from([node_ref_for_path(&nodes, r"C:\root\docs")]);
        let sort = FileTreeSort {
            column: FileTreeColumn::Name,
            direction: FileTreeSortDirection::Ascending,
        };

        let rows = build_visible_file_tree_rows(&nodes, &stats, &expanded_node_refs, sort);

        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            vec!["docs", "alpha.txt", "zeta.txt", "movie.mkv"]
        );
    }

    #[test]
    fn visible_file_tree_rows_sort_by_size_ascending() {
        let nodes = vec![
            test_file("large.bin", r"C:\root\large.bin", 300),
            test_file("small.bin", r"C:\root\small.bin", 10),
            test_file("middle.bin", r"C:\root\middle.bin", 200),
        ];
        let stats = build_file_tree_stats(&nodes);
        let expanded_node_refs = HashSet::new();
        let sort = FileTreeSort {
            column: FileTreeColumn::Size,
            direction: FileTreeSortDirection::Ascending,
        };

        let rows = build_visible_file_tree_rows(&nodes, &stats, &expanded_node_refs, sort);

        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            vec!["small.bin", "middle.bin", "large.bin"]
        );
    }

    #[test]
    fn file_tree_sort_click_toggles_same_column_and_defaults_new_column() {
        let sort = FileTreeSort::default();

        assert_eq!(
            sort.for_column_click(FileTreeColumn::Size),
            FileTreeSort {
                column: FileTreeColumn::Size,
                direction: FileTreeSortDirection::Ascending,
            }
        );
        assert_eq!(
            sort.for_column_click(FileTreeColumn::Name),
            FileTreeSort {
                column: FileTreeColumn::Name,
                direction: FileTreeSortDirection::Ascending,
            }
        );
        assert_eq!(
            sort.for_column_click(FileTreeColumn::Modified),
            FileTreeSort {
                column: FileTreeColumn::Modified,
                direction: FileTreeSortDirection::Descending,
            }
        );
    }

    #[test]
    fn visible_file_tree_rows_use_children_total_when_parent_size_is_too_small() {
        let nodes = with_node_refs(vec![test_dir(
            "docs",
            r"C:\root\docs",
            1,
            vec![
                test_file("movie.mkv", r"C:\root\docs\movie.mkv", 60),
                test_file("notes.txt", r"C:\root\docs\notes.txt", 40),
            ],
        )]);
        let stats = build_file_tree_stats(&nodes);
        let expanded_node_refs = HashSet::from([node_ref_for_path(&nodes, r"C:\root\docs")]);

        let rows = build_visible_file_tree_rows(
            &nodes,
            &stats,
            &expanded_node_refs,
            FileTreeSort::default(),
        );

        assert_eq!(
            rows.iter()
                .map(|row| (row.name.as_str(), row.percent_of_parent))
                .collect::<Vec<_>>(),
            vec![("docs", 100.0), ("movie.mkv", 60.0), ("notes.txt", 40.0)]
        );
    }

    #[test]
    fn percent_of_parent_never_exceeds_one_hundred() {
        assert_eq!(percent_of_parent(56_853_550, 1_000), 100.0);
    }

    #[test]
    fn flat_file_rows_include_files_and_folders_without_directory_hierarchy() {
        let nodes = vec![test_dir(
            "root",
            r"C:\root",
            100,
            vec![
                test_dir(
                    "docs",
                    r"C:\root\docs",
                    70,
                    vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 40)],
                ),
                test_file("movie.mkv", r"C:\root\movie.mkv", 60),
            ],
        )];

        let rows = build_flat_file_rows(&nodes, FileTreeSort::default());

        assert_eq!(
            rows.iter()
                .map(|row| (
                    row.name.as_str(),
                    row.path.as_str(),
                    row.depth,
                    row.has_children
                ))
                .collect::<Vec<_>>(),
            vec![
                ("root", r"C:\root", 0, false),
                ("docs", r"C:\root\docs", 0, false),
                ("movie.mkv", r"C:\root\movie.mkv", 0, false),
                ("notes.txt", r"C:\root\docs\notes.txt", 0, false)
            ]
        );
        assert!(rows[0].is_dir);
        assert_eq!(rows[0].items, 3);
        assert_eq!(rows[0].files, 2);
        assert_eq!(rows[0].folders, 1);
        assert_eq!(rows[0].percent_of_parent, 100.0);
    }

    fn test_dir(name: &str, path: &str, size: u64, children: Vec<FileNode>) -> FileNode {
        FileNode::synthetic_root(name.to_string(), path.to_string(), size, children)
    }

    fn test_file(name: &str, path: &str, size: u64) -> FileNode {
        let mut node =
            FileNode::synthetic_root(name.to_string(), path.to_string(), size, Vec::new());
        node.is_dir = false;
        node.file_attributes = 0;
        node
    }

    fn with_node_refs(mut nodes: Vec<FileNode>) -> Vec<FileNode> {
        let mut next_node_id = 0;
        assign_node_refs(&mut nodes, &mut next_node_id);
        nodes
    }

    fn assign_node_refs(nodes: &mut [FileNode], next_node_id: &mut u32) {
        for node in nodes {
            node.node_ref = Some(NodeRef {
                tree_index: 0,
                node_id: *next_node_id,
            });
            *next_node_id += 1;
            assign_node_refs(&mut node.children, next_node_id);
        }
    }

    fn node_ref_for_path(nodes: &[FileNode], path: &str) -> NodeRef {
        let mut stack: Vec<&FileNode> = nodes.iter().collect();
        while let Some(node) = stack.pop() {
            if node.path == path {
                return node.node_ref.expect("test node should have a NodeRef");
            }
            stack.extend(node.children.iter());
        }
        panic!("missing test path {path}");
    }
}
