use super::layout::{
    ItemKey, TreemapBounds, TreemapConfig, TreemapDataset, TreemapItem, TreemapRect,
    TreemapSemanticClass, layout_treemap,
};
use crate::file_classification::PrimaryClass;
use crate::file_safety::safety_badge_text;
use crate::ntfs::engine::{FileNode, NodeRef};
use gpui::{
    App, BorderStyle, Bounds, BoxShadow, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, Rgba,
    SharedString, TextAlign, TextStyle, Window, point, px, rgb, size,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const TREEMAP_RECT_RADIUS: f32 = 1.0;
const TREEMAP_RECT_BORDER: f32 = 1.0;
const TREEMAP_HOVER_BORDER: f32 = 1.0;
const TREEMAP_SELECTED_BORDER: f32 = 2.0;
const TREEMAP_HOVER_TRANSITION_MS: u64 = 160;
const TREEMAP_MIN_VISIBLE_RECT_SIDE: f32 = 6.0;
const TREEMAP_DIMMED_OPACITY: f32 = 0.32;
const TREEMAP_LABEL_FONT_SIZE: f32 = 10.0;
const TREEMAP_LABEL_LINE_HEIGHT_RATIO: f32 = 1.1;
const TREEMAP_LABEL_GAP_RATIO: f32 = 0.0;
const TREEMAP_LABEL_HORIZONTAL_PADDING: f32 = 2.0;
const TREEMAP_LABEL_VERTICAL_PADDING_RATIO: f32 = 0.1;
const TREEMAP_EXPANDED_HEADER_HEIGHT: f32 = 24.0;
const TREEMAP_EXPANDED_MIN_CONTENT_SIDE: f32 = TREEMAP_MIN_VISIBLE_RECT_SIDE;
const TREEMAP_TOOLTIP_WIDTH: f32 = 360.0;
const TREEMAP_TOOLTIP_PADDING: f32 = 10.0;
const TREEMAP_TOOLTIP_LINE_HEIGHT: f32 = 18.0;
const TREEMAP_TOOLTIP_FONT_SIZE: f32 = 12.0;
const TREEMAP_TOOLTIP_OFFSET_X: f32 = 14.0;
const TREEMAP_TOOLTIP_OFFSET_Y: f32 = 18.0;
const TREEMAP_TOOLTIP_EDGE_PADDING: f32 = 8.0;
const TREEMAP_TOOLTIP_RADIUS: f32 = 6.0;
const TREEMAP_TOOLTIP_MAX_PATH_LINES: usize = 6;
const TREEMAP_LEGEND_MAX_ITEMS: usize = 8;
const TREEMAP_LEGEND_WIDTH: f32 = 188.0;
const TREEMAP_LEGEND_PADDING: f32 = 8.0;
const TREEMAP_LEGEND_LINE_HEIGHT: f32 = 18.0;
const TREEMAP_LEGEND_FONT_SIZE: f32 = 11.0;
const TREEMAP_LEGEND_TITLE_HEIGHT: f32 = 18.0;
const TREEMAP_LEGEND_SWATCH_SIZE: f32 = 9.0;
const TREEMAP_LEGEND_EDGE_PADDING: f32 = 8.0;
const TREEMAP_LEGEND_MIN_CANVAS_WIDTH: f32 = 320.0;
const TREEMAP_LEGEND_MIN_CANVAS_HEIGHT: f32 = 132.0;
const TREEMAP_AGGREGATE_COLOR: u32 = 0x9aa4b2;
const TREEMAP_METADATA_COLOR: u32 = 0xc4c9d3;
const TREEMAP_DARK_LABEL_COLOR: u32 = 0x111827;
const TREEMAP_LIGHT_LABEL_COLOR: u32 = 0xffffff;
pub(crate) const TREEMAP_BACKGROUND_COLOR: u32 = 0xffffff;
const TREEMAP_DIRECTORY_COLOR: u32 = 0x64748b;
const TREEMAP_SEMANTIC_VARIANTS: [f32; 5] = [-0.07, -0.035, 0.0, 0.045, 0.085];

pub(crate) const TREEMAP_SINGLE_CLICK_DELAY_MS: u64 = 200;
pub(crate) const TREEMAP_TOOLTIP_DELAY_MS: u64 = 500;

#[derive(Debug, Clone)]
pub(crate) struct LayoutCache {
    pub(crate) generation: u64,
    pub(crate) viewport: (u32, u32),
    pub(crate) layout: VisibleTreemapLayout,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VisibleTreemapLayout {
    rects: Vec<VisibleTreemapRect>,
    width: f32,
    height: f32,
    total_size: u64,
}

impl VisibleTreemapLayout {
    fn empty(width: f32, height: f32) -> Self {
        Self {
            rects: Vec::new(),
            width,
            height,
            total_size: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct VisibleTreemapRect {
    item: TreemapItem,
    bounds: TreemapBounds,
    show_label: bool,
    depth: usize,
    color_index: Option<usize>,
    expanded: bool,
    header_bounds: Option<TreemapBounds>,
    content_bounds: Option<TreemapBounds>,
}

#[derive(Debug, Clone)]
pub(crate) struct HoverTransition {
    pub(crate) visual_key: Option<ItemKey>,
    pub(crate) started_at: Instant,
    pub(crate) from: f32,
    pub(crate) to: f32,
}

impl HoverTransition {
    pub(crate) fn idle() -> Self {
        Self {
            visual_key: None,
            started_at: Instant::now(),
            from: 0.0,
            to: 0.0,
        }
    }

    pub(crate) fn progress_at(&self, now: Instant) -> f32 {
        let duration = Duration::from_millis(TREEMAP_HOVER_TRANSITION_MS);
        let raw = (now.duration_since(self.started_at).as_secs_f32() / duration.as_secs_f32())
            .clamp(0.0, 1.0);
        self.from + (self.to - self.from) * ease_out_cubic(raw)
    }

    pub(crate) fn is_animating(&self, now: Instant) -> bool {
        (self.from - self.to).abs() > f32::EPSILON
            && now.duration_since(self.started_at)
                < Duration::from_millis(TREEMAP_HOVER_TRANSITION_MS)
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

#[derive(Debug, Clone)]
pub(crate) struct HoverTooltipSnapshot {
    pub(crate) item: TreemapItem,
    pub(crate) cursor_position: gpui::Point<gpui::Pixels>,
    pub(crate) hovered_since: Instant,
    pub(crate) context_total_size: u64,
    pub(crate) interaction_hint: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TreemapLabelMetrics {
    name_font_size: f32,
    size_font_size: f32,
    name_line_height: f32,
    size_line_height: f32,
    line_gap: f32,
    horizontal_padding: f32,
    vertical_padding: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LabelMode {
    None,
    SingleLine,
    DoubleLine,
}

#[derive(Debug, Clone, PartialEq)]
struct TooltipDisplayLine {
    text: String,
    primary: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct TreemapLegendEntry {
    semantic_class: TreemapSemanticClass,
    size: u64,
}

pub(crate) fn find_node_by_path<'a>(nodes: &'a [FileNode], path: &str) -> Option<&'a FileNode> {
    let mut stack: Vec<&FileNode> = nodes.iter().collect();
    while let Some(node) = stack.pop() {
        if node.path == path {
            return Some(node);
        }
        stack.extend(node.children.iter());
    }
    None
}

pub(crate) fn find_node_by_ref(nodes: &[FileNode], node_ref: NodeRef) -> Option<&FileNode> {
    let mut stack: Vec<&FileNode> = nodes.iter().collect();
    while let Some(node) = stack.pop() {
        if node.node_ref == Some(node_ref) {
            return Some(node);
        }
        stack.extend(node.children.iter());
    }
    None
}

pub(crate) fn build_visible_treemap_layout(
    dataset: &TreemapDataset,
    roots: &[FileNode],
    expanded_node_refs: &HashSet<NodeRef>,
    width: f32,
    height: f32,
    config: TreemapConfig,
) -> VisibleTreemapLayout {
    let base_layout = layout_treemap(dataset, width, height, config);
    if base_layout.rects.is_empty() {
        return VisibleTreemapLayout::empty(base_layout.width, base_layout.height);
    }

    let mut layout = VisibleTreemapLayout {
        rects: Vec::new(),
        width: base_layout.width,
        height: base_layout.height,
        total_size: base_layout.total_size,
    };
    append_visible_treemap_rects(
        &mut layout.rects,
        &base_layout.rects,
        0.0,
        0.0,
        roots,
        expanded_node_refs,
        config,
        0,
        None,
    );
    layout
}

fn append_visible_treemap_rects(
    output: &mut Vec<VisibleTreemapRect>,
    rects: &[TreemapRect],
    offset_x: f32,
    offset_y: f32,
    roots: &[FileNode],
    expanded_node_refs: &HashSet<NodeRef>,
    config: TreemapConfig,
    depth: usize,
    parent_color_index: Option<usize>,
) {
    for rect in rects {
        let bounds = offset_bounds(
            spaced_bounds(rect.bounds, config.rect_gap),
            offset_x,
            offset_y,
        );
        let color_index = visible_palette_index_for_item(&rect.item, parent_color_index);
        let mut visible_rect = VisibleTreemapRect {
            item: rect.item.clone(),
            bounds,
            show_label: rect.show_label,
            depth,
            color_index,
            expanded: false,
            header_bounds: None,
            content_bounds: None,
        };

        if rect
            .item
            .node_ref
            .is_some_and(|node_ref| expanded_node_refs.contains(&node_ref))
            && let Some(node) = expandable_node_for_item(roots, &rect.item)
            && let Some((header_bounds, content_bounds)) = expanded_item_regions(bounds)
        {
            let child_dataset = TreemapDataset::from_nodes(&node.children, config);
            let child_layout = layout_treemap(
                &child_dataset,
                content_bounds.width,
                content_bounds.height,
                config,
            );

            if !child_layout.rects.is_empty() {
                visible_rect.expanded = true;
                visible_rect.header_bounds = Some(header_bounds);
                visible_rect.content_bounds = Some(content_bounds);
                output.push(visible_rect);
                append_visible_treemap_rects(
                    output,
                    &child_layout.rects,
                    content_bounds.x,
                    content_bounds.y,
                    roots,
                    expanded_node_refs,
                    config,
                    depth + 1,
                    color_index,
                );
                continue;
            }
        }

        output.push(visible_rect);
    }
}

fn expanded_item_regions(bounds: TreemapBounds) -> Option<(TreemapBounds, TreemapBounds)> {
    if bounds.width < TREEMAP_EXPANDED_MIN_CONTENT_SIDE
        || bounds.height < TREEMAP_EXPANDED_HEADER_HEIGHT + TREEMAP_EXPANDED_MIN_CONTENT_SIDE
    {
        return None;
    }

    let header_bounds = TreemapBounds {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: TREEMAP_EXPANDED_HEADER_HEIGHT,
    };
    let content_bounds = TreemapBounds {
        x: bounds.x,
        y: bounds.y + TREEMAP_EXPANDED_HEADER_HEIGHT,
        width: bounds.width,
        height: bounds.height - TREEMAP_EXPANDED_HEADER_HEIGHT,
    };
    Some((header_bounds, content_bounds))
}

pub(crate) fn is_expandable_item(roots: &[FileNode], item: &TreemapItem) -> bool {
    expandable_node_for_item(roots, item).is_some()
}

fn expandable_node_for_item<'a>(roots: &'a [FileNode], item: &TreemapItem) -> Option<&'a FileNode> {
    if item.is_aggregate || !item.is_dir {
        return None;
    }

    let node = find_node_for_item(roots, item)?;
    node.children
        .iter()
        .any(|child| child.size > 0)
        .then_some(node)
}

pub(crate) fn find_node_for_item<'a>(
    roots: &'a [FileNode],
    item: &TreemapItem,
) -> Option<&'a FileNode> {
    item.node_ref
        .and_then(|node_ref| find_node_by_ref(roots, node_ref))
        .or_else(|| find_node_by_path(roots, &item.path))
}

pub(crate) fn collapse_expanded_item(
    roots: &[FileNode],
    expanded_node_refs: &mut HashSet<NodeRef>,
    item: &TreemapItem,
) {
    let Some(item_ref) = item.node_ref else {
        return;
    };

    let mut descendant_refs = HashSet::new();
    if let Some(node) = find_node_for_item(roots, item) {
        collect_descendant_node_refs(node, &mut descendant_refs);
    }

    expanded_node_refs
        .retain(|expanded| expanded != &item_ref && !descendant_refs.contains(expanded));
}

fn collect_descendant_node_refs(node: &FileNode, output: &mut HashSet<NodeRef>) {
    let mut stack: Vec<&FileNode> = node.children.iter().collect();
    while let Some(child) = stack.pop() {
        if let Some(node_ref) = child.node_ref {
            output.insert(node_ref);
        }
        stack.extend(child.children.iter());
    }
}

fn offset_bounds(bounds: TreemapBounds, offset_x: f32, offset_y: f32) -> TreemapBounds {
    TreemapBounds {
        x: bounds.x + offset_x,
        y: bounds.y + offset_y,
        width: bounds.width,
        height: bounds.height,
    }
}

pub(crate) fn hovered_item_for_event(
    layout: &VisibleTreemapLayout,
    bounds: Bounds<gpui::Pixels>,
    event: &MouseMoveEvent,
) -> Option<TreemapItem> {
    if !bounds.contains(&event.position) {
        return None;
    }

    let local_x = (event.position.x - bounds.origin.x).as_f32();
    let local_y = (event.position.y - bounds.origin.y).as_f32();
    hit_test_visible_layout(layout, local_x, local_y).map(TreemapItem::hover_snapshot)
}

pub(crate) fn is_treemap_open_gesture(
    event: &MouseDownEvent,
    bounds: Bounds<gpui::Pixels>,
) -> bool {
    event.button == MouseButton::Left && event.click_count >= 2 && bounds.contains(&event.position)
}

pub(crate) fn is_treemap_expand_gesture(
    event: &MouseDownEvent,
    bounds: Bounds<gpui::Pixels>,
) -> bool {
    event.button == MouseButton::Left && event.click_count == 1 && bounds.contains(&event.position)
}

pub(crate) fn item_for_position(
    layout: &VisibleTreemapLayout,
    bounds: Bounds<gpui::Pixels>,
    x: gpui::Pixels,
    y: gpui::Pixels,
) -> Option<TreemapItem> {
    let local_x = (x - bounds.origin.x).as_f32();
    let local_y = (y - bounds.origin.y).as_f32();
    hit_test_visible_layout(layout, local_x, local_y).cloned()
}

fn hit_test_visible_layout(layout: &VisibleTreemapLayout, x: f32, y: f32) -> Option<&TreemapItem> {
    layout
        .rects
        .iter()
        .rev()
        .find(|rect| rect.bounds.contains(x, y))
        .map(|rect| &rect.item)
}

pub(crate) fn paint_treemap(
    layout: &VisibleTreemapLayout,
    canvas_bounds: Bounds<gpui::Pixels>,
    hover_transition: &HoverTransition,
    selected_key: Option<&ItemKey>,
    hover_tooltip: Option<&HoverTooltipSnapshot>,
    show_legend: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let now = Instant::now();
    let hover_key = hover_transition.visual_key.as_ref();

    paint_treemap_background(canvas_bounds, window);

    let mut hovered_rect = None;
    let mut selected_rect = None;
    for rect in &layout.rects {
        paint_treemap_rect(rect, canvas_bounds, 0.0, window, cx);

        let key = rect.item.item_key();
        if hover_key == Some(&key) {
            hovered_rect = Some(rect);
        }
        if selected_key == Some(&key) {
            selected_rect = Some(rect);
        }
    }

    if let Some(rect) = hovered_rect
        && selected_key != Some(&rect.item.item_key())
        && let Some(border_width) = treemap_interaction_border_width(true, false)
    {
        paint_treemap_rect_outline(rect, canvas_bounds, border_width, window);
    }
    if let Some(rect) = selected_rect
        && let Some(border_width) = treemap_interaction_border_width(false, true)
    {
        paint_treemap_rect_outline(rect, canvas_bounds, border_width, window);
    }

    if show_legend {
        paint_treemap_legend(
            &legend_entries_for_layout(layout),
            canvas_bounds,
            window,
            cx,
        );
    }

    if let Some(tooltip) = hover_tooltip {
        paint_hover_tooltip(tooltip, canvas_bounds, now, window, cx);
    }
}

fn paint_treemap_background(canvas_bounds: Bounds<gpui::Pixels>, window: &mut Window) {
    if canvas_bounds.size.width.as_f32() <= 0.0 || canvas_bounds.size.height.as_f32() <= 0.0 {
        return;
    }

    let background = rgb(TREEMAP_BACKGROUND_COLOR);
    window.paint_quad(gpui::quad(
        canvas_bounds,
        px(0.0),
        background,
        px(0.0),
        background,
        BorderStyle::default(),
    ));
}

fn paint_treemap_rect(
    rect: &VisibleTreemapRect,
    canvas_bounds: Bounds<gpui::Pixels>,
    dim_progress: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let bounds = gpui_bounds(canvas_bounds, rect.bounds);
    let color = treemap_rect_color(rect, dim_progress);
    let border_color = darken_color(color, 0.22);

    window.paint_quad(gpui::quad(
        bounds,
        px(TREEMAP_RECT_RADIUS),
        color,
        px(TREEMAP_RECT_BORDER),
        border_color,
        BorderStyle::default(),
    ));

    if rect.expanded {
        if let Some(header_bounds) = rect.header_bounds {
            paint_expanded_header(rect, canvas_bounds, header_bounds, dim_progress, window, cx);
        }
    } else if rect.show_label {
        let mut text_color = Hsla::from(label_text_color_for_background(color));
        text_color.a *= dimmed_opacity_scale(dim_progress);
        paint_item_label(&rect.item, bounds, text_color, window, cx);
    }
}

fn treemap_interaction_border_width(is_hovered: bool, is_selected: bool) -> Option<f32> {
    if is_selected {
        Some(TREEMAP_SELECTED_BORDER)
    } else if is_hovered {
        Some(TREEMAP_HOVER_BORDER)
    } else {
        None
    }
}

fn paint_treemap_rect_outline(
    rect: &VisibleTreemapRect,
    canvas_bounds: Bounds<gpui::Pixels>,
    border_width: f32,
    window: &mut Window,
) {
    if border_width <= 0.0 {
        return;
    }

    window.paint_quad(gpui::quad(
        gpui_bounds(canvas_bounds, rect.bounds),
        px(TREEMAP_RECT_RADIUS),
        Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.0,
        },
        px(border_width),
        rgb(0xffffff),
        BorderStyle::default(),
    ));
}

fn legend_entries_for_layout(layout: &VisibleTreemapLayout) -> Vec<TreemapLegendEntry> {
    let mut by_class = HashMap::<TreemapSemanticClass, u64>::new();
    for rect in &layout.rects {
        if rect.expanded {
            continue;
        }

        let entry = by_class.entry(rect.item.semantic_class).or_default();
        *entry = entry.saturating_add(rect.item.size);
    }

    let mut entries = by_class
        .into_iter()
        .map(|(semantic_class, size)| TreemapLegendEntry {
            semantic_class,
            size,
        })
        .collect::<Vec<_>>();
    entries.sort_by(|lhs, rhs| {
        rhs.size.cmp(&lhs.size).then_with(|| {
            semantic_class_label(lhs.semantic_class).cmp(semantic_class_label(rhs.semantic_class))
        })
    });
    entries.truncate(TREEMAP_LEGEND_MAX_ITEMS);
    entries
}

fn paint_treemap_legend(
    entries: &[TreemapLegendEntry],
    canvas_bounds: Bounds<gpui::Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if entries.is_empty()
        || canvas_bounds.size.width.as_f32() < TREEMAP_LEGEND_MIN_CANVAS_WIDTH
        || canvas_bounds.size.height.as_f32() < TREEMAP_LEGEND_MIN_CANVAS_HEIGHT
    {
        return;
    }

    let max_visible_entries = legend_visible_entry_count(canvas_bounds, entries.len());
    if max_visible_entries == 0 {
        return;
    }

    let height = TREEMAP_LEGEND_PADDING * 2.0
        + TREEMAP_LEGEND_TITLE_HEIGHT
        + TREEMAP_LEGEND_LINE_HEIGHT * max_visible_entries as f32;
    let origin_x = canvas_bounds.origin.x + canvas_bounds.size.width
        - px(TREEMAP_LEGEND_WIDTH + TREEMAP_LEGEND_EDGE_PADDING);
    let origin_y = canvas_bounds.origin.y + px(TREEMAP_LEGEND_EDGE_PADDING);
    let bounds = Bounds::new(
        point(origin_x, origin_y),
        size(px(TREEMAP_LEGEND_WIDTH), px(height)),
    );

    window.paint_quad(gpui::quad(
        bounds,
        px(6.0),
        Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.92,
        },
        px(1.0),
        rgb(0xd0d5dd),
        BorderStyle::default(),
    ));

    let title_color = Hsla::from(rgb(0x111827));
    let text_color = Hsla::from(rgb(0x344054));
    let origin_x = bounds.origin.x + px(TREEMAP_LEGEND_PADDING);
    let mut origin_y = bounds.origin.y + px(TREEMAP_LEGEND_PADDING);
    let text_width = bounds.size.width - px(TREEMAP_LEGEND_PADDING * 2.0);
    paint_tooltip_line(
        "颜色",
        point(origin_x, origin_y),
        text_width,
        px(TREEMAP_LEGEND_FONT_SIZE),
        px(TREEMAP_LEGEND_TITLE_HEIGHT),
        title_color,
        window,
        cx,
    );
    origin_y += px(TREEMAP_LEGEND_TITLE_HEIGHT);

    for entry in entries.iter().take(max_visible_entries) {
        let row_center_y = origin_y + px(TREEMAP_LEGEND_LINE_HEIGHT / 2.0);
        let swatch_origin = point(
            origin_x,
            row_center_y - px(TREEMAP_LEGEND_SWATCH_SIZE / 2.0),
        );
        window.paint_quad(gpui::quad(
            Bounds::new(
                swatch_origin,
                size(
                    px(TREEMAP_LEGEND_SWATCH_SIZE),
                    px(TREEMAP_LEGEND_SWATCH_SIZE),
                ),
            ),
            px(2.0),
            semantic_class_color(entry.semantic_class),
            px(1.0),
            rgb(0xffffff),
            BorderStyle::default(),
        ));

        let label_origin_x = origin_x + px(TREEMAP_LEGEND_SWATCH_SIZE + 6.0);
        let label_width = text_width - px(TREEMAP_LEGEND_SWATCH_SIZE + 6.0);
        let label = format!(
            "{} · {}",
            semantic_class_label(entry.semantic_class),
            format_size(entry.size)
        );
        let label = fit_label_to_width(
            &label,
            label_width,
            px(TREEMAP_LEGEND_FONT_SIZE),
            text_color,
            window,
        );
        paint_tooltip_line(
            &label,
            point(label_origin_x, origin_y),
            label_width,
            px(TREEMAP_LEGEND_FONT_SIZE),
            px(TREEMAP_LEGEND_LINE_HEIGHT),
            text_color,
            window,
            cx,
        );
        origin_y += px(TREEMAP_LEGEND_LINE_HEIGHT);
    }
}

fn legend_visible_entry_count(canvas_bounds: Bounds<gpui::Pixels>, entry_count: usize) -> usize {
    let available = canvas_bounds.size.height.as_f32()
        - TREEMAP_LEGEND_EDGE_PADDING * 2.0
        - TREEMAP_LEGEND_PADDING * 2.0
        - TREEMAP_LEGEND_TITLE_HEIGHT;
    if available < TREEMAP_LEGEND_LINE_HEIGHT {
        return 0;
    }

    ((available / TREEMAP_LEGEND_LINE_HEIGHT).floor() as usize)
        .min(TREEMAP_LEGEND_MAX_ITEMS)
        .min(entry_count)
}

pub(crate) fn paint_hover_tooltip(
    tooltip: &HoverTooltipSnapshot,
    canvas_bounds: Bounds<gpui::Pixels>,
    now: Instant,
    window: &mut Window,
    cx: &mut App,
) {
    if !hover_tooltip_is_visible(tooltip.hovered_since, now) {
        return;
    }

    let raw_lines = hover_detail_lines(
        &tooltip.item,
        tooltip.context_total_size,
        tooltip.interaction_hint.as_deref(),
    );
    let initial_bounds = tooltip_bounds_for_cursor(
        tooltip.cursor_position,
        canvas_bounds,
        hover_tooltip_preferred_size(raw_lines.len()),
    );
    let initial_available_width = initial_bounds.size.width - px(TREEMAP_TOOLTIP_PADDING * 2.0);
    let mut lines = hover_detail_display_lines(
        &raw_lines,
        initial_available_width,
        px(TREEMAP_TOOLTIP_FONT_SIZE),
        Hsla::from(rgb(0x4b5563)),
        window,
    );
    let bounds = tooltip_bounds_for_cursor(
        tooltip.cursor_position,
        canvas_bounds,
        hover_tooltip_preferred_size(lines.len()),
    );
    let available_width = bounds.size.width - px(TREEMAP_TOOLTIP_PADDING * 2.0);
    if available_width.as_f32() < 24.0 || bounds.size.height.as_f32() < TREEMAP_TOOLTIP_LINE_HEIGHT
    {
        return;
    }
    lines = hover_detail_display_lines(
        &raw_lines,
        available_width,
        px(TREEMAP_TOOLTIP_FONT_SIZE),
        Hsla::from(rgb(0x4b5563)),
        window,
    );

    let shadows = tooltip_shadows();
    window.paint_shadows(bounds, px(TREEMAP_TOOLTIP_RADIUS).into(), &shadows);
    window.paint_quad(gpui::quad(
        bounds,
        px(TREEMAP_TOOLTIP_RADIUS),
        rgb(0xffffff),
        px(1.0),
        rgb(0xd0d5dd),
        BorderStyle::default(),
    ));

    let primary = Hsla::from(rgb(0x111827));
    let secondary = Hsla::from(rgb(0x4b5563));
    let origin_x = bounds.origin.x + px(TREEMAP_TOOLTIP_PADDING);
    let mut origin_y = bounds.origin.y + px(TREEMAP_TOOLTIP_PADDING);
    for line in &lines {
        let color = if line.primary { primary } else { secondary };
        let text = fit_label_to_width(
            &line.text,
            available_width,
            px(TREEMAP_TOOLTIP_FONT_SIZE),
            color,
            window,
        );
        paint_tooltip_line(
            &text,
            point(origin_x, origin_y),
            available_width,
            px(TREEMAP_TOOLTIP_FONT_SIZE),
            px(TREEMAP_TOOLTIP_LINE_HEIGHT),
            color,
            window,
            cx,
        );
        origin_y += px(TREEMAP_TOOLTIP_LINE_HEIGHT);
    }
}

fn hover_tooltip_is_visible(hovered_since: Instant, now: Instant) -> bool {
    now.checked_duration_since(hovered_since)
        .is_some_and(|elapsed| elapsed >= Duration::from_millis(TREEMAP_TOOLTIP_DELAY_MS))
}

fn hover_detail_lines(
    item: &TreemapItem,
    context_total_size: u64,
    interaction_hint: Option<&str>,
) -> Vec<String> {
    let kind = if item.is_aggregate {
        format!("聚合项 · {} 个项目", item.aggregate_count)
    } else if item.is_dir {
        "目录".to_string()
    } else {
        "文件".to_string()
    };
    let mut lines = vec![
        item.name.clone(),
        format!("类型: {kind}"),
        format!("类别: {}", semantic_class_label(item.semantic_class)),
        format!("大小: {} ({} B)", format_size(item.size), item.size),
    ];

    if let Some(percent) = format_size_percent(item.size, context_total_size) {
        lines.push(format!("占比: {percent} 当前视图"));
    }
    if item.is_aggregate {
        lines.push("说明: 过小或超出显示上限的项目被合并".to_string());
        if let Some(preview) = aggregate_preview_label(item.aggregate_items(), 3) {
            lines.push(format!("最大项: {preview}"));
        }
    }
    if item.is_metadata {
        lines.push("属性: NTFS 元数据".to_string());
    } else if let Some(badge) = safety_badge_text(item.safety_class) {
        lines.push(format!("安全: {badge}"));
    }
    if !item.path.is_empty() {
        lines.push(format!("路径: {}", item.path));
    }
    if let Some(hint) = interaction_hint {
        lines.push(format!("操作: {hint}"));
    }

    lines
}

pub(crate) fn aggregate_preview_label(items: &[TreemapItem], limit: usize) -> Option<String> {
    if items.is_empty() || limit == 0 {
        return None;
    }

    Some(
        items
            .iter()
            .take(limit)
            .map(|item| {
                format!(
                    "{} {}",
                    aggregate_preview_name(item),
                    format_size(item.size)
                )
            })
            .collect::<Vec<_>>()
            .join(" / "),
    )
}

fn aggregate_preview_name(item: &TreemapItem) -> String {
    if item.name.trim().is_empty() {
        item.path
            .rsplit(['\\', '/'])
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or(item.path.as_str())
            .to_string()
    } else {
        item.name.clone()
    }
}

fn hover_detail_display_lines(
    raw_lines: &[String],
    available_width: gpui::Pixels,
    font_size: gpui::Pixels,
    secondary: Hsla,
    window: &mut Window,
) -> Vec<TooltipDisplayLine> {
    let mut lines = Vec::new();
    for (idx, line) in raw_lines.iter().enumerate() {
        if let Some(path) = line.strip_prefix("路径: ")
            && label_width(line, font_size, secondary, window) > available_width
        {
            lines.push(TooltipDisplayLine {
                text: "路径:".to_string(),
                primary: false,
            });
            lines.extend(
                wrap_label_to_width(
                    path,
                    available_width,
                    font_size,
                    secondary,
                    TREEMAP_TOOLTIP_MAX_PATH_LINES,
                    window,
                )
                .into_iter()
                .map(|text| TooltipDisplayLine {
                    text,
                    primary: false,
                }),
            );
            continue;
        }

        lines.push(TooltipDisplayLine {
            text: line.clone(),
            primary: idx == 0,
        });
    }

    lines
}

fn hover_tooltip_preferred_size(line_count: usize) -> gpui::Size<gpui::Pixels> {
    size(
        px(TREEMAP_TOOLTIP_WIDTH),
        px(TREEMAP_TOOLTIP_PADDING * 2.0 + TREEMAP_TOOLTIP_LINE_HEIGHT * line_count as f32),
    )
}

fn tooltip_bounds_for_cursor(
    cursor: gpui::Point<gpui::Pixels>,
    container: Bounds<gpui::Pixels>,
    preferred_size: gpui::Size<gpui::Pixels>,
) -> Bounds<gpui::Pixels> {
    let container_x = container.origin.x.as_f32();
    let container_y = container.origin.y.as_f32();
    let container_w = container.size.width.as_f32().max(0.0);
    let container_h = container.size.height.as_f32().max(0.0);
    let edge_x = TREEMAP_TOOLTIP_EDGE_PADDING.min(container_w / 2.0);
    let edge_y = TREEMAP_TOOLTIP_EDGE_PADDING.min(container_h / 2.0);
    let width = preferred_size
        .width
        .as_f32()
        .min((container_w - edge_x * 2.0).max(0.0));
    let height = preferred_size
        .height
        .as_f32()
        .min((container_h - edge_y * 2.0).max(0.0));

    let right = container_x + container_w;
    let bottom = container_y + container_h;
    let cursor_x = cursor.x.as_f32();
    let cursor_y = cursor.y.as_f32();
    let preferred_x = cursor_x + TREEMAP_TOOLTIP_OFFSET_X;
    let preferred_y = cursor_y + TREEMAP_TOOLTIP_OFFSET_Y;
    let raw_x = if preferred_x + width + edge_x > right {
        cursor_x - TREEMAP_TOOLTIP_OFFSET_X - width
    } else {
        preferred_x
    };
    let raw_y = if preferred_y + height + edge_y > bottom {
        cursor_y - TREEMAP_TOOLTIP_OFFSET_Y - height
    } else {
        preferred_y
    };
    let x = clamp_axis(
        raw_x,
        container_x + edge_x,
        container_x + container_w - width - edge_x,
    );
    let y = clamp_axis(
        raw_y,
        container_y + edge_y,
        container_y + container_h - height - edge_y,
    );

    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

fn clamp_axis(value: f32, min: f32, max: f32) -> f32 {
    if max < min {
        min
    } else {
        value.clamp(min, max)
    }
}

fn tooltip_shadows() -> [BoxShadow; 2] {
    let mut ambient = Hsla::from(rgb(0x101828));
    ambient.a = 0.16;
    let mut contact = Hsla::from(rgb(0x101828));
    contact.a = 0.08;

    [
        BoxShadow {
            color: ambient,
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(18.0),
            spread_radius: px(0.0),
        },
        BoxShadow {
            color: contact,
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(4.0),
            spread_radius: px(0.0),
        },
    ]
}

fn paint_tooltip_line(
    text: &str,
    origin: gpui::Point<gpui::Pixels>,
    available_width: gpui::Pixels,
    font_size: gpui::Pixels,
    line_height: gpui::Pixels,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() {
        return;
    }

    let mut style = TextStyle::default();
    style.color = color;
    style.font_size = font_size.into();
    let run = style.to_run(text.len());
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        font_size,
        &[run],
        None,
    );
    let _ = shaped.paint(
        origin,
        line_height,
        TextAlign::Left,
        Some(available_width),
        window,
        cx,
    );
}

fn label_metrics_for_bounds(_bounds: Bounds<gpui::Pixels>) -> TreemapLabelMetrics {
    label_metrics_for_name_font_size(TREEMAP_LABEL_FONT_SIZE)
}

fn label_metrics_for_name_font_size(name_font_size: f32) -> TreemapLabelMetrics {
    let size_font_size = label_size_font_size_for_name(name_font_size);
    TreemapLabelMetrics {
        name_font_size,
        size_font_size,
        name_line_height: compact_label_line_height(name_font_size),
        size_line_height: compact_label_line_height(size_font_size),
        line_gap: compact_label_gap(name_font_size),
        horizontal_padding: compact_label_horizontal_padding(name_font_size),
        vertical_padding: compact_label_vertical_padding(name_font_size),
    }
}

fn label_name_font_size_for_short_side(_short_side: f32) -> f32 {
    TREEMAP_LABEL_FONT_SIZE
}

fn label_size_font_size_for_name(_name_font_size: f32) -> f32 {
    TREEMAP_LABEL_FONT_SIZE
}

fn compact_label_line_height(font_size: f32) -> f32 {
    (font_size * TREEMAP_LABEL_LINE_HEIGHT_RATIO)
        .ceil()
        .max(font_size.ceil())
}

fn compact_label_gap(font_size: f32) -> f32 {
    (font_size * TREEMAP_LABEL_GAP_RATIO).floor().max(0.0)
}

fn compact_label_horizontal_padding(_font_size: f32) -> f32 {
    TREEMAP_LABEL_HORIZONTAL_PADDING
}

fn compact_label_vertical_padding(font_size: f32) -> f32 {
    (font_size * TREEMAP_LABEL_VERTICAL_PADDING_RATIO)
        .floor()
        .max(1.0)
}

fn label_required_height(metrics: TreemapLabelMetrics) -> f32 {
    metrics.name_line_height
        + metrics.line_gap
        + metrics.size_line_height
        + metrics.vertical_padding * 2.0
}

fn label_available_width(bounds: Bounds<gpui::Pixels>, metrics: TreemapLabelMetrics) -> f32 {
    (bounds.size.width.as_f32() - metrics.horizontal_padding * 2.0).max(0.0)
}

fn single_line_label_required_height(metrics: TreemapLabelMetrics) -> f32 {
    metrics.name_line_height + metrics.vertical_padding * 2.0
}

fn label_mode_for_bounds(bounds: Bounds<gpui::Pixels>, metrics: TreemapLabelMetrics) -> LabelMode {
    if label_available_width(bounds, metrics) <= metrics.name_font_size {
        return LabelMode::None;
    }

    let height = bounds.size.height.as_f32();
    if height >= label_required_height(metrics) {
        LabelMode::DoubleLine
    } else if height >= single_line_label_required_height(metrics) {
        LabelMode::SingleLine
    } else {
        LabelMode::None
    }
}

fn item_label_bounds_can_paint(bounds: Bounds<gpui::Pixels>, metrics: TreemapLabelMetrics) -> bool {
    label_mode_for_bounds(bounds, metrics) != LabelMode::None
}

fn spaced_treemap_bounds(rect: &TreemapRect) -> TreemapBounds {
    spaced_bounds(rect.bounds, TreemapConfig::default().rect_gap)
}

fn spaced_bounds(bounds: TreemapBounds, rect_gap: f32) -> TreemapBounds {
    let inset_x = dense_gap_inset(bounds.width, rect_gap);
    let inset_y = dense_gap_inset(bounds.height, rect_gap);

    TreemapBounds {
        x: bounds.x + inset_x,
        y: bounds.y + inset_y,
        width: (bounds.width - inset_x * 2.0).max(0.0),
        height: (bounds.height - inset_y * 2.0).max(0.0),
    }
}

fn dense_gap_inset(side: f32, rect_gap: f32) -> f32 {
    let rect_gap = rect_gap.max(0.0);
    if side <= rect_gap {
        0.0
    } else {
        (rect_gap / 2.0).min(side / 2.0)
    }
}

fn gpui_bounds(canvas_bounds: Bounds<gpui::Pixels>, bounds: TreemapBounds) -> Bounds<gpui::Pixels> {
    Bounds::new(
        point(
            canvas_bounds.origin.x + px(bounds.x),
            canvas_bounds.origin.y + px(bounds.y),
        ),
        size(px(bounds.width), px(bounds.height)),
    )
}

fn paint_expanded_header(
    rect: &VisibleTreemapRect,
    canvas_bounds: Bounds<gpui::Pixels>,
    header_bounds: TreemapBounds,
    dim_progress: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let bounds = gpui_bounds(canvas_bounds, header_bounds);
    let base_color = treemap_rect_color(rect, dim_progress);
    let header_color = darken_color(base_color, 0.10);
    window.paint_quad(gpui::quad(
        bounds,
        px(TREEMAP_RECT_RADIUS),
        header_color,
        px(TREEMAP_RECT_BORDER),
        darken_color(base_color, 0.24),
        BorderStyle::default(),
    ));

    let metrics = label_metrics_for_bounds(bounds);
    let font_size = px(metrics.name_font_size);
    let line_height = px(metrics.name_line_height);
    let available_width = bounds.size.width - px(metrics.horizontal_padding * 2.0);
    if available_width.as_f32() < metrics.name_font_size || bounds.size.height < line_height {
        return;
    }

    let mut text_color = Hsla::from(label_text_color_for_background(header_color));
    text_color.a *= dimmed_opacity_scale(dim_progress);
    let label = format!("{} · {}", rect.item.name, format_size(rect.item.size));
    let label = fit_label_to_width(&label, available_width, font_size, text_color, window);
    let origin_x = bounds.origin.x + px(metrics.horizontal_padding);
    let origin_y = bounds.origin.y + (bounds.size.height - line_height) / 2.0;

    paint_centered_label_line(
        &label,
        point(origin_x, origin_y),
        available_width,
        font_size,
        line_height,
        text_color,
        window,
        cx,
    );
}

fn paint_item_label(
    item: &TreemapItem,
    bounds: Bounds<gpui::Pixels>,
    text_color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let metrics = label_metrics_for_bounds(bounds);
    let available_width = px(label_available_width(bounds, metrics));
    let mode = label_mode_for_bounds(bounds, metrics);
    let name_font_size = px(metrics.name_font_size);

    match mode {
        LabelMode::None => {}
        LabelMode::SingleLine => {
            let line_height = px(metrics.name_line_height);
            let label = format!("{} · {}", item.name, format_size(item.size));
            let label =
                fit_label_to_width(&label, available_width, name_font_size, text_color, window);
            let origin_x = bounds.origin.x + px(metrics.horizontal_padding);
            let origin_y = bounds.origin.y + (bounds.size.height - line_height) / 2.0;
            paint_centered_label_line(
                &label,
                point(origin_x, origin_y),
                available_width,
                name_font_size,
                line_height,
                text_color,
                window,
                cx,
            );
        }
        LabelMode::DoubleLine => {
            let size_font_size = px(metrics.size_font_size);
            let name = fit_label_to_width(
                &item.name,
                available_width,
                name_font_size,
                text_color,
                window,
            );
            let size_label = format_size(item.size);
            let size_label = fit_label_to_width(
                &size_label,
                available_width,
                size_font_size,
                text_color,
                window,
            );
            let block_height =
                px(metrics.name_line_height + metrics.line_gap + metrics.size_line_height);
            let origin_x = bounds.origin.x + px(metrics.horizontal_padding);
            let origin_y = bounds.origin.y + (bounds.size.height - block_height) / 2.0;
            paint_centered_label_line(
                &name,
                point(origin_x, origin_y),
                available_width,
                name_font_size,
                px(metrics.name_line_height),
                text_color,
                window,
                cx,
            );
            paint_centered_label_line(
                &size_label,
                point(
                    origin_x,
                    origin_y + px(metrics.name_line_height + metrics.line_gap),
                ),
                available_width,
                size_font_size,
                px(metrics.size_line_height),
                text_color,
                window,
                cx,
            );
        }
    }
}

fn paint_centered_label_line(
    text: &str,
    origin: gpui::Point<gpui::Pixels>,
    available_width: gpui::Pixels,
    font_size: gpui::Pixels,
    line_height: gpui::Pixels,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    if text.is_empty() {
        return;
    }

    let mut style = TextStyle::default();
    style.color = color;
    style.font_size = font_size.into();
    let run = style.to_run(text.len());
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        font_size,
        &[run],
        None,
    );
    let _ = shaped.paint(
        origin,
        line_height,
        TextAlign::Center,
        Some(available_width),
        window,
        cx,
    );
}

fn fit_label_to_width(
    text: &str,
    available_width: gpui::Pixels,
    font_size: gpui::Pixels,
    color: Hsla,
    window: &mut Window,
) -> String {
    let label = text.replace(['\r', '\n'], " ");
    if label_width(&label, font_size, color, window) <= available_width {
        return label;
    }

    let chars: Vec<char> = label.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = truncated_label(&chars, mid);
        if label_width(&candidate, font_size, color, window) <= available_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }

    let candidate = truncated_label(&chars, low);
    if !candidate.is_empty() {
        return candidate;
    }

    if label_width("...", font_size, color, window) <= available_width {
        "...".to_string()
    } else {
        String::new()
    }
}

