use crate::ntfs::engine::{FileNode, NodeRef};
use crate::treemap::{
    HoverTooltipSnapshot, HoverTransition, ItemKey, TreemapConfig, TreemapDataset, TreemapItem,
    find_node_for_item, format_size,
};
use gpui::{
    App, BorderStyle, Bounds, BoxShadow, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, Path,
    PathBuilder, Pixels, Rgba, SharedString, TextAlign, TextStyle, Window, point, px, rgb, size,
};
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};
use std::time::Instant;

const SUNBURST_MARGIN: f32 = 18.0;
const SUNBURST_CENTER_RATIO: f32 = 0.20;
const SUNBURST_CENTER_MIN: f32 = 34.0;
const SUNBURST_CENTER_MAX: f32 = 92.0;
const SUNBURST_CENTER_MAX_RATIO: f32 = 0.42;
const SUNBURST_MIN_RING_WIDTH: f32 = 28.0;
const SUNBURST_MAX_DEPTH: usize = 6;
const SUNBURST_ROOT_LIMIT: usize = 360;
const SUNBURST_CHILD_LIMIT: usize = 72;
const SUNBURST_EXPANDED_CHILD_LIMIT: usize = 120;
const SUNBURST_MAX_SEGMENTS: usize = 1400;
const SUNBURST_MAX_LABELS: usize = 160;
const SUNBURST_MIN_ARC_PIXELS: f32 = 2.5;
const SUNBURST_RING_GAP: f32 = 2.0;
const SUNBURST_PAD_ANGLE: f32 = 0.004;
const SUNBURST_MIN_SWEEP: f32 = 0.0015;
const SUNBURST_HOVER_OUTSET: f32 = 4.0;
const SUNBURST_HOVER_INSET: f32 = 1.5;
const SUNBURST_LABEL_FONT_SIZE: f32 = 10.0;
const SUNBURST_LABEL_LINE_HEIGHT: f32 = 13.0;
const SUNBURST_LABEL_MIN_ARC_LENGTH: f32 = 56.0;
const SUNBURST_LABEL_MIN_SWEEP: f32 = 0.075;
const SUNBURST_LABEL_MAX_WIDTH: f32 = 170.0;
const SUNBURST_CENTER_LABEL_FONT_SIZE: f32 = 12.0;
const SUNBURST_CENTER_LABEL_LINE_HEIGHT: f32 = 15.0;
const SUNBURST_CENTER_PADDING: f32 = 10.0;
const SUNBURST_AGGREGATE_COLOR: u32 = 0x9aa4b2;
const SUNBURST_METADATA_COLOR: u32 = 0xc4c9d3;
const SUNBURST_DARK_LABEL_COLOR: u32 = 0x111827;
const SUNBURST_LIGHT_LABEL_COLOR: u32 = 0xffffff;
const SUNBURST_PALETTE: [u32; 16] = [
    0x2563eb, 0x16a34a, 0xf59e0b, 0xdc2626, 0x0891b2, 0x9333ea, 0xea580c, 0x0f766e, 0x4f46e5,
    0x65a30d, 0xbe185d, 0x0284c7, 0xca8a04, 0x7c3aed, 0x059669, 0xb91c1c,
];

#[derive(Debug, Clone)]
pub(crate) struct SunburstLayoutCache {
    pub(crate) generation: u64,
    pub(crate) viewport: (u32, u32),
    pub(crate) layout: VisibleSunburstLayout,
}

#[derive(Debug, Clone)]
pub(crate) struct VisibleSunburstLayout {
    segments: Vec<VisibleSunburstSegment>,
    center_x: f32,
    center_y: f32,
    inner_radius: f32,
    outer_radius: f32,
    total_size: u64,
}

impl VisibleSunburstLayout {
    fn empty(width: f32, height: f32) -> Self {
        Self {
            segments: Vec::new(),
            center_x: width / 2.0,
            center_y: height / 2.0,
            inner_radius: 0.0,
            outer_radius: 0.0,
            total_size: 0,
        }
    }
}

#[derive(Debug, Clone)]
struct VisibleSunburstSegment {
    item: TreemapItem,
    start_angle: f32,
    end_angle: f32,
    inner_radius: f32,
    outer_radius: f32,
    depth: usize,
    color_index: Option<usize>,
    show_label: bool,
    path: Option<Path<Pixels>>,
}

impl VisibleSunburstSegment {
    fn sweep(&self) -> f32 {
        self.end_angle - self.start_angle
    }
}

