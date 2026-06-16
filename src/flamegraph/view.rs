use crate::ntfs::engine::{FileNode, NodeRef};
use crate::treemap::{
    HoverTooltipSnapshot, HoverTransition, ItemKey, TreemapBounds, TreemapConfig, TreemapDataset,
    TreemapItem, find_node_for_item, format_size,
};
use gpui::{
    App, BorderStyle, Bounds, BoxShadow, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, Rgba,
    SharedString, TextAlign, TextStyle, Window, point, px, rgb, size,
};
use std::collections::HashSet;
use std::time::Instant;

const FLAME_GRAPH_MIN_ROW_HEIGHT: f32 = 22.0;
const FLAME_GRAPH_MAX_ROW_HEIGHT: f32 = 34.0;
const FLAME_GRAPH_MAX_DEPTH: usize = 28;
const FLAME_GRAPH_ROOT_LIMIT: usize = 640;
const FLAME_GRAPH_CHILD_LIMIT: usize = 180;
const FLAME_GRAPH_EXPANDED_CHILD_LIMIT: usize = 360;
const FLAME_GRAPH_MAX_RECTS: usize = 3600;
const FLAME_GRAPH_MIN_VISIBLE_RECT_WIDTH: f32 = 4.0;
const FLAME_GRAPH_RECT_GAP: f32 = 1.0;
const FLAME_GRAPH_RECT_RADIUS: f32 = 2.0;
const FLAME_GRAPH_HOVER_GROW: f32 = 1.5;
const FLAME_GRAPH_LABEL_FONT_SIZE: f32 = 10.0;
const FLAME_GRAPH_LABEL_LINE_HEIGHT: f32 = 13.0;
const FLAME_GRAPH_LABEL_HORIZONTAL_PADDING: f32 = 4.0;
const FLAME_GRAPH_LABEL_MIN_WIDTH: f32 = 28.0;
const FLAME_GRAPH_AGGREGATE_COLOR: u32 = 0x9aa4b2;
const FLAME_GRAPH_METADATA_COLOR: u32 = 0xc4c9d3;
const FLAME_GRAPH_DARK_LABEL_COLOR: u32 = 0x111827;
const FLAME_GRAPH_LIGHT_LABEL_COLOR: u32 = 0xffffff;
const FLAME_GRAPH_PALETTE: [u32; 16] = [
    0xdc2626, 0xef4444, 0xf97316, 0xb91c1c, 0xfb7185, 0xea580c, 0xbe123c, 0xf43f5e, 0xc2410c,
    0xe11d48, 0xf59e0b, 0x991b1b, 0xff6b35, 0xd946ef, 0xf97316, 0xb45309,
];
const ICICLE_PALETTE: [u32; 16] = [
    0x2563eb, 0x0ea5e9, 0x0284c7, 0x1d4ed8, 0x06b6d4, 0x4f46e5, 0x0891b2, 0x3b82f6, 0x0f766e,
    0x0369a1, 0x6366f1, 0x14b8a6, 0x1e40af, 0x38bdf8, 0x4338ca, 0x0284c7,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlameGraphDirection {
    Flame,
    Icicle,
}

#[derive(Debug, Clone)]
pub(crate) struct FlameGraphLayoutCache {
    pub(crate) generation: u64,
    pub(crate) viewport: (u32, u32),
    pub(crate) direction: FlameGraphDirection,
    pub(crate) layout: VisibleFlameGraphLayout,
}

#[derive(Debug, Clone)]
pub(crate) struct VisibleFlameGraphLayout {
    rects: Vec<VisibleFlameGraphRect>,
}

impl VisibleFlameGraphLayout {
    fn empty(_width: f32, _height: f32) -> Self {
        Self { rects: Vec::new() }
    }
}

#[derive(Debug, Clone)]
struct VisibleFlameGraphRect {
    item: TreemapItem,
    bounds: TreemapBounds,
    depth: usize,
    color_index: Option<usize>,
    show_label: bool,
}

pub(crate) fn build_visible_flame_graph_layout(
    dataset: &TreemapDataset,
    roots: &[FileNode],
    expanded_node_refs: &HashSet<NodeRef>,
    width: f32,
    height: f32,
    config: TreemapConfig,
    direction: FlameGraphDirection,
) -> VisibleFlameGraphLayout {
    let width = width.max(0.0);
    let height = height.max(0.0);
    if width <= 0.0 || height <= 0.0 || dataset.total_size == 0 || dataset.items.is_empty() {
        return VisibleFlameGraphLayout::empty(width, height);
    }

    let max_depth = max_depth_for_height(height);
    if max_depth == 0 {
        return VisibleFlameGraphLayout::empty(width, height);
    }

    let row_height = row_height_for_canvas(height, max_depth);
    let used_height = row_height * max_depth as f32;
    let top_offset = match direction {
        FlameGraphDirection::Flame => (height - used_height).max(0.0),
        FlameGraphDirection::Icicle => 0.0,
    };

    let mut layout = VisibleFlameGraphLayout { rects: Vec::new() };
    let mut remaining_rects = config.max_rects.max(1).min(FLAME_GRAPH_MAX_RECTS);

    append_flame_graph_rects(
        &mut layout.rects,
        dataset.items.clone(),
        roots,
        expanded_node_refs,
        config,
        FlameGraphBand {
            direction,
            depth: 0,
            max_depth,
            x: 0.0,
            width,
            row_height,
            top_offset,
            parent_color_index: None,
            parent_expanded: false,
        },
        &mut remaining_rects,
    );
    assign_flame_graph_labels(&mut layout.rects, config);

    layout
}

#[derive(Clone, Copy)]
struct FlameGraphBand {
    direction: FlameGraphDirection,
    depth: usize,
    max_depth: usize,
    x: f32,
    width: f32,
    row_height: f32,
    top_offset: f32,
    parent_color_index: Option<usize>,
    parent_expanded: bool,
}

fn append_flame_graph_rects(
    output: &mut Vec<VisibleFlameGraphRect>,
    items: Vec<TreemapItem>,
    roots: &[FileNode],
    expanded_node_refs: &HashSet<NodeRef>,
    config: TreemapConfig,
    band: FlameGraphBand,
    remaining_rects: &mut usize,
) {
    if band.depth >= band.max_depth
        || *remaining_rects == 0
        || band.width <= 0.0
        || band.row_height <= 0.0
    {
        return;
    }

    let item_limit = flame_graph_item_limit(&band, *remaining_rects, config);
    let dataset = TreemapDataset::from_items(
        items,
        TreemapConfig {
            max_rects: usize::MAX,
            ..config
        },
    );
    let items =
        flame_graph_display_items(dataset.items, dataset.total_size, band.width, item_limit);
    if items.is_empty() || dataset.total_size == 0 {
        return;
    }

    let mut cursor = band.x;
    let last_index = items.len().saturating_sub(1);

    for (index, item) in items.into_iter().enumerate() {
        if *remaining_rects == 0 {
            return;
        }

        let next_cursor = if index == last_index {
            band.x + band.width
        } else {
            cursor + band.width * item.size as f32 / dataset.total_size as f32
        };
        let rect_width = (next_cursor - cursor).max(0.0);
        if rect_width <= f32::EPSILON {
            cursor = next_cursor;
            continue;
        }

        let bounds = spaced_flame_graph_bounds(TreemapBounds {
            x: cursor,
            y: y_for_depth(&band),
            width: rect_width,
            height: band.row_height,
        });
        let color_index = visible_palette_index_for_item(&item, band.parent_color_index);
        output.push(VisibleFlameGraphRect {
            item: item.clone(),
            bounds,
            depth: band.depth,
            color_index,
            show_label: flame_graph_label_can_paint(bounds),
        });
        *remaining_rects = remaining_rects.saturating_sub(1);

        if band.depth + 1 < band.max_depth
            && should_show_child_row(&item, band.depth, band.parent_expanded, expanded_node_refs)
            && rect_width >= flame_graph_min_allocated_width()
            && let Some(node) = find_node_for_item(roots, &item)
            && node.children.iter().any(|child| child.size > 0)
        {
            let child_config = flame_graph_child_config(config, *remaining_rects);
            let child_dataset = TreemapDataset::from_nodes(&node.children, child_config);
            append_flame_graph_rects(
                output,
                child_dataset.items,
                roots,
                expanded_node_refs,
                config,
                FlameGraphBand {
                    depth: band.depth + 1,
                    x: cursor,
                    width: rect_width,
                    parent_color_index: color_index,
                    parent_expanded: item
                        .node_ref
                        .is_some_and(|node_ref| expanded_node_refs.contains(&node_ref)),
                    ..band
                },
                remaining_rects,
            );
        }

        cursor = next_cursor;
    }
}

fn flame_graph_display_items(
    items: Vec<TreemapItem>,
    total_size: u64,
    available_width: f32,
    max_visible_rects: usize,
) -> Vec<TreemapItem> {
    if items.is_empty() || total_size == 0 || available_width <= 0.0 || max_visible_rects == 0 {
        return Vec::new();
    }

    let needs_count_aggregate = items.len() > max_visible_rects;
    let max_visible_normals = if needs_count_aggregate {
        max_visible_rects.saturating_sub(1)
    } else {
        max_visible_rects
    };
    let min_width = flame_graph_min_allocated_width();
    let mut visible = Vec::new();
    let mut aggregate_items = Vec::new();

    for item in items {
        let projected_width = available_width * item.size as f32 / total_size as f32;
        if aggregate_items.is_empty()
            && visible.len() < max_visible_normals
            && projected_width >= min_width
        {
            visible.push(item);
        } else {
            aggregate_items.push(item);
        }
    }

    if !aggregate_items.is_empty() {
        visible.push(TreemapItem::aggregate(aggregate_items));
    }

    visible
}

fn y_for_depth(band: &FlameGraphBand) -> f32 {
    match band.direction {
        FlameGraphDirection::Flame => {
            band.top_offset + (band.max_depth - band.depth - 1) as f32 * band.row_height
        }
        FlameGraphDirection::Icicle => band.top_offset + band.depth as f32 * band.row_height,
    }
}

fn max_depth_for_height(height: f32) -> usize {
    if height < FLAME_GRAPH_MIN_ROW_HEIGHT {
        return 0;
    }

    ((height / FLAME_GRAPH_MIN_ROW_HEIGHT).floor() as usize).clamp(1, FLAME_GRAPH_MAX_DEPTH)
}

fn row_height_for_canvas(height: f32, max_depth: usize) -> f32 {
    if max_depth == 0 {
        return 0.0;
    }

    (height / max_depth as f32).clamp(FLAME_GRAPH_MIN_ROW_HEIGHT, FLAME_GRAPH_MAX_ROW_HEIGHT)
}

fn flame_graph_item_limit(
    band: &FlameGraphBand,
    remaining_rects: usize,
    config: TreemapConfig,
) -> usize {
    let width_capacity = (band.width / flame_graph_min_allocated_width())
        .floor()
        .max(1.0) as usize;
    let depth_limit = if band.depth == 0 {
        FLAME_GRAPH_ROOT_LIMIT
    } else if band.parent_expanded {
        FLAME_GRAPH_EXPANDED_CHILD_LIMIT
    } else {
        FLAME_GRAPH_CHILD_LIMIT
    };

    config
        .max_rects
        .max(1)
        .min(depth_limit)
        .min(width_capacity)
        .min(remaining_rects.max(1))
}

fn flame_graph_min_allocated_width() -> f32 {
    FLAME_GRAPH_MIN_VISIBLE_RECT_WIDTH + FLAME_GRAPH_RECT_GAP
}

fn flame_graph_child_config(config: TreemapConfig, remaining_rects: usize) -> TreemapConfig {
    TreemapConfig {
        max_rects: config
            .max_rects
            .max(1)
            .min(FLAME_GRAPH_CHILD_LIMIT)
            .min(remaining_rects.max(1)),
        ..config
    }
}

fn should_show_child_row(
    item: &TreemapItem,
    depth: usize,
    parent_expanded: bool,
    expanded_node_refs: &HashSet<NodeRef>,
) -> bool {
    !item.is_aggregate
        && item.is_dir
        && (depth == 0
            || parent_expanded
            || item
                .node_ref
                .is_some_and(|node_ref| expanded_node_refs.contains(&node_ref)))
}

fn spaced_flame_graph_bounds(bounds: TreemapBounds) -> TreemapBounds {
    let inset = FLAME_GRAPH_RECT_GAP / 2.0;
    TreemapBounds {
        x: bounds.x + inset.min(bounds.width / 2.0),
        y: bounds.y + inset.min(bounds.height / 2.0),
        width: (bounds.width - inset * 2.0).max(0.0),
        height: (bounds.height - inset * 2.0).max(0.0),
    }
}

fn assign_flame_graph_labels(rects: &mut [VisibleFlameGraphRect], config: TreemapConfig) {
    let mut ranked = rects
        .iter()
        .enumerate()
        .filter(|(_, rect)| rect.show_label)
        .map(|(index, rect)| (index, rect.bounds.area()))
        .collect::<Vec<_>>();

    let max_labels = config.max_labels;
    if ranked.len() <= max_labels {
        return;
    }

    ranked.sort_by(|lhs, rhs| rhs.1.total_cmp(&lhs.1));
    let mut keep = vec![false; rects.len()];
    for (index, _) in ranked.into_iter().take(max_labels) {
        keep[index] = true;
    }

    for (index, rect) in rects.iter_mut().enumerate() {
        rect.show_label &= keep[index];
    }
}

fn flame_graph_label_can_paint(bounds: TreemapBounds) -> bool {
    bounds.width >= FLAME_GRAPH_LABEL_MIN_WIDTH
        && bounds.height >= FLAME_GRAPH_LABEL_LINE_HEIGHT + 4.0
}

pub(crate) fn hovered_flame_graph_item_for_event(
    layout: &VisibleFlameGraphLayout,
    bounds: Bounds<gpui::Pixels>,
    event: &MouseMoveEvent,
) -> Option<TreemapItem> {
    if !bounds.contains(&event.position) {
        return None;
    }

    let local_x = (event.position.x - bounds.origin.x).as_f32();
    let local_y = (event.position.y - bounds.origin.y).as_f32();
    hit_test_flame_graph_layout(layout, local_x, local_y).map(TreemapItem::hover_snapshot)
}

pub(crate) fn is_flame_graph_open_gesture(
    event: &MouseDownEvent,
    bounds: Bounds<gpui::Pixels>,
) -> bool {
    event.button == MouseButton::Left && event.click_count >= 2 && bounds.contains(&event.position)
}

pub(crate) fn is_flame_graph_expand_gesture(
    event: &MouseDownEvent,
    bounds: Bounds<gpui::Pixels>,
) -> bool {
    event.button == MouseButton::Left && event.click_count == 1 && bounds.contains(&event.position)
}

pub(crate) fn flame_graph_item_for_position(
    layout: &VisibleFlameGraphLayout,
    bounds: Bounds<gpui::Pixels>,
    x: gpui::Pixels,
    y: gpui::Pixels,
) -> Option<TreemapItem> {
    let local_x = (x - bounds.origin.x).as_f32();
    let local_y = (y - bounds.origin.y).as_f32();
    hit_test_flame_graph_layout(layout, local_x, local_y).cloned()
}

fn hit_test_flame_graph_layout(
    layout: &VisibleFlameGraphLayout,
    x: f32,
    y: f32,
) -> Option<&TreemapItem> {
    layout
        .rects
        .iter()
        .rev()
        .find(|rect| rect.bounds.contains(x, y))
        .map(|rect| &rect.item)
}

pub(crate) fn paint_flame_graph(
    layout: &VisibleFlameGraphLayout,
    canvas_bounds: Bounds<gpui::Pixels>,
    direction: FlameGraphDirection,
    hover_transition: &HoverTransition,
    hover_tooltip: Option<&HoverTooltipSnapshot>,
    window: &mut Window,
    cx: &mut App,
) {
    let now = Instant::now();
    let hover_key = hover_transition.visual_key.as_ref();
    let hover_progress = hover_transition.progress_at(now).clamp(0.0, 1.0);
    if hover_transition.is_animating(now) {
        window.request_animation_frame();
    }

    let hover_path = hover_key
        .and_then(|key| flame_graph_hover_path_rects(layout, key))
        .unwrap_or_default();
    let hover_path_keys = hover_path
        .iter()
        .map(|rect| rect.item.item_key())
        .collect::<HashSet<_>>();
    let dim_progress = if hover_path.is_empty() {
        0.0
    } else {
        hover_progress
    };

    for rect in &layout.rects {
        if hover_path_keys.contains(&rect.item.item_key()) {
            continue;
        }

        paint_flame_graph_rect(
            rect,
            canvas_bounds,
            direction,
            0.0,
            dim_progress,
            window,
            cx,
        );
    }

    for hovered_rect in hover_path {
        paint_flame_graph_rect(
            hovered_rect,
            canvas_bounds,
            direction,
            hover_progress,
            0.0,
            window,
            cx,
        );
    }

    if let Some(tooltip) = hover_tooltip {
        crate::treemap::paint_hover_tooltip(tooltip, canvas_bounds, now, window, cx);
    }
}

fn flame_graph_hover_path_rects<'a>(
    layout: &'a VisibleFlameGraphLayout,
    hover_key: &ItemKey,
) -> Option<Vec<&'a VisibleFlameGraphRect>> {
    let hovered = layout
        .rects
        .iter()
        .find(|rect| rect.item.item_key() == *hover_key)?;
    let mut path = layout
        .rects
        .iter()
        .filter(|rect| {
            rect.item.item_key() == hovered.item.item_key()
                || (rect.item.is_dir && rect.depth < hovered.depth && rect_contains(rect, hovered))
        })
        .collect::<Vec<_>>();

    path.sort_by_key(|rect| rect.depth);
    Some(path)
}