fn fit_middle_label_to_width(
    text: &str,
    available_width: gpui::Pixels,
    font_size: gpui::Pixels,
    color: Hsla,
    window: &mut Window,
) -> String {
    let label = text.replace(['\r', '\n'], " ");
    if label_width(&label, font_size, color, window) <= available_width {
        return label;
    }

    if label_width("...", font_size, color, window) > available_width {
        return String::new();
    }

    let chars: Vec<char> = label.chars().collect();
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = middle_truncated_label(&chars, mid);
        if label_width(&candidate, font_size, color, window) <= available_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }

    middle_truncated_label(&chars, low)
}

fn middle_truncated_label(chars: &[char], keep_chars: usize) -> String {
    if keep_chars == 0 {
        return "...".to_string();
    }

    let prefix_len = keep_chars / 3;
    let suffix_len = keep_chars - prefix_len;
    let mut label = chars.iter().take(prefix_len).collect::<String>();
    label.push_str("...");
    label.push_str(
        &chars[chars.len().saturating_sub(suffix_len)..]
            .iter()
            .collect::<String>(),
    );
    label
}

fn wrap_label_to_width(
    text: &str,
    available_width: gpui::Pixels,
    font_size: gpui::Pixels,
    color: Hsla,
    max_lines: usize,
    window: &mut Window,
) -> Vec<String> {
    let label = text.replace(['\r', '\n'], " ");
    if max_lines == 0 || label.is_empty() {
        return Vec::new();
    }
    if label_width(&label, font_size, color, window) <= available_width {
        return vec![label];
    }

    let mut remaining: Vec<char> = label.chars().collect();
    let mut lines = Vec::new();
    while !remaining.is_empty() && lines.len() < max_lines {
        if label_width(
            &remaining.iter().collect::<String>(),
            font_size,
            color,
            window,
        ) <= available_width
        {
            lines.push(remaining.iter().collect());
            break;
        }

        if lines.len() + 1 == max_lines {
            lines.push(fit_middle_label_to_width(
                &remaining.iter().collect::<String>(),
                available_width,
                font_size,
                color,
                window,
            ));
            break;
        }

        let prefix_len = fitting_prefix_len(&remaining, available_width, font_size, color, window);
        if prefix_len == 0 {
            break;
        }

        let break_len = path_break_len(&remaining, prefix_len);
        lines.push(remaining.iter().take(break_len).collect());
        remaining.drain(..break_len);
    }

    lines
}

