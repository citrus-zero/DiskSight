#![cfg(test)]

use crate::file_safety::FILE_ATTRIBUTE_SYSTEM;
use crate::ntfs::engine::FileNode;
use std::time::Duration;

const DEFAULT_BENCH_FILES: u32 = 1_000_000;
const DEFAULT_BENCH_WARMUPS: usize = 3;
const DEFAULT_BENCH_RUNS: usize = 9;
const SYNTHETIC_PATTERN_SIZE: u32 = 12;

#[derive(Debug, Clone, Copy)]
pub(crate) struct BenchConfig {
    pub file_count: u32,
    pub warmups: usize,
    pub runs: usize,
}

impl BenchConfig {
    pub(crate) fn from_env() -> Self {
        Self {
            file_count: parse_env_u32("DISKSIGHT_BENCH_FILES").unwrap_or(DEFAULT_BENCH_FILES),
            warmups: parse_env_usize("DISKSIGHT_BENCH_WARMUPS").unwrap_or(DEFAULT_BENCH_WARMUPS),
            runs: parse_env_usize("DISKSIGHT_BENCH_RUNS")
                .unwrap_or(DEFAULT_BENCH_RUNS)
                .max(1),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BenchStats {
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub median: f64,
}

impl BenchStats {
    pub(crate) fn from_samples(samples: &[f64]) -> Self {
        assert!(!samples.is_empty());
        let mut sorted = samples.to_vec();
        sorted.sort_by(f64::total_cmp);
        let min = sorted[0];
        let max = sorted[sorted.len() - 1];
        let avg = sorted.iter().sum::<f64>() / sorted.len() as f64;
        let mid = sorted.len() / 2;
        let median = if sorted.len().is_multiple_of(2) {
            (sorted[mid - 1] + sorted[mid]) / 2.0
        } else {
            sorted[mid]
        };

        Self {
            min,
            max,
            avg,
            median,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SyntheticBenchDataset {
    pub roots: Vec<FileNode>,
    pub expected_records: usize,
    pub expected_file_count: u64,
    pub expected_total_size: u64,
    pub expected_unknown_extensions: usize,
}

pub(crate) fn synthetic_bench_dataset(file_count: u32) -> SyntheticBenchDataset {
    let mut children = Vec::with_capacity(file_count as usize);
    let mut expected_total_size = 0u64;
    for idx in 0..file_count {
        let node = synthetic_bench_file(idx);
        expected_total_size = expected_total_size.saturating_add(node.size);
        children.push(node);
    }

    let roots = vec![test_dir("bench", r"C:\bench", file_count as u64, children)];
    SyntheticBenchDataset {
        roots,
        expected_records: file_count as usize + 1,
        expected_file_count: file_count as u64,
        expected_total_size,
        expected_unknown_extensions: unknown_extension_kinds(file_count),
    }
}

pub(crate) fn elapsed_ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn parse_env_u32(key: &str) -> Option<u32> {
    std::env::var(key).ok()?.parse::<u32>().ok()
}

fn parse_env_usize(key: &str) -> Option<usize> {
    std::env::var(key).ok()?.parse::<usize>().ok()
}

fn unknown_extension_kinds(file_count: u32) -> usize {
    let mut has_zzbench = false;
    for idx in 0..file_count {
        if idx % SYNTHETIC_PATTERN_SIZE == 11 {
            has_zzbench = true;
        }
    }
    has_zzbench as usize
}

fn test_dir(name: &str, path: &str, size: u64, children: Vec<FileNode>) -> FileNode {
    FileNode::synthetic_root(name.to_string(), path.to_string(), size, children)
}

fn test_file(name: &str, path: &str, size: u64) -> FileNode {
    let mut node = FileNode::synthetic_root(name.to_string(), path.to_string(), size, Vec::new());
    node.is_dir = false;
    node.file_attributes = 0;
    node
}

fn synthetic_bench_file(idx: u32) -> FileNode {
    let (dir, ext, attrs) = match idx % SYNTHETIC_PATTERN_SIZE {
        0 => ("media", "mp4", 0),
        1 => ("docs", "txt", 0),
        2 => (r"project\node_modules\pkg", "js", 0),
        3 => (r"project\target\debug", "rlib", 0),
        4 => (r"Users\a\AppData\Local\Temp", "tmp", 0),
        5 => ("vmware", "vmdk", 0),
        6 => ("Windows", "sys", FILE_ATTRIBUTE_SYSTEM),
        7 => ("archives", "zip", 0),
        8 => ("database", "sql", 0),
        9 => ("models", "safetensors", 0),
        10 => ("mail", "pst", 0),
        _ => ("unknown", "zzbench", 0),
    };
    let name = format!("file_{idx}.{ext}");
    let mut node = test_file(
        &name,
        &format!(r"C:\bench\{dir}\{name}"),
        128 + u64::from(idx % 65_536),
    );
    node.file_attributes = attrs;
    node.modified_time = 1_735_689_600 - (idx % 86_400);
    node.created_time = node.modified_time.saturating_sub(idx % 10_000);
    node.accessed_time = node.modified_time.saturating_add(idx % 1_000);
    node
}
