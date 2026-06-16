use crate::file_safety::{OperationPolicy, SafetyClass};
use crate::file_tree::FileTreeNodeStats;
#[cfg(test)]
use crate::file_tree::build_file_tree_stats;
use crate::ntfs::engine::{FileNode, NodeRef};
#[cfg(test)]
use crate::search::SearchIndex;
use crate::search::{SearchError, SearchHit, SearchOutput};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchResult {
    pub(crate) node_ref: Option<NodeRef>,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) is_dir: bool,
    pub(crate) is_metadata: bool,
    pub(crate) safety_class: SafetyClass,
    pub(crate) operation_policy: OperationPolicy,
    pub(crate) created_time: u32,
    pub(crate) modified_time: u32,
    pub(crate) accessed_time: u32,
    pub(crate) parent_path: Option<String>,
    pub(crate) parent_node_ref: Option<NodeRef>,
    pub(crate) ancestor_paths: Vec<String>,
    pub(crate) ancestor_node_refs: Vec<NodeRef>,
}

#[derive(Debug, Clone)]
pub(crate) struct SearchRefresh {
    pub(crate) results: Vec<SearchResult>,
    pub(crate) filtered_roots: Vec<FileNode>,
    pub(crate) filtered_file_tree_stats: HashMap<String, FileTreeNodeStats>,
    pub(crate) total_matches: usize,
    pub(crate) visible_matches: usize,
    pub(crate) truncated: bool,
    pub(crate) error: Option<String>,
}

impl SearchRefresh {
    #[cfg(test)]
    pub(crate) fn build_with_index(
        nodes: &[FileNode],
        index: &SearchIndex,
        query: &str,
        filter_enabled: bool,
        now: u32,
    ) -> Self {
        let output = match index.search(query, now) {
            Ok(output) => output,
            Err(error) => return Self::from_error(error),
        };

        let (filtered_roots, filtered_file_tree_stats) =
            if filter_enabled && search_query_is_active(query) {
                match index.matching_paths(query, now) {
                    Ok(paths) => {
                        let roots = filter_nodes_by_paths(nodes, &paths);
                        let stats = build_file_tree_stats(&roots);
                        (roots, stats)
                    }
                    Err(error) => return Self::from_error(error),
                }
            } else {
                (Vec::new(), HashMap::new())
            };

        Self::from_output(output, filtered_roots, filtered_file_tree_stats)
    }

    pub(crate) fn from_output(
        output: SearchOutput,
        filtered_roots: Vec<FileNode>,
        filtered_file_tree_stats: HashMap<String, FileTreeNodeStats>,
    ) -> Self {
        Self {
            results: output.results.into_iter().map(SearchResult::from).collect(),
            filtered_roots,
            filtered_file_tree_stats,
            total_matches: output.total_matches,
            visible_matches: output.visible_matches,
            truncated: output.truncated,
            error: None,
        }
    }

    pub(crate) fn from_error(error: SearchError) -> Self {
        Self {
            results: Vec::new(),
            filtered_roots: Vec::new(),
            filtered_file_tree_stats: HashMap::new(),
            total_matches: 0,
            visible_matches: 0,
            truncated: false,
            error: Some(error.to_string()),
        }
    }

    pub(crate) fn empty() -> Self {
        Self {
            results: Vec::new(),
            filtered_roots: Vec::new(),
            filtered_file_tree_stats: HashMap::new(),
            total_matches: 0,
            visible_matches: 0,
            truncated: false,
            error: None,
        }
    }
}

impl From<SearchHit> for SearchResult {
    fn from(hit: SearchHit) -> Self {
        Self {
            node_ref: Some(hit.node_ref),
            name: hit.name,
            path: hit.path,
            size: hit.size,
            is_dir: hit.is_dir,
            is_metadata: hit.is_metadata,
            safety_class: hit.safety_class,
            operation_policy: hit.operation_policy,
            created_time: hit.created_time,
            modified_time: hit.modified_time,
            accessed_time: hit.accessed_time,
            parent_path: hit.parent_path,
            parent_node_ref: hit.parent_node_ref,
            ancestor_paths: hit.ancestor_paths,
            ancestor_node_refs: hit.ancestor_node_refs,
        }
    }
}

pub(crate) fn current_unix_time() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().min(u32::MAX as u64) as u32)
        .unwrap_or(0)
}

pub(crate) fn search_terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|term| term.to_lowercase())
        .filter(|term| !term.is_empty())
        .collect()
}

pub(crate) fn search_query_is_active(query: &str) -> bool {
    query.split_whitespace().next().is_some()
}

pub(crate) fn collect_search_results(nodes: &[FileNode], terms: &[String]) -> Vec<SearchResult> {
    if terms.is_empty() {
        return Vec::new();
    }

    let mut results = Vec::new();
    let mut ancestors = Vec::new();
    collect_search_results_inner(nodes, terms, &mut ancestors, &mut results);
    results
}

pub(crate) fn filter_nodes_by_terms(nodes: &[FileNode], terms: &[String]) -> Vec<FileNode> {
    if terms.is_empty() {
        return nodes.to_vec();
    }

    nodes
        .iter()
        .filter_map(|node| filter_node_by_terms(node, terms))
        .collect()
}