fn fitting_prefix_len(
    chars: &[char],
    available_width: gpui::Pixels,
    font_size: gpui::Pixels,
    color: Hsla,
    window: &mut Window,
) -> usize {
    let mut low = 0usize;
    let mut high = chars.len();
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = chars.iter().take(mid).collect::<String>();
        if label_width(&candidate, font_size, color, window) <= available_width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    low
}

fn path_break_len(chars: &[char], max_len: usize) -> usize {
    let max_len = max_len.min(chars.len());
    chars
        .iter()
        .take(max_len)
        .enumerate()
        .filter_map(|(idx, ch)| matches!(ch, '\\' | '/').then_some(idx + 1))
        .last()
        .unwrap_or(max_len.max(1))
}

fn truncated_label(chars: &[char], keep_chars: usize) -> String {
    if keep_chars == 0 {
        return String::new();
    }

    let mut label = chars.iter().take(keep_chars).collect::<String>();
    label.push_str("...");
    label
}

fn label_width(
    text: &str,
    font_size: gpui::Pixels,
    color: Hsla,
    window: &mut Window,
) -> gpui::Pixels {
    let mut style = TextStyle::default();
    style.color = color;
    style.font_size = font_size.into();
    let run = style.to_run(text.len());
    window
        .text_system()
        .shape_line(
            SharedString::from(text.to_string()),
            font_size,
            &[run],
            None,
        )
        .width()
}

