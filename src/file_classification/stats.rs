use super::classifier::classify_file;
use super::types::*;
use crate::file_safety::SafetyClass;
use crate::ntfs::engine::FileNode;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Default)]
struct BuilderNode {
    id: String,
    name: String,
    value: u64,
    file_count: u64,
    children: BTreeMap<String, BuilderNode>,
}

pub fn build_classification_index(nodes: &[FileNode]) -> ClassificationIndex {
    let mut builder = BuilderNode {
        id: "classification://root".to_string(),
        name: "全部分类".to_string(),
        ..BuilderNode::default()
    };
    let mut by_usage = HashMap::new();
    let mut unknown_by_ext = HashMap::<String, UnknownExtensionStats>::new();

    for node in nodes {
        collect_node(node, &mut builder, &mut by_usage, &mut unknown_by_ext);
    }

    let mut unknown_extensions = unknown_by_ext.into_values().collect::<Vec<_>>();
    unknown_extensions.sort_by(|lhs, rhs| {
        rhs.total_size
            .cmp(&lhs.total_size)
            .then_with(|| rhs.file_count.cmp(&lhs.file_count))
            .then_with(|| lhs.ext.cmp(&rhs.ext))
    });

    ClassificationIndex {
        tree: builder.into_viz_node(),
        by_usage,
        unknown_extensions,
    }
}

fn collect_node(
    node: &FileNode,
    builder: &mut BuilderNode,
    by_usage: &mut HashMap<UsageClass, CategoryStats>,
    unknown_by_ext: &mut HashMap<String, UnknownExtensionStats>,
) {
    if node.is_metadata || node.safety.class == SafetyClass::InvalidOrOrphan {
        return;
    }

    if node.is_dir {
        for child in &node.children {
            collect_node(child, builder, by_usage, unknown_by_ext);
        }
        return;
    }

    if node.safety.class == SafetyClass::NtfsMetadata {
        return;
    }

    let class = classify_file(node);
    add_classified_file(builder, node, &class);
    update_usage_stats(by_usage.entry(class.usage).or_default(), node);
    if class.primary == PrimaryClass::Unknown {
        let ext = class.extension_name.clone();
        let stats = unknown_by_ext
            .entry(ext.clone())
            .or_insert_with(|| UnknownExtensionStats {
                ext,
                file_count: 0,
                total_size: 0,
                example_path: Some(node.path.clone()),
            });
        stats.file_count += 1;
        stats.total_size = stats.total_size.saturating_add(node.size);
    }
}

fn add_classified_file(builder: &mut BuilderNode, node: &FileNode, class: &FileClass) {
    builder.value = builder.value.saturating_add(node.size);
    builder.file_count += 1;

    let levels = [
        ("category", class.category_name),
        ("group", class.group_name),
        ("family", class.family_name),
        ("extension", class.extension_name.as_str()),
    ];

    let mut current = builder;
    for (level, name) in levels {
        current = child_node(current, level, name);
        current.value = current.value.saturating_add(node.size);
        current.file_count += 1;
    }
}

fn child_node<'a>(parent: &'a mut BuilderNode, level: &str, name: &str) -> &'a mut BuilderNode {
    if parent.children.contains_key(name) {
        return parent
            .children
            .get_mut(name)
            .expect("child key should exist after contains_key");
    }

    let mut id = String::with_capacity(parent.id.len() + level.len() + name.len() + 4);
    id.push_str(&parent.id);
    id.push('/');
    id.push_str(level);
    id.push(':');
    id.push_str(&stable_key(name));

    parent.children.insert(
        name.to_string(),
        BuilderNode {
            id,
            name: name.to_string(),
            value: 0,
            file_count: 0,
            children: BTreeMap::new(),
        },
    );
    parent
        .children
        .get_mut(name)
        .expect("child key should exist after insertion")
}

fn update_usage_stats(stats: &mut CategoryStats, node: &FileNode) {
    stats.file_count += 1;
    stats.total_size = stats.total_size.saturating_add(node.size);
    stats.created_min = Some(
        stats
            .created_min
            .map_or(node.created_time, |v| v.min(node.created_time)),
    );
    stats.created_max = Some(
        stats
            .created_max
            .map_or(node.created_time, |v| v.max(node.created_time)),
    );
    stats.modified_min = Some(
        stats
            .modified_min
            .map_or(node.modified_time, |v| v.min(node.modified_time)),
    );
    stats.modified_max = Some(
        stats
            .modified_max
            .map_or(node.modified_time, |v| v.max(node.modified_time)),
    );
    if node.size > stats.largest_file_size {
        stats.largest_file_size = node.size;
        stats.largest_file_path = Some(node.path.clone());
    }
}