pub(crate) fn filter_nodes_by_paths(
    nodes: &[FileNode],
    matching_paths: &HashSet<String>,
) -> Vec<FileNode> {
    if matching_paths.is_empty() {
        return Vec::new();
    }

    nodes
        .iter()
        .filter_map(|node| filter_node_by_paths(node, matching_paths))
        .collect()
}

pub(crate) fn node_matches_search(node: &FileNode, terms: &[String]) -> bool {
    if terms.is_empty() {
        return true;
    }

    terms.iter().all(|term| {
        text_contains_search_term(&node.name, term) || text_contains_search_term(&node.path, term)
    })
}

fn text_contains_search_term(text: &str, lowercase_term: &str) -> bool {
    if text.contains(lowercase_term) {
        return true;
    }

    if text.is_ascii() && lowercase_term.is_ascii() {
        return ascii_contains_lowercase_term(text.as_bytes(), lowercase_term.as_bytes());
    }

    text.to_lowercase().contains(lowercase_term)
}

fn ascii_contains_lowercase_term(text: &[u8], lowercase_term: &[u8]) -> bool {
    if lowercase_term.is_empty() {
        return true;
    }
    if lowercase_term.len() > text.len() {
        return false;
    }

    text.windows(lowercase_term.len()).any(|window| {
        window
            .iter()
            .zip(lowercase_term)
            .all(|(lhs, rhs)| lhs.to_ascii_lowercase() == *rhs)
    })
}

fn collect_search_results_inner(
    nodes: &[FileNode],
    terms: &[String],
    ancestors: &mut Vec<String>,
    results: &mut Vec<SearchResult>,
) {
    for node in nodes {
        if node_matches_search(node, terms) {
            results.push(SearchResult {
                node_ref: node.node_ref,
                name: node.name.clone(),
                path: node.path.clone(),
                size: node.size,
                is_dir: node.is_dir,
                is_metadata: node.is_metadata,
                safety_class: node.safety.class(),
                operation_policy: node.safety.operation_policy(),
                created_time: node.created_time,
                modified_time: node.modified_time,
                accessed_time: node.accessed_time,
                parent_path: ancestors.last().cloned(),
                parent_node_ref: None,
                ancestor_paths: ancestors.clone(),
                ancestor_node_refs: Vec::new(),
            });
        }

        let pushed = node.is_dir && !node.path.trim().is_empty();
        if pushed {
            ancestors.push(node.path.clone());
        }
        collect_search_results_inner(&node.children, terms, ancestors, results);
        if pushed {
            ancestors.pop();
        }
    }
}

fn filter_node_by_terms(node: &FileNode, terms: &[String]) -> Option<FileNode> {
    if node_matches_search(node, terms) {
        return Some(node.clone());
    }

    let children = node
        .children
        .iter()
        .filter_map(|child| filter_node_by_terms(child, terms))
        .collect::<Vec<_>>();
    if children.is_empty() {
        return None;
    }

    let mut filtered = node.clone();
    filtered.size = children
        .iter()
        .fold(0u64, |total, child| total.saturating_add(child.size));
    filtered.children = children;
    Some(filtered)
}

fn filter_node_by_paths(node: &FileNode, matching_paths: &HashSet<String>) -> Option<FileNode> {
    if matching_paths.contains(&node.path) {
        return Some(node.clone());
    }

    let children = node
        .children
        .iter()
        .filter_map(|child| filter_node_by_paths(child, matching_paths))
        .collect::<Vec<_>>();
    if children.is_empty() {
        return None;
    }

    let mut filtered = node.clone();
    filtered.size = children
        .iter()
        .fold(0u64, |total, child| total.saturating_add(child.size));
    filtered.children = children;
    Some(filtered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_results_match_name_or_path_with_all_terms() {
        let roots = vec![test_dir(
            "root",
            r"C:\root",
            30,
            vec![
                test_dir(
                    "docs",
                    r"C:\root\docs",
                    10,
                    vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 10)],
                ),
                test_file("photo.jpg", r"C:\root\media\photo.jpg", 20),
            ],
        )];
        let terms = search_terms("docs notes");

        let results = collect_search_results(&roots, &terms);

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].path, r"C:\root\docs\notes.txt");
        assert_eq!(results[0].parent_path.as_deref(), Some(r"C:\root\docs"));
        assert_eq!(
            results[0].ancestor_paths,
            vec![r"C:\root".to_string(), r"C:\root\docs".to_string()]
        );
    }

    #[test]
    fn filter_nodes_keep_matching_ancestors_and_adjust_directory_size() {
        let roots = vec![test_dir(
            "root",
            r"C:\root",
            100,
            vec![
                test_dir(
                    "docs",
                    r"C:\root\docs",
                    70,
                    vec![
                        test_file("notes.txt", r"C:\root\docs\notes.txt", 10),
                        test_file("draft.md", r"C:\root\docs\draft.md", 60),
                    ],
                ),
                test_file("photo.jpg", r"C:\root\photo.jpg", 30),
            ],
        )];
        let terms = search_terms("notes");

        let filtered = filter_nodes_by_terms(&roots, &terms);

        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].path, r"C:\root");
        assert_eq!(filtered[0].size, 10);
        assert_eq!(filtered[0].children.len(), 1);
        assert_eq!(filtered[0].children[0].path, r"C:\root\docs");
        assert_eq!(filtered[0].children[0].size, 10);
        assert_eq!(
            filtered[0].children[0].children[0].path,
            r"C:\root\docs\notes.txt"
        );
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
}
