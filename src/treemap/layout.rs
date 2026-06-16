use crate::file_classification::{PrimaryClass, classify_file};
use crate::file_safety::{OperationPolicy, SafetyClass, policy_for};
use crate::ntfs::engine::{FileNode, NodeRef};

const AGGREGATE_KEY: &str = "__treemap_other__";
/// The default minimum visible side length for normal items.
const DEFAULT_MIN_NORMAL_VISIBLE_SIDE: f32 = 6.0;
/// The default minimum visible side length for aggregate items.
const DEFAULT_MIN_AGGREGATE_VISIBLE_SIDE: f32 = 4.0;
/// The default maximum number of aggregate items to show in the detail view.
const DEFAULT_AGGREGATE_DETAIL_ITEM_LIMIT: usize = 8;
/// The default minimum visible side length for aggregate items in the detail view.
const DEFAULT_AGGREGATE_DETAIL_MIN_VISIBLE_SIDE: f32 = 2.0;
/// The default gap between rectangles.
const DEFAULT_RECT_GAP: f32 = 1.0;
const HOVER_AGGREGATE_PREVIEW_LIMIT: usize = 3;
const DEFAULT_MIN_RECT_AREA: f32 =
    DEFAULT_MIN_NORMAL_VISIBLE_SIDE * DEFAULT_MIN_NORMAL_VISIBLE_SIDE;
const MIN_LABEL_RECT_WIDTH: f32 = 18.0;
const MIN_LABEL_RECT_HEIGHT: f32 = 12.0;

#[derive(Debug, Clone, Copy)]
pub struct TreemapConfig {
    pub max_rects: usize,
    pub min_rect_area: f32,
    pub max_labels: usize,
    pub min_normal_visible_side: f32,
    pub min_aggregate_visible_side: f32,
    pub aggregate_detail_item_limit: usize,
    pub aggregate_detail_min_visible_side: f32,
    pub preserve_all_items: bool,
    pub rect_gap: f32,
}