fn rect_contains(parent: &VisibleFlameGraphRect, child: &VisibleFlameGraphRect) -> bool {
    const EPSILON: f32 = 0.000_1;

    parent.bounds.x <= child.bounds.x + EPSILON
        && parent.bounds.x + parent.bounds.width + EPSILON >= child.bounds.x + child.bounds.width
}

fn paint_flame_graph_rect(
    rect: &VisibleFlameGraphRect,
    canvas_bounds: Bounds<gpui::Pixels>,
    direction: FlameGraphDirection,
    hover_progress: f32,
    dim_progress: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let bounds =
        animated_flame_graph_bounds(gpui_bounds(canvas_bounds, rect.bounds), hover_progress);
    let color = flame_graph_color_for_rect(rect, direction, hover_progress, dim_progress);

    if hover_progress > 0.0 {
        window.paint_shadows(
            bounds,
            px(FLAME_GRAPH_RECT_RADIUS).into(),
            &flame_graph_hover_shadows(color, hover_progress),
        );
    }

    window.paint_quad(gpui::quad(
        bounds,
        px(FLAME_GRAPH_RECT_RADIUS),
        color,
        px(0.75 + hover_progress),
        if hover_progress > 0.0 {
            rgb(0xffffff)
        } else {
            darken_color(color, 0.18)
        },
        BorderStyle::default(),
    ));

    if rect.show_label {
        paint_flame_graph_label(rect, bounds, color, dim_progress, window, cx);
    }
}

