use super::ast::*;
use super::evaluator::{matches_query, normalize_ext, primary_name, usage_name};
use super::parser::parse_search_query;
use super::sorter::compare_records;
use crate::file_classification::{
    FileClass, FileClassificationInput, PrimaryClass, UsageClass, classify_file_parts,
    compound_extension, normal_extension,
};
use crate::file_safety::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, OperationPolicy,
    SafetyClass, policy_for,
};
use crate::ntfs::engine::{FileNode, FileTree, FileTreeSet, NodeRef};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone)]
pub(crate) struct SearchRecord {
    pub(crate) id: u32,
    pub(crate) node_ref: NodeRef,
    pub(crate) parent_id: Option<u32>,
    pub(crate) name: String,
    pub(crate) size: u64,
    pub(crate) is_dir: bool,
    pub(crate) is_metadata: bool,
    pub(crate) safety_class: SafetyClass,
    pub(crate) file_attributes: u32,
    pub(crate) created_time: u32,
    pub(crate) modified_time: u32,
    pub(crate) accessed_time: u32,
    pub(crate) depth: u16,
    pub(crate) drive: Option<char>,
    pub(crate) extension: String,
    pub(crate) primary: Option<PrimaryClass>,
    pub(crate) usage: Option<UsageClass>,
    pub(crate) group: Option<&'static str>,
    pub(crate) family: Option<&'static str>,
    pub(crate) confidence: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchHit {
    pub(crate) node_ref: NodeRef,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchOutput {
    pub(crate) results: Vec<SearchHit>,
    pub(crate) total_matches: usize,
    pub(crate) visible_matches: usize,
    pub(crate) truncated: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct SearchIndex {
    records: Vec<SearchRecord>,
    source: Arc<FileTreeSet>,
    by_ext: HashMap<String, Vec<u32>>,
    by_category: HashMap<PrimaryClass, Vec<u32>>,
    by_usage: HashMap<UsageClass, Vec<u32>>,
    by_group: HashMap<&'static str, Vec<u32>>,
    by_drive: HashMap<char, Vec<u32>>,
    files: Vec<u32>,
    dirs: Vec<u32>,
    hidden: Vec<u32>,
    system: Vec<u32>,
    readonly: Vec<u32>,
    metadata: Vec<u32>,
    unknown: Vec<u32>,
    noext: Vec<u32>,
    cleanable: Vec<u32>,
    size_sorted: Vec<(u64, u32)>,
    created_sorted: Vec<(u32, u32)>,
    modified_sorted: Vec<(u32, u32)>,
    accessed_sorted: Vec<(u32, u32)>,
    depth_sorted: Vec<(u16, u32)>,
}

impl SearchIndex {
    #[allow(dead_code)]
    pub(crate) fn build(nodes: &[FileNode]) -> Self {
        let trees = if nodes.is_empty() {
            FileTreeSet::new(Vec::new())
        } else {
            FileTreeSet::new(vec![FileTree::from_legacy_roots(0, nodes)])
        };
        Self::build_trees(Arc::new(trees))
    }

    pub(crate) fn build_trees(source: Arc<FileTreeSet>) -> Self {
        let started_at = Instant::now();
        let mut builder = SearchIndexBuilder::new(Arc::clone(&source));
        builder.push_tree_set();
        let index = builder.finish();
        eprintln!(
            "[DiskSight search] build_index: {:.3} ms for {} records",
            started_at.elapsed().as_secs_f64() * 1000.0,
            index.records.len()
        );
        index
    }

    pub(crate) fn search(&self, input: &str, now: u32) -> Result<SearchOutput, SearchError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Ok(SearchOutput {
                results: Vec::new(),
                total_matches: 0,
                visible_matches: 0,
                truncated: false,
            });
        }

        let query = parse_search_query(trimmed, now)?;
        let candidate_ids = self.candidates_for_expr(&query.expr);
        let matched_ids = self.matching_ids(&query.expr, candidate_ids.as_deref());
        let total_matches = matched_ids.len();
        let limit = query.limit.unwrap_or(total_matches);
        let visible_ids = self.visible_ids(&matched_ids, &query.sort, limit);

        let results = visible_ids
            .iter()
            .map(|id| self.hit_for_record(*id))
            .collect::<Vec<_>>();
        Ok(SearchOutput {
            visible_matches: results.len(),
            truncated: total_matches > results.len(),
            total_matches,
            results,
        })
    }

    pub(crate) fn matching_paths(
        &self,
        input: &str,
        now: u32,
    ) -> Result<HashSet<String>, SearchError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Ok(HashSet::new());
        }