pub(crate) fn build_visible_sunburst_layout(
    dataset: &TreemapDataset,
    roots: &[FileNode],
    expanded_node_refs: &HashSet<NodeRef>,
    width: f32,
    height: f32,
    config: TreemapConfig,
) -> VisibleSunburstLayout {
    let width = width.max(0.0);
    let height = height.max(0.0);
    if width <= 0.0 || height <= 0.0 || dataset.total_size == 0 || dataset.items.is_empty() {
        return VisibleSunburstLayout::empty(width, height);
    }

    let outer_radius = (width.min(height) / 2.0 - SUNBURST_MARGIN).max(0.0);
    if outer_radius <= SUNBURST_MIN_RING_WIDTH {
        return VisibleSunburstLayout::empty(width, height);
    }

    let inner_radius = center_radius_for_outer_radius(outer_radius);
    let available_ring_radius = (outer_radius - inner_radius).max(0.0);
    let max_depth = max_depth_for_available_radius(available_ring_radius);
    if max_depth == 0 {
        return VisibleSunburstLayout::empty(width, height);
    }

    let ring_width = available_ring_radius / max_depth as f32;
    let mut layout = VisibleSunburstLayout {
        segments: Vec::new(),
        center_x: width / 2.0,
        center_y: height / 2.0,
        inner_radius,
        outer_radius,
        total_size: dataset.total_size,
    };
    let mut remaining_segments = config.max_rects.max(1).min(SUNBURST_MAX_SEGMENTS);

    append_sunburst_segments(
        &mut layout.segments,
        dataset.items.clone(),
        dataset.total_size,
        roots,
        expanded_node_refs,
        config,
        SunburstBand {
            depth: 0,
            max_depth,
            start_angle: 0.0,
            end_angle: TAU,
            inner_radius,
            ring_width,
            center_x: layout.center_x,
            center_y: layout.center_y,
            parent_color_index: None,
            parent_expanded: false,
        },
        &mut remaining_segments,
    );
    assign_sunburst_labels(&mut layout.segments, config);

    layout
}

#[derive(Clone, Copy)]
struct SunburstBand {
    depth: usize,
    max_depth: usize,
    start_angle: f32,
    end_angle: f32,
    inner_radius: f32,
    ring_width: f32,
    center_x: f32,
    center_y: f32,
    parent_color_index: Option<usize>,
    parent_expanded: bool,
}

fn append_sunburst_segments(
    output: &mut Vec<VisibleSunburstSegment>,
    items: Vec<TreemapItem>,
    parent_total: u64,
    roots: &[FileNode],
    expanded_node_refs: &HashSet<NodeRef>,
    config: TreemapConfig,
    band: SunburstBand,
    remaining_segments: &mut usize,
) {
    if band.depth >= band.max_depth || *remaining_segments == 0 || parent_total == 0 {
        return;
    }

    let total_size: u64 = items.iter().map(|item| item.size).sum();
    if total_size == 0 {
        return;
    }

    let ring_inner =
        band.inner_radius + band.depth as f32 * band.ring_width + SUNBURST_RING_GAP / 2.0;
    let ring_outer =
        band.inner_radius + (band.depth + 1) as f32 * band.ring_width - SUNBURST_RING_GAP / 2.0;
    if ring_outer <= ring_inner {
        return;
    }

    let item_limit =
        sunburst_ring_item_limit(&band, ring_inner, ring_outer, *remaining_segments, config);
    let dataset = TreemapDataset::from_items(
        items,
        TreemapConfig {
            max_rects: item_limit,
            ..config
        },
    );
    let items = dataset.items;
    if items.is_empty() {
        return;
    }

    let parent_sweep = band.end_angle - band.start_angle;
    let mut cursor = band.start_angle;
    let last_index = items.len().saturating_sub(1);

    for (index, item) in items.into_iter().enumerate() {
        if *remaining_segments == 0 {
            return;
        }

        let next_cursor = if index == last_index {
            band.end_angle
        } else {
            cursor + parent_sweep * item.size as f32 / total_size as f32
        };
        let segment_sweep = next_cursor - cursor;
        if segment_sweep <= SUNBURST_MIN_SWEEP {
            cursor = next_cursor;
            continue;
        }

        let color_index = visible_palette_index_for_item(&item, band.parent_color_index);
        let show_label =
            sunburst_label_can_paint(segment_sweep, ring_inner, ring_outer, band.ring_width);
        let path = build_sunburst_segment_path(
            band.center_x,
            band.center_y,
            cursor,
            next_cursor,
            ring_inner,
            ring_outer,
            sunburst_pad_angle_for_sweep(segment_sweep),
        );
        let segment = VisibleSunburstSegment {
            item: item.clone(),
            start_angle: cursor,
            end_angle: next_cursor,
            inner_radius: ring_inner,
            outer_radius: ring_outer,
            depth: band.depth,
            color_index,
            show_label,
            path,
        };
        output.push(segment);
        *remaining_segments = remaining_segments.saturating_sub(1);

        if band.depth + 1 < band.max_depth
            && should_show_child_ring(&item, band.depth, band.parent_expanded, expanded_node_refs)
            && let Some(node) = find_node_for_item(roots, &item)
            && node.children.iter().any(|child| child.size > 0)
        {
            let child_config = sunburst_child_config(config, *remaining_segments);
            let child_dataset = TreemapDataset::from_nodes(&node.children, child_config);
            append_sunburst_segments(
                output,
                child_dataset.items,
                child_dataset.total_size,
                roots,
                expanded_node_refs,
                config,
                SunburstBand {
                    depth: band.depth + 1,
                    max_depth: band.max_depth,
                    start_angle: cursor,
                    end_angle: next_cursor,
                    inner_radius: band.inner_radius,
                    ring_width: band.ring_width,
                    center_x: band.center_x,
                    center_y: band.center_y,
                    parent_color_index: color_index,
                    parent_expanded: item
                        .node_ref
                        .is_some_and(|node_ref| expanded_node_refs.contains(&node_ref)),
                },
                remaining_segments,
            );
        }

        cursor = next_cursor;
    }
}