fn stable_key(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

impl BuilderNode {
    fn into_viz_node(self) -> VizNode {
        VizNode {
            id: self.id,
            name: self.name,
            value: self.value,
            file_count: self.file_count,
            children: self
                .children
                .into_values()
                .map(BuilderNode::into_viz_node)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench_support::{BenchConfig, BenchStats, elapsed_ms, synthetic_bench_dataset};
    use crate::file_safety::{FileSafetyInfo, SafetyClass, SafetyReason, policy_for};
    use std::time::Instant;

    #[test]
    fn classification_tree_aggregates_by_type_and_excludes_metadata() {
        let mut metadata = test_file(r"C:\$MFT", "$MFT", 100);
        metadata.is_metadata = true;
        metadata.safety = FileSafetyInfo {
            class: SafetyClass::NtfsMetadata,
            reason: SafetyReason::ScannerMarkedMetadata,
            operation_policy: policy_for(SafetyClass::NtfsMetadata),
        };

        let index = build_classification_index(&[
            test_file(r"C:\img.png", "img.png", 40),
            test_file(r"C:\movie.mkv", "movie.mkv", 60),
            metadata,
        ]);

        assert_eq!(index.tree.value, 100);
        assert_eq!(index.tree.file_count, 2);
        assert!(index.tree.children.iter().any(|node| node.name == "Media"));
    }

    #[test]
    fn common_large_extensions_do_not_fall_into_unknown() {
        let index = build_classification_index(&[
            test_file(r"C:\pagefile.sys", "pagefile.sys", 128),
            test_file(r"C:\project\main.dart", "main.dart", 4),
            test_file(r"C:\dump\backup.sql", "backup.sql", 256),
            test_file(r"C:\vm\disk.vmdk", "disk.vmdk", 512),
        ]);

        assert_eq!(index.tree.value, 900);
        assert!(index.unknown_extensions.is_empty());
        assert!(
            !index
                .tree
                .children
                .iter()
                .any(|node| node.name == "Unknown")
        );
        assert!(index.tree.children.iter().any(|node| node.name == "System"));
        assert!(index.tree.children.iter().any(|node| node.name == "Code"));
        assert!(
            index
                .tree
                .children
                .iter()
                .any(|node| node.name == "Database")
        );
        assert!(
            index
                .tree
                .children
                .iter()
                .any(|node| node.name == "DiskImage")
        );
    }

    #[test]
    fn classification_recurses_through_reserved_ntfs_drive_root() {
        let mut drive_root = test_dir(
            "C:",
            "C:",
            42,
            vec![test_file(r"C:\notes.txt", "notes.txt", 42)],
        );
        drive_root.safety = FileSafetyInfo {
            class: SafetyClass::NtfsMetadata,
            reason: SafetyReason::MftReservedRecord,
            operation_policy: policy_for(SafetyClass::NtfsMetadata),
        };

        let index = build_classification_index(&[drive_root]);

        assert_eq!(index.tree.value, 42);
        assert_eq!(index.tree.file_count, 1);
    }

    #[ignore]
    #[test]
    fn bench_classification_index_synthetic_million_files() {
        let config = BenchConfig::from_env();
        let generation_started = Instant::now();
        let dataset = synthetic_bench_dataset(config.file_count);
        let generation_ms = elapsed_ms(generation_started.elapsed());
        let roots = dataset.roots;

        eprintln!(
            "[DiskSight bench] synthetic_generation files={} records={} elapsed_ms={:.3}",
            config.file_count, dataset.expected_records, generation_ms,
        );

        for warmup in 0..config.warmups {
            let started = Instant::now();
            let index = build_classification_index(std::hint::black_box(roots.as_slice()));
            assert_eq!(index.tree.file_count, dataset.expected_file_count);
            assert_eq!(index.tree.value, dataset.expected_total_size);
            assert_eq!(
                index.unknown_extensions.len(),
                dataset.expected_unknown_extensions
            );
            std::hint::black_box(index.tree.file_count);
            std::hint::black_box(index.tree.value);
            std::hint::black_box(index.unknown_extensions.len());
            eprintln!(
                "[DiskSight bench] classification_index_build warmup={} files={} elapsed_ms={:.3}",
                warmup + 1,
                config.file_count,
                elapsed_ms(started.elapsed()),
            );
        }

        let mut samples = Vec::with_capacity(config.runs);
        for run in 0..config.runs {
            let started = Instant::now();
            let index = build_classification_index(std::hint::black_box(roots.as_slice()));
            let elapsed = started.elapsed();
            assert_eq!(index.tree.file_count, dataset.expected_file_count);
            assert_eq!(index.tree.value, dataset.expected_total_size);
            assert_eq!(
                index.unknown_extensions.len(),
                dataset.expected_unknown_extensions
            );
            std::hint::black_box(index.tree.file_count);
            std::hint::black_box(index.tree.value);
            std::hint::black_box(index.unknown_extensions.len());
            samples.push(elapsed_ms(elapsed));
            eprintln!(
                "[DiskSight bench] classification_index_build run={} files={} elapsed_ms={:.3}",
                run + 1,
                config.file_count,
                elapsed_ms(elapsed),
            );
        }

        let stats = BenchStats::from_samples(&samples);
        eprintln!(
            "[DiskSight bench] classification_index_build stats runs={} min_ms={:.3} max_ms={:.3} avg_ms={:.3} median_ms={:.3}",
            config.runs, stats.min, stats.max, stats.avg, stats.median,
        );
    }

    fn test_file(path: &str, name: &str, size: u64) -> FileNode {
        let mut node =
            FileNode::synthetic_root(name.to_string(), path.to_string(), size, Vec::new());
        node.is_dir = false;
        node
    }

    fn test_dir(name: &str, path: &str, size: u64, children: Vec<FileNode>) -> FileNode {
        FileNode::synthetic_root(name.to_string(), path.to_string(), size, children)
    }
}