        let query = parse_search_query(trimmed, now)?;
        let candidate_ids = self.candidates_for_expr(&query.expr);
        Ok(self
            .matching_ids(&query.expr, candidate_ids.as_deref())
            .into_iter()
            .filter_map(|id| self.path_for_record_id(id))
            .collect())
    }

    pub(crate) fn hit_for_record(&self, id: u32) -> SearchHit {
        let record = &self.records[id as usize];
        let path = self
            .path_for_record(record)
            .unwrap_or_else(|| record.name.clone());
        let mut ancestor_paths = Vec::new();
        let mut ancestor_node_refs = Vec::new();
        let mut parent_id = record.parent_id;
        while let Some(id) = parent_id {
            let parent = &self.records[id as usize];
            ancestor_node_refs.push(parent.node_ref);
            if let Some(parent_path) = self.path_for_record(parent)
                && !parent_path.trim().is_empty()
            {
                ancestor_paths.push(parent_path);
            }
            parent_id = parent.parent_id;
        }
        ancestor_paths.reverse();
        ancestor_node_refs.reverse();
        SearchHit {
            node_ref: record.node_ref,
            name: record.name.clone(),
            path,
            size: record.size,
            is_dir: record.is_dir,
            is_metadata: record.is_metadata,
            safety_class: record.safety_class,
            operation_policy: policy_for(record.safety_class),
            created_time: record.created_time,
            modified_time: record.modified_time,
            accessed_time: record.accessed_time,
            parent_path: record.parent_id.and_then(|id| self.path_for_record_id(id)),
            parent_node_ref: record
                .parent_id
                .map(|id| self.records[id as usize].node_ref),
            ancestor_paths,
            ancestor_node_refs,
        }
    }

    fn path_for_record_id(&self, id: u32) -> Option<String> {
        self.records
            .get(id as usize)
            .and_then(|record| self.path_for_record(record))
    }

    fn path_for_record(&self, record: &SearchRecord) -> Option<String> {
        self.source.build_path(record.node_ref)
    }

    fn matching_ids(&self, expr: &Expr, candidate_ids: Option<&[u32]>) -> Vec<u32> {
        match candidate_ids {
            Some(ids) => ids
                .par_iter()
                .copied()
                .filter(|id| {
                    let record = &self.records[*id as usize];
                    let path = self.path_for_record(record).unwrap_or_default();
                    matches_query(expr, record, &path)
                })
                .collect(),
            None => (0..self.records.len() as u32)
                .into_par_iter()
                .filter(|id| {
                    let record = &self.records[*id as usize];
                    let path = self.path_for_record(record).unwrap_or_default();
                    matches_query(expr, record, &path)
                })
                .collect(),
        }
    }

    fn visible_ids(&self, matched_ids: &[u32], sort: &[SortSpec], limit: usize) -> Vec<u32> {
        if limit == 0 || matched_ids.is_empty() {
            return Vec::new();
        }

        if matched_ids.len() <= limit {
            let mut ids = matched_ids.to_vec();
            if !sort.is_empty() {
                ids.sort_by(|lhs, rhs| self.compare_record_ids(*lhs, *rhs, sort));
            }
            return ids;
        }

        if sort.is_empty() {
            return matched_ids.iter().copied().take(limit).collect();
        }

        if sort.len() == 1 {
            if let Some(ids) = self.visible_ids_from_sorted_index(matched_ids, sort[0], limit) {
                return ids;
            }
        }

        let mut ids = matched_ids.to_vec();
        ids.sort_by(|lhs, rhs| self.compare_record_ids(*lhs, *rhs, sort));
        ids.truncate(limit);
        ids
    }

    fn compare_record_ids(&self, lhs: u32, rhs: u32, sort: &[SortSpec]) -> std::cmp::Ordering {
        let lhs_record = &self.records[lhs as usize];
        let rhs_record = &self.records[rhs as usize];
        let lhs_path = self.path_for_record(lhs_record).unwrap_or_default();
        let rhs_path = self.path_for_record(rhs_record).unwrap_or_default();
        compare_records(lhs_record, &lhs_path, rhs_record, &rhs_path, sort)
    }

    fn visible_ids_from_sorted_index(
        &self,
        matched_ids: &[u32],
        sort: SortSpec,
        limit: usize,
    ) -> Option<Vec<u32>> {
        match sort.field {
            SortField::Size => Some(collect_visible_from_sorted(
                &self.size_sorted,
                matched_ids,
                sort.order,
                limit,
            )),
            SortField::Created => Some(collect_visible_from_sorted(
                &self.created_sorted,
                matched_ids,
                sort.order,
                limit,
            )),
            SortField::Modified => Some(collect_visible_from_sorted(
                &self.modified_sorted,
                matched_ids,
                sort.order,
                limit,
            )),
            SortField::Accessed => Some(collect_visible_from_sorted(
                &self.accessed_sorted,
                matched_ids,
                sort.order,
                limit,
            )),
            SortField::Depth => Some(collect_visible_from_sorted(
                &self.depth_sorted,
                matched_ids,
                sort.order,
                limit,
            )),
            _ => None,
        }
    }

    fn candidates_for_expr(&self, expr: &Expr) -> Option<Vec<u32>> {
        match expr {
            Expr::True => None,
            Expr::Term(term) => self.candidates_for_term(term),
            Expr::Not(_) => None,
            Expr::And(exprs) => {
                let mut candidates = exprs
                    .iter()
                    .filter_map(|expr| self.candidates_for_expr(expr))
                    .collect::<Vec<_>>();
                candidates.sort_by_key(Vec::len);
                let mut current = candidates.into_iter().next()?;
                for next in exprs
                    .iter()
                    .filter_map(|expr| self.candidates_for_expr(expr))
                {
                    current = intersect_ids(&current, &next);
                    if current.is_empty() {
                        break;
                    }
                }
                Some(current)
            }
            Expr::Or(exprs) => {
                let mut union = Vec::new();
                for expr in exprs {
                    let candidates = self.candidates_for_expr(expr)?;
                    union.extend(candidates);
                }
                union.sort_unstable();
                union.dedup();
                Some(union)
            }
        }
    }

    fn candidates_for_term(&self, term: &Term) -> Option<Vec<u32>> {
        match term {
            Term::Keyword(_) => None,
            Term::Field { field, op, value } => {
                if *op == MatchOp::NotEquals {
                    return None;
                }
                self.candidates_for_field(*field, value)
            }
            Term::Compare { field, op, value } => self.candidates_for_compare(*field, *op, value),
            Term::Range { field, start, end } => {
                self.candidates_for_range(*field, start.as_ref(), end.as_ref())
            }
            Term::Is(flag) => self.candidates_for_is_flag(*flag),
        }
    }

    fn candidates_for_field(&self, field: Field, value: &Value) -> Option<Vec<u32>> {
        if let Value::StringList(values) = value {
            let mut union = Vec::new();
            for value in values {
                union.extend(self.candidates_for_field(field, &Value::Text(value.clone()))?);
            }
            union.sort_unstable();
            union.dedup();
            return Some(union);
        }

        let Value::Text(value) = value else {
            if matches!(
                field,
                Field::Hidden
                    | Field::System
                    | Field::Readonly
                    | Field::Directory
                    | Field::Metadata
            ) && let Value::Bool(flag) = value
            {
                if !*flag {
                    return None;
                }
                return Some(self.ids_for_bool_field(field, *flag).to_vec());
            }
            return None;
        };

        match field {
            Field::Extension => self.by_ext.get(&normalize_ext(value)).cloned(),
            Field::Category => {
                category_from_name(value).and_then(|class| self.by_category.get(&class).cloned())
            }
            Field::Usage => {
                usage_from_name(value).and_then(|usage| self.by_usage.get(&usage).cloned())
            }
            Field::Group => {
                let key = type_group_key(value);
                self.candidates_for_group(key).or_else(|| {
                    category_from_name(value)
                        .and_then(|class| self.by_category.get(&class).cloned())
                })
            }
            Field::Drive => {
                drive_from_query(value).and_then(|drive| self.by_drive.get(&drive).cloned())
            }
            Field::Hidden
            | Field::System
            | Field::Readonly
            | Field::Directory
            | Field::Metadata => None,
            _ => None,
        }
    }

    fn candidates_for_compare(
        &self,
        field: Field,
        op: CompareOp,
        value: &Value,
    ) -> Option<Vec<u32>> {
        let numeric = numeric_from_value(value)?;
        match field {
            Field::Size => range_from_compare(&self.size_sorted, op, numeric as u64),
            Field::Created => range_from_compare(&self.created_sorted, op, numeric as u32),
            Field::Modified => range_from_compare(&self.modified_sorted, op, numeric as u32),
            Field::Accessed => range_from_compare(&self.accessed_sorted, op, numeric as u32),
            Field::Depth => range_from_compare(&self.depth_sorted, op, numeric as u16),
            _ => None,
        }
    }

    fn candidates_for_range(
        &self,
        field: Field,
        start: Option<&Value>,
        end: Option<&Value>,
    ) -> Option<Vec<u32>> {
        match field {
            Field::Size => range_between(
                &self.size_sorted,
                start.and_then(numeric_from_value).map(|v| v as u64),
                end.and_then(numeric_from_value).map(|v| v as u64),
            ),
            Field::Created => range_between(
                &self.created_sorted,
                start.and_then(numeric_from_value).map(|v| v as u32),
                end.and_then(numeric_from_value).map(|v| v as u32),
            ),
            Field::Modified => range_between(
                &self.modified_sorted,
                start.and_then(numeric_from_value).map(|v| v as u32),
                end.and_then(numeric_from_value).map(|v| v as u32),
            ),
            Field::Accessed => range_between(
                &self.accessed_sorted,
                start.and_then(numeric_from_value).map(|v| v as u32),
                end.and_then(numeric_from_value).map(|v| v as u32),
            ),
            Field::Depth => range_between(
                &self.depth_sorted,
                start.and_then(numeric_from_value).map(|v| v as u16),
                end.and_then(numeric_from_value).map(|v| v as u16),
            ),
            _ => None,
        }
    }

    fn candidates_for_is_flag(&self, flag: IsFlag) -> Option<Vec<u32>> {
        match flag {
            IsFlag::File => Some(self.files.clone()),
            IsFlag::Dir => Some(self.dirs.clone()),
            IsFlag::Hidden => Some(self.hidden.clone()),
            IsFlag::System => Some(self.system.clone()),
            IsFlag::Readonly => Some(self.readonly.clone()),
            IsFlag::Metadata => Some(self.metadata.clone()),
            IsFlag::Unknown => Some(self.unknown.clone()),
            IsFlag::NoExt => Some(self.noext.clone()),
            IsFlag::Empty => range_between(&self.size_sorted, Some(0), Some(0)),
            IsFlag::Large => range_from_compare(&self.size_sorted, CompareOp::Gte, 100_000_000),
            IsFlag::Huge => range_from_compare(&self.size_sorted, CompareOp::Gte, 1_000_000_000),
            IsFlag::Cleanable => Some(self.cleanable.clone()),
        }
    }

    fn ids_for_bool_field(&self, field: Field, flag: bool) -> &[u32] {
        if !flag {
            return &[];
        }
        match field {
            Field::Hidden => &self.hidden,
            Field::System => &self.system,
            Field::Readonly => &self.readonly,
            Field::Directory => &self.dirs,
            Field::Metadata => &self.metadata,
            _ => &[],
        }
    }

    fn candidates_for_group(&self, key: &str) -> Option<Vec<u32>> {
        self.by_group
            .iter()
            .find(|(group, _)| group.eq_ignore_ascii_case(key))
            .map(|(_, ids)| ids.clone())
    }
}