fn sunburst_ring_item_limit(
    band: &SunburstBand,
    ring_inner: f32,
    ring_outer: f32,
    remaining_segments: usize,
    config: TreemapConfig,
) -> usize {
    let mid_radius = (ring_inner + ring_outer) / 2.0;
    let arc_capacity = ((TAU * mid_radius) / SUNBURST_MIN_ARC_PIXELS)
        .floor()
        .max(1.0) as usize;
    let depth_limit = if band.depth == 0 {
        SUNBURST_ROOT_LIMIT
    } else if band.parent_expanded {
        SUNBURST_EXPANDED_CHILD_LIMIT
    } else {
        SUNBURST_CHILD_LIMIT
    };

    config
        .max_rects
        .max(1)
        .min(depth_limit)
        .min(arc_capacity)
        .min(remaining_segments.max(1))
}

fn assign_sunburst_labels(segments: &mut [VisibleSunburstSegment], config: TreemapConfig) {
    let mut ranked = segments
        .iter()
        .enumerate()
        .filter(|(_, segment)| segment.show_label)
        .map(|(index, segment)| {
            let score = segment.sweep() * (segment.outer_radius - segment.inner_radius);
            (index, score)
        })
        .collect::<Vec<_>>();

    let max_labels = config.max_labels.min(SUNBURST_MAX_LABELS);
    if ranked.len() <= max_labels {
        return;
    }

    ranked.sort_by(|lhs, rhs| rhs.1.total_cmp(&lhs.1));
    let mut keep = vec![false; segments.len()];
    for (index, _) in ranked.into_iter().take(max_labels) {
        keep[index] = true;
    }

    for (index, segment) in segments.iter_mut().enumerate() {
        segment.show_label &= keep[index];
    }
}

fn center_radius_for_outer_radius(outer_radius: f32) -> f32 {
    let target =
        (outer_radius * SUNBURST_CENTER_RATIO).clamp(SUNBURST_CENTER_MIN, SUNBURST_CENTER_MAX);
    target
        .min(outer_radius * SUNBURST_CENTER_MAX_RATIO)
        .max(outer_radius * 0.12)
}

fn max_depth_for_available_radius(available_radius: f32) -> usize {
    if available_radius < SUNBURST_MIN_RING_WIDTH {
        return 0;
    }

    ((available_radius / SUNBURST_MIN_RING_WIDTH).floor() as usize).clamp(1, SUNBURST_MAX_DEPTH)
}

fn sunburst_child_config(config: TreemapConfig, remaining_segments: usize) -> TreemapConfig {
    TreemapConfig {
        max_rects: config
            .max_rects
            .max(1)
            .min(SUNBURST_CHILD_LIMIT)
            .min(remaining_segments.max(1)),
        ..config
    }
}