fn color_for_item(item: &TreemapItem) -> Rgba {
    semantic_class_color(item.semantic_class)
}

fn color_for_visible_rect(rect: &VisibleTreemapRect) -> Rgba {
    let base = color_for_item(&rect.item);
    if matches!(
        rect.item.semantic_class,
        TreemapSemanticClass::Aggregate | TreemapSemanticClass::Metadata
    ) {
        return base;
    }

    rect.color_index
        .map(|idx| variant_color(base, idx))
        .unwrap_or(base)
}

fn treemap_rect_color(rect: &VisibleTreemapRect, dim_progress: f32) -> Rgba {
    with_opacity_scale(
        color_for_visible_rect(rect),
        dimmed_opacity_scale(dim_progress),
    )
}

fn dimmed_opacity_scale(progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    1.0 - (1.0 - TREEMAP_DIMMED_OPACITY) * progress
}

fn with_opacity_scale(color: Rgba, opacity_scale: f32) -> Rgba {
    Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a * opacity_scale.clamp(0.0, 1.0),
    }
}

fn visible_palette_index_for_item(
    item: &TreemapItem,
    parent_color_index: Option<usize>,
) -> Option<usize> {
    let idx = base_palette_index_for_item(item);
    if parent_color_index == Some(idx) {
        Some((idx + 1) % TREEMAP_SEMANTIC_VARIANTS.len())
    } else {
        Some(idx)
    }
}