struct SearchIndexBuilder {
    source: Arc<FileTreeSet>,
    records: Vec<SearchRecord>,
}

impl SearchIndexBuilder {
    fn new(source: Arc<FileTreeSet>) -> Self {
        Self {
            source,
            records: Vec::new(),
        }
    }

    fn push_tree_set(&mut self) {
        let roots = self.source.root_refs();
        let mut stack = roots
            .into_iter()
            .rev()
            .map(|node_ref| (node_ref, None, 0u16))
            .collect::<Vec<_>>();

        while let Some((node_ref, parent_id, depth)) = stack.pop() {
            let Some(id) = self.push_record(node_ref, parent_id, depth) else {
                continue;
            };
            if let Some(tree) = self.source.tree(node_ref.tree_index) {
                let child_depth = depth.saturating_add(1);
                for child_id in tree
                    .child_ids(node_ref.node_id)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                {
                    stack.push((
                        NodeRef {
                            tree_index: node_ref.tree_index,
                            node_id: child_id,
                        },
                        Some(id),
                        child_depth,
                    ));
                }
            }
        }
    }

    fn push_record(
        &mut self,
        node_ref: NodeRef,
        parent_id: Option<u32>,
        depth: u16,
    ) -> Option<u32> {
        let (
            name,
            size,
            is_dir,
            is_metadata,
            safety_class,
            file_attributes,
            created_time,
            modified_time,
            accessed_time,
        ) = {
            let node = self.source.node(node_ref)?;
            (
                node.name.to_string(),
                node.size,
                node.is_dir(),
                node.is_metadata(),
                node.safety.class(),
                node.file_attributes,
                node.created_time,
                node.modified_time,
                node.accessed_time,
            )
        };
        let path = self
            .source
            .build_path(node_ref)
            .unwrap_or_else(|| name.clone());
        let id = self.records.len() as u32;
        let class = (!is_dir).then(|| {
            classify_file_parts(FileClassificationInput {
                name: &name,
                path: &path,
                is_dir,
                is_metadata,
                safety_class,
            })
        });
        let extension = if is_dir {
            String::new()
        } else {
            node_extension_from_class_or_name(&name, class.as_ref())
        };
        self.records.push(SearchRecord {
            id,
            node_ref,
            parent_id,
            name,
            size,
            is_dir,
            is_metadata,
            safety_class,
            file_attributes,
            created_time,
            modified_time,
            accessed_time,
            depth,
            drive: drive_for_path(&path),
            extension,
            primary: class.as_ref().map(|class| class.primary),
            usage: class.as_ref().map(|class| class.usage),
            group: class.as_ref().map(|class| class.group_name),
            family: class.as_ref().map(|class| class.family_name),
            confidence: class.as_ref().map(|class| class.confidence),
        });
        Some(id)
    }