fn should_show_child_ring(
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

fn sunburst_label_can_paint(
    sweep: f32,
    inner_radius: f32,
    outer_radius: f32,
    ring_width: f32,
) -> bool {
    let mid_radius = (inner_radius + outer_radius) / 2.0;
    sweep >= SUNBURST_LABEL_MIN_SWEEP
        && sweep * mid_radius >= SUNBURST_LABEL_MIN_ARC_LENGTH
        && ring_width >= SUNBURST_LABEL_LINE_HEIGHT + 4.0
}

pub(crate) fn hovered_sunburst_item_for_event(
    layout: &VisibleSunburstLayout,
    bounds: Bounds<gpui::Pixels>,
    event: &MouseMoveEvent,
) -> Option<TreemapItem> {
    if !bounds.contains(&event.position) {
        return None;
    }

    let local_x = (event.position.x - bounds.origin.x).as_f32();
    let local_y = (event.position.y - bounds.origin.y).as_f32();
    hit_test_sunburst_layout(layout, local_x, local_y).map(TreemapItem::hover_snapshot)
}

pub(crate) fn is_sunburst_open_gesture(
    event: &MouseDownEvent,
    bounds: Bounds<gpui::Pixels>,
) -> bool {
    event.button == MouseButton::Left && event.click_count >= 2 && bounds.contains(&event.position)
}

pub(crate) fn is_sunburst_expand_gesture(
    event: &MouseDownEvent,
    bounds: Bounds<gpui::Pixels>,
) -> bool {
    event.button == MouseButton::Left && event.click_count == 1 && bounds.contains(&event.position)
}

pub(crate) fn sunburst_item_for_position(
    layout: &VisibleSunburstLayout,
    bounds: Bounds<gpui::Pixels>,
    x: gpui::Pixels,
    y: gpui::Pixels,
) -> Option<TreemapItem> {
    let local_x = (x - bounds.origin.x).as_f32();
    let local_y = (y - bounds.origin.y).as_f32();
    hit_test_sunburst_layout(layout, local_x, local_y).cloned()
}

fn hit_test_sunburst_layout(
    layout: &VisibleSunburstLayout,
    x: f32,
    y: f32,
) -> Option<&TreemapItem> {
    let dx = x - layout.center_x;
    let dy = y - layout.center_y;
    let radius = (dx * dx + dy * dy).sqrt();
    if radius < layout.inner_radius || radius > layout.outer_radius {
        return None;
    }

    let angle = angle_for_point(dx, dy);
    layout
        .segments
        .iter()
        .rev()
        .find(|segment| {
            radius >= segment.inner_radius
                && radius <= segment.outer_radius
                && angle_is_inside_segment(angle, segment)
        })
        .map(|segment| &segment.item)
}

fn angle_for_point(dx: f32, dy: f32) -> f32 {
    let mut angle = dy.atan2(dx) + PI / 2.0;
    while angle < 0.0 {
        angle += TAU;
    }
    while angle >= TAU {
        angle -= TAU;
    }
    angle
}

fn angle_is_inside_segment(angle: f32, segment: &VisibleSunburstSegment) -> bool {
    angle >= segment.start_angle - f32::EPSILON && angle <= segment.end_angle + f32::EPSILON
}

pub(crate) fn paint_sunburst(
    layout: &VisibleSunburstLayout,
    canvas_bounds: Bounds<gpui::Pixels>,
    center_label: &str,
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
        .and_then(|key| sunburst_hover_path_segments(layout, key))
        .unwrap_or_default();
    let hover_path_keys = hover_path
        .iter()
        .map(|segment| segment.item.item_key())
        .collect::<HashSet<_>>();
    let dim_progress = if hover_path.is_empty() {
        0.0
    } else {
        hover_progress
    };

    for segment in &layout.segments {
        if hover_path_keys.contains(&segment.item.item_key()) {
            continue;
        }

        paint_sunburst_segment(segment, layout, canvas_bounds, 0.0, dim_progress, window);
    }

    for hovered_segment in hover_path {
        paint_sunburst_segment(
            hovered_segment,
            layout,
            canvas_bounds,
            hover_progress,
            0.0,
            window,
        );
    }

    paint_sunburst_center(layout, canvas_bounds, center_label, window, cx);

    for segment in &layout.segments {
        if segment.show_label && !hover_path_keys.contains(&segment.item.item_key()) {
            paint_sunburst_label(
                segment,
                layout,
                canvas_bounds,
                0.0,
                dim_progress,
                window,
                cx,
            );
        }
    }

    for segment in &layout.segments {
        if segment.show_label && hover_path_keys.contains(&segment.item.item_key()) {
            paint_sunburst_label(
                segment,
                layout,
                canvas_bounds,
                hover_progress,
                0.0,
                window,
                cx,
            );
        }
    }

    if let Some(tooltip) = hover_tooltip {
        crate::treemap::paint_hover_tooltip(tooltip, canvas_bounds, now, window, cx);
    }
}

fn sunburst_hover_path_segments<'a>(
    layout: &'a VisibleSunburstLayout,
    hover_key: &ItemKey,
) -> Option<Vec<&'a VisibleSunburstSegment>> {
    let hovered = layout
        .segments
        .iter()
        .find(|segment| segment.item.item_key() == *hover_key)?;
    let mut path = layout
        .segments
        .iter()
        .filter(|segment| {
            segment.item.item_key() == hovered.item.item_key()
                || (segment.item.is_dir
                    && segment.depth < hovered.depth
                    && segment_contains_segment(segment, hovered))
        })
        .collect::<Vec<_>>();

    path.sort_by_key(|segment| segment.depth);
    Some(path)
}

