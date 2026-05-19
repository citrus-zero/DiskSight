//! Minimal transient index used only to build renderable `FileNode` trees.

mod path_cache;
mod string_pool;

pub(crate) use path_cache::PathCache;
pub(crate) use string_pool::StringPool;

use crate::ntfs::file_entry::{FileId, NameId};
use crate::ntfs::parse_record::record::MftRecord;
use std::collections::HashMap;
use std::sync::Arc;

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0000_0010;

pub(crate) struct FileIndex {
    pub(crate) parent: Vec<FileId>,
    pub(crate) parent_valid: Vec<bool>,
    pub(crate) name_ids: Vec<NameId>,
    pub(crate) is_dir: Vec<bool>,
    pub(crate) mft_ids: Vec<u64>,
    pub(crate) dir_alias_offsets: Vec<u32>,
    pub(crate) dir_aliases: Vec<FileId>,
    pub(crate) file_count: u32,
    root_file_id: Option<FileId>,
    volume_root_display_size: Option<u64>,
    modified: Vec<u32>,
    created: Vec<u32>,
    accessed: Vec<u32>,
    sizes: Vec<u64>,
    file_attributes: Vec<u32>,
    dir_sizes: Vec<u64>,
    pub(crate) names: StringPool,
}

pub(crate) struct FileIndexBuilder {
    mft_ids: Vec<u64>,
    parent_mft_ids: Vec<u64>,
    name_ids: Vec<NameId>,
    is_dir: Vec<bool>,
    file_attributes: Vec<u32>,
    modified: Vec<u32>,
    created: Vec<u32>,
    accessed: Vec<u32>,
    sizes: Vec<u64>,
    extension_sizes: HashMap<u64, u64>,
    names: StringPool,
}

fn filetime_to_unix(ft: u64) -> u32 {
    const EPOCH_DIFF: u64 = 116_444_736_000_000_000;
    const TICKS_PER_SEC: u64 = 10_000_000;
    if ft <= EPOCH_DIFF {
        return 0;
    }
    let secs = (ft - EPOCH_DIFF) / TICKS_PER_SEC;
    if secs > u32::MAX as u64 {
        0
    } else {
        secs as u32
    }
}

impl FileIndexBuilder {
    pub(crate) fn with_capacity(estimated_records: usize) -> Self {
        Self {
            mft_ids: Vec::with_capacity(estimated_records),
            parent_mft_ids: Vec::with_capacity(estimated_records),
            name_ids: Vec::with_capacity(estimated_records),
            is_dir: Vec::with_capacity(estimated_records),
            file_attributes: Vec::with_capacity(estimated_records),
            modified: Vec::with_capacity(estimated_records),
            created: Vec::with_capacity(estimated_records),
            accessed: Vec::with_capacity(estimated_records),
            sizes: Vec::with_capacity(estimated_records),
            extension_sizes: HashMap::new(),
            names: StringPool::with_capacity(estimated_records, 12),
        }
    }

    pub(crate) fn push_record(&mut self, rec: MftRecord) {
        if rec.is_extension {
            let entry = self.extension_sizes.entry(rec.mft_id).or_insert(0);
            *entry = entry.saturating_add(rec.size);
            return;
        }

        self.mft_ids.push(rec.mft_id);
        self.parent_mft_ids.push(rec.parent_mft_id);
        self.name_ids.push(self.names.insert(&rec.name));

        self.is_dir.push(rec.is_dir);
        let mut attrs = rec.file_attributes;
        if rec.is_dir {
            attrs |= FILE_ATTRIBUTE_DIRECTORY;
        }
        self.file_attributes.push(attrs);
        self.modified.push(filetime_to_unix(rec.modified));
        self.created.push(filetime_to_unix(rec.created));
        self.accessed.push(filetime_to_unix(rec.accessed));
        self.sizes.push(rec.size);
    }

    pub(crate) fn extend_records<I>(&mut self, records: I)
    where
        I: IntoIterator<Item = MftRecord>,
    {
        for record in records {
            self.push_record(record);
        }
    }