    fn finish(self) -> SearchIndex {
        let mut index = SearchIndex {
            records: self.records,
            source: self.source,
            by_ext: HashMap::new(),
            by_category: HashMap::new(),
            by_usage: HashMap::new(),
            by_group: HashMap::new(),
            by_drive: HashMap::new(),
            files: Vec::new(),
            dirs: Vec::new(),
            hidden: Vec::new(),
            system: Vec::new(),
            readonly: Vec::new(),
            metadata: Vec::new(),
            unknown: Vec::new(),
            noext: Vec::new(),
            cleanable: Vec::new(),
            size_sorted: Vec::new(),
            created_sorted: Vec::new(),
            modified_sorted: Vec::new(),
            accessed_sorted: Vec::new(),
            depth_sorted: Vec::new(),
        };

        for record in &index.records {
            let id = record.id;
            if record.is_dir {
                index.dirs.push(id);
            } else {
                index.files.push(id);
            }
            if !record.extension.is_empty() {
                index
                    .by_ext
                    .entry(record.extension.clone())
                    .or_default()
                    .push(id);
            } else if !record.is_dir {
                index.noext.push(id);
            }
            if let Some(primary) = record.primary {
                index.by_category.entry(primary).or_default().push(id);
                if primary == PrimaryClass::Unknown {
                    index.unknown.push(id);
                }
            }
            if let Some(usage) = record.usage {
                index.by_usage.entry(usage).or_default().push(id);
                if matches!(
                    usage,
                    UsageClass::TemporaryFile
                        | UsageClass::BrowserCache
                        | UsageClass::BuildArtifact
                        | UsageClass::RecycleBin
                ) {
                    index.cleanable.push(id);
                }
            }
            if let Some(group) = record.group.as_ref() {
                index.by_group.entry(*group).or_default().push(id);
            }
            if let Some(drive) = record.drive {
                index.by_drive.entry(drive).or_default().push(id);
            }
            if record.file_attributes & FILE_ATTRIBUTE_HIDDEN != 0 {
                index.hidden.push(id);
            }
            if record.file_attributes & FILE_ATTRIBUTE_SYSTEM != 0 {
                index.system.push(id);
            }
            if record.file_attributes & FILE_ATTRIBUTE_READONLY != 0 {
                index.readonly.push(id);
            }
            if record.is_metadata {
                index.metadata.push(id);
            }
            index.size_sorted.push((record.size, id));
            index.created_sorted.push((record.created_time, id));
            index.modified_sorted.push((record.modified_time, id));
            index.accessed_sorted.push((record.accessed_time, id));
            index.depth_sorted.push((record.depth, id));
        }

        for values in index.by_ext.values_mut() {
            values.sort_unstable();
        }
        for values in index.by_category.values_mut() {
            values.sort_unstable();
        }
        for values in index.by_usage.values_mut() {
            values.sort_unstable();
        }
        for values in index.by_group.values_mut() {
            values.sort_unstable();
        }
        for values in index.by_drive.values_mut() {
            values.sort_unstable();
        }
        for ids in [
            &mut index.files,
            &mut index.dirs,
            &mut index.hidden,
            &mut index.system,
            &mut index.readonly,
            &mut index.metadata,
            &mut index.unknown,
            &mut index.noext,
            &mut index.cleanable,
        ] {
            ids.sort_unstable();
        }
        index.size_sorted.sort_unstable();
        index.created_sorted.sort_unstable();
        index.modified_sorted.sort_unstable();
        index.accessed_sorted.sort_unstable();
        index.depth_sorted.sort_unstable();
        index
    }
}

