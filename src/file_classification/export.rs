use super::types::{ClassificationIndex, VizNode};
use crate::ntfs::engine::{FileNode, NodeRef};

const CLASSIFICATION_TREE_INDEX: u32 = u32::MAX;

pub fn export_classification_tree(index: &ClassificationIndex) -> VizNode {
    index.tree.clone()
}

pub fn classification_tree_to_file_nodes(tree: &VizNode) -> Vec<FileNode> {
    let mut next_node_id = 0;
    tree.children
        .iter()
        .map(|node| viz_node_to_file_node(node, &mut next_node_id))
        .collect()
}

fn viz_node_to_file_node(node: &VizNode, next_node_id: &mut u32) -> FileNode {
    let node_ref = NodeRef {
        tree_index: CLASSIFICATION_TREE_INDEX,
        node_id: *next_node_id,
    };
    *next_node_id = next_node_id.saturating_add(1);

    let children = node
        .children
        .iter()
        .map(|child| viz_node_to_file_node(child, next_node_id))
        .collect();
    let mut file_node =
        FileNode::synthetic_root(node.name.clone(), node.id.clone(), node.value, children);
    file_node.node_ref = Some(node_ref);
    file_node
}