fn segment_contains_segment(
    parent: &VisibleSunburstSegment,
    child: &VisibleSunburstSegment,
) -> bool {
    const EPSILON: f32 = 0.000_01;

    parent.start_angle <= child.start_angle + EPSILON
        && parent.end_angle + EPSILON >= child.end_angle
}

fn paint_sunburst_segment(
    segment: &VisibleSunburstSegment,
    layout: &VisibleSunburstLayout,
    canvas_bounds: Bounds<gpui::Pixels>,
    hover_progress: f32,
    dim_progress: f32,
    window: &mut Window,
) {
    let color = sunburst_color_for_segment(segment, hover_progress, dim_progress);

    if hover_progress <= 0.0
        && let Some(path) = segment.path.as_ref()
    {
        window.paint_path(
            translated_path(path, canvas_bounds.origin),
            Hsla::from(color),
        );
        return;
    }

    let inner_radius = (segment.inner_radius - SUNBURST_HOVER_INSET * hover_progress).max(0.0);
    let outer_radius = segment.outer_radius + SUNBURST_HOVER_OUTSET * hover_progress;
    if let Some(path) = build_sunburst_segment_path(
        layout.center_x,
        layout.center_y,
        segment.start_angle,
        segment.end_angle,
        inner_radius,
        outer_radius,
        sunburst_pad_angle(segment),
    ) {
        window.paint_path(
            translated_path(&path, canvas_bounds.origin),
            Hsla::from(color),
        );
    }
}

fn sunburst_pad_angle(segment: &VisibleSunburstSegment) -> f32 {
    sunburst_pad_angle_for_sweep(segment.sweep())
}

fn sunburst_pad_angle_for_sweep(sweep: f32) -> f32 {
    SUNBURST_PAD_ANGLE.min(sweep * 0.25)
}