fn node_extension(name: &str) -> String {
    compound_extension(name)
        .or_else(|| normal_extension(name))
        .map(normalize_ext)
        .unwrap_or_default()
}

fn node_extension_from_class_or_name(name: &str, class: Option<&FileClass>) -> String {
    if let Some(class) = class
        && !class.filename_matched
    {
        let ext = class.extension_name.as_str();
        if !ext.is_empty() && ext != "unknown" && !ext.starts_with('[') {
            return normalize_ext(ext.trim_start_matches('.'));
        }
    }

    node_extension(name)
}

fn drive_for_path(path: &str) -> Option<char> {
    let bytes = path.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        .then(|| (bytes[0] as char).to_ascii_uppercase())
}

fn numeric_from_value(value: &Value) -> Option<i128> {
    match value {
        Value::Number(value) => Some(*value as i128),
        Value::SizeBytes(value) => Some(*value as i128),
        Value::Timestamp(value) => Some(*value as i128),
        _ => None,
    }
}

fn range_from_compare<T>(items: &[(T, u32)], op: CompareOp, value: T) -> Option<Vec<u32>>
where
    T: Copy + Ord,
{
    match op {
        CompareOp::Eq => range_between(items, Some(value), Some(value)),
        CompareOp::Ne => None,
        CompareOp::Gt => Some(
            items[upper_bound(items, value)..]
                .iter()
                .map(|(_, id)| *id)
                .collect(),
        ),
        CompareOp::Gte => Some(
            items[lower_bound(items, value)..]
                .iter()
                .map(|(_, id)| *id)
                .collect(),
        ),
        CompareOp::Lt => Some(
            items[..lower_bound(items, value)]
                .iter()
                .map(|(_, id)| *id)
                .collect(),
        ),
        CompareOp::Lte => Some(
            items[..upper_bound(items, value)]
                .iter()
                .map(|(_, id)| *id)
                .collect(),
        ),
    }
}

