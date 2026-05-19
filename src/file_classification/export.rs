use super::types::{ClassificationIndex, VizNode};
use crate::ntfs::engine::FileNode;

pub fn export_classification_tree(index: &ClassificationIndex) -> VizNode {
    index.tree.clone()
}

pub fn classification_tree_to_file_nodes(tree: &VizNode) -> Vec<FileNode> {
    tree.children.iter().map(viz_node_to_file_node).collect()
}

fn viz_node_to_file_node(node: &VizNode) -> FileNode {
    let children = node.children.iter().map(viz_node_to_file_node).collect();
    FileNode::synthetic_root(node.name.clone(), node.id.clone(), node.value, children)
}