fn build_sunburst_segment_path(
    center_x: f32,
    center_y: f32,
    start_angle: f32,
    end_angle: f32,
    inner_radius: f32,
    outer_radius: f32,
    pad_angle: f32,
) -> Option<Path<Pixels>> {
    const EPSILON: f32 = 1e-12;

    let start_angle = start_angle - PI / 2.0;
    let end_angle = end_angle - PI / 2.0;
    let sweep = end_angle - start_angle;
    let inner_radius = inner_radius.max(0.0);
    let outer_radius = outer_radius.max(0.0);
    if outer_radius < EPSILON || sweep.abs() < EPSILON {
        return None;
    }

    let pad_angle = if sweep.abs() >= PI { 0.0001 } else { pad_angle };
    let (outer_start, outer_end, inner_start, inner_end) =
        if inner_radius > EPSILON && pad_angle > 0.0 {
            let pad_width = outer_radius * pad_angle;
            let pad_angle_outer = pad_width / outer_radius;
            let mut pad_angle_inner = pad_width / inner_radius;
            let max_inner_pad = sweep * 0.8;
            if pad_angle_inner > max_inner_pad {
                pad_angle_inner = max_inner_pad;
            }
            (
                start_angle + pad_angle_outer * 0.5,
                end_angle - pad_angle_outer * 0.5,
                start_angle + pad_angle_inner * 0.5,
                end_angle - pad_angle_inner * 0.5,
            )
        } else {
            let pad = pad_angle * 0.5;
            (
                start_angle + pad,
                end_angle - pad,
                start_angle + pad,
                end_angle - pad,
            )
        };

    if outer_end - outer_start <= 0.0 {
        return None;
    }

    let outer_start_point = polar_point(center_x, center_y, outer_radius, outer_start);
    let outer_end_point = polar_point(center_x, center_y, outer_radius, outer_end);
    let mut builder = PathBuilder::fill();
    builder.move_to(outer_start_point);
    builder.arc_to(
        point(px(outer_radius), px(outer_radius)),
        px(0.0),
        (outer_end - outer_start).abs() > PI,
        true,
        outer_end_point,
    );

    if inner_radius > EPSILON {
        let inner_end_point = polar_point(center_x, center_y, inner_radius, inner_end);
        let inner_start_point = polar_point(center_x, center_y, inner_radius, inner_start);
        builder.line_to(inner_end_point);
        builder.arc_to(
            point(px(inner_radius), px(inner_radius)),
            px(0.0),
            (inner_end - inner_start).abs() > PI,
            false,
            inner_start_point,
        );
    } else {
        builder.line_to(point(px(center_x), px(center_y)));
    }

    builder.close();
    builder.build().ok()
}

fn polar_point(center_x: f32, center_y: f32, radius: f32, angle: f32) -> gpui::Point<gpui::Pixels> {
    point(
        px(center_x + radius * angle.cos()),
        px(center_y + radius * angle.sin()),
    )
}

fn translated_path(path: &Path<Pixels>, offset: gpui::Point<gpui::Pixels>) -> Path<Pixels> {
    if offset.x == px(0.0) && offset.y == px(0.0) {
        return path.clone();
    }

    let mut translated = path.clone();
    translated.bounds.origin = point(
        translated.bounds.origin.x + offset.x,
        translated.bounds.origin.y + offset.y,
    );
    for vertex in &mut translated.vertices {
        vertex.xy_position = point(
            vertex.xy_position.x + offset.x,
            vertex.xy_position.y + offset.y,
        );
    }
    translated
}

fn paint_sunburst_center(
    layout: &VisibleSunburstLayout,
    canvas_bounds: Bounds<gpui::Pixels>,
    center_label: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let radius = (layout.inner_radius - SUNBURST_RING_GAP).max(0.0);
    if radius <= 0.0 {
        return;
    }

    let center = canvas_center(layout, canvas_bounds);
    let center_bounds = Bounds::new(
        point(center.x - px(radius), center.y - px(radius)),
        size(px(radius * 2.0), px(radius * 2.0)),
    );
    window.paint_shadows(center_bounds, px(radius).into(), &center_shadows());
    window.paint_quad(gpui::quad(
        center_bounds,
        px(radius),
        rgb(0xffffff),
        px(1.0),
        rgb(0xd0d5dd),
        BorderStyle::default(),
    ));

    paint_center_labels(layout, center_label, center_bounds, window, cx);
}

fn center_shadows() -> [BoxShadow; 1] {
    let mut color = Hsla::from(rgb(0x101828));
    color.a = 0.08;
    [BoxShadow {
        color,
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(4.0),
        spread_radius: px(0.0),
    }]
}

fn paint_center_labels(
    layout: &VisibleSunburstLayout,
    center_label: &str,
    bounds: Bounds<gpui::Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let available_width = bounds.size.width - px(SUNBURST_CENTER_PADDING * 2.0);
    if available_width.as_f32() < 24.0
        || bounds.size.height.as_f32() < SUNBURST_CENTER_LABEL_LINE_HEIGHT * 2.0
    {
        return;
    }

    let primary = Hsla::from(rgb(0x111827));
    let secondary = Hsla::from(rgb(0x667085));
    let name_label = fit_label_to_width(
        center_label,
        available_width,
        px(SUNBURST_CENTER_LABEL_FONT_SIZE),
        primary,
        window,
    );
    let size_label = fit_label_to_width(
        &format_size(layout.total_size),
        available_width,
        px(SUNBURST_CENTER_LABEL_FONT_SIZE),
        secondary,
        window,
    );
    let block_height = px(SUNBURST_CENTER_LABEL_LINE_HEIGHT * 2.0);
    let origin_x = bounds.origin.x + px(SUNBURST_CENTER_PADDING);
    let origin_y = bounds.origin.y + (bounds.size.height - block_height) / 2.0;

    paint_centered_label_line(
        &name_label,
        point(origin_x, origin_y),
        available_width,
        px(SUNBURST_CENTER_LABEL_FONT_SIZE),
        px(SUNBURST_CENTER_LABEL_LINE_HEIGHT),
        primary,
        window,
        cx,
    );
    paint_centered_label_line(
        &size_label,
        point(origin_x, origin_y + px(SUNBURST_CENTER_LABEL_LINE_HEIGHT)),
        available_width,
        px(SUNBURST_CENTER_LABEL_FONT_SIZE),
        px(SUNBURST_CENTER_LABEL_LINE_HEIGHT),
        secondary,
        window,
        cx,
    );
}