fn range_between<T>(items: &[(T, u32)], start: Option<T>, end: Option<T>) -> Option<Vec<u32>>
where
    T: Copy + Ord,
{
    let start_idx = start.map(|value| lower_bound(items, value)).unwrap_or(0);
    let end_idx = end
        .map(|value| upper_bound(items, value))
        .unwrap_or(items.len());
    if start_idx > end_idx {
        return Some(Vec::new());
    }
    let mut ids = items[start_idx..end_idx]
        .iter()
        .map(|(_, id)| *id)
        .collect::<Vec<_>>();
    ids.sort_unstable();
    Some(ids)
}

fn lower_bound<T: Copy + Ord>(items: &[(T, u32)], value: T) -> usize {
    items.partition_point(|(item, _)| *item < value)
}

fn upper_bound<T: Copy + Ord>(items: &[(T, u32)], value: T) -> usize {
    items.partition_point(|(item, _)| *item <= value)
}

fn intersect_ids(lhs: &[u32], rhs: &[u32]) -> Vec<u32> {
    if lhs.len() <= rhs.len() {
        let lhs = lhs.iter().copied().collect::<HashSet<_>>();
        rhs.iter().copied().filter(|id| lhs.contains(id)).collect()
    } else {
        let rhs = rhs.iter().copied().collect::<HashSet<_>>();
        lhs.iter().copied().filter(|id| rhs.contains(id)).collect()
    }
}

fn collect_visible_from_sorted<T>(
    sorted: &[(T, u32)],
    matched_ids: &[u32],
    order: SortOrder,
    limit: usize,
) -> Vec<u32>
where
    T: Copy + Ord,
{
    let matched = matched_ids.iter().copied().collect::<HashSet<_>>();
    let mut out = Vec::with_capacity(limit.min(matched_ids.len()));
    match order {
        SortOrder::Asc => {
            for (_, id) in sorted {
                if matched.contains(id) {
                    out.push(*id);
                    if out.len() == limit {
                        break;
                    }
                }
            }
        }
        SortOrder::Desc => {
            for (_, id) in sorted.iter().rev() {
                if matched.contains(id) {
                    out.push(*id);
                    if out.len() == limit {
                        break;
                    }
                }
            }
        }
    }
    out
}

fn category_from_name(value: &str) -> Option<PrimaryClass> {
    let key = value.to_ascii_lowercase();
    [
        PrimaryClass::Media,
        PrimaryClass::Document,
        PrimaryClass::Code,
        PrimaryClass::Archive,
        PrimaryClass::Executable,
        PrimaryClass::System,
        PrimaryClass::Cache,
        PrimaryClass::Database,
        PrimaryClass::DataScience,
        PrimaryClass::Model,
        PrimaryClass::Font,
        PrimaryClass::Design,
        PrimaryClass::Game,
        PrimaryClass::DiskImage,
        PrimaryClass::Virtualization,
        PrimaryClass::Security,
        PrimaryClass::Mail,
        PrimaryClass::Backup,
        PrimaryClass::Log,
        PrimaryClass::Unknown,
        PrimaryClass::NoExtension,
    ]
    .into_iter()
    .find(|class| primary_name(*class).eq_ignore_ascii_case(&key))
}