    pub(crate) fn finish(mut self) -> FileIndex {
        let n = self.name_ids.len();

        if !self.extension_sizes.is_empty() {
            for (idx, &mft_id) in self.mft_ids.iter().enumerate() {
                if let Some(extra_size) = self.extension_sizes.get(&mft_id) {
                    self.sizes[idx] = self.sizes[idx].max(*extra_size);
                }
            }
        }

        let max_mft_id = self.mft_ids.iter().copied().max().unwrap_or(0) as usize;
        let mut mft_to_file: Vec<FileId> = vec![u32::MAX; max_mft_id.saturating_add(1)];

        for (i, &mft_id) in self.mft_ids.iter().enumerate() {
            let idx = mft_id as usize;
            let file_id = i as FileId;
            let rec_is_dir = self.is_dir[i];

            if mft_to_file[idx] == u32::MAX {
                mft_to_file[idx] = file_id;
                continue;
            }

            let existing_id = mft_to_file[idx];
            let existing_is_dir = self.is_dir[existing_id as usize];
            if rec_is_dir && !existing_is_dir {
                mft_to_file[idx] = file_id;
            }
        }

        let mut dir_alias_degree = vec![0u32; n];
        for (i, &mft_id) in self.mft_ids.iter().enumerate() {
            if !self.is_dir[i] {
                continue;
            }
            let rep = mft_to_file[mft_id as usize];
            if rep != u32::MAX {
                dir_alias_degree[rep as usize] += 1;
            }
        }

        let mut dir_alias_offsets = vec![0u32; n + 1];
        let mut running = 0u32;
        for (idx, degree) in dir_alias_degree.iter().enumerate() {
            dir_alias_offsets[idx] = running;
            running = running.saturating_add(*degree);
        }
        dir_alias_offsets[n] = running;

        let mut dir_aliases = vec![0u32; running as usize];
        let mut dir_alias_cursor = dir_alias_degree;
        dir_alias_cursor.copy_from_slice(&dir_alias_offsets[..n]);
        for (i, &mft_id) in self.mft_ids.iter().enumerate() {
            if !self.is_dir[i] {
                continue;
            }
            let rep = mft_to_file[mft_id as usize] as usize;
            let slot = dir_alias_cursor[rep] as usize;
            dir_aliases[slot] = i as FileId;
            dir_alias_cursor[rep] += 1;
        }

        let mut parent = Vec::with_capacity(n);
        let mut parent_valid = Vec::with_capacity(n);
        for (i, &parent_mft_id) in self.parent_mft_ids.iter().enumerate() {
            let file_id = i as FileId;
            let (parent_file_id, valid_parent) = {
                let pid = parent_mft_id as usize;
                if pid < mft_to_file.len() {
                    let fid = mft_to_file[pid];
                    if fid != u32::MAX {
                        (fid, true)
                    } else {
                        (file_id, false)
                    }
                } else {
                    (file_id, false)
                }
            };
            parent.push(parent_file_id);
            parent_valid.push(valid_parent);
        }

        let mut depths = vec![0u8; n];
        compute_depths(&parent, &mut depths);
        let dir_sizes = compute_dir_sizes(
            &parent,
            &self.is_dir,
            &depths,
            &self.mft_ids,
            &mft_to_file,
            &self.name_ids,
            &self.names,
            &self.sizes,
        );

        let root_file_id = mft_to_file
            .get(5)
            .copied()
            .filter(|&id| id != u32::MAX && self.is_dir[id as usize]);

        let mut index = FileIndex {
            parent,
            parent_valid,
            name_ids: self.name_ids,
            is_dir: self.is_dir,
            mft_ids: self.mft_ids,
            dir_alias_offsets,
            dir_aliases,
            file_count: n as u32,
            root_file_id,
            volume_root_display_size: None,
            modified: self.modified,
            created: self.created,
            accessed: self.accessed,
            sizes: self.sizes,
            file_attributes: self.file_attributes,
            dir_sizes,
            names: self.names,
        };
        index.freeze();
        index
    }
}

impl FileIndex {
    #[cfg(test)]
    pub(crate) fn from_mft_records(records: Vec<MftRecord>) -> Self {
        let mut builder = FileIndexBuilder::with_capacity(records.len());
        builder.extend_records(records);
        builder.finish()
    }

