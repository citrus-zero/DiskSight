//! NTFS scan facade: produce renderable `FileNode` trees directly.

use crate::file_safety::{
    FileSafetyFacts, FileSafetyInfo, PackedSafety, classify_file_facts, classify_file_node,
};
use crate::ntfs::error::Error;
use crate::ntfs::file_entry::FileId;
use crate::ntfs::file_index::{FileIndex, PathCache};
use crate::ntfs::read_all_runs::{self, load_mft_runs_for_scan};
use crate::ntfs::volume::{
    NtfsLayout, PhysicalDeviceId, list_ntfs_drives, open_volume_overlapped, physical_device_id,
};
use crate::platform::windows::file_identity::FileIdentity;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub type NodeId = u32;
pub const INVALID_NODE: NodeId = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NodeRef {
    pub tree_index: u32,
    pub node_id: NodeId,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct NodeFlags(u16);

impl NodeFlags {
    pub const IS_DIR: u16 = 1 << 0;
    pub const IS_METADATA: u16 = 1 << 1;
    pub const PARENT_RECORD_VALID: u16 = 1 << 2;

    pub const fn empty() -> Self {
        Self(0)
    }

    pub fn from_facts(is_dir: bool, is_metadata: bool, parent_record_valid: bool) -> Self {
        let mut flags = Self::empty();
        flags.set(Self::IS_DIR, is_dir);
        flags.set(Self::IS_METADATA, is_metadata);
        flags.set(Self::PARENT_RECORD_VALID, parent_record_valid);
        flags
    }

    #[allow(dead_code)]
    pub fn bits(self) -> u16 {
        self.0
    }

    pub fn is_dir(self) -> bool {
        self.has(Self::IS_DIR)
    }

    pub fn is_metadata(self) -> bool {
        self.has(Self::IS_METADATA)
    }

    pub fn parent_record_valid(self) -> bool {
        self.has(Self::PARENT_RECORD_VALID)
    }

    pub fn has(self, bit: u16) -> bool {
        self.0 & bit != 0
    }

    pub fn set(&mut self, bit: u16, enabled: bool) {
        if enabled {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileNodeCompact {
    pub name: Box<str>,
    pub parent: NodeId,
    pub first_child: NodeId,
    pub child_count: u32,
    pub size: u64,
    pub mft_record_number: u64,
    pub file_attributes: u32,
    pub safety: PackedSafety,
    pub flags: NodeFlags,
    pub created_time: u32,
    pub modified_time: u32,
    pub accessed_time: u32,
}

impl FileNodeCompact {
    fn from_legacy_node(node: &FileNode, parent: NodeId) -> Self {
        let name = if parent == INVALID_NODE && !node.path.is_empty() {
            node.path.as_str()
        } else {
            node.name.as_str()
        };
        Self {
            name: name.into(),
            parent,
            first_child: INVALID_NODE,
            child_count: 0,
            size: node.size,
            mft_record_number: node.mft_record_number,
            file_attributes: node.file_attributes,
            safety: node.safety.packed,
            flags: NodeFlags::from_facts(node.is_dir, node.is_metadata, node.parent_record_valid),
            created_time: node.created_time,
            modified_time: node.modified_time,
            accessed_time: node.accessed_time,
        }
    }

    pub fn is_dir(&self) -> bool {
        self.flags.is_dir()
    }

    pub fn is_metadata(&self) -> bool {
        self.flags.is_metadata()
    }

    pub fn parent_record_valid(&self) -> bool {
        self.flags.parent_record_valid()
    }
}

#[derive(Debug, Clone)]
pub struct FileTree {
    #[allow(dead_code)]
    pub volume_serial_number: u64,
    pub nodes: Vec<FileNodeCompact>,
}

impl FileTree {
    pub fn new(volume_serial_number: u64) -> Self {
        Self {
            volume_serial_number,
            nodes: Vec::new(),
        }
    }

    pub fn with_capacity(volume_serial_number: u64, capacity: usize) -> Self {
        Self {
            volume_serial_number,
            nodes: Vec::with_capacity(capacity),
        }
    }

    pub fn from_legacy_roots(volume_serial_number: u64, roots: &[FileNode]) -> Self {
        let mut tree = Self::with_capacity(volume_serial_number, count_legacy_nodes(roots));
        let mut pending = Vec::new();

        for root in roots {
            let root_id = tree.push_legacy_shallow(root, INVALID_NODE);
            pending.push((root_id, root));
        }

        while let Some((parent_id, legacy)) = pending.pop() {
            if legacy.children.is_empty() {
                continue;
            }

            let first_child = tree.nodes.len() as NodeId;
            let child_count = legacy.children.len() as u32;
            if let Some(parent) = tree.nodes.get_mut(parent_id as usize) {
                parent.first_child = first_child;
                parent.child_count = child_count;
            }

            for child in &legacy.children {
                tree.push_legacy_shallow(child, parent_id);
            }
            for offset in (0..legacy.children.len()).rev() {
                pending.push((first_child + offset as NodeId, &legacy.children[offset]));
            }
        }

        tree
    }

    fn push_legacy_shallow(&mut self, node: &FileNode, parent: NodeId) -> NodeId {
        let id = self.nodes.len() as NodeId;
        self.nodes
            .push(FileNodeCompact::from_legacy_node(node, parent));
        id
    }

    pub fn node(&self, node_id: NodeId) -> Option<&FileNodeCompact> {
        self.nodes.get(node_id as usize)
    }

    pub fn root_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(idx, node)| (node.parent == INVALID_NODE).then_some(idx as NodeId))
    }

    pub fn child_ids(&self, node_id: NodeId) -> ChildIds {
        let Some(node) = self.node(node_id) else {
            return ChildIds::empty();
        };
        if node.first_child == INVALID_NODE || node.child_count == 0 {
            return ChildIds::empty();
        }

        ChildIds {
            next: node.first_child,
            end: node.first_child.saturating_add(node.child_count),
        }
    }

    #[allow(dead_code)]
    pub fn children_of(&self, node_id: NodeId) -> Option<&[FileNodeCompact]> {
        let node = self.node(node_id)?;
        if node.first_child == INVALID_NODE || node.child_count == 0 {
            return Some(&[]);
        }
        let start = node.first_child as usize;
        let end = start.checked_add(node.child_count as usize)?;
        self.nodes.get(start..end)
    }

    pub fn build_path(&self, node_id: NodeId) -> Option<String> {
        let mut names = Vec::new();
        let mut current = node_id;
        let mut guard = 0usize;
        loop {
            let node = self.node(current)?;
            if !node.name.is_empty() {
                names.push(node.name.as_ref());
            }
            if node.parent == INVALID_NODE {
                break;
            }
            current = node.parent;
            guard += 1;
            if guard > self.nodes.len() {
                return None;
            }
        }

        names.reverse();
        Some(names.join("\\"))
    }

    #[allow(dead_code)]
    pub fn iter_dfs(&self, roots: impl IntoIterator<Item = NodeId>) -> DfsIter<'_> {
        let mut stack: Vec<_> = roots.into_iter().collect();
        stack.reverse();
        DfsIter { tree: self, stack }
    }

    pub fn to_legacy_roots(&self) -> Vec<FileNode> {
        self.to_legacy_roots_with_tree_index(0)
    }

    fn to_legacy_roots_with_tree_index(&self, tree_index: u32) -> Vec<FileNode> {
        let paths = self.materialized_paths();
        let mut built: Vec<Option<FileNode>> = vec![None; self.nodes.len()];

        for node_id in (0..self.nodes.len()).rev() {
            let compact = &self.nodes[node_id];
            let children = self
                .child_ids(node_id as NodeId)
                .filter_map(|child_id| built.get_mut(child_id as usize)?.take())
                .collect();
            built[node_id] = Some(FileNode {
                name: compact.name.to_string(),
                path: paths
                    .get(node_id)
                    .cloned()
                    .unwrap_or_else(|| compact.name.to_string()),
                size: compact.size,
                is_dir: compact.is_dir(),
                is_metadata: compact.is_metadata(),
                mft_record_number: compact.mft_record_number,
                file_attributes: compact.file_attributes,
                file_identity: None,
                node_ref: Some(NodeRef {
                    tree_index,
                    node_id: node_id as NodeId,
                }),
                parent_record_valid: compact.parent_record_valid(),
                safety: FileSafetyInfo {
                    packed: compact.safety,
                },
                created_time: compact.created_time,
                modified_time: compact.modified_time,
                accessed_time: compact.accessed_time,
                children,
            });
        }

        self.root_ids()
            .filter_map(|node_id| built.get_mut(node_id as usize)?.take())
            .collect()
    }

    fn materialized_paths(&self) -> Vec<String> {
        let mut paths: Vec<String> = Vec::with_capacity(self.nodes.len());
        for (idx, node) in self.nodes.iter().enumerate() {
            if node.parent != INVALID_NODE
                && (node.parent as usize) < idx
                && let Some(parent_path) = paths.get(node.parent as usize)
            {
                paths.push(join_tree_path(parent_path, &node.name));
                continue;
            }
            paths.push(
                self.build_path(idx as NodeId)
                    .unwrap_or_else(|| node.name.to_string()),
            );
        }
        paths
    }
}

#[derive(Debug, Clone, Default)]
pub struct FileTreeSet {
    pub trees: Vec<FileTree>,
}

impl FileTreeSet {
    pub fn new(trees: Vec<FileTree>) -> Self {
        Self { trees }
    }

    pub fn root_refs(&self) -> Vec<NodeRef> {
        let mut roots = Vec::new();
        for (tree_index, tree) in self.trees.iter().enumerate() {
            roots.extend(tree.root_ids().map(|node_id| NodeRef {
                tree_index: tree_index as u32,
                node_id,
            }));
        }
        roots
    }

    pub fn is_empty(&self) -> bool {
        self.trees.iter().all(|tree| tree.nodes.is_empty())
    }

    pub fn tree(&self, tree_index: u32) -> Option<&FileTree> {
        self.trees.get(tree_index as usize)
    }

    pub fn node(&self, node_ref: NodeRef) -> Option<&FileNodeCompact> {
        self.tree(node_ref.tree_index)?.node(node_ref.node_id)
    }

    pub fn build_path(&self, node_ref: NodeRef) -> Option<String> {
        self.tree(node_ref.tree_index)?.build_path(node_ref.node_id)
    }

    #[allow(dead_code)]
    pub fn parent_ref(&self, node_ref: NodeRef) -> Option<NodeRef> {
        let parent = self.node(node_ref)?.parent;
        (parent != INVALID_NODE).then_some(NodeRef {
            tree_index: node_ref.tree_index,
            node_id: parent,
        })
    }

    pub fn to_legacy_roots(&self) -> Vec<FileNode> {
        self.trees
            .iter()
            .enumerate()
            .flat_map(|(tree_index, tree)| tree.to_legacy_roots_with_tree_index(tree_index as u32))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct ChildIds {
    next: NodeId,
    end: NodeId,
}

impl ChildIds {
    fn empty() -> Self {
        Self { next: 0, end: 0 }
    }
}

impl Iterator for ChildIds {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.end {
            return None;
        }
        let id = self.next;
        self.next = self.next.saturating_add(1);
        Some(id)
    }
}

#[allow(dead_code)]
pub struct DfsIter<'a> {
    tree: &'a FileTree,
    stack: Vec<NodeId>,
}

impl<'a> Iterator for DfsIter<'a> {
    type Item = (NodeId, &'a FileNodeCompact);

    fn next(&mut self) -> Option<Self::Item> {
        let node_id = self.stack.pop()?;
        let node = self.tree.node(node_id)?;
        let child_ids = self.tree.child_ids(node_id).collect::<Vec<_>>();
        self.stack.extend(child_ids.into_iter().rev());
        Some((node_id, node))
    }
}

fn count_legacy_nodes(nodes: &[FileNode]) -> usize {
    let mut count = 0usize;
    let mut stack: Vec<&FileNode> = nodes.iter().collect();
    while let Some(node) = stack.pop() {
        count += 1;
        stack.extend(node.children.iter());
    }
    count
}

#[derive(Debug, Clone)]
pub struct FileNode {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
    pub is_metadata: bool,
    pub mft_record_number: u64,
    pub file_attributes: u32,
    pub file_identity: Option<FileIdentity>,
    pub node_ref: Option<NodeRef>,
    pub parent_record_valid: bool,
    pub safety: FileSafetyInfo,
    pub created_time: u32,
    pub modified_time: u32,
    pub accessed_time: u32,
    pub children: Vec<FileNode>,
}

impl FileNode {
    pub fn synthetic_root(name: String, path: String, size: u64, children: Vec<FileNode>) -> Self {
        let mut node = Self {
            name,
            path,
            size,
            is_dir: true,
            is_metadata: false,
            mft_record_number: u64::MAX,
            file_attributes: crate::file_safety::FILE_ATTRIBUTE_DIRECTORY,
            file_identity: None,
            node_ref: None,
            parent_record_valid: true,
            safety: FileSafetyInfo::default(),
            created_time: 0,
            modified_time: 0,
            accessed_time: 0,
            children,
        };
        node.safety = classify_file_node(&node);
        node
    }
}

struct DriveIndex {
    drive: char,
    volume_serial_number: u64,
    index: FileIndex,
}

#[derive(Debug, Clone)]
struct RequestedPath {
    drive: char,
    relative: String,
    relative_key: String,
}

impl RequestedPath {
    fn parse(raw: &str) -> Result<Self, Error> {
        let trimmed = raw.trim();
        if trimmed.len() < 2 {
            return Err(Error::invalid_path(format!(
                "路径必须是带盘符的绝对路径: {trimmed}"
            )));
        }

        let drive = trimmed
            .chars()
            .next()
            .expect("trimmed path should contain at least one character");
        if !drive.is_ascii_alphabetic() || !trimmed.as_bytes().get(1).is_some_and(|b| *b == b':') {
            return Err(Error::invalid_path(format!(
                "路径必须以盘符开头: {trimmed}"
            )));
        }

        let relative = normalize_requested_relative_path(&trimmed[2..]).ok_or_else(|| {
            Error::invalid_path(format!("路径必须是 Windows 绝对路径: {trimmed}"))
        })?;

        Ok(Self {
            drive: drive.to_ascii_uppercase(),
            relative_key: normalize_requested_path_key(&relative),
            relative,
        })
    }

    fn is_drive_root(&self) -> bool {
        self.relative.is_empty()
    }
}

#[derive(Default)]
struct DrivePathSelection {
    root_requested: bool,
    exact_relative_keys: HashSet<String>,
    exact_nodes: HashMap<String, FileNode>,
    root_nodes: Vec<FileNode>,
}

struct PreparedDrive {
    vol_id: u8,
    drive: char,
    volume: File,
    layout: NtfsLayout,
    device_key: u64,
    mft_size_bytes: u64,
    shared_device_scan_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BootstrapTicket {
    drive: char,
    vol_id: u8,
    mft_size_bytes: u64,
}

impl BootstrapTicket {
    fn new(drive: char, vol_id: u8, mft_size_bytes: u64) -> Self {
        Self {
            drive,
            vol_id,
            mft_size_bytes,
        }
    }
}

struct BootstrapGateState {
    active: bool,
    waiting: Vec<BootstrapTicket>,
}

struct BootstrapGate {
    state: Mutex<BootstrapGateState>,
    ready: Condvar,
}

struct PipelineBarrierState {
    remaining: usize,
}

struct PipelineBarrier {
    state: Mutex<PipelineBarrierState>,
    ready: Condvar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PipelineTicket {
    drive: char,
    vol_id: u8,
    mft_size_bytes: u64,
}

impl PipelineTicket {
    fn new(drive: char, vol_id: u8, mft_size_bytes: u64) -> Self {
        Self {
            drive,
            vol_id,
            mft_size_bytes,
        }
    }
}

struct PipelineGateState {
    active: usize,
    limit: usize,
    waiting: Vec<PipelineTicket>,
}

struct PipelineGate {
    state: Mutex<PipelineGateState>,
    ready: Condvar,
}

impl BootstrapGate {
    fn new(mut waiting: Vec<BootstrapTicket>) -> Self {
        waiting.sort_by(|lhs, rhs| {
            rhs.mft_size_bytes
                .cmp(&lhs.mft_size_bytes)
                .then_with(|| lhs.drive.cmp(&rhs.drive))
                .then_with(|| lhs.vol_id.cmp(&rhs.vol_id))
        });

        Self {
            state: Mutex::new(BootstrapGateState {
                active: false,
                waiting,
            }),
            ready: Condvar::new(),
        }
    }

    fn acquire(self: &Arc<Self>, ticket: BootstrapTicket) -> BootstrapPermit {
        let mut state = self.state.lock().unwrap();
        loop {
            let ready = !state.active && state.waiting.first().copied() == Some(ticket);
            if ready {
                state.waiting.remove(0);
                state.active = true;
                return BootstrapPermit {
                    gate: Arc::clone(self),
                };
            }
            state = self.ready.wait(state).unwrap();
        }
    }
}

impl PipelineBarrier {
    fn new(remaining: usize) -> Self {
        Self {
            state: Mutex::new(PipelineBarrierState { remaining }),
            ready: Condvar::new(),
        }
    }

    fn arrive_and_wait(&self) {
        let mut state = self.state.lock().unwrap();
        debug_assert!(state.remaining > 0);

        state.remaining -= 1;
        if state.remaining == 0 {
            drop(state);
            self.ready.notify_all();
            return;
        }

        while state.remaining > 0 {
            state = self.ready.wait(state).unwrap();
        }
    }
}

impl PipelineGate {
    fn new(mut waiting: Vec<PipelineTicket>, limit: usize) -> Self {
        waiting.sort_by(|lhs, rhs| {
            rhs.mft_size_bytes
                .cmp(&lhs.mft_size_bytes)
                .then_with(|| lhs.drive.cmp(&rhs.drive))
                .then_with(|| lhs.vol_id.cmp(&rhs.vol_id))
        });

        Self {
            state: Mutex::new(PipelineGateState {
                active: 0,
                limit: limit.max(1),
                waiting,
            }),
            ready: Condvar::new(),
        }
    }

    fn acquire(self: &Arc<Self>, ticket: PipelineTicket) -> PipelinePermit {
        let mut state = self.state.lock().unwrap();

        loop {
            let remaining_slots = state.limit.saturating_sub(state.active);
            let ready = remaining_slots > 0
                && state
                    .waiting
                    .iter()
                    .take(remaining_slots)
                    .any(|waiting| *waiting == ticket);

            if ready {
                let ticket_pos = state
                    .waiting
                    .iter()
                    .position(|waiting| *waiting == ticket)
                    .expect("pipeline ticket should exist while waiting");
                state.waiting.remove(ticket_pos);
                state.active += 1;
                return PipelinePermit {
                    gate: Arc::clone(self),
                    planned_pipeline_count: state.limit,
                };
            }

            state = self.ready.wait(state).unwrap();
        }
    }
}

struct BootstrapPermit {
    gate: Arc<BootstrapGate>,
}

struct PipelinePermit {
    gate: Arc<PipelineGate>,
    planned_pipeline_count: usize,
}

impl Drop for BootstrapPermit {
    fn drop(&mut self) {
        let mut state = self.gate.state.lock().unwrap();
        state.active = false;
        drop(state);
        self.gate.ready.notify_all();
    }
}

impl PipelinePermit {
    fn planned_pipeline_count(&self) -> usize {
        self.planned_pipeline_count
    }
}

impl Drop for PipelinePermit {
    fn drop(&mut self) {
        let mut state = self.gate.state.lock().unwrap();
        state.active = state.active.saturating_sub(1);
        drop(state);
        self.gate.ready.notify_all();
    }
}

fn default_pipeline_parallelism_limit(shared_device_scan_count: usize) -> usize {
    if shared_device_scan_count >= 3 {
        2
    } else {
        shared_device_scan_count.max(1)
    }
}

fn needs_pipeline_barrier(shared_device_scan_count: usize, pipeline_limit: usize) -> bool {
    shared_device_scan_count >= 3 || shared_device_scan_count > pipeline_limit
}

fn physical_device_key(physical_device: Option<PhysicalDeviceId>, drive: char) -> u64 {
    physical_device
        .map(|id| id.disk_number as u64)
        .unwrap_or((1u64 << 63) | drive as u64)
}

fn volume_serial_or_fallback(volume_serial_number: u64, drive: char) -> u64 {
    if volume_serial_number == 0 {
        (1u64 << 63) | drive.to_ascii_uppercase() as u64
    } else {
        volume_serial_number
    }
}

pub struct SearchEngine {
    drives: Vec<DriveIndex>,
}

struct SearchEngineBuilder {
    drive_filter: Option<Vec<char>>,
}

struct DriveScanScheduler {
    bootstrap_gates: HashMap<u64, Arc<BootstrapGate>>,
    pipeline_barriers: HashMap<u64, Arc<PipelineBarrier>>,
    pipeline_gates: HashMap<u64, Arc<PipelineGate>>,
}

impl SearchEngineBuilder {
    fn new(drive_filter: Option<Vec<char>>) -> Self {
        Self { drive_filter }
    }

    fn build(self) -> Result<SearchEngine, Error> {
        let drive_letters = self.discover_drives()?;
        let mut prepared_drives = self.prepare_drives(&drive_letters);
        Self::annotate_shared_device_counts(&mut prepared_drives);
        Self::sort_prepared_drives(&mut prepared_drives);

        let scheduler = DriveScanScheduler::from_prepared_drives(&prepared_drives);
        let drives = self.scan_prepared_drives(prepared_drives, &scheduler);
        Ok(SearchEngine { drives })
    }

    fn discover_drives(&self) -> Result<Vec<char>, Error> {
        let mut drive_letters = list_ntfs_drives()?;
        if let Some(filter) = self.drive_filter.as_ref() {
            drive_letters.retain(|drive| {
                let drive = drive.to_ascii_uppercase();
                filter
                    .iter()
                    .any(|requested| requested.to_ascii_uppercase() == drive)
            });
        }
        Ok(drive_letters)
    }

    fn prepare_drives(&self, drive_letters: &[char]) -> Vec<PreparedDrive> {
        let mut prepared_drives = Vec::with_capacity(drive_letters.len());

        for (vol_id, &drive) in drive_letters.iter().enumerate() {
            let drive_str = drive.to_string();
            let Ok((volume_file, layout)) = open_volume_overlapped(&drive_str) else {
                continue;
            };

            let physical_device = physical_device_id(&volume_file).ok();
            let device_key = physical_device_key(physical_device, drive);
            let mft_size_bytes = layout
                .mft_valid_data_length
                .max(u64::from(layout.mft_record_size));

            prepared_drives.push(PreparedDrive {
                vol_id: vol_id as u8,
                drive,
                volume: volume_file,
                layout,
                device_key,
                mft_size_bytes,
                shared_device_scan_count: 1,
            });
        }

        prepared_drives
    }

    fn annotate_shared_device_counts(prepared_drives: &mut [PreparedDrive]) {
        let mut same_device_counts: HashMap<u64, usize> = HashMap::new();
        for prepared in prepared_drives.iter() {
            *same_device_counts.entry(prepared.device_key).or_insert(0) += 1;
        }

        for prepared in prepared_drives {
            prepared.shared_device_scan_count = same_device_counts
                .get(&prepared.device_key)
                .copied()
                .unwrap_or(1);
        }
    }

    fn sort_prepared_drives(prepared_drives: &mut [PreparedDrive]) {
        prepared_drives.sort_by(|lhs, rhs| {
            lhs.device_key
                .cmp(&rhs.device_key)
                .then_with(|| rhs.mft_size_bytes.cmp(&lhs.mft_size_bytes))
                .then_with(|| lhs.drive.cmp(&rhs.drive))
        });
    }

    fn scan_prepared_drives(
        &self,
        prepared_drives: Vec<PreparedDrive>,
        scheduler: &DriveScanScheduler,
    ) -> Vec<DriveIndex> {
        std::thread::scope(|s| {
            let handles: Vec<_> = prepared_drives
                .into_iter()
                .map(|prepared| s.spawn(move || Self::scan_prepared_drive(prepared, scheduler)))
                .collect();

            handles
                .into_iter()
                .filter_map(|h| h.join().ok().flatten())
                .collect()
        })
    }

    fn scan_prepared_drive(
        prepared: PreparedDrive,
        scheduler: &DriveScanScheduler,
    ) -> Option<DriveIndex> {
        let drive = prepared.drive;
        let vol = prepared.volume;
        let layout = prepared.layout;
        let vol_id = prepared.vol_id;
        let device_key = prepared.device_key;
        let mft_size_bytes = prepared.mft_size_bytes;
        let bootstrap_gate = scheduler.bootstrap_gates.get(&device_key).cloned();
        let pipeline_barrier = scheduler.pipeline_barriers.get(&device_key).cloned();
        let pipeline_gate = scheduler.pipeline_gates.get(&device_key).cloned();
        let bootstrap_ticket = BootstrapTicket::new(drive, vol_id, mft_size_bytes);
        let pipeline_ticket = PipelineTicket::new(drive, vol_id, mft_size_bytes);

        let bootstrap_permit = bootstrap_gate
            .as_ref()
            .map(|gate| gate.acquire(bootstrap_ticket));

        let runs = load_mft_runs_for_scan(&vol, &layout).ok()?;
        drop(bootstrap_permit);

        if let Some(barrier) = pipeline_barrier.as_ref() {
            barrier.arrive_and_wait();
        }
        let pipeline_permit = pipeline_gate
            .as_ref()
            .map(|gate| gate.acquire(pipeline_ticket));
        let tuned_shared_device_scan_count = pipeline_permit
            .as_ref()
            .map(|permit| permit.planned_pipeline_count())
            .unwrap_or(1);

        let index = read_all_runs::scan_mft_to_index_from_runs(
            &vol,
            &layout,
            &runs,
            tuned_shared_device_scan_count,
        )
        .ok()?;

        Some(DriveIndex {
            drive,
            volume_serial_number: volume_serial_or_fallback(layout.volume_serial_number, drive),
            index,
        })
    }
}

impl DriveScanScheduler {
    fn from_prepared_drives(prepared_drives: &[PreparedDrive]) -> Self {
        let mut grouped_bootstrap_tickets: HashMap<u64, Vec<BootstrapTicket>> = HashMap::new();
        let mut grouped_pipeline_tickets: HashMap<u64, Vec<PipelineTicket>> = HashMap::new();

        for prepared in prepared_drives {
            if prepared.shared_device_scan_count > 1 {
                grouped_bootstrap_tickets
                    .entry(prepared.device_key)
                    .or_default()
                    .push(BootstrapTicket::new(
                        prepared.drive,
                        prepared.vol_id,
                        prepared.mft_size_bytes,
                    ));
                grouped_pipeline_tickets
                    .entry(prepared.device_key)
                    .or_default()
                    .push(PipelineTicket::new(
                        prepared.drive,
                        prepared.vol_id,
                        prepared.mft_size_bytes,
                    ));
            }
        }

        let mut scheduler = Self {
            bootstrap_gates: HashMap::new(),
            pipeline_barriers: HashMap::new(),
            pipeline_gates: HashMap::new(),
        };

        for (device_key, tickets) in grouped_bootstrap_tickets {
            let same_device_scan_count = tickets.len();
            let pipeline_tickets = grouped_pipeline_tickets
                .remove(&device_key)
                .expect("pipeline tickets should exist for shared device scans");
            let pipeline_limit = default_pipeline_parallelism_limit(same_device_scan_count);

            if needs_pipeline_barrier(same_device_scan_count, pipeline_limit) {
                scheduler
                    .pipeline_barriers
                    .insert(device_key, Arc::new(PipelineBarrier::new(tickets.len())));
            }
            scheduler.pipeline_gates.insert(
                device_key,
                Arc::new(PipelineGate::new(pipeline_tickets, pipeline_limit)),
            );
            scheduler
                .bootstrap_gates
                .insert(device_key, Arc::new(BootstrapGate::new(tickets)));
        }

        scheduler
    }
}

impl SearchEngine {
    #[allow(dead_code)]
    pub fn scan_paths<S: AsRef<str>>(paths: &[S]) -> Result<Vec<FileNode>, Error> {
        let requested_paths = Self::parse_requested_paths(paths)?;
        if requested_paths.is_empty() {
            return Ok(Vec::new());
        }

        let engine =
            SearchEngineBuilder::new(Some(collect_requested_drives(&requested_paths))).build()?;
        Ok(engine.file_tree_for_requested_paths(&requested_paths))
    }

    pub fn scan_paths_trees<S: AsRef<str>>(paths: &[S]) -> Result<FileTreeSet, Error> {
        let requested_paths = Self::parse_requested_paths(paths)?;
        if requested_paths.is_empty() {
            return Ok(FileTreeSet::new(Vec::new()));
        }

        let engine =
            SearchEngineBuilder::new(Some(collect_requested_drives(&requested_paths))).build()?;
        Ok(engine.file_tree_set_for_requested_paths(&requested_paths))
    }

    #[allow(dead_code)]
    pub fn scan_all() -> Result<Vec<FileNode>, Error> {
        let started_at = Instant::now();
        let engine = SearchEngineBuilder::new(None).build()?;
        log_scan_timing("scan_all index build", started_at.elapsed());

        let started_at = Instant::now();
        let trees = engine.file_tree_set();
        log_scan_timing("scan_all compact file_tree_set", started_at.elapsed());

        let started_at = Instant::now();
        let roots = trees.to_legacy_roots();
        log_scan_timing("scan_all legacy view materialization", started_at.elapsed());
        Ok(roots)
    }

    pub fn scan_all_trees() -> Result<FileTreeSet, Error> {
        let started_at = Instant::now();
        let engine = SearchEngineBuilder::new(None).build()?;
        log_scan_timing("scan_all_trees index build", started_at.elapsed());

        let started_at = Instant::now();
        let trees = engine.file_tree_set();
        log_scan_timing("scan_all_trees file_tree_set", started_at.elapsed());
        Ok(trees)
    }

    fn parse_requested_paths<S: AsRef<str>>(paths: &[S]) -> Result<Vec<RequestedPath>, Error> {
        paths
            .iter()
            .map(|path| RequestedPath::parse(path.as_ref()))
            .collect()
    }

    #[allow(dead_code)]
    fn file_tree(&self) -> Vec<FileNode> {
        self.drives
            .par_iter()
            .map(Self::build_file_tree_for_drive)
            .collect::<Vec<_>>()
            .into_iter()
            .flatten()
            .collect()
    }

    fn file_tree_set(&self) -> FileTreeSet {
        FileTreeSet::new(
            self.drives
                .par_iter()
                .map(Self::build_compact_file_tree_for_drive)
                .collect(),
        )
    }

    fn file_tree_for_requested_paths(&self, requested_paths: &[RequestedPath]) -> Vec<FileNode> {
        if requested_paths.is_empty() {
            return Vec::new();
        }

        let mut selections: HashMap<char, DrivePathSelection> = HashMap::new();
        for requested in requested_paths {
            let selection = selections.entry(requested.drive).or_default();
            if requested.is_drive_root() {
                selection.root_requested = true;
            } else {
                selection
                    .exact_relative_keys
                    .insert(requested.relative_key.clone());
            }
        }

        for di in &self.drives {
            let Some(selection) = selections.get_mut(&di.drive) else {
                continue;
            };
            if di.index.parent.is_empty() {
                continue;
            }

            let (child_offsets, children) = build_child_csr(&di.index.parent);
            let metadata_mask = build_metadata_mask(&di.index, &child_offsets, &children);
            let alias_owner = build_directory_alias_owner(&di.index);

            if selection.root_requested {
                selection.root_nodes = Self::build_file_tree_for_drive_with_csr(
                    di,
                    &child_offsets,
                    &children,
                    &metadata_mask,
                );
            }

            if !selection.exact_relative_keys.is_empty() {
                selection.exact_nodes = Self::collect_requested_visible_nodes(
                    di,
                    &selection.exact_relative_keys,
                    &child_offsets,
                    &children,
                    &metadata_mask,
                    &alias_owner,
                );
            }
        }

        let mut result = Vec::new();
        for requested in requested_paths {
            let Some(selection) = selections.get(&requested.drive) else {
                continue;
            };

            if requested.is_drive_root() {
                result.extend(selection.root_nodes.clone());
            } else if let Some(node) = selection.exact_nodes.get(&requested.relative_key) {
                result.push(node.clone());
            }
        }

        result
    }

    fn file_tree_set_for_requested_paths(&self, requested_paths: &[RequestedPath]) -> FileTreeSet {
        let nodes = self.file_tree_for_requested_paths(requested_paths);
        let mut order = Vec::new();
        let mut grouped: HashMap<char, Vec<FileNode>> = HashMap::new();

        for node in nodes {
            let Some(drive) = drive_for_tree_path(&node.path) else {
                continue;
            };
            if !grouped.contains_key(&drive) {
                order.push(drive);
            }
            grouped.entry(drive).or_default().push(node);
        }

        let trees = order
            .into_iter()
            .filter_map(|drive| {
                let roots = grouped.remove(&drive)?;
                let volume_serial_number = self
                    .drives
                    .iter()
                    .find(|di| di.drive.eq_ignore_ascii_case(&drive))
                    .map(|di| di.volume_serial_number)
                    .unwrap_or_else(|| volume_serial_or_fallback(0, drive));
                Some(FileTree::from_legacy_roots(volume_serial_number, &roots))
            })
            .collect();
        FileTreeSet::new(trees)
    }

    #[allow(dead_code)]
    fn build_file_tree_for_drive(di: &DriveIndex) -> Vec<FileNode> {
        let n = di.index.parent.len();
        if n == 0 {
            return Vec::new();
        }

        let (child_offsets, children) = build_child_csr(&di.index.parent);
        let metadata_mask = build_metadata_mask(&di.index, &child_offsets, &children);
        Self::build_file_tree_for_drive_with_csr(di, &child_offsets, &children, &metadata_mask)
    }

    fn build_compact_file_tree_for_drive(di: &DriveIndex) -> FileTree {
        let n = di.index.parent.len();
        if n == 0 {
            return FileTree::new(di.volume_serial_number);
        }

        let (child_offsets, children) = build_child_csr(&di.index.parent);
        let metadata_mask = build_metadata_mask(&di.index, &child_offsets, &children);
        Self::build_compact_file_tree_for_drive_with_csr(
            di,
            &child_offsets,
            &children,
            &metadata_mask,
        )
    }

    fn build_compact_file_tree_for_drive_with_csr(
        di: &DriveIndex,
        child_offsets: &[u32],
        children: &[FileId],
        metadata_mask: &[bool],
    ) -> FileTree {
        let n = di.index.parent.len();
        let visible_roots = di
            .index
            .parent
            .iter()
            .enumerate()
            .filter(|(idx, parent_id)| {
                let parent_idx = **parent_id as usize;
                (parent_idx == *idx || parent_idx >= n)
                    && !metadata_mask.get(*idx).copied().unwrap_or(false)
            })
            .count();
        let mut tree = FileTree::with_capacity(di.volume_serial_number, visible_roots);
        let mut pending = Vec::new();

        for (idx, &parent_id) in di.index.parent.iter().enumerate() {
            let parent_idx = parent_id as usize;
            if parent_idx == idx || parent_idx >= n {
                if metadata_mask.get(idx).copied().unwrap_or(false) {
                    continue;
                }
                let rec = di.index.record(idx as FileId);
                let path = root_tree_path(di.drive, rec.name());
                let node_id = push_compact_record(
                    &mut tree,
                    di,
                    idx as FileId,
                    INVALID_NODE,
                    &path,
                    metadata_mask,
                );
                pending.push((node_id, idx as FileId, path));
            }
        }

        while let Some((parent_node_id, file_id, path)) = pending.pop() {
            let idx = file_id as usize;
            let start = child_offsets[idx] as usize;
            let end = child_offsets[idx + 1] as usize;
            let first_child = tree.nodes.len() as NodeId;
            let mut child_count = 0u32;
            let mut child_work = Vec::new();

            for &child_id in &children[start..end] {
                if metadata_mask
                    .get(child_id as usize)
                    .copied()
                    .unwrap_or(false)
                {
                    continue;
                }

                let child_rec = di.index.record(child_id);
                let child_path = join_tree_path(&path, child_rec.name());
                let child_node_id = push_compact_record(
                    &mut tree,
                    di,
                    child_id,
                    parent_node_id,
                    &child_path,
                    metadata_mask,
                );
                child_count = child_count.saturating_add(1);
                child_work.push((child_node_id, child_id, child_path));
            }

            if child_count > 0 {
                if let Some(parent) = tree.nodes.get_mut(parent_node_id as usize) {
                    parent.first_child = first_child;
                    parent.child_count = child_count;
                }
                pending.extend(child_work.into_iter().rev());
            }
        }

        tree
    }

    fn build_file_tree_for_drive_with_csr(
        di: &DriveIndex,
        child_offsets: &[u32],
        children: &[FileId],
        metadata_mask: &[bool],
    ) -> Vec<FileNode> {
        let n = di.index.parent.len();
        let mut roots = Vec::new();

        for (idx, &parent_id) in di.index.parent.iter().enumerate() {
            let parent_idx = parent_id as usize;
            if parent_idx == idx || parent_idx >= n {
                if metadata_mask.get(idx).copied().unwrap_or(false) {
                    continue;
                }
                roots.push(Self::build_file_node(
                    di,
                    idx as FileId,
                    "",
                    child_offsets,
                    children,
                    metadata_mask,
                ));
            }
        }

        roots
    }

    fn build_file_node(
        di: &DriveIndex,
        file_id: FileId,
        parent_path: &str,
        child_offsets: &[u32],
        children: &[FileId],
        metadata_mask: &[bool],
    ) -> FileNode {
        let rec = di.index.record(file_id);
        let name = rec.name();
        let path = if parent_path.is_empty() {
            root_tree_path(di.drive, name)
        } else {
            join_tree_path(parent_path, name)
        };

        Self::build_file_node_with_path(di, file_id, path, child_offsets, children, metadata_mask)
    }

    fn build_file_node_with_path(
        di: &DriveIndex,
        file_id: FileId,
        path: String,
        child_offsets: &[u32],
        children: &[FileId],
        metadata_mask: &[bool],
    ) -> FileNode {
        let rec = di.index.record(file_id);

        let idx = file_id as usize;
        let start = child_offsets[idx] as usize;
        let end = child_offsets[idx + 1] as usize;
        let mut child_nodes = Vec::with_capacity(end.saturating_sub(start));
        for &child_id in &children[start..end] {
            if metadata_mask
                .get(child_id as usize)
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            let child_rec = di.index.record(child_id);
            let child_path = join_tree_path(&path, child_rec.name());
            child_nodes.push(Self::build_file_node_with_path(
                di,
                child_id,
                child_path,
                child_offsets,
                children,
                metadata_mask,
            ));
        }

        let mut node = FileNode {
            name: file_node_display_name(di.drive, rec.name(), &path),
            path,
            size: rec.display_size(),
            is_dir: rec.is_dir(),
            is_metadata: metadata_mask.get(idx).copied().unwrap_or(false),
            mft_record_number: rec.mft_record_number(),
            file_attributes: rec.file_attributes(),
            file_identity: None,
            node_ref: None,
            parent_record_valid: rec.parent_record_valid(),
            safety: FileSafetyInfo::default(),
            created_time: rec.created(),
            modified_time: rec.modified(),
            accessed_time: rec.accessed(),
            children: child_nodes,
        };
        node.safety = classify_file_node(&node);
        node
    }

    fn collect_requested_visible_nodes(
        di: &DriveIndex,
        requested_relative_keys: &HashSet<String>,
        child_offsets: &[u32],
        children: &[FileId],
        metadata_mask: &[bool],
        alias_owner: &[FileId],
    ) -> HashMap<String, FileNode> {
        let mut path_cache = PathCache::new(8192);
        let mut matched_nodes = HashMap::with_capacity(requested_relative_keys.len());

        for file_id in 0..di.index.file_count {
            let is_metadata = metadata_mask
                .get(file_id as usize)
                .copied()
                .unwrap_or(false);
            if is_metadata {
                continue;
            }

            let paths = di.index.resolve_all_paths(file_id, &mut path_cache);
            for path in paths.iter() {
                if path.is_empty() {
                    continue;
                }

                let path_key = normalize_requested_path_key(path.as_ref());
                if !requested_relative_keys.contains(&path_key)
                    || matched_nodes.contains_key(&path_key)
                {
                    continue;
                }

                let owner_file_id = alias_owner
                    .get(file_id as usize)
                    .copied()
                    .unwrap_or(file_id);
                let node = Self::build_file_node_with_visible_path(
                    di,
                    file_id,
                    owner_file_id,
                    absolute_tree_path(di.drive, path),
                    child_offsets,
                    children,
                    metadata_mask,
                    alias_owner,
                );
                matched_nodes.insert(path_key, node);

                if matched_nodes.len() == requested_relative_keys.len() {
                    return matched_nodes;
                }
            }
        }

        matched_nodes
    }

    fn build_file_node_with_visible_path(
        di: &DriveIndex,
        file_id: FileId,
        owner_file_id: FileId,
        path: String,
        child_offsets: &[u32],
        children: &[FileId],
        metadata_mask: &[bool],
        alias_owner: &[FileId],
    ) -> FileNode {
        let rec = di.index.record(file_id);
        let owner_idx = owner_file_id as usize;
        let start = child_offsets.get(owner_idx).copied().unwrap_or_default() as usize;
        let end = child_offsets
            .get(owner_idx + 1)
            .copied()
            .unwrap_or(start as u32) as usize;

        let mut child_nodes = Vec::with_capacity(end.saturating_sub(start));
        for &child_id in &children[start..end] {
            if metadata_mask
                .get(child_id as usize)
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            let child_rec = di.index.record(child_id);
            let child_path = join_tree_path(&path, child_rec.name());
            let child_owner_id = alias_owner
                .get(child_id as usize)
                .copied()
                .unwrap_or(child_id);
            child_nodes.push(Self::build_file_node_with_visible_path(
                di,
                child_id,
                child_owner_id,
                child_path,
                child_offsets,
                children,
                metadata_mask,
                alias_owner,
            ));
        }

        let mut node = FileNode {
            name: visible_leaf_name(&path).to_string(),
            path,
            size: rec.display_size(),
            is_dir: rec.is_dir(),
            is_metadata: metadata_mask
                .get(file_id as usize)
                .copied()
                .unwrap_or(false),
            mft_record_number: rec.mft_record_number(),
            file_attributes: rec.file_attributes(),
            file_identity: None,
            node_ref: None,
            parent_record_valid: rec.parent_record_valid(),
            safety: FileSafetyInfo::default(),
            created_time: rec.created(),
            modified_time: rec.modified(),
            accessed_time: rec.accessed(),
            children: child_nodes,
        };
        node.safety = classify_file_node(&node);
        node
    }
}

fn normalize_requested_relative_path(raw_suffix: &str) -> Option<String> {
    let normalized = raw_suffix.replace('/', "\\");
    if normalized.is_empty() {
        return Some(String::new());
    }
    if !normalized.starts_with('\\') {
        return None;
    }

    let mut parts = Vec::new();
    for part in normalized.split('\\') {
        if part.is_empty() {
            continue;
        }
        if matches!(part, "." | "..") {
            return None;
        }
        parts.push(part);
    }

    Some(parts.join("\\"))
}

fn normalize_requested_path_key(path: &str) -> String {
    path.to_ascii_lowercase()
}

fn visible_leaf_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn drive_for_tree_path(path: &str) -> Option<char> {
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some(bytes[0].to_ascii_uppercase() as char)
    } else {
        None
    }
}

fn drive_root_label(drive: char) -> String {
    format!("{}:", drive.to_ascii_uppercase())
}

fn absolute_tree_path(drive: char, relative_path: &str) -> String {
    let drive_root = drive_root_label(drive);
    let relative_path = relative_path.trim_matches('\\');
    if relative_path.is_empty() {
        drive_root
    } else {
        join_tree_path(&drive_root, relative_path)
    }
}

fn is_volume_root_name(name: &str) -> bool {
    name.is_empty() || name == "."
}

fn root_tree_path(drive: char, name: &str) -> String {
    if is_volume_root_name(name) {
        drive_root_label(drive)
    } else {
        name.to_string()
    }
}

fn file_node_display_name(drive: char, name: &str, path: &str) -> String {
    if is_volume_root_name(name) && path.eq_ignore_ascii_case(&drive_root_label(drive)) {
        drive_root_label(drive)
    } else {
        name.to_string()
    }
}

fn join_tree_path(parent_path: &str, name: &str) -> String {
    if parent_path.is_empty() {
        name.to_string()
    } else {
        let mut path = String::with_capacity(parent_path.len() + 1 + name.len());
        path.push_str(parent_path);
        path.push('\\');
        path.push_str(name);
        path
    }
}

fn push_compact_record(
    tree: &mut FileTree,
    di: &DriveIndex,
    file_id: FileId,
    parent: NodeId,
    path: &str,
    metadata_mask: &[bool],
) -> NodeId {
    let rec = di.index.record(file_id);
    let is_metadata = metadata_mask
        .get(file_id as usize)
        .copied()
        .unwrap_or(false);
    let safety = classify_file_facts(FileSafetyFacts {
        path,
        file_attributes: rec.file_attributes(),
        is_metadata,
        mft_record_number: rec.mft_record_number(),
        parent_record_valid: rec.parent_record_valid(),
    });
    let node_id = tree.nodes.len() as NodeId;
    tree.nodes.push(FileNodeCompact {
        name: file_node_display_name(di.drive, rec.name(), path).into_boxed_str(),
        parent,
        first_child: INVALID_NODE,
        child_count: 0,
        size: rec.display_size(),
        mft_record_number: rec.mft_record_number(),
        file_attributes: rec.file_attributes(),
        safety: safety.packed,
        flags: NodeFlags::from_facts(rec.is_dir(), is_metadata, rec.parent_record_valid()),
        created_time: rec.created(),
        modified_time: rec.modified(),
        accessed_time: rec.accessed(),
    });
    node_id
}

fn collect_requested_drives(requested_paths: &[RequestedPath]) -> Vec<char> {
    let mut seen = HashSet::new();
    let mut drives = Vec::new();

    for requested in requested_paths {
        if seen.insert(requested.drive) {
            drives.push(requested.drive);
        }
    }

    drives
}

fn build_child_csr(parent: &[FileId]) -> (Vec<u32>, Vec<FileId>) {
    let n = parent.len();
    let mut degree = vec![0u32; n];
    for (idx, &parent_id) in parent.iter().enumerate() {
        let parent_idx = parent_id as usize;
        if parent_idx < n && parent_idx != idx {
            degree[parent_idx] = degree[parent_idx].saturating_add(1);
        }
    }

    let mut offsets = Vec::with_capacity(n + 1);
    let mut running = 0u32;
    for &count in &degree {
        offsets.push(running);
        running = running.saturating_add(count);
    }
    offsets.push(running);

    degree.iter_mut().for_each(|count| *count = 0);
    let mut children = vec![0u32; running as usize];
    for (idx, &parent_id) in parent.iter().enumerate() {
        let parent_idx = parent_id as usize;
        if parent_idx < n && parent_idx != idx {
            let slot = offsets[parent_idx] as usize + degree[parent_idx] as usize;
            children[slot] = idx as FileId;
            degree[parent_idx] = degree[parent_idx].saturating_add(1);
        }
    }

    (offsets, children)
}

fn build_directory_alias_owner(index: &FileIndex) -> Vec<FileId> {
    let n = index.parent.len();
    let mut owner: Vec<FileId> = (0..n as FileId).collect();

    for representative_id in 0..n {
        let Some(&start) = index.dir_alias_offsets.get(representative_id) else {
            continue;
        };
        let Some(&end) = index.dir_alias_offsets.get(representative_id + 1) else {
            continue;
        };

        for &alias_id in &index.dir_aliases[start as usize..end as usize] {
            if let Some(slot) = owner.get_mut(alias_id as usize) {
                *slot = representative_id as FileId;
            }
        }
    }

    owner
}

fn build_metadata_mask(index: &FileIndex, child_offsets: &[u32], children: &[FileId]) -> Vec<bool> {
    let n = index.parent.len();
    let mut metadata_mask = vec![false; n];
    let mut queue = Vec::new();

    for (idx, &parent_id) in index.parent.iter().enumerate() {
        let parent_idx = parent_id as usize;
        if parent_idx >= n || parent_idx == idx {
            continue;
        }

        if index.parent[parent_idx] as usize == parent_idx {
            let name = index.names.get(index.name_ids[idx]);
            if is_ntfs_metadata_root_name(name) {
                metadata_mask[idx] = true;
                queue.push(idx as FileId);
            }
        }
    }

    let mut head = 0usize;
    while head < queue.len() {
        let node = queue[head] as usize;
        head += 1;

        let start = child_offsets[node] as usize;
        let end = child_offsets[node + 1] as usize;
        for &child_id in &children[start..end] {
            let child_idx = child_id as usize;
            if !metadata_mask[child_idx] {
                metadata_mask[child_idx] = true;
                queue.push(child_id);
            }
        }
    }

    metadata_mask
}

fn is_ntfs_metadata_root_name(name: &str) -> bool {
    matches!(
        name,
        "$MFT"
            | "$MFTMirr"
            | "$LogFile"
            | "$Volume"
            | "$AttrDef"
            | "$Bitmap"
            | "$Boot"
            | "$BadClus"
            | "$Secure"
            | "$UpCase"
            | "$Extend"
    )
}

fn log_scan_timing(label: &str, elapsed: Duration) {
    eprintln!(
        "[DiskSight scan] {label}: {:.3} ms",
        elapsed.as_secs_f64() * 1000.0
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntfs::file_index::FileIndex;
    use crate::ntfs::parse_record::record::MftRecord;
    use std::sync::Arc;

    #[test]
    fn compact_file_tree_builds_paths_and_contiguous_child_ranges() {
        let roots = vec![FileNode::synthetic_root(
            "C:".to_string(),
            "C:".to_string(),
            30,
            vec![
                FileNode::synthetic_root(
                    "docs".to_string(),
                    r"C:\docs".to_string(),
                    20,
                    vec![test_file_node("notes.txt", r"C:\docs\notes.txt", 20)],
                ),
                test_file_node("photo.jpg", r"C:\photo.jpg", 10),
            ],
        )];

        let tree = FileTree::from_legacy_roots(42, &roots);
        let root = tree.root_ids().next().expect("root should exist");
        let child_ids = tree.child_ids(root).collect::<Vec<_>>();

        assert_eq!(INVALID_NODE, u32::MAX);
        assert_eq!(tree.volume_serial_number, 42);
        assert_eq!(tree.nodes[root as usize].first_child, 1);
        assert_eq!(child_ids, vec![1, 2]);
        assert_eq!(
            tree.children_of(root)
                .unwrap()
                .iter()
                .map(|node| node.name.as_ref())
                .collect::<Vec<_>>(),
            vec!["docs", "photo.jpg"]
        );
        assert_eq!(tree.build_path(3).as_deref(), Some(r"C:\docs\notes.txt"));

        let file = tree.node(2).expect("file node should exist");
        assert!(!file.is_dir());
        assert!(!file.is_metadata());
        assert!(file.parent_record_valid());
        assert_eq!(file.size, 10);
        assert_eq!(file.mft_record_number, u64::MAX);
        assert_eq!(file.file_attributes, 0);
        assert_eq!(file.safety.class(), crate::file_safety::SafetyClass::Normal);
        assert_eq!(file.created_time, 0);
        assert_eq!(file.modified_time, 0);
        assert_eq!(file.accessed_time, 0);

        let legacy = tree.to_legacy_roots();
        assert_eq!(legacy[0].children[0].children[0].path, r"C:\docs\notes.txt");
    }

    #[test]
    fn compact_file_tree_iterates_depth_first_without_recursion() {
        let roots = vec![FileNode::synthetic_root(
            "root".to_string(),
            "root".to_string(),
            3,
            vec![
                FileNode::synthetic_root(
                    "a".to_string(),
                    "root\\a".to_string(),
                    2,
                    vec![test_file_node("leaf.txt", "root\\a\\leaf.txt", 1)],
                ),
                test_file_node("b.txt", "root\\b.txt", 1),
            ],
        )];
        let tree = FileTree::from_legacy_roots(7, &roots);
        let names = tree
            .iter_dfs(tree.root_ids())
            .map(|(_, node)| node.name.as_ref())
            .collect::<Vec<_>>();

        assert_eq!(names, vec!["root", "a", "leaf.txt", "b.txt"]);
    }

    #[test]
    fn file_tree_set_exposes_cross_tree_root_refs() {
        let empty = FileTree::new(0);
        assert!(empty.nodes.is_empty());

        let roots = vec![test_file_node("one.txt", r"C:\one.txt", 1)];
        let tree = FileTree::from_legacy_roots(1, &roots);
        let set = FileTreeSet::new(vec![tree]);

        assert_eq!(
            set.root_refs(),
            vec![NodeRef {
                tree_index: 0,
                node_id: 0,
            }]
        );
    }

    #[test]
    fn node_flags_pack_directory_metadata_and_parent_valid_bits() {
        let flags = NodeFlags::from_facts(true, true, false);

        assert_eq!(flags.bits(), NodeFlags::IS_DIR | NodeFlags::IS_METADATA);
        assert!(flags.is_dir());
        assert!(flags.is_metadata());
        assert!(!flags.parent_record_valid());
        assert_eq!(std::mem::size_of::<NodeFlags>(), 2);
        assert!(
            std::mem::size_of::<FileNodeCompact>() <= 80,
            "FileNodeCompact should remain compact for million-node scans"
        );
    }

    #[test]
    fn zero_volume_serial_uses_drive_scoped_fallback() {
        assert_eq!(volume_serial_or_fallback(123, 'c'), 123);
        assert_eq!(volume_serial_or_fallback(0, 'c'), (1u64 << 63) | 'C' as u64);
    }

    #[test]
    fn file_tree_merges_drive_roots_and_excludes_metadata_by_default() {
        let engine = SearchEngine {
            drives: vec![DriveIndex {
                drive: 'C',
                volume_serial_number: 0xC0FFEE,
                index: FileIndex::from_mft_records(vec![
                    dir_record(1, 1, "root"),
                    dir_record(2, 1, "docs"),
                    file_record(3, 2, "note.txt"),
                    dir_record(4, 1, "$MFT"),
                    file_record(5, 4, "$BITMAP"),
                ]),
            }],
        };

        let tree = engine.file_tree();

        assert_eq!(tree.len(), 1);
        let root = &tree[0];
        assert_eq!(root.name, "root");
        assert_eq!(root.path, "root");
        assert_eq!(root.children.len(), 1);
        assert_eq!(root.children[0].path, "root\\docs");
    }

    #[test]
    fn compact_file_tree_for_drive_uses_volume_serial_and_excludes_metadata() {
        let engine = SearchEngine {
            drives: vec![DriveIndex {
                drive: 'C',
                volume_serial_number: 0xC0FFEE,
                index: FileIndex::from_mft_records(vec![
                    dir_record(5, 5, "."),
                    dir_record(6, 5, "Users"),
                    file_record(7, 6, "me.txt"),
                    dir_record(8, 5, "$MFT"),
                    file_record(9, 8, "$BITMAP"),
                ]),
            }],
        };

        let set = engine.file_tree_set();
        let tree = &set.trees[0];
        let root = set.root_refs()[0].node_id;

        assert_eq!(tree.volume_serial_number, 0xC0FFEE);
        assert_eq!(tree.build_path(root).as_deref(), Some("C:"));
        assert_eq!(
            tree.iter_dfs([root])
                .map(|(_, node)| node.name.as_ref())
                .collect::<Vec<_>>(),
            vec!["C:", "Users", "me.txt"]
        );
        assert_eq!(tree.child_ids(root).collect::<Vec<_>>(), vec![1]);
        assert_eq!(tree.node(1).unwrap().parent, root);
    }

    #[test]
    fn compact_scan_entrypoint_is_available_without_invoking_disk_io() {
        fn scan_paths_for_str(paths: &[&str]) -> Result<FileTreeSet, Error> {
            SearchEngine::scan_paths_trees(paths)
        }

        let _scan_all: fn() -> Result<FileTreeSet, Error> = SearchEngine::scan_all_trees;
        let _scan_paths: fn(&[&str]) -> Result<FileTreeSet, Error> = scan_paths_for_str;
    }

    #[test]
    fn file_tree_for_paths_matches_directory_alias_paths() {
        let engine = SearchEngine {
            drives: vec![DriveIndex {
                drive: 'G',
                volume_serial_number: 0x600D,
                index: FileIndex::from_mft_records(vec![
                    dir_record(1, 1, ""),
                    dir_record(2, 1, "Games"),
                    dir_record(2, 1, "TapTap"),
                    file_record(3, 2, "game.exe"),
                ]),
            }],
        };
        let requested = SearchEngine::parse_requested_paths(&["G:\\TapTap"]).unwrap();

        let nodes = engine.file_tree_for_requested_paths(&requested);

        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].path, r"G:\TapTap");
        assert_eq!(nodes[0].children[0].path, r"G:\TapTap\game.exe");
    }

    #[test]
    fn compact_file_tree_for_paths_keeps_visible_alias_path() {
        let engine = SearchEngine {
            drives: vec![DriveIndex {
                drive: 'G',
                volume_serial_number: 0x600D,
                index: FileIndex::from_mft_records(vec![
                    dir_record(1, 1, ""),
                    dir_record(2, 1, "Games"),
                    dir_record(2, 1, "TapTap"),
                    file_record(3, 2, "game.exe"),
                ]),
            }],
        };
        let requested = SearchEngine::parse_requested_paths(&["G:\\TapTap"]).unwrap();

        let set = engine.file_tree_set_for_requested_paths(&requested);
        let tree = &set.trees[0];
        let root = set.root_refs()[0].node_id;

        assert_eq!(tree.volume_serial_number, 0x600D);
        assert_eq!(tree.build_path(root).as_deref(), Some(r"G:\TapTap"));
        assert_eq!(tree.build_path(1).as_deref(), Some(r"G:\TapTap\game.exe"));
    }

    #[test]
    fn file_tree_for_paths_labels_ntfs_drive_root() {
        let engine = SearchEngine {
            drives: vec![DriveIndex {
                drive: 'C',
                volume_serial_number: 0xC0FFEE,
                index: FileIndex::from_mft_records(vec![
                    dir_record(5, 5, "."),
                    dir_record(6, 5, "Users"),
                    file_record(7, 6, "me.txt"),
                ]),
            }],
        };
        let requested = SearchEngine::parse_requested_paths(&["C:\\"]).unwrap();

        let nodes = engine.file_tree_for_requested_paths(&requested);

        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name, "C:");
        assert_eq!(nodes[0].path, "C:");
        assert_eq!(
            nodes[0].safety.class(),
            crate::file_safety::SafetyClass::Normal
        );
        assert!(nodes[0].safety.operation_policy().can_reveal_in_explorer);
        assert_eq!(nodes[0].children[0].path, r"C:\Users");
    }

    #[test]
    fn default_pipeline_parallelism_caps_three_same_disk_scans_to_two() {
        assert_eq!(default_pipeline_parallelism_limit(1), 1);
        assert_eq!(default_pipeline_parallelism_limit(2), 2);
        assert_eq!(default_pipeline_parallelism_limit(3), 2);
        assert_eq!(default_pipeline_parallelism_limit(4), 2);
    }

    #[test]
    fn pipeline_barrier_keeps_three_same_disk_bootstraps_together() {
        assert!(!needs_pipeline_barrier(1, 1));
        assert!(!needs_pipeline_barrier(2, 2));
        assert!(needs_pipeline_barrier(2, 1));
        assert!(needs_pipeline_barrier(3, 3));
        assert!(needs_pipeline_barrier(3, 2));
        assert!(needs_pipeline_barrier(4, 2));
        assert!(needs_pipeline_barrier(4, 4));
    }

    #[test]
    fn pipeline_gate_orders_first_two_by_mft_size() {
        let large = PipelineTicket::new('C', 0, 300);
        let medium = PipelineTicket::new('D', 1, 200);
        let small = PipelineTicket::new('E', 2, 100);
        let gate = Arc::new(PipelineGate::new(vec![small, large, medium], 2));
        let second = gate.acquire(medium);
        let first = gate.acquire(large);

        assert_eq!(second.planned_pipeline_count(), 2);
        assert_eq!(first.planned_pipeline_count(), 2);
    }

    fn dir_record(mft_id: u64, parent_mft_id: u64, name: &str) -> MftRecord {
        MftRecord {
            mft_id,
            is_extension: false,
            parent_mft_id,
            name: name.into(),
            is_dir: true,
            file_attributes: crate::file_safety::FILE_ATTRIBUTE_DIRECTORY,
            size: 0,
            created: 0,
            modified: 0,
            accessed: 0,
        }
    }

    fn file_record(mft_id: u64, parent_mft_id: u64, name: &str) -> MftRecord {
        MftRecord {
            mft_id,
            is_extension: false,
            parent_mft_id,
            name: name.into(),
            is_dir: false,
            file_attributes: 0,
            size: 123,
            created: 0,
            modified: 0,
            accessed: 0,
        }
    }

    fn test_file_node(name: &str, path: &str, size: u64) -> FileNode {
        let mut node =
            FileNode::synthetic_root(name.to_string(), path.to_string(), size, Vec::new());
        node.is_dir = false;
        node.file_attributes = 0;
        node.safety = classify_file_node(&node);
        node
    }
}
