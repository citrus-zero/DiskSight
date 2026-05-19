//! 路径缓存：LRU 缓存完整路径

use super::string_pool::StringPool;
use crate::ntfs::file_entry::{FileId, NameId};
use lru::LruCache;
use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::sync::Arc;

/// 完整路径按需计算，用 LRU 缓存热路径
#[derive(Debug)]
pub struct PathCache {
    /// 多父链路径视图缓存
    multi_parent_cache: LruCache<FileId, Arc<[Arc<str>]>>,
}

impl PathCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            multi_parent_cache: LruCache::new(NonZeroUsize::new(capacity.max(1)).unwrap()),
        }
    }

    /// 解析文件的全部可见路径视图。
    pub fn resolve_all(
        &mut self,
        id: FileId,
        parents: &[FileId],
        dir_alias_offsets: &[u32],
        dir_aliases: &[FileId],
        names: &StringPool,
        name_ids: &[NameId],
    ) -> Arc<[Arc<str>]> {
        let mut stack = Vec::with_capacity(16);
        self.resolve_all_with_stack(
            id,
            parents,
            dir_alias_offsets,
            dir_aliases,
            names,
            name_ids,
            &mut stack,
        )
    }

    fn resolve_all_with_stack(
        &mut self,
        id: FileId,
        parents: &[FileId],
        dir_alias_offsets: &[u32],
        dir_aliases: &[FileId],
        names: &StringPool,
        name_ids: &[NameId],
        stack: &mut Vec<FileId>,
    ) -> Arc<[Arc<str>]> {
        if let Some(cached) = self.multi_parent_cache.get(&id) {
            return cached.clone();
        }

        let paths = self.resolve_all_uncached(
            id,
            parents,
            dir_alias_offsets,
            dir_aliases,
            names,
            name_ids,
            stack,
        );

        self.multi_parent_cache.put(id, paths.clone());
        paths
    }

    fn resolve_all_uncached(
        &mut self,
        id: FileId,
        parents: &[FileId],
        dir_alias_offsets: &[u32],
        dir_aliases: &[FileId],
        names: &StringPool,
        name_ids: &[NameId],
        stack: &mut Vec<FileId>,
    ) -> Arc<[Arc<str>]> {
        let idx = id as usize;
        if idx >= parents.len() || idx >= name_ids.len() {
            return Arc::from(Vec::<Arc<str>>::new().into_boxed_slice());
        }

        let name = names.get(name_ids[idx]);
        if stack.contains(&id) {
            return Arc::from(vec![Arc::<str>::from(name)].into_boxed_slice());
        }

        let parent = parents[idx];
        if parent == id || parent == 5 || parent as usize >= parents.len() {
            return Arc::from(vec![Arc::<str>::from(name)].into_boxed_slice());
        }

        let alias_slice = directory_aliases(parent, dir_alias_offsets, dir_aliases);
        if alias_slice.contains(&id) {
            return Arc::from(vec![Arc::<str>::from(name)].into_boxed_slice());
        }

        stack.push(id);

        let mut resolved_paths = Vec::with_capacity(4);
        let mut seen = HashSet::<Arc<str>>::with_capacity(4);

        if alias_slice.is_empty() {
            append_parent_paths(
                self,
                parent,
                name,
                &mut resolved_paths,
                &mut seen,
                parents,
                dir_alias_offsets,
                dir_aliases,
                names,
                name_ids,
                stack,
            );
        } else {
            for &parent_alias_id in alias_slice {
                append_parent_paths(
                    self,
                    parent_alias_id,
                    name,
                    &mut resolved_paths,
                    &mut seen,
                    parents,
                    dir_alias_offsets,
                    dir_aliases,
                    names,
                    name_ids,
                    stack,
                );
            }
        }

        stack.pop();

        if resolved_paths.is_empty() {
            resolved_paths.push(Arc::<str>::from(name));
        }

        Arc::from(resolved_paths.into_boxed_slice())
    }
}

fn append_parent_paths(
    cache: &mut PathCache,
    parent_id: FileId,
    leaf_name: &str,
    resolved_paths: &mut Vec<Arc<str>>,
    seen: &mut HashSet<Arc<str>>,
    parents: &[FileId],
    dir_alias_offsets: &[u32],
    dir_aliases: &[FileId],
    names: &StringPool,
    name_ids: &[NameId],
    stack: &mut Vec<FileId>,
) {
    let parent_paths = cache.resolve_all_with_stack(
        parent_id,
        parents,
        dir_alias_offsets,
        dir_aliases,
        names,
        name_ids,
        stack,
    );

    if parent_paths.is_empty() {
        let path = Arc::<str>::from(leaf_name);
        if seen.insert(path.clone()) {
            resolved_paths.push(path);
        }
        return;
    }

    for parent_path in parent_paths.iter() {
        let joined = if parent_path.is_empty() {
            Arc::<str>::from(leaf_name)
        } else {
            Arc::<str>::from(format!("{}\\{}", parent_path, leaf_name))
        };
        if seen.insert(joined.clone()) {
            resolved_paths.push(joined);
        }
    }
}

fn directory_aliases<'a>(
    representative_id: FileId,
    dir_alias_offsets: &'a [u32],
    dir_aliases: &'a [FileId],
) -> &'a [FileId] {
    let idx = representative_id as usize;
    if idx + 1 >= dir_alias_offsets.len() {
        return &dir_aliases[0..0];
    }
    let start = dir_alias_offsets[idx] as usize;
    let end = dir_alias_offsets[idx + 1] as usize;
    &dir_aliases[start..end]
}