impl Default for TreemapConfig {
    fn default() -> Self {
        Self {
            max_rects: 5000,
            min_rect_area: DEFAULT_MIN_RECT_AREA,
            max_labels: 5000,
            min_normal_visible_side: DEFAULT_MIN_NORMAL_VISIBLE_SIDE,
            min_aggregate_visible_side: DEFAULT_MIN_AGGREGATE_VISIBLE_SIDE,
            aggregate_detail_item_limit: DEFAULT_AGGREGATE_DETAIL_ITEM_LIMIT,
            aggregate_detail_min_visible_side: DEFAULT_AGGREGATE_DETAIL_MIN_VISIBLE_SIDE,
            preserve_all_items: false,
            rect_gap: DEFAULT_RECT_GAP,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TreemapItem {
    pub key: String,
    pub node_ref: Option<NodeRef>,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
    pub is_metadata: bool,
    pub safety_class: SafetyClass,
    pub operation_policy: OperationPolicy,
    pub semantic_class: TreemapSemanticClass,
    pub is_aggregate: bool,
    pub aggregate_count: usize,
    aggregate_items: Vec<TreemapItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ItemKey {
    Real(NodeRef),
    Virtual(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreemapSemanticClass {
    Aggregate,
    Metadata,
    Directory,
    Primary(PrimaryClass),
}

impl TreemapItem {
    pub(crate) fn key_for_node_ref(node_ref: NodeRef) -> String {
        format!("node:{}:{}", node_ref.tree_index, node_ref.node_id)
    }

    pub fn new(key: impl Into<String>, name: impl Into<String>, size: u64) -> Self {
        let key = key.into();
        Self {
            path: key.clone(),
            key,
            node_ref: None,
            name: name.into(),
            size,
            is_dir: false,
            is_metadata: false,
            safety_class: SafetyClass::Normal,
            operation_policy: policy_for(SafetyClass::Normal),
            semantic_class: TreemapSemanticClass::Primary(PrimaryClass::Unknown),
            is_aggregate: false,
            aggregate_count: 0,
            aggregate_items: Vec::new(),
        }
    }

    pub fn from_node(node: &FileNode) -> Self {
        let semantic_class = semantic_class_for_node(node);
        Self {
            key: node
                .node_ref
                .map(Self::key_for_node_ref)
                .unwrap_or_else(|| node.path.clone()),
            node_ref: node.node_ref,
            name: if node.name.is_empty() {
                node.path.clone()
            } else {
                node.name.clone()
            },
            path: node.path.clone(),
            size: node.size,
            is_dir: node.is_dir,
            is_metadata: node.is_metadata,
            safety_class: node.safety.class(),
            operation_policy: node.safety.operation_policy(),
            semantic_class,
            is_aggregate: false,
            aggregate_count: 0,
            aggregate_items: Vec::new(),
        }
    }

    pub fn aggregate(items: Vec<TreemapItem>) -> Self {
        aggregate_item(items)
    }

    pub fn aggregate_items(&self) -> &[TreemapItem] {
        &self.aggregate_items
    }

    pub fn hover_snapshot(&self) -> Self {
        Self {
            key: self.key.clone(),
            node_ref: self.node_ref,
            name: self.name.clone(),
            path: self.path.clone(),
            size: self.size,
            is_dir: self.is_dir,
            is_metadata: self.is_metadata,
            safety_class: self.safety_class,
            operation_policy: self.operation_policy,
            semantic_class: self.semantic_class,
            is_aggregate: self.is_aggregate,
            aggregate_count: self.aggregate_count,
            aggregate_items: self
                .aggregate_items
                .iter()
                .take(HOVER_AGGREGATE_PREVIEW_LIMIT)
                .map(TreemapItem::hover_snapshot)
                .collect(),
        }
    }

    pub fn item_key(&self) -> ItemKey {
        self.node_ref
            .map(ItemKey::Real)
            .unwrap_or_else(|| ItemKey::Virtual(self.key.clone()))
    }
}

#[derive(Debug, Clone)]
pub struct TreemapDataset {
    pub items: Vec<TreemapItem>,
    pub total_size: u64,
    pub original_count: usize,
}

impl TreemapDataset {
    pub fn empty() -> Self {
        Self {
            items: Vec::new(),
            total_size: 0,
            original_count: 0,
        }
    }

    pub fn from_nodes(nodes: &[FileNode], config: TreemapConfig) -> Self {
        Self::from_items(nodes.iter().map(TreemapItem::from_node), config)
    }

    pub fn from_items(items: impl IntoIterator<Item = TreemapItem>, config: TreemapConfig) -> Self {
        let mut items: Vec<_> = items.into_iter().filter(|item| item.size > 0).collect();
        let original_count = items.len();

        items.sort_by(|lhs, rhs| {
            rhs.size
                .cmp(&lhs.size)
                .then_with(|| lhs.name.cmp(&rhs.name))
                .then_with(|| lhs.key.cmp(&rhs.key))
        });

        let total_size = items.iter().map(|item| item.size).sum();
        if items.is_empty() {
            return Self {
                items,
                total_size,
                original_count,
            };
        }

        let visible_limit = config.max_rects.max(1);
        if !config.preserve_all_items && items.len() > visible_limit {
            let aggregate_items = items.drain(visible_limit..).collect();
            items.push(aggregate_item(aggregate_items));
        }

        Self {
            items,
            total_size,
            original_count,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreemapBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl TreemapBounds {
    pub fn area(self) -> f32 {
        self.width.max(0.0) * self.height.max(0.0)
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x <= self.x + self.width && y <= self.y + self.height
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TreemapRect {
    pub item: TreemapItem,
    pub bounds: TreemapBounds,
    pub show_label: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TreemapLayout {
    pub rects: Vec<TreemapRect>,
    pub width: f32,
    pub height: f32,
    pub total_size: u64,
}

impl TreemapLayout {
    pub fn empty(width: f32, height: f32) -> Self {
        Self {
            rects: Vec::new(),
            width,
            height,
            total_size: 0,
        }
    }
}

pub fn layout_treemap(
    dataset: &TreemapDataset,
    width: f32,
    height: f32,
    config: TreemapConfig,
) -> TreemapLayout {
    if width <= 0.0 || height <= 0.0 || dataset.total_size == 0 || dataset.items.is_empty() {
        return TreemapLayout::empty(width.max(0.0), height.max(0.0));
    }

    if config.preserve_all_items {
        return layout_display_items(dataset.items.clone(), width, height, config)
            .unwrap_or_else(|| TreemapLayout::empty(width, height));
    }

    let max_visible_normals = max_visible_normal_count(dataset, width, height, config);
    find_largest_valid_layout(dataset, width, height, config, max_visible_normals)
        .unwrap_or_else(|| TreemapLayout::empty(width, height))
}

fn find_largest_valid_layout(
    dataset: &TreemapDataset,
    width: f32,
    height: f32,
    config: TreemapConfig,
    max_visible_normals: usize,
) -> Option<TreemapLayout> {
    let mut low = 0usize;
    let mut high = max_visible_normals;
    let mut best = None;

    while low <= high {
        let visible_normal_count = low + (high - low) / 2;
        if let Some(layout) =
            valid_layout_for_visible_count(dataset, width, height, config, visible_normal_count)
        {
            best = Some(layout);
            low = visible_normal_count.saturating_add(1);
        } else if visible_normal_count == 0 {
            break;
        } else {
            high = visible_normal_count - 1;
        }
    }

    best
}

fn valid_layout_for_visible_count(
    dataset: &TreemapDataset,
    width: f32,
    height: f32,
    config: TreemapConfig,
    visible_normal_count: usize,
) -> Option<TreemapLayout> {
    let display_items = display_items_for_visible_count(dataset, visible_normal_count);
    if display_items.is_empty() {
        return None;
    }

    let layout = layout_display_items(display_items, width, height, config)?;
    layout_respects_visible_side_floor(&layout, visible_normal_count, config).then_some(layout)
}

fn layout_display_items(
    display_items: Vec<TreemapItem>,
    width: f32,
    height: f32,
    config: TreemapConfig,
) -> Option<TreemapLayout> {
    let total_size: u64 = display_items.iter().map(|item| item.size).sum();
    if total_size == 0 {
        return Some(TreemapLayout::empty(width, height));
    }

    let weighted_items =
        weighted_items_for_display_items(&display_items, total_size, width, height, config);
    let mut rects = squarify_weighted_items(weighted_items, width, height);
    assign_labels(&mut rects, config);

    Some(TreemapLayout {
        rects,
        width,
        height,
        total_size,
    })
}

fn squarify_weighted_items(
    weighted_items: Vec<WeightedItem>,
    width: f32,
    height: f32,
) -> Vec<TreemapRect> {
    let mut bounds = TreemapBounds {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let mut rects = Vec::with_capacity(weighted_items.len());
    let mut row = Vec::new();
    let mut index = 0usize;

    while index < weighted_items.len() {
        let next = weighted_items[index].clone();
        let side = bounds.width.min(bounds.height).max(1.0);

        if row.is_empty() || worst_ratio_with(&row, next.area, side) <= worst_ratio(&row, side) {
            row.push(next);
            index += 1;
        } else {
            layout_row(&mut rects, &mut bounds, &row);
            row.clear();
        }
    }

    if !row.is_empty() {
        layout_row(&mut rects, &mut bounds, &row);
    }

    rects
}

pub fn hit_test(layout: &TreemapLayout, x: f32, y: f32) -> Option<&TreemapRect> {
    layout
        .rects
        .iter()
        .rev()
        .find(|rect| rect.bounds.contains(x, y))
}

#[derive(Debug, Clone)]
struct WeightedItem {
    item: TreemapItem,
    area: f32,
}

fn max_visible_normal_count(
    dataset: &TreemapDataset,
    width: f32,
    height: f32,
    config: TreemapConfig,
) -> usize {
    let normal_count = dataset
        .items
        .iter()
        .filter(|item| !item.is_aggregate)
        .count();
    if config.preserve_all_items {
        return normal_count;
    }

    let configured_limit = config.max_rects.max(1).min(normal_count);
    let min_rect_area = effective_min_rect_area(config);
    let rect_capacity = ((width.max(0.0) * height.max(0.0)) / min_rect_area)
        .floor()
        .max(1.0) as usize;
    let needs_aggregate = configured_limit < normal_count
        || rect_capacity < normal_count
        || dataset.items.iter().any(|item| item.is_aggregate);

    if needs_aggregate {
        configured_limit.min(rect_capacity.saturating_sub(1))
    } else {
        configured_limit.min(rect_capacity)
    }
}

fn display_items_for_visible_count(
    dataset: &TreemapDataset,
    visible_normal_count: usize,
) -> Vec<TreemapItem> {
    let mut visible = Vec::with_capacity(dataset.items.len().min(visible_normal_count + 1));
    let mut aggregate_items = Vec::new();
    let mut normal_visible = 0usize;

    for item in &dataset.items {
        if !item.is_aggregate && normal_visible < visible_normal_count {
            visible.push(item.clone());
            normal_visible += 1;
        } else {
            aggregate_items.push(item.clone());
        }
    }

    if !aggregate_items.is_empty() {
        visible.push(aggregate_item(aggregate_items));
    }

    visible
}

fn weighted_items_for_display_items(
    display_items: &[TreemapItem],
    total_size: u64,
    width: f32,
    height: f32,
    config: TreemapConfig,
) -> Vec<WeightedItem> {
    let total_area = width * height;
    if display_items.is_empty() || total_size == 0 || total_area <= 0.0 {
        return Vec::new();
    }

    if config.preserve_all_items {
        return weighted_items_with_detail_floor(
            display_items,
            total_size,
            total_area,
            detail_min_item_area(width, height, display_items.len(), config),
        );
    }

    let display_count = display_items.len();
    let mut allocated_area = 0.0f32;
    display_items
        .iter()
        .cloned()
        .enumerate()
        .map(|(idx, item)| {
            let area = if idx + 1 == display_count {
                (total_area - allocated_area).max(0.0)
            } else {
                ((item.size as f64 / total_size as f64) * total_area as f64) as f32
            };
            allocated_area += area;
            WeightedItem { item, area }
        })
        .filter(|item| item.area > 0.0)
        .collect()
}

fn weighted_items_with_detail_floor(
    display_items: &[TreemapItem],
    total_size: u64,
    total_area: f32,
    min_item_area: f32,
) -> Vec<WeightedItem> {
    if display_items.is_empty() {
        return Vec::new();
    }

    let display_count = display_items.len();
    let floor_area = min_item_area
        .max(0.0)
        .min(total_area / display_count as f32);
    let remaining_area = (total_area - floor_area * display_count as f32).max(0.0);
    let mut allocated_area = 0.0f32;

    display_items
        .iter()
        .cloned()
        .enumerate()
        .map(|(idx, item)| {
            let area = if idx + 1 == display_count {
                (total_area - allocated_area).max(0.0)
            } else {
                floor_area + ((item.size as f64 / total_size as f64) * remaining_area as f64) as f32
            };
            allocated_area += area;
            WeightedItem { item, area }
        })
        .filter(|item| item.area > 0.0)
        .collect()
}

fn detail_min_item_area(width: f32, height: f32, item_count: usize, config: TreemapConfig) -> f32 {
    if item_count == 0 {
        return 0.0;
    }

    let visible_side = config.aggregate_detail_min_visible_side.max(0.0);
    if visible_side <= 0.0 {
        return 0.0;
    }

    let layout_side = visible_side + config.rect_gap.max(0.0);
    let span = width.max(height).max(layout_side);
    (layout_side * span).min((width * height) / item_count as f32)
}

fn effective_min_rect_area(config: TreemapConfig) -> f32 {
    config.min_rect_area.max(1.0)
}

fn layout_respects_visible_side_floor(
    layout: &TreemapLayout,
    visible_normal_count: usize,
    config: TreemapConfig,
) -> bool {
    let min_normal_side = config.min_normal_visible_side.max(0.0);
    let min_aggregate_side = config.min_aggregate_visible_side.max(0.0);

    layout.rects.iter().all(|rect| {
        let visible_short_side = rendered_visible_short_side(rect.bounds, config.rect_gap);
        if rect.item.is_aggregate {
            visible_short_side >= min_aggregate_side || visible_normal_count <= 1
        } else {
            visible_short_side >= min_normal_side
        }
    })
}

fn rendered_visible_short_side(bounds: TreemapBounds, rect_gap: f32) -> f32 {
    rendered_visible_side(bounds.width, rect_gap)
        .min(rendered_visible_side(bounds.height, rect_gap))
}

fn rendered_visible_side(side: f32, rect_gap: f32) -> f32 {
    let side = side.max(0.0);
    let gap = rect_gap.max(0.0);
    if side <= gap {
        side
    } else {
        (side - gap).max(0.0)
    }
}

fn assign_labels(rects: &mut [TreemapRect], config: TreemapConfig) {
    for (idx, rect) in rects.iter_mut().enumerate() {
        rect.show_label = idx < config.max_labels
            && rect.bounds.width >= MIN_LABEL_RECT_WIDTH
            && rect.bounds.height >= MIN_LABEL_RECT_HEIGHT;
    }
}

fn aggregate_item(items: Vec<TreemapItem>) -> TreemapItem {
    let aggregate_items = flattened_aggregate_items(items);
    let size = aggregate_items
        .iter()
        .fold(0u64, |total, item| total.saturating_add(item.size));
    let count = aggregate_items
        .iter()
        .map(|item| item.aggregate_count.max(1))
        .sum();

    TreemapItem {
        key: aggregate_key_for_items(&aggregate_items, size, count),
        node_ref: None,
        name: format!("其他 {count} 项"),
        path: aggregate_parent_path(&aggregate_items),
        size,
        is_dir: false,
        is_metadata: false,
        safety_class: SafetyClass::Normal,
        operation_policy: policy_for(SafetyClass::Normal),
        semantic_class: TreemapSemanticClass::Aggregate,
        is_aggregate: true,
        aggregate_count: count,
        aggregate_items,
    }
}

fn semantic_class_for_node(node: &FileNode) -> TreemapSemanticClass {
    if node.is_metadata || node.safety.class() == SafetyClass::NtfsMetadata {
        return TreemapSemanticClass::Metadata;
    }

    if let Some(primary) = classification_primary_for_node(node) {
        return TreemapSemanticClass::Primary(primary);
    }

    let class = classify_file(node);
    if node.is_dir
        && matches!(
            class.primary,
            PrimaryClass::NoExtension | PrimaryClass::Unknown
        )
    {
        TreemapSemanticClass::Directory
    } else {
        TreemapSemanticClass::Primary(class.primary)
    }
}

fn classification_primary_for_node(node: &FileNode) -> Option<PrimaryClass> {
    if !node.path.starts_with("classification://") {
        return None;
    }

    node.path
        .split('/')
        .find_map(|segment| segment.strip_prefix("category:"))
        .or_else(|| Some(node.name.as_str()))
        .and_then(primary_for_classification_key)
}

fn primary_for_classification_key(key: &str) -> Option<PrimaryClass> {
    match normalized_classification_key(key).as_str() {
        "media" => Some(PrimaryClass::Media),
        "document" => Some(PrimaryClass::Document),
        "code" => Some(PrimaryClass::Code),
        "archive" => Some(PrimaryClass::Archive),
        "executable" => Some(PrimaryClass::Executable),
        "system" => Some(PrimaryClass::System),
        "cache" => Some(PrimaryClass::Cache),
        "database" => Some(PrimaryClass::Database),
        "datascience" => Some(PrimaryClass::DataScience),
        "model" => Some(PrimaryClass::Model),
        "font" => Some(PrimaryClass::Font),
        "design" => Some(PrimaryClass::Design),
        "game" => Some(PrimaryClass::Game),
        "diskimage" => Some(PrimaryClass::DiskImage),
        "virtualization" => Some(PrimaryClass::Virtualization),
        "security" => Some(PrimaryClass::Security),
        "mail" => Some(PrimaryClass::Mail),
        "backup" => Some(PrimaryClass::Backup),
        "log" => Some(PrimaryClass::Log),
        "unknown" => Some(PrimaryClass::Unknown),
        "noextension" => Some(PrimaryClass::NoExtension),
        _ => None,
    }
}

fn normalized_classification_key(key: &str) -> String {
    key.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

fn flattened_aggregate_items(items: Vec<TreemapItem>) -> Vec<TreemapItem> {
    let mut flattened = Vec::new();
    for item in items {
        flatten_aggregate_item(item, &mut flattened);
    }
    flattened
}

fn flatten_aggregate_item(item: TreemapItem, output: &mut Vec<TreemapItem>) {
    if item.is_aggregate && !item.aggregate_items.is_empty() {
        for child in item.aggregate_items {
            flatten_aggregate_item(child, output);
        }
    } else {
        output.push(item);
    }
}

fn aggregate_key_for_items(items: &[TreemapItem], size: u64, count: usize) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for item in items {
        for byte in item.key.as_bytes() {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= item.size;
        hash = hash.wrapping_mul(0x100000001b3);
    }

    format!("{AGGREGATE_KEY}:{count}:{size}:{hash:016x}")
}

fn aggregate_parent_path(items: &[TreemapItem]) -> String {
    let mut parents = items
        .iter()
        .filter_map(|item| parent_path(item_path_for_parent(item)))
        .filter(|path| !path.is_empty());
    let Some(first) = parents.next() else {
        return String::new();
    };

    if parents
        .all(|path| normalized_path_text(&path).eq_ignore_ascii_case(&normalized_path_text(&first)))
    {
        first
    } else {
        String::new()
    }
}

fn item_path_for_parent(item: &TreemapItem) -> &str {
    if item.path.trim().is_empty() {
        &item.key
    } else {
        &item.path
    }
}

fn parent_path(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return None;
    }

    let separator_index = trimmed
        .rfind('\\')
        .into_iter()
        .chain(trimmed.rfind('/'))
        .max()?;
    if separator_index == 0 {
        Some(trimmed[..=separator_index].to_string())
    } else {
        Some(trimmed[..separator_index].to_string())
    }
}

fn normalized_path_text(path: &str) -> String {
    let mut normalized = path.trim().replace('/', "\\");
    while normalized.len() > 1 && normalized.ends_with('\\') {
        normalized.pop();
    }
    normalized
}

#[cfg(test)]
fn aggregate_tail_nodes(nodes: &[FileNode], visible_count: usize) -> Vec<FileNode> {
    let mut nodes = nodes.to_vec();
    nodes.sort_by(|lhs, rhs| {
        rhs.size
            .cmp(&lhs.size)
            .then_with(|| lhs.name.cmp(&rhs.name))
            .then_with(|| lhs.path.cmp(&rhs.path))
    });
    nodes.into_iter().skip(visible_count).collect()
}

fn worst_ratio(row: &[WeightedItem], side: f32) -> f32 {
    if row.is_empty() {
        return f32::INFINITY;
    }

    let sum: f32 = row.iter().map(|item| item.area).sum();
    let min = row
        .iter()
        .map(|item| item.area)
        .fold(f32::INFINITY, f32::min)
        .max(0.0001);
    let max = row
        .iter()
        .map(|item| item.area)
        .fold(0.0f32, f32::max)
        .max(0.0001);
    let side_squared = side * side;
    let sum_squared = sum * sum;

    ((side_squared * max) / sum_squared).max(sum_squared / (side_squared * min))
}

fn worst_ratio_with(row: &[WeightedItem], next_area: f32, side: f32) -> f32 {
    let mut candidate = row.to_vec();
    candidate.push(WeightedItem {
        item: TreemapItem::new("", "", 0),
        area: next_area,
    });
    worst_ratio(&candidate, side)
}

fn layout_row(rects: &mut Vec<TreemapRect>, bounds: &mut TreemapBounds, row: &[WeightedItem]) {
    if row.is_empty() || bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }

    let row_area: f32 = row.iter().map(|item| item.area).sum();
    if row_area <= 0.0 {
        return;
    }

    // Squarified treemap: 行/列沿当前剩余区域的"短边"展开，
    // 这样得到的子矩形长宽比最接近 1（正方形）。
    // 短边为 width 时：横向铺一行（高 = row_area / width）
    // 短边为 height 时：纵向铺一列（宽 = row_area / height）
    if bounds.width <= bounds.height {
        // 行沿水平方向铺开，高度由 row_area 决定
        let row_height = (row_area / bounds.width.max(0.0001)).clamp(0.0, bounds.height);
        let mut x = bounds.x;
        let mut remaining_width = bounds.width;
        for (idx, item) in row.iter().enumerate() {
            let width = if idx + 1 == row.len() {
                remaining_width
            } else {
                (item.area / row_height.max(0.0001)).clamp(0.0, remaining_width)
            };
            rects.push(TreemapRect {
                item: item.item.clone(),
                bounds: TreemapBounds {
                    x,
                    y: bounds.y,
                    width,
                    height: row_height,
                },
                show_label: false,
            });
            x += width;
            remaining_width = (bounds.x + bounds.width - x).max(0.0);
        }
        bounds.y += row_height;
        bounds.height = (bounds.height - row_height).max(0.0);
    } else {
        // 列沿垂直方向铺开，宽度由 row_area 决定
        let column_width = (row_area / bounds.height.max(0.0001)).clamp(0.0, bounds.width);
        let mut y = bounds.y;
        let mut remaining_height = bounds.height;
        for (idx, item) in row.iter().enumerate() {
            let height = if idx + 1 == row.len() {
                remaining_height
            } else {
                (item.area / column_width.max(0.0001)).clamp(0.0, remaining_height)
            };
            rects.push(TreemapRect {
                item: item.item.clone(),
                bounds: TreemapBounds {
                    x: bounds.x,
                    y,
                    width: column_width,
                    height,
                },
                show_label: false,
            });
            y += height;
            remaining_height = (bounds.y + bounds.height - y).max(0.0);
        }
        bounds.x += column_width;
        bounds.width = (bounds.width - column_width).max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ItemKey, TreemapBounds, TreemapConfig, TreemapDataset, TreemapItem, TreemapRect,
        TreemapSemanticClass, aggregate_tail_nodes, assign_labels, layout_treemap,
        rendered_visible_short_side,
    };
    use crate::file_classification::PrimaryClass;
    use crate::ntfs::engine::{FileNode, NodeRef};

    const MIN_RENDERABLE_RECT_SIDE: f32 = 6.0;
    const MIN_RENDERABLE_RECT_AREA: f32 = MIN_RENDERABLE_RECT_SIDE * MIN_RENDERABLE_RECT_SIDE;

    #[test]
    fn default_config_uses_six_pixel_rect_area_budget() {
        let config = TreemapConfig::default();

        assert_eq!(config.min_rect_area, MIN_RENDERABLE_RECT_AREA);
        assert_eq!(config.max_rects, 5000);
        assert_eq!(config.min_normal_visible_side, MIN_RENDERABLE_RECT_SIDE);
        assert_eq!(config.min_aggregate_visible_side, 4.0);
        assert_eq!(config.aggregate_detail_item_limit, 8);
        assert_eq!(config.aggregate_detail_min_visible_side, 2.0);
        assert!(!config.preserve_all_items);
        assert_eq!(config.rect_gap, 1.0);
    }

    #[test]
    fn treemap_item_carries_file_primary_class_for_semantic_color() {
        let item = TreemapItem::from_node(&test_node("movie.mkv", r"C:\media\movie.mkv", 100));

        assert_eq!(
            item.semantic_class,
            TreemapSemanticClass::Primary(PrimaryClass::Media)
        );
    }

    #[test]
    fn treemap_item_uses_node_ref_as_real_identity_key() {
        let node_ref = NodeRef {
            tree_index: 7,
            node_id: 42,
        };
        let mut node = test_node("movie.mkv", r"C:\media\movie.mkv", 100);
        node.node_ref = Some(node_ref);

        let item = TreemapItem::from_node(&node);

        assert_eq!(item.key, TreemapItem::key_for_node_ref(node_ref));
        assert_eq!(item.item_key(), ItemKey::Real(node_ref));
        assert_eq!(item.path, r"C:\media\movie.mkv");
    }

    #[test]
    fn regular_directories_use_directory_semantic_color_class() {
        let item = TreemapItem::from_node(&test_dir("docs", r"C:\root\docs", 100, Vec::new()));

        assert_eq!(item.semantic_class, TreemapSemanticClass::Directory);
    }

    #[test]
    fn classification_virtual_nodes_keep_category_semantic_color_class() {
        let item = TreemapItem::from_node(&test_dir(
            "Code",
            "classification://root/category:code",
            100,
            Vec::new(),
        ));

        assert_eq!(
            item.semantic_class,
            TreemapSemanticClass::Primary(PrimaryClass::Code)
        );
    }

    #[test]
    fn layout_aggregates_tiny_normal_items_below_visible_side_floor() {
        let config = TreemapConfig::default();
        let dataset = TreemapDataset::from_items(
            [
                TreemapItem::new("large", "large", 999),
                TreemapItem::new("tiny", "tiny", 1),
            ],
            config,
        );

        let layout = layout_treemap(&dataset, 1000.0, 600.0, config);

        assert!(layout.rects.iter().all(|rect| rect.item.key != "tiny"));

        let large = layout
            .rects
            .iter()
            .find(|rect| rect.item.key == "large")
            .expect("large item should remain visible");
        assert!(
            rendered_visible_short_side(large.bounds, config.rect_gap)
                >= config.min_normal_visible_side
        );

        let aggregate = layout
            .rects
            .iter()
            .find(|rect| rect.item.is_aggregate)
            .expect("tiny item should be aggregated");
        assert!(
            aggregate
                .item
                .aggregate_items()
                .iter()
                .any(|item| item.key == "tiny")
        );
        assert!(
            rendered_visible_short_side(aggregate.bounds, config.rect_gap)
                < config.min_aggregate_visible_side,
            "single aggregate fallback should allow a tiny aggregate, got {:?}",
            aggregate.bounds
        );
    }

    #[test]
    fn visible_normal_rects_respect_configured_rendered_side_floor() {
        let config = TreemapConfig::default();
        let items = [
            TreemapItem::new("large-0", "large-0", 1000),
            TreemapItem::new("large-1", "large-1", 900),
            TreemapItem::new("large-2", "large-2", 800),
            TreemapItem::new("large-3", "large-3", 700),
        ]
        .into_iter()
        .chain((0..120).map(|idx| TreemapItem::new(format!("tiny-{idx}"), "tiny", 1)));
        let dataset = TreemapDataset::from_items(items, config);

        let layout = layout_treemap(&dataset, 120.0, 120.0, config);
        let normal_rects = layout
            .rects
            .iter()
            .filter(|rect| !rect.item.is_aggregate)
            .collect::<Vec<_>>();

        assert!(!normal_rects.is_empty());
        for rect in normal_rects {
            assert!(
                rendered_visible_short_side(rect.bounds, config.rect_gap)
                    >= config.min_normal_visible_side,
                "normal rect should respect visible side floor: {:?}",
                rect
            );
        }
    }

    #[test]
    fn preserve_all_items_keeps_extreme_small_items_visible_without_aggregate() {
        let config = TreemapConfig {
            preserve_all_items: true,
            ..TreemapConfig::default()
        };
        let dataset = TreemapDataset::from_items(
            [
                TreemapItem::new("large", "large", 999),
                TreemapItem::new("tiny", "tiny", 1),
            ],
            config,
        );

        let layout = layout_treemap(&dataset, 1000.0, 600.0, config);

        assert_eq!(layout.rects.len(), 2);
        assert!(layout.rects.iter().all(|rect| !rect.item.is_aggregate));
        assert!(layout.rects.iter().any(|rect| rect.item.key == "large"));

        let tiny = layout
            .rects
            .iter()
            .find(|rect| rect.item.key == "tiny")
            .expect("detail mode should preserve the tiny item");
        assert!(
            rendered_visible_short_side(tiny.bounds, config.rect_gap)
                >= config.aggregate_detail_min_visible_side,
            "tiny detail rect should be visibly selectable: {:?}",
            tiny.bounds
        );
    }

    #[test]
    fn aggregate_detail_floor_keeps_nested_tail_visible_next_to_dominant_item() {
        let dataset_config = TreemapConfig {
            max_rects: TreemapConfig::default().aggregate_detail_item_limit,
            ..TreemapConfig::default()
        };
        let layout_config = TreemapConfig {
            preserve_all_items: true,
            ..TreemapConfig::default()
        };
        let dataset = TreemapDataset::from_items(
            std::iter::once(TreemapItem::new("large", "large", 1_000_000_000)).chain(
                (0..10)
                    .map(|idx| TreemapItem::new(format!("tiny-{idx}"), format!("tiny-{idx}"), 1)),
            ),
            dataset_config,
        );

        let layout = layout_treemap(&dataset, 1000.0, 600.0, layout_config);

        let tail = layout
            .rects
            .iter()
            .find(|rect| rect.item.is_aggregate)
            .expect("overflowing tiny files should remain grouped in an enterable tail");
        assert!(
            rendered_visible_short_side(tail.bounds, layout_config.rect_gap)
                >= layout_config.aggregate_detail_min_visible_side,
            "nested aggregate tail should remain visibly selectable: {:?}",
            tail.bounds
        );
    }

    #[test]
    fn hover_snapshot_keeps_small_aggregate_preview_without_cloning_all_children() {
        let aggregate = TreemapItem::aggregate(vec![
            TreemapItem::new("large", "large", 999),
            TreemapItem::new("middle", "middle", 100),
            TreemapItem::new("small", "small", 10),
            TreemapItem::new("tiny", "tiny", 1),
        ]);

        let snapshot = aggregate.hover_snapshot();

        assert!(snapshot.is_aggregate);
        assert_eq!(snapshot.aggregate_count, 4);
        assert_eq!(
            snapshot
                .aggregate_items()
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["large", "middle", "small"]
        );
    }

    #[test]
    fn layout_aggregates_tail_by_dense_area_budget() {
        let items =
            (0..2000).map(|idx| TreemapItem::new(format!("item-{idx}"), idx.to_string(), 1));
        let dataset = TreemapDataset::from_items(items, TreemapConfig::default());

        let layout = layout_treemap(&dataset, 64.0, 64.0, TreemapConfig::default());

        assert!(layout.rects.len() < dataset.original_count);
        assert!(layout.rects.iter().any(|rect| rect.item.is_aggregate));
        assert!(
            layout.rects.len() <= (64.0 * 64.0 / MIN_RENDERABLE_RECT_AREA) as usize,
            "visible rects should respect dense area budget: {}",
            layout.rects.len()
        );
    }

    #[test]
    fn dataset_aggregate_preserves_sorted_tail_items() {
        let dataset = TreemapDataset::from_items(
            [
                TreemapItem::new("root\\largest", "largest", 400),
                TreemapItem::new("root\\smallest", "smallest", 10),
                TreemapItem::new("root\\middle", "middle", 200),
                TreemapItem::new("root\\small", "small", 20),
            ],
            TreemapConfig {
                max_rects: 2,
                ..TreemapConfig::default()
            },
        );

        let aggregate = dataset
            .items
            .iter()
            .find(|item| item.is_aggregate)
            .expect("tail items should be aggregated");

        assert_eq!(aggregate.name, "其他 2 项");
        assert_eq!(aggregate.path, "root");
        assert_eq!(aggregate.aggregate_count, 2);
        assert_eq!(aggregate.size, 30);
        assert_eq!(
            aggregate
                .aggregate_items()
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["small", "smallest"]
        );
    }

    #[test]
    fn viewport_aggregate_preserves_enterable_items() {
        let items =
            (0..2000).map(|idx| TreemapItem::new(format!("item-{idx}"), idx.to_string(), 1));
        let dataset = TreemapDataset::from_items(items, TreemapConfig::default());

        let layout = layout_treemap(&dataset, 64.0, 64.0, TreemapConfig::default());
        let aggregate = layout
            .rects
            .iter()
            .find(|rect| rect.item.is_aggregate)
            .expect("small viewport should aggregate hidden items");

        assert_eq!(
            aggregate.item.aggregate_items().len(),
            aggregate.item.aggregate_count
        );
        assert!(!aggregate.item.aggregate_items().is_empty());
    }

    #[test]
    fn label_assignment_accepts_dense_readable_rectangles() {
        let mut rects = vec![TreemapRect {
            item: TreemapItem::new("tiny", "tiny", 1),
            bounds: TreemapBounds {
                x: 0.0,
                y: 0.0,
                width: 18.0,
                height: 12.0,
            },
            show_label: false,
        }];

        assign_labels(&mut rects, TreemapConfig::default());

        assert!(rects[0].show_label);
    }

    #[test]
    fn aggregate_tail_nodes_returns_sorted_tail_items() {
        let nodes = vec![
            test_node("largest", "root\\largest", 400),
            test_node("smallest", "root\\smallest", 10),
            test_node("middle", "root\\middle", 200),
            test_node("small", "root\\small", 20),
        ];

        let tail = aggregate_tail_nodes(&nodes, 2);

        assert_eq!(
            tail.iter()
                .map(|node| node.name.as_str())
                .collect::<Vec<_>>(),
            vec!["small", "smallest"]
        );
    }

    fn test_node(name: &str, path: &str, size: u64) -> FileNode {
        let mut node =
            FileNode::synthetic_root(name.to_string(), path.to_string(), size, Vec::new());
        node.is_dir = false;
        node.file_attributes = 0;
        node
    }

    fn test_dir(name: &str, path: &str, size: u64, children: Vec<FileNode>) -> FileNode {
        FileNode::synthetic_root(name.to_string(), path.to_string(), size, children)
    }
}