    pub(crate) fn freeze(&mut self) {
        self.names.freeze();
        self.parent.shrink_to_fit();
        self.parent_valid.shrink_to_fit();
        self.name_ids.shrink_to_fit();
        self.is_dir.shrink_to_fit();
        self.mft_ids.shrink_to_fit();
        self.dir_alias_offsets.shrink_to_fit();
        self.dir_aliases.shrink_to_fit();
        self.modified.shrink_to_fit();
        self.created.shrink_to_fit();
        self.accessed.shrink_to_fit();
        self.sizes.shrink_to_fit();
        self.file_attributes.shrink_to_fit();
        self.dir_sizes.shrink_to_fit();
    }

    #[inline]
    pub(crate) fn set_volume_root_display_size(&mut self, size: u64) {
        self.volume_root_display_size = Some(size);
    }

    #[inline]
    pub(crate) fn name(&self, id: FileId) -> &str {
        self.names.get(self.name_ids[id as usize])
    }

    #[inline]
    pub(crate) fn is_dir(&self, id: FileId) -> bool {
        self.is_dir[id as usize]
    }

    #[inline]
    pub(crate) fn size(&self, id: FileId) -> u64 {
        self.sizes.get(id as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub(crate) fn mft_record_number(&self, id: FileId) -> u64 {
        self.mft_ids.get(id as usize).copied().unwrap_or(id as u64)
    }

    #[inline]
    pub(crate) fn file_attributes(&self, id: FileId) -> u32 {
        self.file_attributes.get(id as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub(crate) fn parent_record_valid(&self, id: FileId) -> bool {
        self.parent_valid.get(id as usize).copied().unwrap_or(false)
    }

    #[inline]
    pub(crate) fn display_size(&self, id: FileId) -> u64 {
        if self.is_dir(id) {
            if self.root_file_id == Some(id) {
                if let Some(size) = self.volume_root_display_size {
                    return size;
                }
            }
            self.dir_sizes
                .get(id as usize)
                .copied()
                .unwrap_or_else(|| self.size(id))
        } else {
            self.size(id)
        }
    }

    pub(crate) fn resolve_all_paths(&self, id: FileId, cache: &mut PathCache) -> Arc<[Arc<str>]> {
        cache.resolve_all(
            id,
            &self.parent,
            &self.dir_alias_offsets,
            &self.dir_aliases,
            &self.names,
            &self.name_ids,
        )
    }

    #[inline]
    pub(crate) fn record(&self, id: FileId) -> FileRecord<'_> {
        FileRecord { index: self, id }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct FileRecord<'a> {
    index: &'a FileIndex,
    id: FileId,
}

impl<'a> FileRecord<'a> {
    #[inline]
    pub(crate) fn name(&self) -> &str {
        self.index.name(self.id)
    }

    #[inline]
    pub(crate) fn is_dir(&self) -> bool {
        self.index.is_dir(self.id)
    }

    #[inline]
    pub(crate) fn display_size(&self) -> u64 {
        self.index.display_size(self.id)
    }

    #[inline]
    pub(crate) fn created(&self) -> u32 {
        self.index
            .created
            .get(self.id as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    pub(crate) fn modified(&self) -> u32 {
        self.index
            .modified
            .get(self.id as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    pub(crate) fn accessed(&self) -> u32 {
        self.index
            .accessed
            .get(self.id as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    pub(crate) fn mft_record_number(&self) -> u64 {
        self.index.mft_record_number(self.id)
    }

    #[inline]
    pub(crate) fn file_attributes(&self) -> u32 {
        self.index.file_attributes(self.id)
    }

    #[inline]
    pub(crate) fn parent_record_valid(&self) -> bool {
        self.index.parent_record_valid(self.id)
    }
}

fn compute_depths(parent: &[FileId], depths: &mut [u8]) {
    let n = parent.len();
    if n == 0 {
        return;
    }

    let mut degree = vec![0u32; n];
    for (idx, &parent_id) in parent.iter().enumerate() {
        let parent_idx = parent_id as usize;
        if parent_idx != idx && parent_idx < n {
            degree[parent_idx] += 1;
        }
    }

    let mut offsets = Vec::with_capacity(n + 1);
    let mut running = 0u32;
    for d in &degree {
        offsets.push(running);
        running = running.saturating_add(*d);
    }
    offsets.push(running);

    degree.iter_mut().for_each(|d| *d = 0);
    let mut children = vec![0u32; running as usize];
    for (idx, &parent_id) in parent.iter().enumerate() {
        let parent_idx = parent_id as usize;
        if parent_idx != idx && parent_idx < n {
            let slot = offsets[parent_idx] as usize + degree[parent_idx] as usize;
            children[slot] = idx as u32;
            degree[parent_idx] += 1;
        }
    }

    let mut queue = Vec::with_capacity(n.min(1024));
    for (idx, &parent_id) in parent.iter().enumerate() {
        let parent_idx = parent_id as usize;
        if parent_idx == idx || parent_idx >= n {
            depths[idx] = 0;
            queue.push(idx as FileId);
        }
    }

    let mut head = 0usize;
    while head < queue.len() {
        let node = queue[head] as usize;
        head += 1;
        let next_d = depths[node].saturating_add(1);
        let start = offsets[node] as usize;
        let end = offsets[node + 1] as usize;
        for &child in &children[start..end] {
            depths[child as usize] = next_d;
            queue.push(child);
        }
    }
}

fn compute_dir_sizes(
    parent: &[FileId],
    is_dir: &[bool],
    depths: &[u8],
    mft_ids: &[u64],
    mft_to_file: &[FileId],
    name_ids: &[NameId],
    names: &StringPool,
    sizes: &[u64],
) -> Vec<u64> {
    let n = parent.len();
    if n == 0 {
        return Vec::new();
    }

    let mut totals = vec![0u64; n];
    for (idx, total) in totals.iter_mut().enumerate() {
        if !is_dir[idx] {
            *total = sizes.get(idx).copied().unwrap_or(0);
        }
    }

    let mut metadata_mask = vec![false; n];
    for (idx, &parent_id) in parent.iter().enumerate() {
        let parent_idx = parent_id as usize;
        if parent_idx >= n || parent_idx == idx {
            continue;
        }

        let name = names.get(name_ids[idx]);
        if parent[parent_idx] as usize == parent_idx && is_ntfs_metadata_root_name(name) {
            metadata_mask[idx] = true;
        }
    }

    let mut depth_counts = [0usize; 256];
    for &depth in depths {
        depth_counts[depth as usize] += 1;
    }

    let mut depth_offsets = [0usize; 256];
    let mut running = 0usize;
    for depth in 0..depth_offsets.len() {
        depth_offsets[depth] = running;
        running += depth_counts[depth];
    }

    let mut ordered_ids = vec![0u32; n];
    let mut depth_cursor = depth_offsets;
    for (idx, &depth) in depths.iter().enumerate() {
        let slot = depth_cursor[depth as usize];
        ordered_ids[slot] = idx as FileId;
        depth_cursor[depth as usize] += 1;
    }

    for depth in 0..depth_offsets.len() {
        let start = depth_offsets[depth];
        let end = start + depth_counts[depth];
        for &file_id in &ordered_ids[start..end] {
            let idx = file_id as usize;
            if metadata_mask[idx] {
                continue;
            }

            let parent_idx = parent[idx] as usize;
            if parent_idx < n && parent_idx != idx && metadata_mask[parent_idx] {
                metadata_mask[idx] = true;
            }
        }
    }

    for depth in (0..depth_offsets.len()).rev() {
        let start = depth_offsets[depth];
        let end = start + depth_counts[depth];
        for &file_id in &ordered_ids[start..end] {
            let idx = file_id as usize;
            let parent_id = parent[idx] as usize;
            if parent_id == idx || parent_id >= n {
                continue;
            }

            if metadata_mask[idx] && !metadata_mask[parent_id] {
                continue;
            }

            let size = totals[idx];
            if size != 0 {
                totals[parent_id] = totals[parent_id].saturating_add(size);
            }
        }
    }

    let mut dir_sizes = vec![0u64; n];
    for (idx, dir_size) in dir_sizes.iter_mut().enumerate() {
        if !is_dir[idx] {
            continue;
        }

        let rep = mft_ids
            .get(idx)
            .and_then(|&mft_id| mft_to_file.get(mft_id as usize))
            .copied()
            .unwrap_or(idx as FileId) as usize;
        *dir_size = totals.get(rep).copied().unwrap_or(0);
    }

    dir_sizes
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntfs::parse_record::record::MftRecord;

    #[test]
    fn directory_display_size_accumulates_descendant_files() {
        let index = FileIndex::from_mft_records(vec![
            dir_record(1, 1, "root"),
            dir_record(2, 1, "child"),
            file_record(3, 1, "a.txt", 10),
            file_record(4, 2, "b.txt", 20),
        ]);

        assert_eq!(index.size(0), 0);
        assert_eq!(index.display_size(0), 30);
        assert_eq!(index.display_size(1), 20);
        assert_eq!(index.size(2), 10);
        assert_eq!(index.display_size(2), 10);
    }

    #[test]
    fn directory_display_size_counts_same_mft_entries_under_same_parent() {
        let index = FileIndex::from_mft_records(vec![
            dir_record(1, 1, "root"),
            file_record(3, 1, "same.bin", 10),
            file_record(3, 1, "same-alias.bin", 10),
        ]);

        assert_eq!(index.display_size(0), 20);
        assert_eq!(index.size(1), 10);
        assert_eq!(index.size(2), 10);
    }

    #[test]
    fn extension_record_size_is_folded_into_base_file_without_extra_entry() {
        let index = FileIndex::from_mft_records(vec![
            dir_record(1, 1, "root"),
            file_record(3, 1, "big.bin", 0),
            extension_record(3, 4096),
        ]);

        assert_eq!(index.file_count, 2);
        assert_eq!(index.size(1), 4096);
        assert_eq!(index.display_size(0), 4096);
    }

    #[test]
    fn extension_record_size_does_not_double_count_file_name_fallback_size() {
        let index = FileIndex::from_mft_records(vec![
            dir_record(1, 1, "root"),
            file_record(3, 1, "big.bin", 4096),
            extension_record(3, 4096),
        ]);

        assert_eq!(index.file_count, 2);
        assert_eq!(index.size(1), 4096);
        assert_eq!(index.display_size(0), 4096);
    }

    #[test]
    fn directory_display_size_excludes_ntfs_metadata_from_normal_parent_totals() {
        let index = FileIndex::from_mft_records(vec![
            dir_record(1, 1, "."),
            file_record(2, 1, "visible.bin", 10),
            file_record(3, 1, "$MFT", 100),
            dir_record(4, 1, "$Extend"),
            file_record(5, 4, "$TxfLog.blf", 30),
        ]);

        assert_eq!(index.display_size(0), 10);
        assert_eq!(index.display_size(3), 30);
        assert_eq!(index.size(2), 100);
    }

    #[test]
    fn ntfs_root_display_size_can_use_volume_used_space() {
        let mut index = FileIndex::from_mft_records(vec![
            dir_record(5, 5, "."),
            file_record(6, 5, "visible.bin", 10),
        ]);
        index.set_volume_root_display_size(1234);

        assert_eq!(index.display_size(0), 1234);
        assert_eq!(index.display_size(1), 10);
    }

    fn dir_record(mft_id: u64, parent_mft_id: u64, name: &str) -> MftRecord {
        MftRecord {
            mft_id,
            is_extension: false,
            parent_mft_id,
            name: name.into(),
            is_dir: true,
            file_attributes: FILE_ATTRIBUTE_DIRECTORY,
            size: 0,
            created: 0,
            modified: 0,
            accessed: 0,
        }
    }

    fn file_record(mft_id: u64, parent_mft_id: u64, name: &str, size: u64) -> MftRecord {
        MftRecord {
            mft_id,
            is_extension: false,
            parent_mft_id,
            name: name.into(),
            is_dir: false,
            file_attributes: 0,
            size,
            created: 0,
            modified: 0,
            accessed: 0,
        }
    }

    fn extension_record(base_mft_id: u64, size: u64) -> MftRecord {
        MftRecord {
            mft_id: base_mft_id,
            is_extension: true,
            parent_mft_id: 0,
            name: "".into(),
            is_dir: false,
            file_attributes: 0,
            size,
            created: 0,
            modified: 0,
            accessed: 0,
        }
    }
}