fn paint_sunburst_label(
    segment: &VisibleSunburstSegment,
    layout: &VisibleSunburstLayout,
    canvas_bounds: Bounds<gpui::Pixels>,
    hover_progress: f32,
    dim_progress: f32,
    window: &mut Window,
    cx: &mut App,
) {
    let mid_radius = (segment.inner_radius + segment.outer_radius) / 2.0;
    let label_width = (segment.sweep() * mid_radius * 0.78)
        .min(SUNBURST_LABEL_MAX_WIDTH)
        .max(0.0);
    if label_width < SUNBURST_LABEL_FONT_SIZE * 2.0 {
        return;
    }

    let label_point = polar_canvas_point(
        layout,
        canvas_bounds,
        mid_radius,
        segment_mid_angle(segment),
    );
    let color = sunburst_color_for_segment(segment, hover_progress, dim_progress);
    let mut text_color = Hsla::from(label_text_color_for_background(color));
    if dim_progress > 0.0 {
        text_color.a *= 1.0 - 0.42 * dim_progress;
    }
    let label = if label_width > 92.0 {
        format!("{} · {}", segment.item.name, format_size(segment.item.size))
    } else {
        segment.item.name.clone()
    };
    let label = fit_label_to_width(
        &label,
        px(label_width),
        px(SUNBURST_LABEL_FONT_SIZE),
        text_color,
        window,
    );
    let origin = point(
        label_point.x - px(label_width / 2.0),
        label_point.y - px(SUNBURST_LABEL_LINE_HEIGHT / 2.0),
    );

    paint_centered_label_line(
        &label,
        origin,
        px(label_width),
        px(SUNBURST_LABEL_FONT_SIZE),
        px(SUNBURST_LABEL_LINE_HEIGHT),
        text_color,
        window,
        cx,
    );
}

fn segment_mid_angle(segment: &VisibleSunburstSegment) -> f32 {
    (segment.start_angle + segment.end_angle) / 2.0
}

fn polar_canvas_point(
    layout: &VisibleSunburstLayout,
    canvas_bounds: Bounds<gpui::Pixels>,
    radius: f32,
    angle: f32,
) -> gpui::Point<gpui::Pixels> {
    let center = canvas_center(layout, canvas_bounds);
    let visual_angle = angle - PI / 2.0;
    point(
        center.x + px(radius * visual_angle.cos()),
        center.y + px(radius * visual_angle.sin()),
    )
}