fn usage_from_name(value: &str) -> Option<UsageClass> {
    let key = value.to_ascii_lowercase();
    [
        UsageClass::Normal,
        UsageClass::UserDocument,
        UsageClass::SystemFile,
        UsageClass::TemporaryFile,
        UsageClass::BrowserCache,
        UsageClass::AppCache,
        UsageClass::DevDependency,
        UsageClass::BuildArtifact,
        UsageClass::GameData,
        UsageClass::VirtualMachineData,
        UsageClass::WslData,
        UsageClass::DockerData,
        UsageClass::RecycleBin,
        UsageClass::BackupData,
        UsageClass::MailData,
        UsageClass::Cleanable,
        UsageClass::Unknown,
    ]
    .into_iter()
    .find(|usage| usage_name(*usage).eq_ignore_ascii_case(&key))
}

fn drive_from_query(value: &str) -> Option<char> {
    let value = value.trim().trim_end_matches(':');
    let mut chars = value.chars();
    let drive = chars.next()?;
    if chars.next().is_some() || !drive.is_ascii_alphabetic() {
        return None;
    }
    Some(drive.to_ascii_uppercase())
}

fn type_group_key(value: &str) -> &str {
    let value = value.trim();
    if value.eq_ignore_ascii_case("video") {
        "Video"
    } else if value.eq_ignore_ascii_case("image") {
        "Image"
    } else if value.eq_ignore_ascii_case("audio") {
        "Audio"
    } else if value.eq_ignore_ascii_case("pdf") {
        "PDF"
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench_support::{BenchConfig, BenchStats, elapsed_ms, synthetic_bench_dataset};
    use crate::file_safety::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY};

    #[test]
    fn indexed_search_matches_keyword_ext_size_and_type() {
        let roots = vec![test_dir(
            "root",
            r"C:\root",
            0,
            vec![
                test_file("movie.mp4", r"C:\root\movie.mp4", 2_000_000_000),
                test_file("notes.txt", r"C:\root\docs\notes.txt", 10),
            ],
        )];
        let index = SearchIndex::build(&roots);

        assert_eq!(
            index.search("movie", 1_735_689_600).unwrap().total_matches,
            1
        );
        assert_eq!(
            index
                .search("ext:.mp4", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
        assert_eq!(
            index
                .search("size>1GB", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
        assert_eq!(
            index
                .search("type:video", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
    }

    #[test]
    fn indexed_search_accepts_full_width_colon_in_field_query() {
        let roots = vec![test_dir(
            "root",
            r"C:\root",
            0,
            vec![test_file("setup.exe", r"C:\root\setup.exe", 100)],
        )];
        let index = SearchIndex::build(&roots);

        assert_eq!(
            index
                .search("ext：exe", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
    }

    #[test]
    fn indexed_search_matches_is_flags_and_usage() {
        let mut hidden = test_file("hidden.tmp", r"C:\Users\a\AppData\Local\Temp\hidden.tmp", 0);
        hidden.file_attributes = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_READONLY;
        let index = SearchIndex::build(&[hidden]);

        assert_eq!(
            index
                .search("is:hidden", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
        assert_eq!(
            index
                .search("hidden:false", 1_735_689_600)
                .unwrap()
                .total_matches,
            0
        );
        assert_eq!(
            index
                .search("is:readonly", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
        assert_eq!(
            index
                .search("is:empty", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
        assert_eq!(
            index
                .search("usage:TemporaryFile", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
    }

    #[test]
    fn indexed_search_matches_drive_without_allocated_drive_strings() {
        let index = SearchIndex::build(&[
            test_file("c.txt", r"C:\root\c.txt", 1),
            test_file("d.txt", r"D:\root\d.txt", 1),
        ]);

        assert_eq!(
            index
                .search("drive:c", 1_735_689_600)
                .unwrap()
                .total_matches,
            1
        );
        assert_eq!(
            index
                .search("drive:e", 1_735_689_600)
                .unwrap()
                .total_matches,
            0
        );
    }

    #[test]
    fn search_record_size_regression() {
        assert!(
            std::mem::size_of::<SearchRecord>() <= 144,
            "SearchRecord should stay compact for million-file indexes"
        );
    }

    #[test]
    fn indexed_search_builds_from_compact_tree_source() {
        let roots = vec![test_dir(
            "root",
            r"C:\root",
            0,
            vec![test_dir(
                "docs",
                r"C:\root\docs",
                10,
                vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 10)],
            )],
        )];
        let trees = Arc::new(FileTreeSet::new(vec![FileTree::from_legacy_roots(
            42, &roots,
        )]));
        let index = SearchIndex::build_trees(Arc::clone(&trees));

        let output = index.search("docs ext:txt", 1_735_689_600).unwrap();

        assert_eq!(output.total_matches, 1);
        assert_eq!(output.results[0].path, r"C:\root\docs\notes.txt");
        assert_eq!(
            index.records[2].node_ref,
            NodeRef {
                tree_index: 0,
                node_id: 2
            }
        );
    }

    #[test]
    fn default_search_returns_all_matches() {
        let roots = (0..10_050)
            .map(|idx| {
                test_file(
                    &format!("file{idx}.txt"),
                    &format!(r"C:\root\file{idx}.txt"),
                    1,
                )
            })
            .collect::<Vec<_>>();
        let index = SearchIndex::build(&roots);

        let output = index.search("ext:txt", 1_735_689_600).unwrap();

        assert_eq!(output.total_matches, 10_050);
        assert_eq!(output.visible_matches, 10_050);
        assert_eq!(output.results.len(), 10_050);
        assert!(!output.truncated);
    }

    #[test]
    fn explicit_limit_truncates_results() {
        let roots = (0..120)
            .map(|idx| {
                test_file(
                    &format!("file{idx}.txt"),
                    &format!(r"C:\root\file{idx}.txt"),
                    1,
                )
            })
            .collect::<Vec<_>>();
        let index = SearchIndex::build(&roots);

        let output = index.search("ext:txt limit:25", 1_735_689_600).unwrap();

        assert_eq!(output.total_matches, 120);
        assert_eq!(output.visible_matches, 25);
        assert_eq!(output.results.len(), 25);
        assert!(output.truncated);
    }

    #[ignore]
    #[test]
    fn search_three_million_common_queries_under_half_second() {
        let roots = (0..3_000_000u32)
            .map(|idx| {
                let name = if idx % 3 == 0 {
                    format!("movie{idx}.mp4")
                } else {
                    format!("doc{idx}.txt")
                };
                let mut node = test_file(
                    &name,
                    &format!(r"C:\bench\{name}"),
                    600_000_000 + u64::from(idx % 1_000),
                );
                node.modified_time = 1_735_689_600 - (idx % 86_400);
                node
            })
            .collect::<Vec<_>>();
        let index = SearchIndex::build(&roots);
        let queries = [
            "ext:mp4 size>500MB sort:size desc limit:100",
            "category:Media sort:size desc limit:100",
            "modified:within(7d) limit:100",
        ];

        for query in queries {
            let started = Instant::now();
            let output = index.search(query, 1_735_689_600).unwrap();
            assert!(!output.results.is_empty());
            assert!(
                started.elapsed().as_millis() <= 500,
                "{query} took {:?}",
                started.elapsed()
            );
        }
    }

    #[ignore]
    #[test]
    fn bench_search_index_build_synthetic_million_files() {
        let config = BenchConfig::from_env();
        let file_count = config.file_count;

        let generation_started = Instant::now();
        let dataset = synthetic_bench_dataset(file_count);
        let generation_ms = elapsed_ms(generation_started.elapsed());
        let expected_records = dataset.expected_records;
        let roots = dataset.roots;

        eprintln!(
            "[DiskSight bench] synthetic_generation files={} records={} elapsed_ms={:.3} record_size_bytes={}",
            file_count,
            expected_records,
            generation_ms,
            std::mem::size_of::<SearchRecord>(),
        );

        for warmup in 0..config.warmups {
            let started = Instant::now();
            let index = SearchIndex::build(std::hint::black_box(roots.as_slice()));
            assert_eq!(index.records.len(), expected_records);
            std::hint::black_box(index.records.len());
            eprintln!(
                "[DiskSight bench] search_index_build warmup={} files={} records={} elapsed_ms={:.3}",
                warmup + 1,
                file_count,
                expected_records,
                elapsed_ms(started.elapsed()),
            );
        }

        let mut elapsed_samples = Vec::with_capacity(config.runs);
        for run in 0..config.runs {
            let started = Instant::now();
            let index = SearchIndex::build(std::hint::black_box(roots.as_slice()));
            let elapsed = started.elapsed();
            assert_eq!(index.records.len(), expected_records);
            std::hint::black_box(index.records.len());
            elapsed_samples.push(elapsed_ms(elapsed));
            eprintln!(
                "[DiskSight bench] search_index_build run={} files={} records={} elapsed_ms={:.3}",
                run + 1,
                file_count,
                expected_records,
                elapsed_ms(elapsed),
            );
        }

        let stats = BenchStats::from_samples(&elapsed_samples);
        let throughput = expected_records as f64 / (stats.median / 1000.0);
        eprintln!(
            "[DiskSight bench] search_index_build stats runs={} min_ms={:.3} max_ms={:.3} avg_ms={:.3} median_ms={:.3} throughput_records_per_s={:.0}",
            config.runs, stats.min, stats.max, stats.avg, stats.median, throughput,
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