fn base_palette_index_for_item(item: &TreemapItem) -> usize {
    stable_hash(&palette_key_for_item(item)) as usize % TREEMAP_SEMANTIC_VARIANTS.len()
}

fn palette_key_for_item(item: &TreemapItem) -> String {
    if item.is_dir {
        return item.key.clone();
    }

    let name = item.name.rsplit(['\\', '/']).next().unwrap_or(&item.name);
    if let Some((_, extension)) = name.rsplit_once('.')
        && !extension.is_empty()
    {
        return format!(".{}", extension.to_ascii_lowercase());
    }

    "[no extension]".to_string()
}

fn semantic_class_color(class: TreemapSemanticClass) -> Rgba {
    match class {
        TreemapSemanticClass::Aggregate => rgb(TREEMAP_AGGREGATE_COLOR),
        TreemapSemanticClass::Metadata => rgb(TREEMAP_METADATA_COLOR),
        TreemapSemanticClass::Directory => rgb(TREEMAP_DIRECTORY_COLOR),
        TreemapSemanticClass::Primary(primary) => rgb(primary_class_color(primary)),
    }
}

fn primary_class_color(primary: PrimaryClass) -> u32 {
    match primary {
        PrimaryClass::Media => 0x0ea5e9,
        PrimaryClass::Document => 0x22c55e,
        PrimaryClass::Code => 0x8b5cf6,
        PrimaryClass::Archive => 0xf97316,
        PrimaryClass::Executable => 0xef4444,
        PrimaryClass::System => 0x475569,
        PrimaryClass::Cache => 0xf59e0b,
        PrimaryClass::Database => 0x14b8a6,
        PrimaryClass::DataScience => 0x06b6d4,
        PrimaryClass::Model => 0xa855f7,
        PrimaryClass::Font => 0xec4899,
        PrimaryClass::Design => 0xd946ef,
        PrimaryClass::Game => 0x84cc16,
        PrimaryClass::DiskImage => 0x7c3aed,
        PrimaryClass::Virtualization => 0x6366f1,
        PrimaryClass::Security => 0xdc2626,
        PrimaryClass::Mail => 0x2563eb,
        PrimaryClass::Backup => 0x10b981,
        PrimaryClass::Log => 0x78716c,
        PrimaryClass::Unknown => 0x94a3b8,
        PrimaryClass::NoExtension => 0xa3a3a3,
    }
}

