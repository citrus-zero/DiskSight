//! 字符串池：高效存储和去重字符串

use crate::ntfs::file_entry::NameId;
use fxhash::FxHasher;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};

/// 字符串池：高效存储和去重字符串
#[derive(Debug, Clone)]
pub struct StringPool {
    /// 所有字符串连续存储（UTF-8）
    arena: Vec<u8>,
    /// name_id → (offset, len) 用 u32 pair 节省空间
    offsets: Vec<(u32, u16)>,
    /// 去重：hash → name_id（同名文件共享 name_id）
    dedup: HashMap<u64, NameId, BuildHasherDefault<FxHasher>>,
}

impl StringPool {
    /// 带预分配容量创建
    pub fn with_capacity(string_count: usize, avg_len: usize) -> Self {
        Self {
            arena: Vec::with_capacity(string_count * avg_len),
            offsets: Vec::with_capacity(string_count),
            dedup: HashMap::with_capacity_and_hasher(string_count, Default::default()),
        }
    }

    /// 插入字符串（去重），返回 NameId
    pub fn insert(&mut self, s: &str) -> NameId {
        let hash = fx_hash_str(s);
        if let Some(&id) = self.dedup.get(&hash) {
            return id;
        }
        let offset = self.arena.len() as u32;
        let len = s.len().min(u16::MAX as usize) as u16;
        self.arena.extend_from_slice(s.as_bytes());
        let id = self.offsets.len() as NameId;
        self.offsets.push((offset, len));
        self.dedup.insert(hash, id);
        id
    }

    /// 按 NameId 获取字符串
    pub fn get(&self, id: NameId) -> &str {
        let (offset, len) = self.offsets[id as usize];
        let bytes = &self.arena[offset as usize..(offset as usize + len as usize)];
        // Safety: 我们只存入了合法的 UTF-8
        unsafe { std::str::from_utf8_unchecked(bytes) }
    }

    /// 冻结字符串池：释放去重 HashMap，收缩内存
    /// 调用后 insert() 仍可用但不再去重
    pub fn freeze(&mut self) {
        self.dedup.clear();
        self.dedup.shrink_to_fit();
        self.arena.shrink_to_fit();
        self.offsets.shrink_to_fit();
    }
}

/// FxHash 快速哈希字符串
fn fx_hash_str(s: &str) -> u64 {
    let mut hasher = FxHasher::default();
    s.hash(&mut hasher);
    hasher.finish()
}