fn animated_flame_graph_bounds(
    bounds: Bounds<gpui::Pixels>,
    hover_progress: f32,
) -> Bounds<gpui::Pixels> {
    bounds.dilate(px(FLAME_GRAPH_HOVER_GROW * hover_progress))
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

fn flame_graph_hover_shadows(color: Rgba, hover_progress: f32) -> [BoxShadow; 2] {
    let mut ambient = Hsla::from(color);
    ambient.a = 0.20 * hover_progress;
    let mut contact = Hsla::from(color);
    contact.a = 0.14 * hover_progress;

    [
        BoxShadow {
            color: ambient,
            offset: point(px(0.0), px(2.0 * hover_progress)),
            blur_radius: px(8.0 * hover_progress),
            spread_radius: px(0.0),
        },
        BoxShadow {
            color: contact,
            offset: point(px(0.0), px(hover_progress)),
            blur_radius: px(2.0 * hover_progress),
            spread_radius: px(0.0),
        },
    ]
}

fn paint_flame_graph_label(
    rect: &VisibleFlameGraphRect,
    bounds: Bounds<gpui::Pixels>,
    color: Rgba,
    dim_progress: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let available_width = bounds.size.width - px(FLAME_GRAPH_LABEL_HORIZONTAL_PADDING * 2.0);
    if available_width.as_f32() < FLAME_GRAPH_LABEL_FONT_SIZE
        || bounds.size.height.as_f32() < FLAME_GRAPH_LABEL_LINE_HEIGHT
    {
        return;
    }

    let mut text_color = Hsla::from(label_text_color_for_background(color));
    if dim_progress > 0.0 {
        text_color.a *= 1.0 - 0.42 * dim_progress;
    }

    let label = if available_width.as_f32() > 112.0 {
        format!("{} | {}", rect.item.name, format_size(rect.item.size))
    } else {
        rect.item.name.clone()
    };
    let label = fit_label_to_width(
        &label,
        available_width,
        px(FLAME_GRAPH_LABEL_FONT_SIZE),
        text_color,
        window,
    );
    let origin = point(
        bounds.origin.x + px(FLAME_GRAPH_LABEL_HORIZONTAL_PADDING),
        bounds.origin.y + (bounds.size.height - px(FLAME_GRAPH_LABEL_LINE_HEIGHT)) / 2.0,
    );

    paint_label_line(
        &label,
        origin,
        available_width,
        px(FLAME_GRAPH_LABEL_FONT_SIZE),
        px(FLAME_GRAPH_LABEL_LINE_HEIGHT),
        text_color,
        window,
        cx,
    );
}

fn paint_label_line(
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

fn flame_graph_color_for_rect(
    rect: &VisibleFlameGraphRect,
    direction: FlameGraphDirection,
    hover_progress: f32,
    dim_progress: f32,
) -> Rgba {
    let mut color = color_for_item(&rect.item, rect.color_index, direction);
    if !rect.item.is_aggregate && !rect.item.is_metadata {
        color = color_for_depth(color, rect.depth, direction);
    }
    if dim_progress > 0.0 {
        color = dim_color(color, dim_progress);
    }
    if hover_progress > 0.0 {
        color = lighten_color(color, 0.12 * hover_progress);
    }
    color
}

fn color_for_item(
    item: &TreemapItem,
    color_index: Option<usize>,
    direction: FlameGraphDirection,
) -> Rgba {
    if item.is_aggregate {
        return rgb(FLAME_GRAPH_AGGREGATE_COLOR);
    }
    if item.is_metadata {
        return rgb(FLAME_GRAPH_METADATA_COLOR);
    }

    let palette = palette_for_direction(direction);
    rgb(palette[color_index
        .unwrap_or_else(|| base_palette_index_for_item(item).expect("normal items use palette"))])
}

fn color_for_depth(color: Rgba, depth: usize, direction: FlameGraphDirection) -> Rgba {
    match direction {
        FlameGraphDirection::Flame => match depth % 3 {
            0 => color,
            1 => lighten_color(color, 0.05),
            _ => darken_color(color, 0.04),
        },
        FlameGraphDirection::Icicle => match depth % 3 {
            0 => color,
            1 => lighten_color(color, 0.04),
            _ => darken_color(color, 0.05),
        },
    }
}

fn palette_for_direction(direction: FlameGraphDirection) -> &'static [u32; 16] {
    match direction {
        FlameGraphDirection::Flame => &FLAME_GRAPH_PALETTE,
        FlameGraphDirection::Icicle => &ICICLE_PALETTE,
    }
}

fn visible_palette_index_for_item(
    item: &TreemapItem,
    parent_color_index: Option<usize>,
) -> Option<usize> {
    let idx = base_palette_index_for_item(item)?;
    if parent_color_index == Some(idx) {
        Some((idx + 1) % FLAME_GRAPH_PALETTE.len())
    } else {
        Some(idx)
    }
}

fn base_palette_index_for_item(item: &TreemapItem) -> Option<usize> {
    if item.is_aggregate || item.is_metadata {
        return None;
    }

    Some(stable_hash(&palette_key_for_item(item)) as usize % FLAME_GRAPH_PALETTE.len())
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

fn stable_hash(value: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in value.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn label_text_color_for_background(background: Rgba) -> Rgba {
    if relative_luminance(background) > 0.54 {
        rgb(FLAME_GRAPH_DARK_LABEL_COLOR)
    } else {
        rgb(FLAME_GRAPH_LIGHT_LABEL_COLOR)
    }
}

fn relative_luminance(color: Rgba) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

fn lighten_color(color: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: (color.r + amount).min(1.0),
        g: (color.g + amount).min(1.0),
        b: (color.b + amount).min(1.0),
        a: color.a,
    }
}

fn darken_color(color: Rgba, amount: f32) -> Rgba {
    Rgba {
        r: (color.r - amount).max(0.0),
        g: (color.g - amount).max(0.0),
        b: (color.b - amount).max(0.0),
        a: color.a,
    }
}

fn dim_color(color: Rgba, progress: f32) -> Rgba {
    let progress = progress.clamp(0.0, 1.0);
    let darkened = darken_color(color, 0.08 * progress);
    mix_color(darkened, rgb(0x334155), 0.34 * progress)
}

fn mix_color(color: Rgba, target: Rgba, amount: f32) -> Rgba {
    let amount = amount.clamp(0.0, 1.0);
    let keep = 1.0 - amount;
    Rgba {
        r: color.r * keep + target.r * amount,
        g: color.g * keep + target.g * amount,
        b: color.b * keep + target.b * amount,
        a: color.a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flame_and_icicle_use_opposite_depth_directions() {
        let roots = vec![test_dir(
            "root",
            "root",
            300,
            vec![test_dir(
                "docs",
                "root\\docs",
                300,
                vec![test_file("leaf.txt", "root\\docs\\leaf.txt", 300)],
            )],
        )];
        let dataset = TreemapDataset::from_nodes(&roots[0].children, TreemapConfig::default());

        let flame = build_visible_flame_graph_layout(
            &dataset,
            &roots,
            &HashSet::new(),
            500.0,
            260.0,
            TreemapConfig::default(),
            FlameGraphDirection::Flame,
        );
        let icicle = build_visible_flame_graph_layout(
            &dataset,
            &roots,
            &HashSet::new(),
            500.0,
            260.0,
            TreemapConfig::default(),
            FlameGraphDirection::Icicle,
        );

        let flame_parent = rect_for_path(&flame, "root\\docs");
        let flame_child = rect_for_path(&flame, "root\\docs\\leaf.txt");
        let icicle_parent = rect_for_path(&icicle, "root\\docs");
        let icicle_child = rect_for_path(&icicle, "root\\docs\\leaf.txt");

        assert!(flame_parent.bounds.y > flame_child.bounds.y);
        assert!(icicle_parent.bounds.y < icicle_child.bounds.y);
        assert_eq!(flame_parent.bounds.x, icicle_parent.bounds.x);
        assert_eq!(flame_child.bounds.width, icicle_child.bounds.width);
    }

    #[test]
    fn flame_graph_hit_test_prefers_child_row() {
        let roots = with_node_refs(vec![test_dir(
            "root",
            "root",
            300,
            vec![test_dir(
                "docs",
                "root\\docs",
                300,
                vec![test_file("leaf.txt", "root\\docs\\leaf.txt", 300)],
            )],
        )]);
        let dataset = TreemapDataset::from_nodes(&roots[0].children, TreemapConfig::default());
        let layout = build_visible_flame_graph_layout(
            &dataset,
            &roots,
            &HashSet::new(),
            500.0,
            260.0,
            TreemapConfig::default(),
            FlameGraphDirection::Icicle,
        );
        let child = rect_for_path(&layout, "root\\docs\\leaf.txt");
        let x = child.bounds.x + child.bounds.width / 2.0;
        let y = child.bounds.y + child.bounds.height / 2.0;

        let hit = hit_test_flame_graph_layout(&layout, x, y).expect("child row should be hit");

        assert_eq!(hit.path, "root\\docs\\leaf.txt");
    }

    #[test]
    fn flame_graph_hover_path_includes_visible_ancestors() {
        let roots = with_node_refs(vec![test_dir(
            "root",
            "root",
            600,
            vec![
                test_dir(
                    "docs",
                    "root\\docs",
                    400,
                    vec![test_dir(
                        "nested",
                        "root\\docs\\nested",
                        400,
                        vec![test_file("leaf.txt", "root\\docs\\nested\\leaf.txt", 400)],
                    )],
                ),
                test_dir(
                    "media",
                    "root\\media",
                    200,
                    vec![test_file("clip.mp4", "root\\media\\clip.mp4", 200)],
                ),
            ],
        )]);
        let dataset = TreemapDataset::from_nodes(&roots[0].children, TreemapConfig::default());
        let expanded_node_refs = HashSet::from([node_ref_for_path(&roots, "root\\docs\\nested")]);
        let layout = build_visible_flame_graph_layout(
            &dataset,
            &roots,
            &expanded_node_refs,
            500.0,
            260.0,
            TreemapConfig::default(),
            FlameGraphDirection::Flame,
        );

        let hover_key = ItemKey::Real(node_ref_for_path(&roots, "root\\docs\\nested\\leaf.txt"));
        let path = flame_graph_hover_path_rects(&layout, &hover_key)
            .expect("leaf hover path should be visible")
            .into_iter()
            .map(|rect| rect.item.path.as_str())
            .collect::<Vec<_>>();

        assert_eq!(
            path,
            vec![
                "root\\docs",
                "root\\docs\\nested",
                "root\\docs\\nested\\leaf.txt"
            ]
        );
        assert!(!path.contains(&"root\\media"));
    }

    #[test]
    fn flame_graph_aggregates_items_narrower_than_four_visible_pixels() {
        let items = std::iter::once(TreemapItem::new("root\\huge.bin", "huge.bin", 1000)).chain(
            (0..20).map(|idx| {
                TreemapItem::new(
                    format!("root\\tiny-{idx}.bin"),
                    format!("tiny-{idx}.bin"),
                    1,
                )
            }),
        );
        let dataset = TreemapDataset::from_items(items, TreemapConfig::default());

        let layout = build_visible_flame_graph_layout(
            &dataset,
            &[],
            &HashSet::new(),
            100.0,
            120.0,
            TreemapConfig::default(),
            FlameGraphDirection::Flame,
        );
        let aggregate = layout
            .rects
            .iter()
            .find(|rect| rect.item.is_aggregate)
            .expect("tiny tail should be aggregated");

        assert_eq!(aggregate.item.aggregate_count, 20);
        assert_eq!(aggregate.item.path, "root");
        assert!(
            layout
                .rects
                .iter()
                .filter(|rect| !rect.item.is_aggregate)
                .all(|rect| rect.bounds.width >= FLAME_GRAPH_MIN_VISIBLE_RECT_WIDTH)
        );
    }

    fn rect_for_path<'a>(
        layout: &'a VisibleFlameGraphLayout,
        path: &str,
    ) -> &'a VisibleFlameGraphRect {
        layout
            .rects
            .iter()
            .find(|rect| rect.item.path == path)
            .expect("rect should be visible")
    }

    fn test_dir(name: &str, path: &str, size: u64, children: Vec<FileNode>) -> FileNode {
        test_node(name, path, size, true, children)
    }

    fn test_file(name: &str, path: &str, size: u64) -> FileNode {
        test_node(name, path, size, false, Vec::new())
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
        let mut stack: Vec<&FileNode> = nodes.iter().collect();
        while let Some(node) = stack.pop() {
            if node.path == path {
                return node.node_ref.expect("test node should have a NodeRef");
            }
            stack.extend(node.children.iter());
        }
        panic!("missing test path {path}");
    }
}