fn semantic_class_label(class: TreemapSemanticClass) -> &'static str {
    match class {
        TreemapSemanticClass::Aggregate => "其他",
        TreemapSemanticClass::Metadata => "NTFS 元数据",
        TreemapSemanticClass::Directory => "目录",
        TreemapSemanticClass::Primary(primary) => primary_class_label(primary),
    }
}

fn primary_class_label(primary: PrimaryClass) -> &'static str {
    match primary {
        PrimaryClass::Media => "媒体",
        PrimaryClass::Document => "文档",
        PrimaryClass::Code => "代码",
        PrimaryClass::Archive => "压缩包",
        PrimaryClass::Executable => "程序",
        PrimaryClass::System => "系统",
        PrimaryClass::Cache => "缓存",
        PrimaryClass::Database => "数据库",
        PrimaryClass::DataScience => "数据",
        PrimaryClass::Model => "模型",
        PrimaryClass::Font => "字体",
        PrimaryClass::Design => "设计",
        PrimaryClass::Game => "游戏",
        PrimaryClass::DiskImage => "磁盘镜像",
        PrimaryClass::Virtualization => "虚拟化",
        PrimaryClass::Security => "安全",
        PrimaryClass::Mail => "邮件",
        PrimaryClass::Backup => "备份",
        PrimaryClass::Log => "日志",
        PrimaryClass::Unknown => "未知",
        PrimaryClass::NoExtension => "无扩展名",
    }
}

fn variant_color(color: Rgba, idx: usize) -> Rgba {
    let adjustment = TREEMAP_SEMANTIC_VARIANTS[idx % TREEMAP_SEMANTIC_VARIANTS.len()];
    if adjustment >= 0.0 {
        mix_color(color, rgb(0xffffff), adjustment)
    } else {
        mix_color(color, rgb(0x111827), -adjustment)
    }
}

fn mix_color(lhs: Rgba, rhs: Rgba, amount: f32) -> Rgba {
    let amount = amount.clamp(0.0, 1.0);
    Rgba {
        r: lhs.r + (rhs.r - lhs.r) * amount,
        g: lhs.g + (rhs.g - lhs.g) * amount,
        b: lhs.b + (rhs.b - lhs.b) * amount,
        a: lhs.a,
    }
}

fn label_text_color_for_background(background: Rgba) -> Rgba {
    if relative_luminance(background) > 0.54 {
        rgb(TREEMAP_DARK_LABEL_COLOR)
    } else {
        rgb(TREEMAP_LIGHT_LABEL_COLOR)
    }
}

fn relative_luminance(color: Rgba) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

fn darken_color(color: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: (color.r - amount).max(0.0),
        g: (color.g - amount).max(0.0),
        b: (color.b - amount).max(0.0),
        a: color.a,
    }
}