fn canvas_center(
    layout: &VisibleSunburstLayout,
    canvas_bounds: Bounds<gpui::Pixels>,
) -> gpui::Point<gpui::Pixels> {
    point(
        canvas_bounds.origin.x + px(layout.center_x),
        canvas_bounds.origin.y + px(layout.center_y),
    )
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

fn sunburst_color_for_segment(
    segment: &VisibleSunburstSegment,
    hover_progress: f32,
    dim_progress: f32,
) -> Rgba {
    let mut color = color_for_item(&segment.item, segment.color_index);
    if !segment.item.is_aggregate && !segment.item.is_metadata {
        color = color_for_depth(color, segment.depth);
    }
    if dim_progress > 0.0 {
        color = dim_color(color, dim_progress);
    }
    if hover_progress > 0.0 {
        color = lighten_color(color, 0.12 * hover_progress);
    }
    color
}

fn color_for_item(item: &TreemapItem, color_index: Option<usize>) -> Rgba {
    if item.is_aggregate {
        return rgb(SUNBURST_AGGREGATE_COLOR);
    }
    if item.is_metadata {
        return rgb(SUNBURST_METADATA_COLOR);
    }

    rgb(SUNBURST_PALETTE[color_index
        .unwrap_or_else(|| base_palette_index_for_item(item).expect("normal items use palette"))])
}

fn color_for_depth(color: Rgba, depth: usize) -> Rgba {
    match depth % 3 {
        0 => color,
        1 => lighten_color(color, 0.05),
        _ => darken_color(color, 0.04),
    }
}

fn visible_palette_index_for_item(
    item: &TreemapItem,
    parent_color_index: Option<usize>,
) -> Option<usize> {
    let idx = base_palette_index_for_item(item)?;
    if parent_color_index == Some(idx) {
        Some((idx + 1) % SUNBURST_PALETTE.len())
    } else {
        Some(idx)
    }
}

fn base_palette_index_for_item(item: &TreemapItem) -> Option<usize> {
    if item.is_aggregate || item.is_metadata {
        return None;
    }

    Some(stable_hash(&palette_key_for_item(item)) as usize % SUNBURST_PALETTE.len())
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
        rgb(SUNBURST_DARK_LABEL_COLOR)
    } else {
        rgb(SUNBURST_LIGHT_LABEL_COLOR)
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
    fn sunburst_layout_shows_first_child_ring_by_default() {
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

        let layout = build_visible_sunburst_layout(
            &dataset,
            &roots,
            &HashSet::new(),
            500.0,
            500.0,
            TreemapConfig::default(),
        );

        assert!(
            layout
                .segments
                .iter()
                .any(|segment| segment.item.path == "root\\docs")
        );
        assert!(
            layout
                .segments
                .iter()
                .any(|segment| segment.item.path == "root\\docs\\nested.txt")
        );
    }

    #[test]
    fn sunburst_deeper_rings_follow_expanded_node_refs() {
        let roots = with_node_refs(vec![test_dir(
            "root",
            "root",
            500,
            vec![test_dir(
                "docs",
                "root\\docs",
                500,
                vec![test_dir(
                    "nested",
                    "root\\docs\\nested",
                    500,
                    vec![test_file("leaf.txt", "root\\docs\\nested\\leaf.txt", 500)],
                )],
            )],
        )]);
        let dataset = TreemapDataset::from_nodes(&roots[0].children, TreemapConfig::default());

        let collapsed = build_visible_sunburst_layout(
            &dataset,
            &roots,
            &HashSet::new(),
            500.0,
            500.0,
            TreemapConfig::default(),
        );
        assert!(
            !collapsed
                .segments
                .iter()
                .any(|segment| segment.item.path == "root\\docs\\nested\\leaf.txt")
        );

        let expanded_node_refs = HashSet::from([node_ref_for_path(&roots, "root\\docs\\nested")]);
        let expanded = build_visible_sunburst_layout(
            &dataset,
            &roots,
            &expanded_node_refs,
            500.0,
            500.0,
            TreemapConfig::default(),
        );
        assert!(
            expanded
                .segments
                .iter()
                .any(|segment| segment.item.path == "root\\docs\\nested\\leaf.txt")
        );
    }

    #[test]
    fn sunburst_hit_test_prefers_deepest_segment() {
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
        let layout = build_visible_sunburst_layout(
            &dataset,
            &roots,
            &HashSet::new(),
            500.0,
            500.0,
            TreemapConfig::default(),
        );
        let child = layout
            .segments
            .iter()
            .find(|segment| segment.item.path == "root\\docs\\nested.txt")
            .expect("child segment should be visible");
        let radius = (child.inner_radius + child.outer_radius) / 2.0;
        let angle = segment_mid_angle(child);
        let visual_angle = angle - PI / 2.0;
        let x = layout.center_x + radius * visual_angle.cos();
        let y = layout.center_y + radius * visual_angle.sin();

        let hit = hit_test_sunburst_layout(&layout, x, y).expect("point should hit child segment");

        assert_eq!(hit.path, "root\\docs\\nested.txt");
    }

    #[test]
    fn sunburst_hover_path_includes_visible_ancestors() {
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
        let layout = build_visible_sunburst_layout(
            &dataset,
            &roots,
            &expanded_node_refs,
            500.0,
            500.0,
            TreemapConfig::default(),
        );

        let hover_key = ItemKey::Real(node_ref_for_path(&roots, "root\\docs\\nested\\leaf.txt"));
        let path = sunburst_hover_path_segments(&layout, &hover_key)
            .expect("leaf hover path should be visible")
            .into_iter()
            .map(|segment| segment.item.path.as_str())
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