fn stable_hash(value: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in value.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub(crate) fn format_size(size: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = size as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        format!("{} {}", size, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub(crate) fn format_size_percent(size: u64, total_size: u64) -> Option<String> {
    if total_size == 0 {
        return None;
    }

    let percent = size as f64 * 100.0 / total_size as f64;
    if percent >= 99.95 {
        Some("100%".to_string())
    } else if percent >= 10.0 {
        Some(format!("{percent:.1}%"))
    } else if percent >= 1.0 {
        Some(format!("{percent:.2}%"))
    } else if percent > 0.0 {
        Some("<1%".to_string())
    } else {
        Some("0%".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{MouseButton, MouseDownEvent, point, px};
    use std::collections::HashSet;

    #[test]
    fn treemap_open_gesture_requires_left_button_double_click_inside_bounds() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(100.0), px(100.0)));
        let mut event = MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(10.0), px(10.0)),
            click_count: 1,
            ..Default::default()
        };

        assert!(!is_treemap_open_gesture(&event, bounds));

        event.click_count = 2;
        assert!(is_treemap_open_gesture(&event, bounds));

        event.button = MouseButton::Right;
        assert!(!is_treemap_open_gesture(&event, bounds));

        event.button = MouseButton::Left;
        event.position = point(px(120.0), px(120.0));
        assert!(!is_treemap_open_gesture(&event, bounds));
    }

    #[test]
    fn treemap_expand_gesture_requires_left_button_single_click_inside_bounds() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(100.0), px(100.0)));
        let mut event = MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(10.0), px(10.0)),
            click_count: 1,
            ..Default::default()
        };

        assert!(is_treemap_expand_gesture(&event, bounds));

        event.click_count = 2;
        assert!(!is_treemap_expand_gesture(&event, bounds));

        event.click_count = 1;
        event.button = MouseButton::Right;
        assert!(!is_treemap_expand_gesture(&event, bounds));

        event.button = MouseButton::Left;
        event.position = point(px(120.0), px(120.0));
        assert!(!is_treemap_expand_gesture(&event, bounds));
    }

    #[test]
    fn treemap_interaction_border_width_uses_one_pixel_hover_and_two_pixel_selection() {
        assert_eq!(treemap_interaction_border_width(false, false), None);
        assert_eq!(
            treemap_interaction_border_width(true, false),
            Some(TREEMAP_HOVER_BORDER)
        );
        assert_eq!(
            treemap_interaction_border_width(false, true),
            Some(TREEMAP_SELECTED_BORDER)
        );
        assert_eq!(
            treemap_interaction_border_width(true, true),
            Some(TREEMAP_SELECTED_BORDER)
        );
    }

    #[test]
    fn hover_tooltip_appears_only_after_delay() {
        let hovered_since = Instant::now();

        assert!(!hover_tooltip_is_visible(
            hovered_since,
            hovered_since + Duration::from_millis(TREEMAP_TOOLTIP_DELAY_MS - 1)
        ));
        assert!(hover_tooltip_is_visible(
            hovered_since,
            hovered_since + Duration::from_millis(TREEMAP_TOOLTIP_DELAY_MS)
        ));
    }

    #[test]
    fn tooltip_bounds_follow_cursor_with_offset_by_default() {
        let container = Bounds::new(point(px(0.0), px(0.0)), size(px(500.0), px(300.0)));
        let bounds = tooltip_bounds_for_cursor(
            point(px(100.0), px(50.0)),
            container,
            size(px(180.0), px(80.0)),
        );

        assert_eq!(bounds.origin.x.as_f32(), 100.0 + TREEMAP_TOOLTIP_OFFSET_X);
        assert_eq!(bounds.origin.y.as_f32(), 50.0 + TREEMAP_TOOLTIP_OFFSET_Y);
    }

    #[test]
    fn tooltip_bounds_stay_inside_container_near_edges() {
        let container = Bounds::new(point(px(0.0), px(0.0)), size(px(500.0), px(300.0)));
        let bounds = tooltip_bounds_for_cursor(
            point(px(490.0), px(290.0)),
            container,
            size(px(180.0), px(80.0)),
        );

        assert!(bounds.origin.x.as_f32() >= TREEMAP_TOOLTIP_EDGE_PADDING);
        assert!(bounds.origin.y.as_f32() >= TREEMAP_TOOLTIP_EDGE_PADDING);
        assert!(
            bounds.origin.x.as_f32() + bounds.size.width.as_f32()
                <= 500.0 - TREEMAP_TOOLTIP_EDGE_PADDING
        );
        assert!(
            bounds.origin.y.as_f32() + bounds.size.height.as_f32()
                <= 300.0 - TREEMAP_TOOLTIP_EDGE_PADDING
        );
        assert!(bounds.origin.x.as_f32() < 490.0);
        assert!(bounds.origin.y.as_f32() < 290.0);
    }

    #[test]
    fn hover_detail_lines_include_file_information() {
        let mut item = TreemapItem::new("C:\\data\\file.txt", "file.txt", 1536);
        item.is_metadata = true;
        item.semantic_class = TreemapSemanticClass::Metadata;

        let lines = hover_detail_lines(&item, 3072, Some("单击选中；右键打开菜单"));

        assert_eq!(lines[0], "file.txt");
        assert!(lines.iter().any(|line| line == "类型: 文件"));
        assert!(lines.iter().any(|line| line == "类别: NTFS 元数据"));
        assert!(lines.iter().any(|line| line == "大小: 1.5 KB (1536 B)"));
        assert!(lines.iter().any(|line| line == "占比: 50.0% 当前视图"));
        assert!(lines.iter().any(|line| line == "属性: NTFS 元数据"));
        assert!(lines.iter().any(|line| line == "路径: C:\\data\\file.txt"));
        assert!(
            lines
                .iter()
                .any(|line| line == "操作: 单击选中；右键打开菜单")
        );
    }

    #[test]
    fn aggregate_hover_lines_explain_hidden_tail_and_preview_largest_items() {
        let aggregate = TreemapItem::aggregate(vec![
            TreemapItem::new("large", "large", 999),
            TreemapItem::new("middle", "middle", 100),
            TreemapItem::new("small", "small", 10),
            TreemapItem::new("tiny", "tiny", 1),
        ])
        .hover_snapshot();

        let lines = hover_detail_lines(&aggregate, 2_220, Some("选中后双击查看包含项目"));

        assert!(lines.iter().any(|line| line == "类型: 聚合项 · 4 个项目"));
        assert!(lines.iter().any(|line| line == "占比: 50.0% 当前视图"));
        assert!(
            lines
                .iter()
                .any(|line| line == "说明: 过小或超出显示上限的项目被合并")
        );
        assert!(
            lines
                .iter()
                .any(|line| line == "最大项: large 999 B / middle 100 B / small 10 B")
        );
        assert!(
            lines
                .iter()
                .any(|line| line == "操作: 选中后双击查看包含项目")
        );
    }

    #[test]
    fn path_break_prefers_directory_separators() {
        let chars = r"C:\root\very-long-file-name.txt"
            .chars()
            .collect::<Vec<_>>();

        assert_eq!(path_break_len(&chars, 9), 8);
    }

    #[test]
    fn spaced_treemap_bounds_use_dense_one_pixel_gutters() {
        let rect = TreemapRect {
            item: TreemapItem::new("tiny", "tiny", 1),
            bounds: TreemapBounds {
                x: 0.0,
                y: 0.0,
                width: 24.0,
                height: 48.0,
            },
            show_label: false,
        };

        let bounds = spaced_treemap_bounds(&rect);

        assert_eq!(bounds.width, 23.0);
        assert_eq!(bounds.height, 47.0);
    }

    #[test]
    fn label_font_stays_fixed_for_all_rect_sizes() {
        assert_close(label_name_font_size_for_short_side(24.0), 10.0);

        assert_close(label_name_font_size_for_short_side(92.0), 10.0);
        assert_close(label_name_font_size_for_short_side(160.0), 10.0);
        assert_close(label_name_font_size_for_short_side(240.0), 10.0);
    }

    #[test]
    fn label_size_font_stays_fixed_for_all_name_sizes() {
        assert_close(label_size_font_size_for_name(10.0), 10.0);
        assert_close(label_size_font_size_for_name(20.0), 10.0);
        assert_close(label_size_font_size_for_name(40.0), 10.0);
    }

    #[test]
    fn label_metrics_do_not_grow_with_bounds() {
        let small = Bounds::new(point(px(0.0), px(0.0)), size(px(24.0), px(24.0)));
        let large = Bounds::new(point(px(0.0), px(0.0)), size(px(240.0), px(240.0)));

        assert_eq!(
            label_metrics_for_bounds(small),
            label_metrics_for_bounds(large)
        );
    }

    #[test]
    fn dark_background_label_text_is_white() {
        let color = label_text_color_for_background(rgb(0x1f2937));

        assert_close(color.r, 1.0);
        assert_close(color.g, 1.0);
        assert_close(color.b, 1.0);
        assert_close(color.a, 1.0);
    }

    #[test]
    fn compact_label_metrics_fit_two_ten_pixel_lines_in_twenty_four_pixels() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(24.0), px(24.0)));
        let metrics = label_metrics_for_bounds(bounds);

        assert_close(metrics.name_font_size, 10.0);
        assert_close(metrics.size_font_size, 10.0);
        assert!(label_required_height(metrics) <= 24.0);
    }

    #[test]
    fn horizontal_label_height_check_accepts_twenty_four_pixel_rects() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(24.0), px(24.0)));
        let metrics = label_metrics_for_bounds(bounds);

        assert!(bounds.size.height.as_f32() >= label_required_height(metrics));
    }

    #[test]
    fn compact_label_metrics_leave_text_width_in_twenty_four_square_rects() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(24.0), px(24.0)));
        let metrics = label_metrics_for_bounds(bounds);
        let available_width = bounds.size.width.as_f32() - metrics.horizontal_padding * 2.0;

        assert!(available_width >= 20.0);
    }

    #[test]
    fn item_label_gate_accepts_twenty_four_square_rects() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(24.0), px(24.0)));
        let metrics = label_metrics_for_bounds(bounds);

        assert!(item_label_bounds_can_paint(bounds, metrics));
    }

    #[test]
    fn item_label_gate_accepts_single_line_dense_rows() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(88.0), px(14.0)));
        let metrics = label_metrics_for_bounds(bounds);

        assert_eq!(
            label_mode_for_bounds(bounds, metrics),
            LabelMode::SingleLine
        );
        assert!(item_label_bounds_can_paint(bounds, metrics));
    }

    #[test]
    fn file_palette_key_groups_extensions_case_insensitively() {
        let zip_upper = TreemapItem::new(r"C:\data\A.ZIP", "A.ZIP", 10);
        let zip_lower = TreemapItem::new(r"C:\data\b.zip", "b.zip", 10);
        let png = TreemapItem::new(r"C:\data\image.png", "image.png", 10);
        let dir = test_dir("zip", r"C:\data\zip", 10, Vec::new());
        let dir_item = TreemapItem::from_node(&dir);

        assert_eq!(palette_key_for_item(&zip_upper), ".zip");
        assert_eq!(palette_key_for_item(&zip_lower), ".zip");
        assert_eq!(
            base_palette_index_for_item(&zip_upper),
            base_palette_index_for_item(&zip_lower)
        );
        assert_ne!(palette_key_for_item(&png), palette_key_for_item(&zip_lower));
        assert_eq!(palette_key_for_item(&dir_item), r"C:\data\zip");
    }

    #[test]
    fn semantic_colors_use_distinct_base_colors_for_major_classes() {
        assert_ne!(
            semantic_class_color(TreemapSemanticClass::Primary(PrimaryClass::Media)),
            semantic_class_color(TreemapSemanticClass::Primary(PrimaryClass::Code))
        );
        assert_eq!(
            semantic_class_label(TreemapSemanticClass::Primary(PrimaryClass::Archive)),
            "压缩包"
        );
    }

    #[test]
    fn legend_entries_group_visible_leaf_rects_by_semantic_class() {
        let layout = VisibleTreemapLayout {
            rects: vec![
                test_visible_rect(
                    semantic_item(
                        "movie",
                        "movie.mkv",
                        100,
                        TreemapSemanticClass::Primary(PrimaryClass::Media),
                    ),
                    false,
                ),
                test_visible_rect(
                    semantic_item(
                        "clip",
                        "clip.mp4",
                        40,
                        TreemapSemanticClass::Primary(PrimaryClass::Media),
                    ),
                    false,
                ),
                test_visible_rect(
                    semantic_item(
                        "src",
                        "src",
                        60,
                        TreemapSemanticClass::Primary(PrimaryClass::Code),
                    ),
                    false,
                ),
                test_visible_rect(
                    semantic_item("expanded", "expanded", 900, TreemapSemanticClass::Directory),
                    true,
                ),
            ],
            width: 320.0,
            height: 200.0,
            total_size: 1_100,
        };

        let entries = legend_entries_for_layout(&layout);

        assert_eq!(
            entries
                .iter()
                .map(|entry| (entry.semantic_class, entry.size))
                .collect::<Vec<_>>(),
            vec![
                (TreemapSemanticClass::Primary(PrimaryClass::Media), 140),
                (TreemapSemanticClass::Primary(PrimaryClass::Code), 60),
            ]
        );
    }

    #[test]
    fn label_text_color_switches_for_light_and_dark_backgrounds() {
        let dark = label_text_color_for_background(rgb(0x1456a3));
        let light = label_text_color_for_background(rgb(0xf2c94c));

        assert_close(dark.r, 1.0);
        assert_close(light.r, 0.067);
    }

    #[test]
    fn expanded_directory_child_rects_stay_below_header_inside_parent() {
        let roots = with_node_refs(vec![test_dir(
            "root",
            "root",
            300,
            vec![
                test_dir(
                    "docs",
                    "root\\docs",
                    200,
                    vec![test_file("nested.txt", "root\\docs\\nested.txt", 200)],
                ),
                test_file("loose.bin", "root\\loose.bin", 100),
            ],
        )]);
        let dataset = TreemapDataset::from_nodes(&roots[0].children, TreemapConfig::default());
        let expanded_node_refs = HashSet::from([node_ref_for_path(&roots, "root\\docs")]);

        let layout = build_visible_treemap_layout(
            &dataset,
            &roots,
            &expanded_node_refs,
            400.0,
            240.0,
            TreemapConfig::default(),
        );

        let parent = layout
            .rects
            .iter()
            .find(|rect| rect.item.path == "root\\docs")
            .expect("expanded parent should be visible");
        assert!(parent.expanded);
        let header = parent
            .header_bounds
            .expect("expanded parent should have header");
        let content = parent
            .content_bounds
            .expect("expanded parent should have content");
        let child = layout
            .rects
            .iter()
            .find(|rect| rect.item.path == "root\\docs\\nested.txt")
            .expect("expanded child should be visible");

        assert!(child.bounds.y >= header.y + header.height);
        assert!(content.contains(child.bounds.x, child.bounds.y));
        assert!(content.contains(
            child.bounds.x + child.bounds.width,
            child.bounds.y + child.bounds.height
        ));
    }

    #[test]
    fn visible_hit_test_prefers_child_rects_but_keeps_header_on_parent() {
        let roots = with_node_refs(vec![test_dir(
            "root",
            "root",
            300,
            vec![
                test_dir(
                    "docs",
                    "root\\docs",
                    200,
                    vec![test_file("nested.txt", "root\\docs\\nested.txt", 200)],
                ),
                test_file("loose.bin", "root\\loose.bin", 100),
            ],
        )]);
        let dataset = TreemapDataset::from_nodes(&roots[0].children, TreemapConfig::default());
        let expanded_node_refs = HashSet::from([node_ref_for_path(&roots, "root\\docs")]);

        let layout = build_visible_treemap_layout(
            &dataset,
            &roots,
            &expanded_node_refs,
            400.0,
            240.0,
            TreemapConfig::default(),
        );
        let parent = layout
            .rects
            .iter()
            .find(|rect| rect.item.path == "root\\docs")
            .expect("expanded parent should be visible");
        let header = parent
            .header_bounds
            .expect("expanded parent should have header");
        let child = layout
            .rects
            .iter()
            .find(|rect| rect.item.path == "root\\docs\\nested.txt")
            .expect("expanded child should be visible");

        let header_hit = hit_test_visible_layout(
            &layout,
            header.x + header.width / 2.0,
            header.y + header.height / 2.0,
        )
        .expect("header should hit the parent item");
        assert_eq!(header_hit.path, "root\\docs");

        let child_hit = hit_test_visible_layout(
            &layout,
            child.bounds.x + child.bounds.width / 2.0,
            child.bounds.y + child.bounds.height / 2.0,
        )
        .expect("child rect should hit the child item");
        assert_eq!(child_hit.path, "root\\docs\\nested.txt");
    }

    #[test]
    fn expanded_child_color_differs_from_parent_when_base_palette_collides() {
        let parent_path = "root\\docs";
        let child_path = colliding_child_path(parent_path);
        let leaf_path = format!("{child_path}\\leaf.txt");
        let parent_probe = TreemapItem::new(parent_path, "docs", 200);
        let child_probe = TreemapItem::new(&child_path, "child", 200);
        assert_eq!(
            base_palette_index_for_item(&parent_probe),
            base_palette_index_for_item(&child_probe)
        );

        let roots = with_node_refs(vec![test_dir(
            "root",
            "root",
            300,
            vec![
                test_dir(
                    "docs",
                    parent_path,
                    200,
                    vec![test_dir(
                        "child",
                        &child_path,
                        200,
                        vec![test_file("leaf.txt", &leaf_path, 200)],
                    )],
                ),
                test_file("loose.bin", "root\\loose.bin", 100),
            ],
        )]);
        let dataset = TreemapDataset::from_nodes(&roots[0].children, TreemapConfig::default());
        let expanded_node_refs = HashSet::from([node_ref_for_path(&roots, parent_path)]);

        let layout = build_visible_treemap_layout(
            &dataset,
            &roots,
            &expanded_node_refs,
            400.0,
            240.0,
            TreemapConfig::default(),
        );
        let parent = layout
            .rects
            .iter()
            .find(|rect| rect.item.path == parent_path)
            .expect("expanded parent should be visible");
        let child = layout
            .rects
            .iter()
            .find(|rect| rect.item.path == child_path)
            .expect("child should be visible inside parent");

        assert_ne!(parent.color_index, child.color_index);
    }

    #[test]
    fn collapsing_expanded_node_ref_removes_descendant_expansions() {
        let roots = with_node_refs(vec![test_dir(
            "root",
            "root",
            3,
            vec![
                test_dir(
                    "docs",
                    "root\\docs",
                    2,
                    vec![test_dir("nested", "root\\docs\\nested", 1, Vec::new())],
                ),
                test_dir("other", "root\\other", 1, Vec::new()),
            ],
        )]);
        let docs_ref = node_ref_for_path(&roots, "root\\docs");
        let nested_ref = node_ref_for_path(&roots, "root\\docs\\nested");
        let other_ref = node_ref_for_path(&roots, "root\\other");
        let mut expanded_node_refs = HashSet::from([docs_ref, nested_ref, other_ref]);
        let docs_item = TreemapItem::from_node(node_for_path(&roots, "root\\docs"));

        collapse_expanded_item(&roots, &mut expanded_node_refs, &docs_item);

        assert!(!expanded_node_refs.contains(&docs_ref));
        assert!(!expanded_node_refs.contains(&nested_ref));
        assert!(expanded_node_refs.contains(&other_ref));
    }

    fn colliding_child_path(parent_path: &str) -> String {
        let parent_item = TreemapItem::new(parent_path, parent_path, 1);
        let parent_index = base_palette_index_for_item(&parent_item);

        (0..1000)
            .map(|idx| format!("{parent_path}\\child-{idx}"))
            .find(|path| {
                let child_item = TreemapItem::new(path, path, 1);
                base_palette_index_for_item(&child_item) == parent_index
            })
            .expect("a palette collision should exist in a small search space")
    }

    fn semantic_item(
        key: &str,
        name: &str,
        size: u64,
        semantic_class: TreemapSemanticClass,
    ) -> TreemapItem {
        let mut item = TreemapItem::new(key, name, size);
        item.semantic_class = semantic_class;
        item
    }

    fn test_visible_rect(item: TreemapItem, expanded: bool) -> VisibleTreemapRect {
        VisibleTreemapRect {
            item,
            bounds: TreemapBounds {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            },
            show_label: true,
            depth: 0,
            color_index: Some(0),
            expanded,
            header_bounds: None,
            content_bounds: None,
        }
    }

    fn test_dir(name: &str, path: &str, size: u64, children: Vec<FileNode>) -> FileNode {
        test_node(name, path, size, true, children)
    }

    fn test_file(name: &str, path: &str, size: u64) -> FileNode {
        test_node(name, path, size, false, Vec::new())
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.001,
            "expected {expected}, got {actual}"
        );
    }

    fn test_node(
        name: &str,
        path: &str,
        size: u64,
        is_dir: bool,
        children: Vec<FileNode>,
    ) -> FileNode {
        let mut node = FileNode::synthetic_root(name.to_string(), path.to_string(), size, children);
        node.is_dir = is_dir;
        if !is_dir {
            node.file_attributes = 0;
        }
        node
    }

    fn with_node_refs(mut nodes: Vec<FileNode>) -> Vec<FileNode> {
        let mut next_node_id = 0;
        assign_node_refs(&mut nodes, &mut next_node_id);
        nodes
    }

    fn assign_node_refs(nodes: &mut [FileNode], next_node_id: &mut u32) {
        for node in nodes {
            node.node_ref = Some(NodeRef {
                tree_index: 0,
                node_id: *next_node_id,
            });
            *next_node_id += 1;
            assign_node_refs(&mut node.children, next_node_id);
        }
    }

    fn node_ref_for_path(nodes: &[FileNode], path: &str) -> NodeRef {
        node_for_path(nodes, path)
            .node_ref
            .expect("test node should have a NodeRef")
    }

    fn node_for_path<'a>(nodes: &'a [FileNode], path: &str) -> &'a FileNode {
        let mut stack: Vec<&FileNode> = nodes.iter().collect();
        while let Some(node) = stack.pop() {
            if node.path == path {
                return node;
            }
            stack.extend(node.children.iter());
        }
        panic!("missing test path {path}");
    }
}
