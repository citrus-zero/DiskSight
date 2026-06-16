use crate::components::title_bar::{
    TITLE_MENU_DROPDOWN_GAP, TITLE_MENU_DROPDOWN_LEFT_MARGIN, TITLE_MENU_DROPDOWN_SAFE_TOP,
    TitleMenu, window_title_bar,
};
use crate::components::toolbar::{SearchToolbarState, empty_state, footer_bar, tool_bar};
use crate::file_classification::{
    build_classification_index, classification_tree_to_file_nodes, export_classification_tree,
};
use crate::file_tree::{
    FileTreeColumn, FileTreeColumnWidths, FileTreeNodeStats, FileTreeRow, FileTreeRowMouseAction,
    FileTreeSort, build_file_tree_stats, build_flat_file_rows, build_visible_file_tree_rows,
    file_tree_row_mouse_action, render_file_tree_view, sort_file_tree_rows,
};
use crate::flamegraph::{
    FlameGraphDirection, FlameGraphLayoutCache, build_visible_flame_graph_layout,
    flame_graph_item_for_position, hovered_flame_graph_item_for_event,
    is_flame_graph_expand_gesture, is_flame_graph_open_gesture, paint_flame_graph,
};
use crate::ntfs::engine::{FileNode, FileTree, FileTreeSet, NodeRef, SearchEngine};
use crate::platform::windows::file_operation_gateway::{FileOperation, OperationGateway};
use crate::search::SearchIndex;
use crate::sunburst::{
    SunburstLayoutCache, build_visible_sunburst_layout, hovered_sunburst_item_for_event,
    is_sunburst_expand_gesture, is_sunburst_open_gesture, paint_sunburst,
    sunburst_item_for_position,
};
use crate::treemap::{
    HoverTooltipSnapshot, HoverTransition, ItemKey, LayoutCache, TREEMAP_BACKGROUND_COLOR,
    TREEMAP_SINGLE_CLICK_DELAY_MS, TREEMAP_TOOLTIP_DELAY_MS, TreemapConfig, TreemapDataset,
    TreemapItem, aggregate_preview_label, build_visible_treemap_layout, collapse_expanded_item,
    find_node_by_path, find_node_for_item, format_size, format_size_percent,
    hovered_item_for_event, is_expandable_item, is_treemap_expand_gesture, is_treemap_open_gesture,
    item_for_position, paint_treemap,
};
use crate::utils::breadcrumb_util::{
    BreadcrumbSegment, BreadcrumbTarget, aggregate_breadcrumb_label, breadcrumb_segments,
};
use crate::utils::format_util::format_scan_elapsed;
use crate::utils::navigation_util::{
    ViewLocation, file_tree_row_hover_item, location_for_open_item,
};
use crate::utils::scan_util::{ScanTarget, scan_result_roots};
use crate::utils::search_util::{
    SearchRefresh, SearchResult, current_unix_time, filter_nodes_by_paths, search_query_is_active,
};
use crate::{
    FocusSearch, LocateSearchResult, ScanAllFiles, SearchNext, SearchPrevious, SelectFolder,
    ToggleSearchFilter, ToggleTreemapLegend, ViewBarChart, ViewClassificationTreemap,
    ViewDirectoryTree, ViewFileList, ViewFlameGraph, ViewIcicleChart, ViewSunburst, ViewTreemap,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Bounds, BoxShadow, ClipboardItem, Context, CursorStyle, Div, Edges, Entity,
    FocusHandle, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, PathPromptOptions, Render, Stateful, StatefulInteractiveElement, Styled,
    Subscription, UniformListScrollHandle, Window, anchored, canvas, deferred, div, hsla, point,
    px, rgb,
};
use gpui_component::input::{InputEvent, InputState};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAIN_VIEW_CONTEXT: &str = "MainView";
const FILE_CONTEXT_MENU_MIN_WIDTH: f32 = 236.0;
const FILE_CONTEXT_MENU_MAX_WIDTH: f32 = 420.0;
const FILE_CONTEXT_MENU_WINDOW_MARGIN: f32 = 8.0;
const FILE_CONTEXT_MENU_TITLE_MAX_CHARS: usize = 48;
const FILE_CONTEXT_MENU_PATH_MAX_CHARS: usize = 72;
const AGGREGATE_DETAIL_SIZE_CLIFF_RATIO: f64 = 64.0;
const SEARCH_INPUT_DEBOUNCE_MS: u64 = 180;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ContentView {
    Treemap,
    ClassificationTreemap,
    Sunburst,
    FlameGraph,
    IcicleChart,
    BarChart,
    FileTree,
    FileList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreemapSingleClickAction {
    SelectOnly,
    ExpandSelected,
}

#[derive(Debug, Clone)]
enum ScanState {
    Empty,
    Scanning,
    Ready,
    Failed(String),
}

#[derive(Debug, Clone)]
struct FileContextMenu {
    item: TreemapItem,
    position: gpui::Point<gpui::Pixels>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OperationKind {
    View,
    Search,
}

impl OperationKind {
    fn label(self) -> &'static str {
        match self {
            OperationKind::View => "视图",
            OperationKind::Search => "搜索",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct OperationTiming {
    kind: OperationKind,
    elapsed: Duration,
}

#[derive(Clone)]
struct DatasetBuildInput {
    roots: Arc<Vec<FileNode>>,
    current_path: Option<String>,
    aggregate_chain: Vec<TreemapItem>,
    config: TreemapConfig,
}

fn legacy_tree_set_from_roots(nodes: &[FileNode]) -> FileTreeSet {
    if nodes.is_empty() {
        FileTreeSet::default()
    } else {
        FileTreeSet::new(vec![FileTree::from_legacy_roots(0, nodes)])
    }
}

#[cfg(test)]
fn attach_node_refs_by_path(nodes: &mut [FileNode], materialized_nodes: &[FileNode]) {
    let mut node_refs_by_path = HashMap::new();
    collect_node_refs_by_path(materialized_nodes, &mut node_refs_by_path);
    apply_node_refs_by_path(nodes, &node_refs_by_path);
}

#[cfg(test)]
fn collect_node_refs_by_path(nodes: &[FileNode], output: &mut HashMap<String, NodeRef>) {
    for node in nodes {
        if let Some(node_ref) = node.node_ref {
            output.insert(node.path.clone(), node_ref);
        }
        collect_node_refs_by_path(&node.children, output);
    }
}

#[cfg(test)]
fn apply_node_refs_by_path(nodes: &mut [FileNode], node_refs_by_path: &HashMap<String, NodeRef>) {
    for node in nodes {
        node.node_ref = node_refs_by_path.get(&node.path).copied();
        apply_node_refs_by_path(&mut node.children, node_refs_by_path);
    }
}

fn search_result_item_key(result: &SearchResult) -> ItemKey {
    result
        .node_ref
        .map(ItemKey::Real)
        .unwrap_or_else(|| ItemKey::Virtual(result.path.clone()))
}

fn find_node_for_file_tree_row<'a>(
    roots: &'a [FileNode],
    row: &FileTreeRow,
) -> Option<&'a FileNode> {
    row.node_ref
        .and_then(|node_ref| {
            roots
                .iter()
                .find_map(|root| find_node_ref_in_tree(root, node_ref))
        })
        .or_else(|| find_node_by_path(roots, &row.path))
}

fn find_node_ref_in_tree(node: &FileNode, node_ref: NodeRef) -> Option<&FileNode> {
    if node.node_ref == Some(node_ref) {
        return Some(node);
    }
    node.children
        .iter()
        .find_map(|child| find_node_ref_in_tree(child, node_ref))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileContextMenuAction {
    Open,
    ToggleExpansion,
    RevealInFileManager,
    CopyPath,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FooterStatusItem {
    pub(crate) label: &'static str,
    pub(crate) value: String,
}

impl FooterStatusItem {
    fn new(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
        }
    }
}

pub struct MainView {
    focus_handle: Option<FocusHandle>,
    scan_target: Option<ScanTarget>,
    scan_state: ScanState,
    pub(super) view_mode: ContentView,
    roots: Arc<Vec<FileNode>>,
    trees: Arc<FileTreeSet>,
    filtered_roots: Arc<Vec<FileNode>>,
    classification_roots: Arc<Vec<FileNode>>,
    classification_roots_ready: bool,
    classification_roots_preheating: bool,
    current_path: Option<String>,
    aggregate_chain: Vec<TreemapItem>,
    file_location: ViewLocation,
    classification_location: ViewLocation,
    current_dataset: TreemapDataset,
    current_dataset_pending: bool,
    dataset_build_generation: u64,
    hovered_key: Option<ItemKey>,
    hovered_item: Option<TreemapItem>,
    hovered_position: Option<gpui::Point<gpui::Pixels>>,
    hovered_since: Option<Instant>,
    hover_transition: HoverTransition,
    selected_treemap_key: Option<ItemKey>,
    layout_cache: Rc<RefCell<Option<LayoutCache>>>,
    sunburst_layout_cache: Rc<RefCell<Option<SunburstLayoutCache>>>,
    flame_graph_layout_cache: Rc<RefCell<Option<FlameGraphLayoutCache>>>,
    file_tree_stats: HashMap<String, FileTreeNodeStats>,
    filtered_file_tree_stats: HashMap<String, FileTreeNodeStats>,
    file_tree_stats_ready: bool,
    file_tree_stats_pending: bool,
    file_tree_scroll_handle: UniformListScrollHandle,
    pub(crate) file_tree_column_widths: FileTreeColumnWidths,
    file_tree_column_widths_initialized: bool,
    file_tree_sort: FileTreeSort,
    file_list_rows_cache: RefCell<Option<Arc<Vec<FileTreeRow>>>>,
    expanded_node_refs: HashSet<NodeRef>,
    pub(super) active_title_menu: Option<TitleMenu>,
    file_context_menu: Option<FileContextMenu>,
    title_menu_button_bounds: HashMap<TitleMenu, Bounds<gpui::Pixels>>,
    hover_detail_epoch: u64,
    pending_expand_epoch: u64,
    scan_generation: u64,
    search_generation: u64,
    search_refresh_pending: bool,
    search_index: Option<Arc<SearchIndex>>,
    search_index_pending: bool,
    search_total_matches: usize,
    search_visible_matches: usize,
    search_truncated: bool,
    search_error: Option<String>,
    scan_started_at: Option<Instant>,
    last_scan_elapsed: Option<Duration>,
    last_operation_elapsed: Option<OperationTiming>,
    config: TreemapConfig,
    show_treemap_legend: bool,
    search_query: String,
    search_filter_enabled: bool,
    search_results: Vec<SearchResult>,
    search_result_index: Option<usize>,
    search_input: Option<Entity<InputState>>,
    search_input_subscriptions: Vec<Subscription>,
}

impl MainView {
    pub(crate) fn new() -> Self {
        Self {
            focus_handle: None,
            scan_target: None,
            scan_state: ScanState::Empty,
            view_mode: ContentView::Treemap,
            roots: Arc::new(Vec::new()),
            trees: Arc::new(FileTreeSet::default()),
            filtered_roots: Arc::new(Vec::new()),
            classification_roots: Arc::new(Vec::new()),
            classification_roots_ready: false,
            classification_roots_preheating: false,
            current_path: None,
            aggregate_chain: Vec::new(),
            file_location: ViewLocation::new(None),
            classification_location: ViewLocation::new(None),
            current_dataset: TreemapDataset::empty(),
            current_dataset_pending: false,
            dataset_build_generation: 0,
            hovered_key: None,
            hovered_item: None,
            hovered_position: None,
            hovered_since: None,
            hover_transition: HoverTransition::idle(),
            selected_treemap_key: None,
            layout_cache: Rc::new(RefCell::new(None)),
            sunburst_layout_cache: Rc::new(RefCell::new(None)),
            flame_graph_layout_cache: Rc::new(RefCell::new(None)),
            file_tree_stats: HashMap::new(),
            filtered_file_tree_stats: HashMap::new(),
            file_tree_stats_ready: false,
            file_tree_stats_pending: false,
            file_tree_scroll_handle: UniformListScrollHandle::new(),
            file_tree_column_widths: FileTreeColumnWidths::default(),
            file_tree_column_widths_initialized: false,
            file_tree_sort: FileTreeSort::default(),
            file_list_rows_cache: RefCell::new(None),
            expanded_node_refs: HashSet::new(),
            active_title_menu: None,
            file_context_menu: None,
            title_menu_button_bounds: HashMap::new(),
            hover_detail_epoch: 0,
            pending_expand_epoch: 0,
            scan_generation: 0,
            search_generation: 0,
            search_refresh_pending: false,
            search_index: None,
            search_index_pending: false,
            search_total_matches: 0,
            search_visible_matches: 0,
            search_truncated: false,
            search_error: None,
            scan_started_at: None,
            last_scan_elapsed: None,
            last_operation_elapsed: None,
            config: TreemapConfig::default(),
            show_treemap_legend: true,
            search_query: String::new(),
            search_filter_enabled: false,
            search_results: Vec::new(),
            search_result_index: None,
            search_input: None,
            search_input_subscriptions: Vec::new(),
        }
    }

    fn ensure_focus_handle(&mut self, cx: &mut Context<Self>) -> FocusHandle {
        self.focus_handle
            .get_or_insert_with(|| cx.focus_handle())
            .clone()
    }

    fn ensure_search_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(input) = self.search_input.as_ref() {
            return input.clone();
        }

        let initial_value = self.search_query.clone();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("搜索文件名，或 ext:mp4 size>1GB modified:within(7d)")
                .clean_on_escape()
                .default_value(initial_value)
        });
        let subscription = cx.subscribe_in(&input, window, Self::on_search_input_event);
        self.search_input = Some(input.clone());
        self.search_input_subscriptions.push(subscription);
        input
    }

    fn on_search_input_event(
        &mut self,
        state: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.set_search_query(state.read(cx).value().to_string(), cx);
            }
            InputEvent::PressEnter { secondary } => {
                if *secondary {
                    self.go_to_previous_search_result(cx);
                } else {
                    self.locate_active_search_result(cx);
                }
            }
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    /// 处理选择文件夹菜单操作
    fn on_select_folder(&mut self, _: &SelectFolder, _: &mut Window, cx: &mut Context<Self>) {
        let paths = std::borrow::Borrow::<App>::borrow(cx).prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择文件夹".into()),
        });
        let entity = cx.entity().downgrade();

        cx.spawn(async move |_, cx| match paths.await {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.first().cloned() {
                    entity.update(cx, |this, cx| this.begin_scan(path, cx)).ok();
                }
            }
            Ok(Ok(None)) | Ok(Err(_)) | Err(_) => {}
        })
        .detach();
    }

    fn on_scan_all_files(&mut self, _: &ScanAllFiles, _: &mut Window, cx: &mut Context<Self>) {
        self.begin_scan_all_files(cx);
    }

    pub(super) fn toggle_title_menu(&mut self, menu: TitleMenu, cx: &mut Context<Self>) {
        if self.file_context_menu.take().is_some() {
            self.restart_hover_delay(cx);
        }
        self.active_title_menu = if self.active_title_menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    pub(super) fn switch_title_menu_on_hover(&mut self, menu: TitleMenu, cx: &mut Context<Self>) {
        if self.active_title_menu.is_some() && self.active_title_menu != Some(menu) {
            self.active_title_menu = Some(menu);
            cx.notify();
        }
    }

    pub(super) fn close_title_menu(&mut self, cx: &mut Context<Self>) {
        if self.active_title_menu.take().is_some() {
            cx.notify();
        }
    }

    fn open_file_context_menu(
        &mut self,
        item: TreemapItem,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.active_title_menu = None;
        self.cancel_pending_expand();
        self.file_context_menu = Some(FileContextMenu { item, position });
        cx.notify();
    }

    fn close_file_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.file_context_menu.take().is_some() {
            self.restart_hover_delay(cx);
            cx.notify();
        }
    }

    fn execute_file_context_menu_action(
        &mut self,
        action: FileContextMenuAction,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.file_context_menu.take() else {
            return;
        };

        self.cancel_pending_expand();
        match action {
            FileContextMenuAction::Open => self.open_item(&menu.item, cx),
            FileContextMenuAction::ToggleExpansion => self.toggle_item_expansion(&menu.item, cx),
            FileContextMenuAction::RevealInFileManager => {
                if self.validate_reveal_in_file_manager(&menu.item).is_ok() {
                    let _ = reveal_path_in_file_manager(&menu.item.path, menu.item.is_dir);
                }
            }
            FileContextMenuAction::CopyPath => {
                cx.write_to_clipboard(ClipboardItem::new_string(menu.item.path));
            }
        }
        self.restart_hover_delay(cx);
        cx.notify();
    }

    pub(super) fn update_title_menu_button_bounds(
        &mut self,
        menu: TitleMenu,
        bounds: Bounds<gpui::Pixels>,
    ) {
        self.title_menu_button_bounds.insert(menu, bounds);
    }

    pub(super) fn title_menu_dropdown_position(
        &self,
        menu: TitleMenu,
    ) -> gpui::Point<gpui::Pixels> {
        let Some(bounds) = self.title_menu_button_bounds.get(&menu) else {
            return point(
                px(TITLE_MENU_DROPDOWN_LEFT_MARGIN),
                px(TITLE_MENU_DROPDOWN_SAFE_TOP),
            );
        };

        let min_edge = px(TITLE_MENU_DROPDOWN_LEFT_MARGIN);
        let min_top = px(TITLE_MENU_DROPDOWN_SAFE_TOP);
        let mut x = bounds.left();
        let mut y = bounds.bottom() + px(TITLE_MENU_DROPDOWN_GAP);
        if x < min_edge {
            x = min_edge;
        }
        if y < min_top {
            y = min_top;
        }

        point(x, y)
    }

    /// 开始扫描文件夹
    fn begin_scan(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let generation = self.scan_generation;
        let scan_target = ScanTarget::Folder(path.clone());
        let path_for_scan = path.display().to_string();
        let entity = cx.entity().downgrade();

        self.prepare_scan(scan_target.clone());
        cx.notify();

        let scan_task = cx.background_spawn(async move {
            let started_at = Instant::now();
            let result = SearchEngine::scan_paths_trees(&[path_for_scan.as_str()]);
            log_scan_timing("background scan_paths_trees", started_at.elapsed());
            result
        });

        cx.spawn(async move |_, cx| {
            let result = scan_task.await;
            entity
                .update(cx, |this, cx| {
                    if this.scan_generation != generation {
                        return;
                    }

                    match result {
                        Ok(trees) => {
                            this.apply_scan_tree_result_deferred(scan_target, trees, cx);
                            this.schedule_search_index_build(cx);
                            this.schedule_view_data_build(this.view_mode, cx);
                        }
                        Err(error) => this.apply_scan_failure(error.to_string()),
                    }
                    this.schedule_classification_preheat(cx);
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn begin_scan_all_files(&mut self, cx: &mut Context<Self>) {
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let generation = self.scan_generation;
        let scan_target = ScanTarget::AllFiles;
        let entity = cx.entity().downgrade();

        self.prepare_scan(scan_target.clone());
        cx.notify();

        let scan_task = cx.background_spawn(async move {
            let started_at = Instant::now();
            let result = SearchEngine::scan_all_trees();
            log_scan_timing("background scan_all_trees", started_at.elapsed());
            result
        });

        cx.spawn(async move |_, cx| {
            let result = scan_task.await;
            entity
                .update(cx, |this, cx| {
                    if this.scan_generation != generation {
                        return;
                    }

                    match result {
                        Ok(trees) => {
                            this.apply_scan_tree_result_deferred(scan_target, trees, cx);
                            this.schedule_search_index_build(cx);
                            this.schedule_view_data_build(this.view_mode, cx);
                        }
                        Err(error) => this.apply_scan_failure(error.to_string()),
                    }
                    this.schedule_classification_preheat(cx);
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn prepare_scan(&mut self, target: ScanTarget) {
        self.scan_target = Some(target);
        self.scan_state = ScanState::Scanning;
        self.scan_started_at = Some(Instant::now());
        self.last_scan_elapsed = None;
        self.last_operation_elapsed = None;
        self.roots = Arc::new(Vec::new());
        self.trees = Arc::new(FileTreeSet::default());
        self.filtered_roots = Arc::new(Vec::new());
        self.classification_roots = Arc::new(Vec::new());
        self.classification_roots_ready = false;
        self.classification_roots_preheating = false;
        self.file_tree_stats.clear();
        self.filtered_file_tree_stats.clear();
        self.file_tree_stats_ready = false;
        self.file_tree_stats_pending = false;
        self.search_results.clear();
        self.search_result_index = None;
        self.search_index = None;
        self.search_index_pending = false;
        self.search_total_matches = 0;
        self.search_visible_matches = 0;
        self.search_truncated = false;
        self.search_error = None;
        self.file_tree_scroll_handle = UniformListScrollHandle::new();
        self.file_tree_column_widths_initialized = false;
        self.clear_file_list_rows_cache();
        self.reset_location_state();
        self.current_dataset = TreemapDataset::empty();
        self.current_dataset_pending = false;
        self.file_context_menu = None;
        self.clear_expanded_state();
        self.clear_hover_state();
        self.clear_treemap_selection_state();
        self.clear_layout_cache();
    }

    #[cfg(test)]
    fn apply_scan_result(&mut self, target: ScanTarget, mut nodes: Vec<FileNode>) {
        let trees = legacy_tree_set_from_roots(&nodes);
        attach_node_refs_by_path(&mut nodes, &trees.to_legacy_roots());
        self.apply_scan_result_state(target, trees, nodes, true);
    }

    fn apply_scan_tree_result_deferred(
        &mut self,
        target: ScanTarget,
        trees: FileTreeSet,
        cx: &mut Context<Self>,
    ) {
        let started_at = Instant::now();
        let nodes = trees.to_legacy_roots();
        log_scan_timing(
            "scan_tree legacy view materialization",
            started_at.elapsed(),
        );
        self.apply_scan_result_state(target, trees, nodes, false);
        self.schedule_current_dataset_build(OperationKind::View, cx);
    }

    fn apply_scan_result_state(
        &mut self,
        target: ScanTarget,
        trees: FileTreeSet,
        nodes: Vec<FileNode>,
        rebuild_dataset_now: bool,
    ) {
        let apply_started_at = Instant::now();
        let mut step_started_at = Instant::now();

        let nodes = scan_result_roots(&target, nodes);
        log_scan_timing("scan_result_roots", step_started_at.elapsed());

        step_started_at = Instant::now();
        let current_path = self.initial_current_path(&nodes);
        log_scan_timing("initial_current_path", step_started_at.elapsed());

        step_started_at = Instant::now();
        self.scan_target = Some(target);
        self.file_tree_scroll_handle = UniformListScrollHandle::new();
        self.file_tree_column_widths_initialized = false;
        self.roots = Arc::new(nodes);
        self.trees = Arc::new(trees);
        self.classification_roots = Arc::new(Vec::new());
        self.classification_roots_ready = false;
        self.classification_roots_preheating = false;
        self.file_tree_stats.clear();
        self.filtered_file_tree_stats.clear();
        self.file_tree_stats_ready = false;
        self.file_tree_stats_pending = false;
        self.search_index = None;
        self.search_index_pending = false;
        self.search_total_matches = 0;
        self.search_visible_matches = 0;
        self.search_truncated = false;
        self.search_error = None;
        self.clear_file_list_rows_cache();
        self.scan_state = ScanState::Ready;
        self.clear_expanded_state();
        self.clear_hover_state();
        self.clear_treemap_selection_state();
        self.file_location = ViewLocation::new(current_path);
        self.classification_location = ViewLocation::new(None);
        self.apply_location_state(self.stored_location_for_view(self.view_mode));
        log_scan_timing("apply_scan_state", step_started_at.elapsed());

        step_started_at = Instant::now();
        if rebuild_dataset_now {
            self.rebuild_current_dataset();
            log_scan_timing("rebuild_current_dataset", step_started_at.elapsed());
        } else if Self::view_uses_current_dataset(self.view_mode) && !self.roots.is_empty() {
            self.dataset_build_generation = self.dataset_build_generation.wrapping_add(1);
            self.current_dataset = TreemapDataset::empty();
            self.current_dataset_pending = true;
            self.clear_layout_cache();
            log_scan_timing("defer rebuild_current_dataset", step_started_at.elapsed());
        } else {
            self.current_dataset = TreemapDataset::empty();
            self.current_dataset_pending = false;
            self.clear_layout_cache();
            log_scan_timing("skip rebuild_current_dataset", step_started_at.elapsed());
        }
        self.finish_scan_timer();
        log_scan_timing("apply_scan_result total", apply_started_at.elapsed());
        if let Some(elapsed) = self.last_scan_elapsed {
            log_scan_timing("trigger_to_ready total", elapsed);
        }
    }

    fn apply_scan_failure(&mut self, error: String) {
        self.scan_state = ScanState::Failed(error);
        self.roots = Arc::new(Vec::new());
        self.trees = Arc::new(FileTreeSet::default());
        self.filtered_roots = Arc::new(Vec::new());
        self.classification_roots = Arc::new(Vec::new());
        self.classification_roots_ready = false;
        self.classification_roots_preheating = false;
        self.file_tree_stats.clear();
        self.filtered_file_tree_stats.clear();
        self.file_tree_stats_ready = false;
        self.file_tree_stats_pending = false;
        self.search_results.clear();
        self.search_result_index = None;
        self.search_index = None;
        self.search_index_pending = false;
        self.search_total_matches = 0;
        self.search_visible_matches = 0;
        self.search_truncated = false;
        self.search_error = None;
        self.file_tree_scroll_handle = UniformListScrollHandle::new();
        self.file_tree_column_widths_initialized = false;
        self.clear_file_list_rows_cache();
        self.reset_location_state();
        self.current_dataset = TreemapDataset::empty();
        self.current_dataset_pending = false;
        self.file_context_menu = None;
        self.clear_expanded_state();
        self.clear_hover_state();
        self.clear_treemap_selection_state();
        self.clear_layout_cache();
        self.finish_scan_timer();
    }

    fn finish_scan_timer(&mut self) {
        self.last_scan_elapsed = self
            .scan_started_at
            .take()
            .map(|started_at| started_at.elapsed());
    }

    fn schedule_search_index_build(&mut self, cx: &mut Context<Self>) {
        if self.trees.is_empty() && !self.roots.is_empty() {
            self.trees = Arc::new(legacy_tree_set_from_roots(self.roots.as_slice()));
        }
        if !matches!(self.scan_state, ScanState::Ready)
            || self.trees.is_empty()
            || self.search_index.is_some()
            || self.search_index_pending
        {
            return;
        }

        self.search_index_pending = true;
        let generation = self.scan_generation;
        let trees = Arc::clone(&self.trees);
        let entity = cx.entity().downgrade();
        let task = cx.background_spawn(async move {
            let started_at = Instant::now();
            let index = Arc::new(SearchIndex::build_trees(trees));
            log_scan_timing("background SearchIndex::build_trees", started_at.elapsed());
            index
        });

        cx.spawn(async move |_, cx| {
            let index = task.await;
            entity
                .update(cx, |this, cx| {
                    if this.scan_generation != generation {
                        return;
                    }

                    this.search_index = Some(index);
                    this.search_index_pending = false;
                    if this.search_query_active() {
                        this.schedule_search_refresh(cx);
                    }
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    #[cfg(test)]
    fn ensure_search_index_now(&mut self) -> Option<Arc<SearchIndex>> {
        if self.trees.is_empty() && !self.roots.is_empty() {
            self.trees = Arc::new(legacy_tree_set_from_roots(self.roots.as_slice()));
        }
        if self.search_index.is_none() && !self.trees.is_empty() {
            self.search_index = Some(Arc::new(SearchIndex::build_trees(Arc::clone(&self.trees))));
            self.search_index_pending = false;
        }
        self.search_index.clone()
    }

    fn schedule_classification_preheat(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.scan_state, ScanState::Ready)
            || self.classification_roots_ready
            || self.classification_roots_preheating
            || self.roots.is_empty()
        {
            return;
        }

        self.classification_roots_preheating = true;
        let generation = self.scan_generation;
        let roots = Arc::clone(&self.roots);
        let entity = cx.entity().downgrade();

        let preheat_task = cx.background_spawn(async move {
            let started_at = Instant::now();
            let classification_index = build_classification_index(roots.as_slice());
            log_scan_timing("preheat build_classification_index", started_at.elapsed());

            let started_at = Instant::now();
            let classification_tree = export_classification_tree(&classification_index);
            log_scan_timing("preheat export_classification_tree", started_at.elapsed());

            let started_at = Instant::now();
            let classification_roots = classification_tree_to_file_nodes(&classification_tree);
            log_scan_timing(
                "preheat classification_tree_to_file_nodes",
                started_at.elapsed(),
            );
            classification_roots
        });

        cx.spawn(async move |_, cx| {
            let classification_roots = preheat_task.await;
            entity
                .update(cx, |this, cx| {
                    if this.scan_generation != generation {
                        return;
                    }

                    this.classification_roots_preheating = false;
                    if this.classification_roots_ready {
                        return;
                    }

                    this.classification_roots = Arc::new(classification_roots);
                    this.classification_roots_ready = true;

                    if this.view_mode == ContentView::ClassificationTreemap {
                        let location = this.sanitized_location_for_active_roots(
                            this.stored_location_for_view(this.view_mode),
                        );
                        this.apply_location_state(location);
                        this.schedule_current_dataset_build(OperationKind::View, cx);
                        cx.notify();
                    }
                })
                .ok();
        })
        .detach();
    }

    fn schedule_file_tree_stats_build(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.scan_state, ScanState::Ready)
            || self.file_tree_stats_ready
            || self.file_tree_stats_pending
            || self.roots.is_empty()
        {
            return;
        }

        self.file_tree_stats_pending = true;
        let generation = self.scan_generation;
        let roots = Arc::clone(&self.roots);
        let entity = cx.entity().downgrade();

        let task = cx.background_spawn(async move {
            let started_at = Instant::now();
            let stats = build_file_tree_stats(roots.as_slice());
            let elapsed = started_at.elapsed();
            log_scan_timing("background build_file_tree_stats", elapsed);
            (stats, elapsed)
        });

        cx.spawn(async move |_, cx| {
            let (stats, elapsed) = task.await;
            entity
                .update(cx, |this, cx| {
                    if this.scan_generation != generation {
                        return;
                    }

                    this.file_tree_stats = stats;
                    this.file_tree_stats_ready = true;
                    this.file_tree_stats_pending = false;
                    if this.view_mode == ContentView::FileTree {
                        this.record_operation_elapsed(OperationKind::View, elapsed);
                        cx.notify();
                    }
                })
                .ok();
        })
        .detach();
    }

    fn schedule_current_dataset_build(
        &mut self,
        kind: OperationKind,
        cx: &mut Context<Self>,
    ) -> bool {
        if !matches!(self.scan_state, ScanState::Ready)
            || !Self::view_uses_current_dataset(self.view_mode)
            || !self.view_data_ready_for_current_dataset()
        {
            return false;
        }

        self.dataset_build_generation = self.dataset_build_generation.wrapping_add(1);
        let dataset_generation = self.dataset_build_generation;
        let scan_generation = self.scan_generation;
        let input = self.current_dataset_build_input();
        let entity = cx.entity().downgrade();

        self.current_dataset = TreemapDataset::empty();
        self.current_dataset_pending = true;
        self.clear_layout_cache();

        let task = cx.background_spawn(async move {
            let started_at = Instant::now();
            let dataset = build_current_dataset(input);
            let elapsed = started_at.elapsed();
            log_scan_timing("background rebuild_current_dataset", elapsed);
            (dataset, elapsed)
        });

        cx.spawn(async move |_, cx| {
            let (dataset, elapsed) = task.await;
            entity
                .update(cx, |this, cx| {
                    if this.scan_generation != scan_generation
                        || this.dataset_build_generation != dataset_generation
                    {
                        return;
                    }

                    this.current_dataset = dataset;
                    this.current_dataset_pending = false;
                    this.record_operation_elapsed(kind, elapsed);
                    this.clear_layout_cache();
                    cx.notify();
                })
                .ok();
        })
        .detach();

        true
    }

    fn initial_current_path(&self, roots: &[FileNode]) -> Option<String> {
        if roots.len() == 1 && roots[0].is_dir {
            Some(roots[0].path.clone())
        } else {
            None
        }
    }

    fn reset_location_state(&mut self) {
        self.current_path = None;
        self.aggregate_chain.clear();
        self.file_location = ViewLocation::new(None);
        self.classification_location = ViewLocation::new(None);
    }

    fn is_classification_view(view_mode: ContentView) -> bool {
        view_mode == ContentView::ClassificationTreemap
    }

    fn save_current_location_for_active_view(&mut self) {
        let location = self.current_location();
        if Self::is_classification_view(self.view_mode) {
            self.classification_location = location;
        } else {
            self.file_location = location;
        }
    }

    fn stored_location_for_view(&self, view_mode: ContentView) -> ViewLocation {
        if Self::is_classification_view(view_mode) {
            self.classification_location.clone()
        } else {
            self.file_location.clone()
        }
    }

    fn sanitized_location_for_active_roots(&self, mut location: ViewLocation) -> ViewLocation {
        if let Some(path) = location.path.as_deref()
            && find_node_by_path(self.active_roots(), path).is_none()
        {
            location.path = None;
            location.aggregate_chain.clear();
        }
        location
    }

    fn on_view_treemap(&mut self, _: &ViewTreemap, _: &mut Window, cx: &mut Context<Self>) {
        self.set_content_view(ContentView::Treemap, cx);
    }

    fn on_view_classification_treemap(
        &mut self,
        _: &ViewClassificationTreemap,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_content_view(ContentView::ClassificationTreemap, cx);
    }

    fn on_view_sunburst(&mut self, _: &ViewSunburst, _: &mut Window, cx: &mut Context<Self>) {
        self.set_content_view(ContentView::Sunburst, cx);
    }

    fn on_view_flame_graph(&mut self, _: &ViewFlameGraph, _: &mut Window, cx: &mut Context<Self>) {
        self.set_content_view(ContentView::FlameGraph, cx);
    }

    fn on_view_icicle_chart(
        &mut self,
        _: &ViewIcicleChart,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_content_view(ContentView::IcicleChart, cx);
    }

    fn on_view_bar_chart(&mut self, _: &ViewBarChart, _: &mut Window, cx: &mut Context<Self>) {
        self.set_content_view(ContentView::BarChart, cx);
    }

    fn on_view_file_tree(&mut self, _: &ViewDirectoryTree, _: &mut Window, cx: &mut Context<Self>) {
        self.set_content_view(ContentView::FileTree, cx);
    }

    fn on_view_file_list(&mut self, _: &ViewFileList, _: &mut Window, cx: &mut Context<Self>) {
        self.set_content_view(ContentView::FileList, cx);
    }

    fn on_toggle_treemap_legend(
        &mut self,
        _: &ToggleTreemapLegend,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_treemap_legend_state();
        cx.notify();
    }

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_search_input(window, cx);
    }

    fn on_search_next(&mut self, _: &SearchNext, _: &mut Window, cx: &mut Context<Self>) {
        self.go_to_next_search_result(cx);
    }

    fn on_search_previous(&mut self, _: &SearchPrevious, _: &mut Window, cx: &mut Context<Self>) {
        self.go_to_previous_search_result(cx);
    }

    fn on_locate_search_result(
        &mut self,
        _: &LocateSearchResult,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.locate_active_search_result(cx);
    }

    fn on_toggle_search_filter(
        &mut self,
        _: &ToggleSearchFilter,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_search_filter(cx);
    }

    pub(super) fn treemap_legend_enabled(&self) -> bool {
        self.show_treemap_legend
    }

    fn toggle_treemap_legend_state(&mut self) {
        self.show_treemap_legend = !self.show_treemap_legend;
    }

    pub(super) fn search_filter_enabled(&self) -> bool {
        self.search_filter_enabled
    }

    pub(crate) fn search_toolbar_state(&self) -> SearchToolbarState {
        SearchToolbarState {
            query_active: self.search_query_active(),
            index_pending: self.search_index_pending,
            refresh_pending: self.search_refresh_pending,
            filter_enabled: self.search_filter_enabled,
            filter_active: self.search_filter_active(),
            result_count: self.search_total_matches,
            visible_count: self.search_visible_matches,
            active_match_number: self
                .search_result_index
                .and_then(|index| (index < self.search_results.len()).then_some(index + 1)),
            truncated: self.search_truncated,
            error: self.search_error.clone(),
        }
    }

    pub(crate) fn focus_search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.ensure_search_input(window, cx);
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(crate) fn toggle_search_filter(&mut self, cx: &mut Context<Self>) {
        self.search_filter_enabled = !self.search_filter_enabled;
        if !self.search_filter_enabled {
            self.filtered_roots = Arc::new(Vec::new());
            self.filtered_file_tree_stats.clear();
            self.apply_search_view_state_change();
        }
        self.schedule_search_refresh(cx);
        cx.notify();
    }

    pub(crate) fn go_to_next_search_result(&mut self, cx: &mut Context<Self>) {
        if !self.search_results_ready_for_navigation(cx) {
            return;
        }
        if self.step_search_result(1) {
            self.locate_active_search_result(cx);
        }
    }

    pub(crate) fn go_to_previous_search_result(&mut self, cx: &mut Context<Self>) {
        if !self.search_results_ready_for_navigation(cx) {
            return;
        }
        if self.step_search_result(-1) {
            self.locate_active_search_result(cx);
        }
    }

    pub(crate) fn locate_active_search_result(&mut self, cx: &mut Context<Self>) {
        if !self.search_results_ready_for_navigation(cx) {
            return;
        }
        if self.locate_active_search_result_state() {
            cx.notify();
        }
    }

    fn search_results_ready_for_navigation(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.search_query_active() {
            return true;
        }

        if self.search_index.is_none() || self.search_index_pending || self.search_refresh_pending {
            self.schedule_search_refresh(cx);
            cx.notify();
            return false;
        }

        true
    }

    fn set_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        if !self.set_search_query_state(query) {
            return;
        }

        self.schedule_search_refresh(cx);
        cx.notify();
    }

    fn set_search_query_state(&mut self, query: String) -> bool {
        if self.search_query == query {
            return false;
        }

        self.search_query = query;
        self.search_generation = self.search_generation.wrapping_add(1);
        self.search_refresh_pending = self.search_query_active();
        self.clear_file_list_rows_cache();
        if !self.search_query_active() {
            self.apply_search_refresh(SearchRefresh::empty());
        }
        true
    }

    fn schedule_search_refresh(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.scan_state, ScanState::Ready) || !self.search_query_active() {
            self.search_refresh_pending = false;
            self.apply_search_refresh(SearchRefresh::empty());
            return;
        }

        if self.search_index.is_none() {
            self.schedule_search_index_build(cx);
            self.search_refresh_pending = true;
            return;
        }

        self.search_generation = self.search_generation.wrapping_add(1);
        self.search_refresh_pending = true;
        let generation = self.search_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(SEARCH_INPUT_DEBOUNCE_MS))
                .await;

            let _ = this.update(cx, |this, cx| {
                if this.search_generation == generation {
                    this.begin_search_refresh(generation, cx);
                }
            });
        })
        .detach();
    }

    fn begin_search_refresh(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(index) = self.search_index.clone() else {
            self.search_refresh_pending = self.search_query_active();
            self.schedule_search_index_build(cx);
            return;
        };
        let query = self.search_query.clone();
        let now = current_unix_time();
        let entity = cx.entity().downgrade();
        let task = cx.background_spawn(async move {
            let started_at = Instant::now();
            let result = index.search(&query, now);
            (result, started_at.elapsed())
        });

        cx.spawn(async move |_, cx| {
            let (search_result, elapsed) = task.await;
            let refresh = match search_result {
                Ok(output) => SearchRefresh::from_output(output, Vec::new(), HashMap::new()),
                Err(error) => SearchRefresh::from_error(error),
            };
            entity
                .update(cx, |this, cx| {
                    if this.search_generation != generation {
                        return;
                    }

                    this.apply_search_refresh_deferred(refresh, cx);
                    if this.search_filter_active() && this.search_error.is_none() {
                        this.begin_search_filter_refresh(generation, cx);
                    } else {
                        this.record_operation_elapsed(OperationKind::Search, elapsed);
                    }
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    #[cfg(test)]
    fn refresh_search_indexes_now(&mut self) {
        let refresh = if let Some(index) = self.ensure_search_index_now() {
            SearchRefresh::build_with_index(
                self.roots.as_slice(),
                &index,
                &self.search_query,
                self.search_filter_enabled,
                current_unix_time(),
            )
        } else {
            SearchRefresh::empty()
        };
        self.search_generation = self.search_generation.wrapping_add(1);
        self.apply_search_refresh(refresh);
    }

    fn begin_search_filter_refresh(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(index) = self.search_index.clone() else {
            return;
        };
        let roots = Arc::clone(&self.roots);
        let query = self.search_query.clone();
        let now = current_unix_time();
        let entity = cx.entity().downgrade();
        self.search_refresh_pending = true;
        let task = cx.background_spawn(async move {
            let started_at = Instant::now();
            let result = index.matching_paths(&query, now).map(|paths| {
                let filtered_roots = filter_nodes_by_paths(roots.as_slice(), &paths);
                let filtered_file_tree_stats = build_file_tree_stats(&filtered_roots);
                (filtered_roots, filtered_file_tree_stats)
            });
            (result, started_at.elapsed())
        });

        cx.spawn(async move |_, cx| {
            let (filter_result, elapsed) = task.await;
            entity
                .update(cx, |this, cx| {
                    if this.search_generation != generation || !this.search_filter_active() {
                        return;
                    }

                    match filter_result {
                        Ok((filtered_roots, filtered_file_tree_stats)) => {
                            this.filtered_roots = Arc::new(filtered_roots);
                            this.filtered_file_tree_stats = filtered_file_tree_stats;
                            this.apply_search_view_state_change_deferred(cx);
                        }
                        Err(error) => {
                            this.search_error = Some(error.to_string());
                            this.search_refresh_pending = false;
                        }
                    }
                    this.record_operation_elapsed(OperationKind::Search, elapsed);
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    fn apply_search_refresh(&mut self, refresh: SearchRefresh) {
        self.apply_search_refresh_inner(refresh, true);
    }

    fn apply_search_refresh_deferred(&mut self, refresh: SearchRefresh, cx: &mut Context<Self>) {
        if self.apply_search_refresh_inner(refresh, false) {
            self.schedule_current_dataset_build(OperationKind::Search, cx);
        }
    }

    fn apply_search_refresh_inner(&mut self, refresh: SearchRefresh, rebuild_now: bool) -> bool {
        let had_filtered_view =
            !self.filtered_roots.is_empty() || !self.filtered_file_tree_stats.is_empty();
        self.clear_file_list_rows_cache();
        self.search_refresh_pending = false;
        self.search_results = refresh.results;
        self.search_total_matches = refresh.total_matches;
        self.search_visible_matches = refresh.visible_matches;
        self.search_truncated = refresh.truncated;
        self.search_error = refresh.error;
        self.search_result_index = match (self.search_result_index, self.search_results.len()) {
            (_, 0) => None,
            (Some(index), len) if index < len => Some(index),
            _ => Some(0),
        };

        if self.search_filter_active() && !refresh.filtered_roots.is_empty() {
            self.filtered_roots = Arc::new(refresh.filtered_roots);
            self.filtered_file_tree_stats = refresh.filtered_file_tree_stats;
            self.apply_search_view_state_change_inner(rebuild_now)
        } else {
            self.filtered_roots = Arc::new(Vec::new());
            self.filtered_file_tree_stats.clear();
            if had_filtered_view {
                self.apply_search_view_state_change_inner(rebuild_now)
            } else {
                false
            }
        }
    }

    fn apply_search_view_state_change(&mut self) {
        self.apply_search_view_state_change_inner(true);
    }

    fn apply_search_view_state_change_deferred(&mut self, cx: &mut Context<Self>) {
        self.search_refresh_pending = false;
        if self.apply_search_view_state_change_inner(false) {
            self.schedule_current_dataset_build(OperationKind::Search, cx);
        }
    }

    fn apply_search_view_state_change_inner(&mut self, rebuild_now: bool) -> bool {
        self.clear_file_list_rows_cache();
        self.file_context_menu = None;
        self.cancel_pending_expand();
        self.clear_hover_state();
        self.clear_treemap_selection_state();
        let location = self.sanitized_location_for_active_roots(self.current_location());
        self.apply_location_state(location);
        if rebuild_now {
            self.rebuild_current_dataset();
            false
        } else if Self::view_uses_current_dataset(self.view_mode) {
            self.dataset_build_generation = self.dataset_build_generation.wrapping_add(1);
            self.current_dataset = TreemapDataset::empty();
            self.current_dataset_pending = true;
            self.clear_layout_cache();
            true
        } else {
            self.dataset_build_generation = self.dataset_build_generation.wrapping_add(1);
            self.current_dataset_pending = false;
            false
        }
    }

    fn search_query_active(&self) -> bool {
        search_query_is_active(&self.search_query)
    }

    fn search_filter_active(&self) -> bool {
        self.search_filter_enabled && self.search_query_active()
    }

    fn step_search_result(&mut self, direction: isize) -> bool {
        let len = self.search_results.len();
        if len == 0 {
            self.search_result_index = None;
            return false;
        }

        let current = self.search_result_index.unwrap_or(0).min(len - 1);
        let next = if direction < 0 {
            if current == 0 { len - 1 } else { current - 1 }
        } else {
            (current + 1) % len
        };
        self.search_result_index = Some(next);
        true
    }

    fn locate_active_search_result_state(&mut self) -> bool {
        let Some(result) = self.active_search_result().cloned() else {
            return false;
        };
        if !matches!(self.scan_state, ScanState::Ready) {
            return false;
        }

        if Self::is_classification_view(self.view_mode) || self.view_mode == ContentView::BarChart {
            self.apply_content_view_state(ContentView::Treemap);
        }

        self.file_context_menu = None;
        self.cancel_pending_expand();
        self.clear_hover_state();
        self.apply_location_state(ViewLocation::new(result.parent_path.clone()));
        let location = self.sanitized_location_for_active_roots(self.current_location());
        self.apply_location_state(location);
        self.expand_search_result_ancestors(&result);
        self.selected_treemap_key = Some(search_result_item_key(&result));
        self.rebuild_current_dataset();
        true
    }

    fn active_search_result(&self) -> Option<&SearchResult> {
        let index = self.search_result_index?;
        self.search_results.get(index)
    }

    fn expand_search_result_ancestors(&mut self, result: &SearchResult) {
        for node_ref in &result.ancestor_node_refs {
            self.expanded_node_refs.insert(*node_ref);
        }
    }

    fn set_content_view(&mut self, view_mode: ContentView, cx: &mut Context<Self>) {
        let closed_menu = self.active_title_menu.take().is_some();
        if !self.apply_content_view_state_deferred(view_mode) {
            if closed_menu {
                cx.notify();
            }
            return;
        }

        self.schedule_view_data_build(view_mode, cx);
        self.schedule_current_dataset_build(OperationKind::View, cx);
        cx.notify();
    }

    fn apply_content_view_state(&mut self, view_mode: ContentView) -> bool {
        self.apply_content_view_state_inner(view_mode, true)
    }

    fn apply_content_view_state_deferred(&mut self, view_mode: ContentView) -> bool {
        self.apply_content_view_state_inner(view_mode, false)
    }

    fn apply_content_view_state_inner(
        &mut self,
        view_mode: ContentView,
        ensure_data_now: bool,
    ) -> bool {
        if self.view_mode == view_mode {
            return false;
        }

        self.save_current_location_for_active_view();
        self.view_mode = view_mode;
        if ensure_data_now {
            self.ensure_view_data(view_mode);
        }
        let location =
            self.sanitized_location_for_active_roots(self.stored_location_for_view(view_mode));
        self.apply_location_state(location);
        self.file_context_menu = None;
        self.cancel_pending_expand();
        self.clear_hover_state();
        self.clear_treemap_selection_state();
        if ensure_data_now {
            self.rebuild_current_dataset();
        } else {
            self.dataset_build_generation = self.dataset_build_generation.wrapping_add(1);
            if Self::view_uses_current_dataset(view_mode) {
                self.current_dataset = TreemapDataset::empty();
                self.current_dataset_pending = true;
                self.clear_layout_cache();
            } else {
                self.current_dataset_pending = false;
            }
        }
        true
    }

    fn ensure_view_data(&mut self, view_mode: ContentView) {
        match view_mode {
            ContentView::ClassificationTreemap => self.ensure_classification_roots(),
            ContentView::FileTree => self.ensure_file_tree_stats(),
            _ => {}
        }
    }

    fn schedule_view_data_build(&mut self, view_mode: ContentView, cx: &mut Context<Self>) {
        match view_mode {
            ContentView::ClassificationTreemap => self.schedule_classification_preheat(cx),
            ContentView::FileTree => self.schedule_file_tree_stats_build(cx),
            _ => {}
        }
    }

    fn ensure_classification_roots(&mut self) {
        if self.classification_roots_ready || self.classification_roots_preheating {
            return;
        }

        let started_at = Instant::now();
        let classification_index = build_classification_index(self.roots.as_slice());
        log_scan_timing("build_classification_index", started_at.elapsed());

        let started_at = Instant::now();
        let classification_tree = export_classification_tree(&classification_index);
        log_scan_timing("export_classification_tree", started_at.elapsed());

        let started_at = Instant::now();
        self.classification_roots =
            Arc::new(classification_tree_to_file_nodes(&classification_tree));
        self.classification_roots_ready = true;
        self.classification_roots_preheating = false;
        log_scan_timing("classification_tree_to_file_nodes", started_at.elapsed());
    }

    fn ensure_file_tree_stats(&mut self) {
        if self.file_tree_stats_ready {
            return;
        }

        let started_at = Instant::now();
        self.file_tree_stats = build_file_tree_stats(self.roots.as_slice());
        self.file_tree_stats_ready = true;
        self.file_tree_stats_pending = false;
        log_scan_timing("build_file_tree_stats", started_at.elapsed());
    }

    fn navigate_to_breadcrumb_path(&mut self, target_path: String, cx: &mut Context<Self>) {
        if find_node_by_path(self.active_roots(), &target_path).is_none() {
            return;
        }

        self.navigate_to_location(ViewLocation::new(Some(target_path)), cx);
    }

    pub(super) fn navigate_to_breadcrumb_target(
        &mut self,
        target: BreadcrumbTarget,
        cx: &mut Context<Self>,
    ) {
        match target {
            BreadcrumbTarget::Root => self.navigate_to_location(ViewLocation::new(None), cx),
            BreadcrumbTarget::Path(path) => self.navigate_to_breadcrumb_path(path, cx),
            BreadcrumbTarget::AggregateDepth(depth) => {
                if depth == 0 || depth > self.aggregate_chain.len() {
                    return;
                }

                let mut location = self.current_location();
                location.aggregate_chain.truncate(depth);
                self.navigate_to_location(location, cx);
            }
        }
    }

    fn open_item(&mut self, item: &TreemapItem, cx: &mut Context<Self>) {
        let Some(location) =
            location_for_open_item(self.active_roots(), self.current_location(), item)
        else {
            return;
        };

        self.navigate_to_location(location, cx);
    }

    fn validate_reveal_in_file_manager(&self, item: &TreemapItem) -> Result<(), ()> {
        let Some(node) = find_node_for_item(self.active_roots(), item) else {
            return Err(());
        };
        OperationGateway
            .validate_before_operation(node, FileOperation::RevealInExplorer)
            .map(|_| ())
            .map_err(|_| ())
    }

    fn current_location(&self) -> ViewLocation {
        ViewLocation {
            path: self.current_path.clone(),
            aggregate_chain: self.aggregate_chain.clone(),
        }
    }

    fn navigate_to_location(&mut self, location: ViewLocation, cx: &mut Context<Self>) {
        if self.current_location() == location {
            return;
        }

        self.apply_location(location, cx);
    }

    fn apply_location(&mut self, location: ViewLocation, cx: &mut Context<Self>) {
        self.apply_location_state(location);
        self.file_context_menu = None;
        self.cancel_pending_expand();
        self.clear_hover_state();
        self.clear_treemap_selection_state();
        self.rebuild_current_dataset();
        cx.notify();
    }

    fn apply_location_state(&mut self, location: ViewLocation) {
        self.current_path = location.path;
        self.aggregate_chain = location.aggregate_chain;
        self.save_current_location_for_active_view();
    }

    fn schedule_item_expansion(&mut self, item: TreemapItem, cx: &mut Context<Self>) {
        if !is_expandable_item(self.active_roots(), &item) {
            self.cancel_pending_expand();
            return;
        }

        self.pending_expand_epoch = self.pending_expand_epoch.wrapping_add(1);
        let epoch = self.pending_expand_epoch;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(TREEMAP_SINGLE_CLICK_DELAY_MS))
                .await;

            let _ = this.update(cx, |this, cx| {
                if this.pending_expand_epoch == epoch {
                    this.toggle_item_expansion(&item, cx);
                }
            });
        })
        .detach();
    }

    fn toggle_item_expansion(&mut self, item: &TreemapItem, cx: &mut Context<Self>) {
        if !is_expandable_item(self.active_roots(), item) {
            self.cancel_pending_expand();
            return;
        }

        let Some(node_ref) = item.node_ref else {
            self.cancel_pending_expand();
            return;
        };

        if self.expanded_node_refs.contains(&node_ref) {
            self.collapse_expanded_item(item);
        } else {
            self.expanded_node_refs.insert(node_ref);
        }

        self.clear_hover_state();
        self.clear_layout_cache();
        cx.notify();
    }

    fn collapse_expanded_item(&mut self, item: &TreemapItem) {
        let roots = self.active_roots_arc();
        collapse_expanded_item(roots.as_slice(), &mut self.expanded_node_refs, item);
        self.cancel_pending_expand();
    }

    fn rebuild_current_dataset(&mut self) {
        self.dataset_build_generation = self.dataset_build_generation.wrapping_add(1);
        self.current_dataset = if let Some(aggregate) = self.aggregate_chain.last() {
            TreemapDataset::from_items(
                aggregate.aggregate_items().iter().cloned(),
                self.aggregate_detail_dataset_config(aggregate),
            )
        } else {
            TreemapDataset::from_nodes(self.current_nodes(), self.config)
        };
        self.current_dataset_pending = false;
        self.clear_layout_cache();
    }

    fn aggregate_detail_dataset_config(&self, aggregate: &TreemapItem) -> TreemapConfig {
        aggregate_detail_dataset_config_for(self.config, aggregate)
    }

    fn treemap_layout_config(&self) -> TreemapConfig {
        let mut config = self.config;
        if self.aggregate_chain.last().is_some() {
            config.preserve_all_items = true;
        }
        config
    }

    fn current_nodes(&self) -> &[FileNode] {
        let roots = self.active_roots();
        if let Some(path) = self.current_path.as_deref() {
            return find_node_by_path(roots, path)
                .map(|node| node.children.as_slice())
                .unwrap_or(roots);
        }

        roots
    }

    fn current_dataset_build_input(&self) -> DatasetBuildInput {
        DatasetBuildInput {
            roots: self.active_roots_arc(),
            current_path: self.current_path.clone(),
            aggregate_chain: self.aggregate_chain.clone(),
            config: self.config,
        }
    }

    fn view_uses_current_dataset(view_mode: ContentView) -> bool {
        matches!(
            view_mode,
            ContentView::Treemap
                | ContentView::ClassificationTreemap
                | ContentView::Sunburst
                | ContentView::FlameGraph
                | ContentView::IcicleChart
        )
    }

    fn view_data_ready_for_current_dataset(&self) -> bool {
        self.view_mode != ContentView::ClassificationTreemap || self.classification_roots_ready
    }

    fn record_operation_elapsed(&mut self, kind: OperationKind, elapsed: Duration) {
        self.last_operation_elapsed = Some(OperationTiming { kind, elapsed });
    }

    fn active_roots_total_size(&self) -> u64 {
        self.active_roots()
            .iter()
            .fold(0u64, |total, node| total.saturating_add(node.size))
    }

    fn file_list_context_total_size(&self) -> u64 {
        if self.file_list_should_show_search_results() {
            self.visible_file_list_rows()
                .iter()
                .fold(0u64, |total, row| total.saturating_add(row.size))
        } else {
            self.active_roots_total_size()
        }
    }

    fn active_roots(&self) -> &[FileNode] {
        if self.view_mode == ContentView::ClassificationTreemap {
            self.classification_roots.as_slice()
        } else if self.search_filter_active() {
            self.filtered_roots.as_slice()
        } else {
            self.roots.as_slice()
        }
    }

    fn active_roots_arc(&self) -> Arc<Vec<FileNode>> {
        if self.view_mode == ContentView::ClassificationTreemap {
            Arc::clone(&self.classification_roots)
        } else if self.search_filter_active() {
            Arc::clone(&self.filtered_roots)
        } else {
            Arc::clone(&self.roots)
        }
    }

    fn visible_file_tree_rows(&self) -> Vec<FileTreeRow> {
        build_visible_file_tree_rows(
            self.file_tree_nodes(),
            self.active_file_tree_stats(),
            &self.expanded_node_refs,
            self.file_tree_sort,
        )
    }

    fn visible_file_list_rows(&self) -> Arc<Vec<FileTreeRow>> {
        if let Some(rows) = self.file_list_rows_cache.borrow().clone() {
            return rows;
        }

        let rows = if self.search_query_active() {
            if self.file_list_should_show_search_results() {
                self.search_result_file_list_rows()
            } else {
                Vec::new()
            }
        } else {
            build_flat_file_rows(self.active_roots(), self.file_tree_sort)
        };
        let rows = Arc::new(rows);
        *self.file_list_rows_cache.borrow_mut() = Some(Arc::clone(&rows));
        rows
    }

    fn file_list_should_show_search_results(&self) -> bool {
        self.view_mode == ContentView::FileList
            && self.search_query_active()
            && self.search_error.is_none()
            && !self.search_refresh_pending
            && !self.search_index_pending
    }

    fn search_result_file_list_rows(&self) -> Vec<FileTreeRow> {
        let total_size = self
            .search_results
            .iter()
            .fold(0u64, |total, result| total.saturating_add(result.size));
        let mut rows = self
            .search_results
            .iter()
            .map(|result| FileTreeRow {
                node_ref: result.node_ref,
                name: result.name.clone(),
                path: result.path.clone(),
                size: result.size,
                modified_time: result.modified_time,
                created_time: result.created_time,
                accessed_time: result.accessed_time,
                percent_of_parent: if total_size == 0 {
                    0.0
                } else {
                    (result.size as f64 / total_size as f64 * 100.0).clamp(0.0, 100.0)
                },
                items: if result.is_dir { 0 } else { 1 },
                files: if result.is_dir { 0 } else { 1 },
                folders: 0,
                depth: 0,
                is_dir: result.is_dir,
                is_metadata: result.is_metadata,
                safety_class: result.safety_class,
                operation_policy: result.operation_policy,
                has_children: false,
                is_expanded: false,
            })
            .collect::<Vec<_>>();
        sort_file_tree_rows(&mut rows, self.file_tree_sort);
        rows
    }

    fn active_file_tree_stats(&self) -> &HashMap<String, FileTreeNodeStats> {
        if self.search_filter_active() {
            &self.filtered_file_tree_stats
        } else {
            &self.file_tree_stats
        }
    }

    fn file_tree_nodes(&self) -> &[FileNode] {
        if !self.search_filter_active() && self.is_showing_selected_folder_root() {
            return self.roots.as_slice();
        }

        self.current_nodes()
    }

    fn is_showing_selected_folder_root(&self) -> bool {
        matches!(self.scan_target, Some(ScanTarget::Folder(_)))
            && self.roots.len() == 1
            && self
                .current_path
                .as_deref()
                .is_some_and(|path| self.roots[0].path == path)
    }

    pub(crate) fn handle_file_tree_row_mouse_down(
        &mut self,
        row: &FileTreeRow,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        match file_tree_row_mouse_action(row, event, self.selected_treemap_key.as_ref()) {
            FileTreeRowMouseAction::SelectOnly => {
                let item = file_tree_row_hover_item(row);
                self.select_treemap_item(&item, cx);
                self.cancel_pending_expand();
            }
            FileTreeRowMouseAction::OpenDirectory => {
                if self.view_mode == ContentView::FileList {
                    self.cancel_pending_expand();
                    return;
                }
                self.cancel_pending_expand();
                self.navigate_to_location(ViewLocation::new(Some(row.path.clone())), cx);
            }
            FileTreeRowMouseAction::ToggleExpansion => {
                self.schedule_file_tree_row_expansion(row.clone(), cx);
            }
            FileTreeRowMouseAction::None => {
                if event.button == MouseButton::Left {
                    self.cancel_pending_expand();
                }
            }
        }
    }

    pub(crate) fn open_file_tree_row_context_menu(
        &mut self,
        row: &FileTreeRow,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let item = file_tree_row_hover_item(row);
        self.select_treemap_item(&item, cx);
        self.open_file_context_menu(item, position, cx);
    }

    pub(crate) fn update_file_tree_row_hover(
        &mut self,
        row: &FileTreeRow,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let hovered = Some(file_tree_row_hover_item(row));
        if self.update_hovered_item(hovered, Some(position), cx) {
            cx.notify();
        }
    }

    pub(crate) fn clear_file_tree_row_hover(&mut self, path: &str, cx: &mut Context<Self>) {
        if self
            .hovered_item
            .as_ref()
            .is_none_or(|item| item.path != path)
        {
            return;
        }

        if self.update_hovered_item(None, None, cx) {
            cx.notify();
        }
    }

    fn schedule_file_tree_row_expansion(&mut self, row: FileTreeRow, cx: &mut Context<Self>) {
        if !self.is_file_tree_row_expandable(&row) {
            self.cancel_pending_expand();
            return;
        }

        self.pending_expand_epoch = self.pending_expand_epoch.wrapping_add(1);
        let epoch = self.pending_expand_epoch;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(TREEMAP_SINGLE_CLICK_DELAY_MS))
                .await;

            let _ = this.update(cx, |this, cx| {
                if this.pending_expand_epoch == epoch && this.is_file_tree_row_expandable(&row) {
                    this.toggle_file_tree_row(&row, cx);
                }
            });
        })
        .detach();
    }

    fn is_file_tree_row_expandable(&self, row: &FileTreeRow) -> bool {
        find_node_for_file_tree_row(self.active_roots(), row)
            .is_some_and(|node| node.is_dir && !node.children.is_empty())
    }

    pub(crate) fn resize_file_tree_column(
        &mut self,
        column: FileTreeColumn,
        width: f32,
        cx: &mut Context<Self>,
    ) {
        self.file_tree_column_widths_initialized = true;
        if self.file_tree_column_widths.resize(column, width) {
            cx.notify();
        }
    }

    pub(crate) fn initialize_file_tree_column_widths(
        &mut self,
        available_width: f32,
        cx: &mut Context<Self>,
    ) {
        if self.file_tree_column_widths_initialized || available_width <= 0.0 {
            return;
        }

        self.file_tree_column_widths_initialized = true;
        if self
            .file_tree_column_widths
            .fit_to_available_width(available_width)
        {
            cx.notify();
        }
    }

    pub(crate) fn set_file_tree_sort(&mut self, column: FileTreeColumn, cx: &mut Context<Self>) {
        let next_sort = self.file_tree_sort.for_column_click(column);
        if self.file_tree_sort == next_sort {
            return;
        }

        self.file_tree_sort = next_sort;
        self.clear_file_list_rows_cache();
        self.cancel_pending_expand();
        self.clear_hover_state();
        cx.notify();
    }

    fn toggle_file_tree_row(&mut self, row: &FileTreeRow, cx: &mut Context<Self>) {
        let item = file_tree_row_hover_item(row);
        let Some(node_ref) = row.node_ref else {
            self.cancel_pending_expand();
            return;
        };

        if self.expanded_node_refs.contains(&node_ref) {
            self.collapse_expanded_item(&item);
        } else {
            self.expanded_node_refs.insert(node_ref);
        }

        self.cancel_pending_expand();
        self.clear_hover_state();
        self.clear_layout_cache();
        cx.notify();
    }

    fn clear_layout_cache(&self) {
        *self.layout_cache.borrow_mut() = None;
        *self.sunburst_layout_cache.borrow_mut() = None;
        *self.flame_graph_layout_cache.borrow_mut() = None;
    }

    fn clear_file_list_rows_cache(&self) {
        *self.file_list_rows_cache.borrow_mut() = None;
    }

    fn clear_expanded_state(&mut self) {
        self.expanded_node_refs.clear();
        self.cancel_pending_expand();
    }

    fn cancel_pending_expand(&mut self) {
        self.pending_expand_epoch = self.pending_expand_epoch.wrapping_add(1);
    }

    fn select_treemap_item(&mut self, item: &TreemapItem, cx: &mut Context<Self>) {
        let next_key = Some(item.item_key());
        let selection_changed = self.selected_treemap_key != next_key;
        self.selected_treemap_key = next_key;
        let menu_changed = self.file_context_menu.take().is_some();

        if selection_changed || menu_changed {
            cx.notify();
        }
    }

    fn clear_treemap_selection(&mut self, cx: &mut Context<Self>) {
        if self.selected_treemap_key.take().is_some() {
            cx.notify();
        }
    }

    fn clear_treemap_selection_state(&mut self) {
        self.selected_treemap_key = None;
    }

    fn treemap_single_click_action(
        selected_key: Option<&ItemKey>,
        item: &TreemapItem,
    ) -> TreemapSingleClickAction {
        if selected_key == Some(&item.item_key()) {
            TreemapSingleClickAction::ExpandSelected
        } else {
            TreemapSingleClickAction::SelectOnly
        }
    }

    fn clear_hover_state(&mut self) {
        self.hovered_key = None;
        self.hovered_item = None;
        self.hovered_position = None;
        self.hovered_since = None;
        self.hover_transition = HoverTransition::idle();
        self.cancel_hover_detail();
    }

    fn restart_hover_delay(&mut self, cx: &mut Context<Self>) {
        if self.restart_hover_delay_at(Instant::now()) {
            self.schedule_hover_detail_refresh(cx);
        }
    }

    fn restart_hover_delay_at(&mut self, now: Instant) -> bool {
        if self.hovered_item.is_none() {
            return false;
        }

        self.hovered_since = Some(now);
        self.cancel_hover_detail();
        true
    }

    fn update_hovered_item(
        &mut self,
        hovered: Option<TreemapItem>,
        position: Option<gpui::Point<gpui::Pixels>>,
        cx: &mut Context<Self>,
    ) -> bool {
        let next_key = hovered.as_ref().map(TreemapItem::item_key);
        if self.hovered_key == next_key {
            let next_position = hovered.as_ref().and(position);
            if self.hovered_position == next_position {
                return false;
            }

            self.hovered_position = next_position;
            return self.hovered_since.is_some_and(|since| {
                since.elapsed() >= Duration::from_millis(TREEMAP_TOOLTIP_DELAY_MS)
            });
        }

        let now = Instant::now();
        let hover_transition = if self.view_mode == ContentView::Treemap {
            HoverTransition {
                visual_key: next_key.clone(),
                started_at: now,
                from: if next_key.is_some() { 1.0 } else { 0.0 },
                to: if next_key.is_some() { 1.0 } else { 0.0 },
            }
        } else {
            let current_progress = self.hover_transition.progress_at(now);
            let visual_key = match next_key.as_ref() {
                Some(key) => Some(key.clone()),
                None => self
                    .hover_transition
                    .visual_key
                    .clone()
                    .or_else(|| self.hovered_key.clone()),
            };
            let from = match next_key.as_ref() {
                Some(key) if self.hover_transition.visual_key.as_ref() == Some(key) => {
                    current_progress
                }
                Some(_) => 0.0,
                None => current_progress,
            };
            let to = if next_key.is_some() { 1.0 } else { 0.0 };

            HoverTransition {
                visual_key,
                started_at: now,
                from,
                to,
            }
        };

        self.hovered_key = next_key;
        self.hovered_item = hovered.clone();
        self.hovered_position = hovered.as_ref().and(position);
        self.hovered_since = hovered.as_ref().map(|_| now);
        self.hover_transition = hover_transition;
        self.cancel_hover_detail();
        if hovered.is_some() {
            self.schedule_hover_detail_refresh(cx);
        }
        true
    }

    fn cancel_hover_detail(&mut self) {
        self.hover_detail_epoch = self.hover_detail_epoch.wrapping_add(1);
    }

    fn schedule_hover_detail_refresh(&mut self, cx: &mut Context<Self>) {
        let epoch = self.hover_detail_epoch;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(TREEMAP_TOOLTIP_DELAY_MS))
                .await;

            let _ = this.update(cx, |this, cx| {
                if this.hover_detail_epoch == epoch && this.hovered_item.is_some() {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn hover_tooltip_snapshot(&self) -> Option<HoverTooltipSnapshot> {
        if self.menu_blocks_background_mouse_events() {
            return None;
        }

        let item = self.hovered_item.clone()?;
        let interaction_hint = self.interaction_hint_for_item(&item);
        let context_total_size = if self.view_mode == ContentView::FileList {
            self.file_list_context_total_size()
        } else {
            self.current_dataset.total_size
        };
        Some(HoverTooltipSnapshot {
            item,
            cursor_position: self.hovered_position?,
            hovered_since: self.hovered_since?,
            context_total_size,
            interaction_hint,
        })
    }

    fn menu_blocks_background_mouse_events(&self) -> bool {
        self.active_title_menu.is_some() || self.file_context_menu.is_some()
    }

    fn interaction_hint_for_item(&self, item: &TreemapItem) -> Option<String> {
        if item.operation_policy.can_open || item.operation_policy.can_reveal_in_explorer {
            let selected = self.selected_treemap_key.as_ref() == Some(&item.item_key());
            let expandable = self.view_mode != ContentView::FileList
                && is_expandable_item(self.active_roots(), item);
            let openable = self.view_mode != ContentView::FileList
                && location_for_open_item(self.active_roots(), self.current_location(), item)
                    .is_some()
                && item.operation_policy.can_open;

            if item.is_aggregate {
                return Some(if selected {
                    "双击查看包含项目；右键打开菜单".to_string()
                } else {
                    "单击选中；选中后双击查看包含项目".to_string()
                });
            }
            if expandable && openable {
                return Some(if selected {
                    "单击展开/折叠；双击进入目录".to_string()
                } else {
                    "单击选中；选中后可展开或进入目录".to_string()
                });
            }
            if openable {
                return Some(if selected {
                    "双击进入目录；右键打开菜单".to_string()
                } else {
                    "单击选中；选中后双击进入目录".to_string()
                });
            }
            if item.operation_policy.can_reveal_in_explorer {
                return Some("单击选中；右键可定位或复制路径".to_string());
            }
        }

        Some("单击选中；右键查看可用操作".to_string())
    }

    fn breadcrumb_segments(&self) -> Vec<BreadcrumbSegment> {
        if self.view_mode == ContentView::ClassificationTreemap {
            return self.classification_breadcrumb_segments();
        }

        if self.view_mode == ContentView::FileList {
            return vec![BreadcrumbSegment::disabled("文件列表")];
        }

        breadcrumb_segments(
            self.active_roots().first().map(|node| node.path.as_str()),
            self.current_path.as_deref(),
            self.scan_target.as_ref(),
            &self.aggregate_chain,
        )
    }

    fn classification_breadcrumb_segments(&self) -> Vec<BreadcrumbSegment> {
        let mut segments = if let Some(path) = self.current_path.as_deref() {
            let mut segments = vec![BreadcrumbSegment::root("全部分类")];
            if let Some(node_segments) =
                node_path_segments(self.classification_roots.as_slice(), path)
            {
                segments.extend(
                    node_segments
                        .into_iter()
                        .map(|(label, path)| BreadcrumbSegment::new(label, path)),
                );
            } else {
                segments.push(BreadcrumbSegment::disabled(path_display_name(path)));
            }
            segments
        } else {
            vec![if self.aggregate_chain.is_empty() {
                BreadcrumbSegment::disabled("全部分类")
            } else {
                BreadcrumbSegment::root("全部分类")
            }]
        };

        for (index, aggregate) in self.aggregate_chain.iter().enumerate() {
            segments.push(BreadcrumbSegment::aggregate(
                aggregate_breadcrumb_label(aggregate),
                index + 1,
            ));
        }

        segments
    }

    fn current_title(&self) -> String {
        if self.view_mode == ContentView::FileList {
            return "文件列表".to_string();
        }

        let base = if self.view_mode == ContentView::ClassificationTreemap {
            self.classification_location_label()
        } else if let Some(path) = self.current_path.as_deref() {
            path.to_string()
        } else {
            self.scan_target
                .as_ref()
                .map(ScanTarget::title)
                .unwrap_or_else(|| "未选择文件夹".to_string())
        };

        if self.aggregate_chain.is_empty() {
            base
        } else {
            let aggregate_labels = self
                .aggregate_chain
                .iter()
                .map(aggregate_breadcrumb_label)
                .collect::<Vec<_>>()
                .join(" / ");
            format!("{base} / {aggregate_labels}")
        }
    }

    fn sunburst_center_label(&self) -> String {
        if let Some(aggregate) = self.aggregate_chain.last() {
            return aggregate.name.clone();
        }

        if self.view_mode == ContentView::ClassificationTreemap && self.current_path.is_none() {
            return "全部分类".to_string();
        }

        if let Some(path) = self.current_path.as_deref() {
            if let Some(node) = find_node_by_path(self.active_roots(), path)
                && !node.name.is_empty()
            {
                return node.name.clone();
            }

            return path_display_name(path);
        }

        self.scan_target
            .as_ref()
            .map(ScanTarget::title)
            .unwrap_or_else(|| "未选择文件夹".to_string())
    }

    fn classification_location_label(&self) -> String {
        self.current_path
            .as_deref()
            .and_then(|path| find_node_by_path(self.classification_roots.as_slice(), path))
            .map(|node| node.name.clone())
            .unwrap_or_else(|| "全部分类".to_string())
    }

    fn current_view_loading_message(&self) -> &'static str {
        match self.view_mode {
            ContentView::ClassificationTreemap => "正在准备分类树图...",
            ContentView::Sunburst => "正在准备旭日图...",
            ContentView::FlameGraph => "正在准备火焰图...",
            ContentView::IcicleChart => "正在准备冰柱图...",
            _ => "正在准备视图...",
        }
    }

    pub(super) fn footer_status_items(&self) -> Vec<FooterStatusItem> {
        if let Some(item) = self.hovered_item.as_ref() {
            return self.hovered_footer_status_items(item);
        }

        match &self.scan_state {
            ScanState::Empty => vec![FooterStatusItem::new(
                "状态",
                "选择文件夹后开始分析磁盘空间",
            )],
            ScanState::Scanning => vec![FooterStatusItem::new(
                "状态",
                self.scan_target
                    .as_ref()
                    .map(ScanTarget::footer_scanning_message)
                    .unwrap_or_else(|| "正在扫描...".to_string()),
            )],
            ScanState::Ready => {
                let (count_label, item_count, total_size) =
                    if self.view_mode == ContentView::FileList {
                        let rows = self.visible_file_list_rows();
                        ("项目", rows.len(), self.file_list_context_total_size())
                    } else {
                        (
                            "项目",
                            self.current_dataset.original_count,
                            self.current_dataset.total_size,
                        )
                    };
                let mut items = vec![
                    FooterStatusItem::new(count_label, format!("{item_count} 个")),
                    FooterStatusItem::new("大小", format_size(total_size)),
                ];
                if let Some(elapsed) = self.last_scan_elapsed {
                    items.push(FooterStatusItem::new("耗时", format_scan_elapsed(elapsed)));
                }
                if let Some(status) = self.operation_status_item() {
                    items.push(status);
                }
                if let Some(timing) = self.operation_timing_status_item() {
                    items.push(timing);
                }
                items.push(FooterStatusItem::new("选中项", self.selected_item_status()));
                if let Some(search) = self.search_status_item() {
                    items.push(search);
                }
                items.push(FooterStatusItem::new("当前位置", self.current_title()));
                items
            }
            ScanState::Failed(error) => {
                let mut items = vec![FooterStatusItem::new("状态", "扫描失败")];
                if let Some(elapsed) = self.last_scan_elapsed {
                    items.push(FooterStatusItem::new("耗时", format_scan_elapsed(elapsed)));
                }
                items.push(FooterStatusItem::new("错误", error.clone()));
                items
            }
        }
    }

    fn hovered_footer_status_items(&self, item: &TreemapItem) -> Vec<FooterStatusItem> {
        let context_total_size = if self.view_mode == ContentView::FileList {
            self.file_list_context_total_size()
        } else {
            self.current_dataset.total_size
        };
        let mut items = vec![FooterStatusItem::new("大小", format_size(item.size))];
        let mut variable_items = Vec::new();
        if let Some(percent) = format_size_percent(item.size, context_total_size) {
            items.push(FooterStatusItem::new("占比", percent));
        }

        if item.is_aggregate {
            items.push(FooterStatusItem::new(
                "类型",
                format!("聚合 {} 项", item.aggregate_count),
            ));
            if let Some(preview) = aggregate_preview_label(item.aggregate_items(), 2) {
                variable_items.push(FooterStatusItem::new("最大项", preview));
            }
        } else {
            items.push(FooterStatusItem::new(
                "类型",
                if item.is_dir { "目录" } else { "文件" },
            ));
            if item.is_metadata {
                items.push(FooterStatusItem::new("属性", "NTFS 元数据"));
            }
            if !item.path.trim().is_empty() {
                variable_items.push(FooterStatusItem::new("路径", item.path.clone()));
            }
        }

        items.push(FooterStatusItem::new("选中项", self.selected_item_status()));
        if let Some(status) = self.operation_status_item() {
            items.push(status);
        }
        if let Some(timing) = self.operation_timing_status_item() {
            items.push(timing);
        }
        if let Some(search) = self.search_status_item() {
            items.push(search);
        }
        items.push(FooterStatusItem::new("悬停项", status_item_name(item)));
        items.extend(variable_items);
        items
    }

    fn operation_status_item(&self) -> Option<FooterStatusItem> {
        if self.current_dataset_pending
            && Self::view_uses_current_dataset(self.view_mode)
            && !self.roots.is_empty()
        {
            return Some(FooterStatusItem::new(
                "状态",
                self.current_view_loading_message(),
            ));
        }

        if self.view_mode == ContentView::FileTree && self.file_tree_stats_pending {
            return Some(FooterStatusItem::new("状态", "正在准备文件树..."));
        }

        None
    }

    fn operation_timing_status_item(&self) -> Option<FooterStatusItem> {
        self.last_operation_elapsed.map(|timing| {
            FooterStatusItem::new(
                "操作耗时",
                format!(
                    "{} {}",
                    timing.kind.label(),
                    format_scan_elapsed(timing.elapsed)
                ),
            )
        })
    }

    fn search_status_item(&self) -> Option<FooterStatusItem> {
        if !self.search_query_active() {
            return None;
        }

        if let Some(error) = self.search_error.as_ref() {
            return Some(FooterStatusItem::new(
                "搜索",
                format!("{}: {error}", self.search_query.trim()),
            ));
        }

        if self.search_index_pending {
            return Some(FooterStatusItem::new(
                "搜索",
                format!("{}: 正在建立索引", self.search_query.trim()),
            ));
        }

        if self.search_refresh_pending {
            return Some(FooterStatusItem::new(
                "搜索",
                format!("{}: 正在搜索", self.search_query.trim()),
            ));
        }

        let value = match (self.search_results.len(), self.search_result_index) {
            (0, _) => format!("{}: 0 项", self.search_query.trim()),
            (count, Some(index)) if index < count => {
                let filter = if self.search_filter_active() {
                    " · 已过滤"
                } else {
                    ""
                };
                let total = if self.search_truncated {
                    format!("{}/{}+", index + 1, self.search_visible_matches)
                } else {
                    format!("{}/{}", index + 1, self.search_total_matches)
                };
                format!("{}: {}{}", self.search_query.trim(), total, filter)
            }
            (_, _) if self.search_truncated => format!(
                "{}: 显示 {}/{} 项",
                self.search_query.trim(),
                self.search_visible_matches,
                self.search_total_matches
            ),
            (_, _) => format!(
                "{}: {} 项",
                self.search_query.trim(),
                self.search_total_matches
            ),
        };
        Some(FooterStatusItem::new("搜索", value))
    }

    fn selected_item_status(&self) -> String {
        if let Some(label) = self.selected_treemap_item().map(status_item_label) {
            return label;
        }

        self.selected_file_list_item_status()
            .unwrap_or_else(|| "未选中".to_string())
    }

    fn selected_treemap_item(&self) -> Option<&TreemapItem> {
        let selected_key = self.selected_treemap_key.as_ref()?;
        find_treemap_item_by_key(&self.current_dataset.items, selected_key)
    }

    fn selected_file_list_item_status(&self) -> Option<String> {
        if self.view_mode != ContentView::FileList {
            return None;
        }

        let selected_key = self.selected_treemap_key.as_ref()?;
        find_node_by_item_key(self.active_roots(), selected_key)
            .map(TreemapItem::from_node)
            .map(|item| status_item_label(&item))
    }

    fn main_content(&self, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.scan_state {
            ScanState::Empty => empty_state("选择文件夹以生成磁盘占用树图"),
            ScanState::Scanning => {
                let message = self
                    .scan_target
                    .as_ref()
                    .map(ScanTarget::scanning_message)
                    .unwrap_or_else(|| "正在扫描...".to_string());
                empty_state(message)
            }
            ScanState::Failed(error) => empty_state(format!("扫描失败: {error}")),
            ScanState::Ready
                if self.view_mode == ContentView::ClassificationTreemap
                    && !self.classification_roots_ready
                    && !self.roots.is_empty() =>
            {
                empty_state("正在准备分类树图...")
            }
            ScanState::Ready
                if self.view_mode == ContentView::FileTree
                    && !self.search_filter_active()
                    && !self.file_tree_stats_ready
                    && !self.roots.is_empty() =>
            {
                empty_state("正在准备文件树...")
            }
            ScanState::Ready
                if self.current_dataset_pending
                    && Self::view_uses_current_dataset(self.view_mode)
                    && !self.roots.is_empty() =>
            {
                empty_state(self.current_view_loading_message())
            }
            ScanState::Ready if self.view_mode == ContentView::FileTree => self.file_tree_view(cx),
            ScanState::Ready if self.view_mode == ContentView::FileList => self.file_list_view(cx),
            ScanState::Ready
                if self.search_filter_active() && self.current_dataset.items.is_empty() =>
            {
                empty_state("没有匹配当前搜索过滤的项目")
            }
            ScanState::Ready if self.current_dataset.items.is_empty() => {
                empty_state("此目录没有可绘制的文件大小数据")
            }
            ScanState::Ready if self.view_mode == ContentView::Sunburst => self.sunburst_canvas(cx),
            ScanState::Ready if self.view_mode == ContentView::FlameGraph => {
                self.flame_graph_canvas(cx, FlameGraphDirection::Flame)
            }
            ScanState::Ready if self.view_mode == ContentView::IcicleChart => {
                self.flame_graph_canvas(cx, FlameGraphDirection::Icicle)
            }
            ScanState::Ready if self.view_mode == ContentView::BarChart => {
                empty_state("柱状图视图暂未实现")
            }
            ScanState::Ready => self.treemap_canvas(cx),
        }
    }

    fn treemap_canvas(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let cache = Rc::clone(&self.layout_cache);
        let dataset = self.current_dataset.clone();
        let roots = self.active_roots_arc();
        let expanded_node_refs = self.expanded_node_refs.clone();
        let generation = self.scan_generation;
        let config = self.treemap_layout_config();
        let hover_transition = self.hover_transition.clone();
        let selected_treemap_key = self.selected_treemap_key.clone();
        let hover_tooltip = self.hover_tooltip_snapshot();
        let show_legend = self.show_treemap_legend;
        let block_background_mouse_events = self.menu_blocks_background_mouse_events();
        let entity = cx.entity();

        div()
            .id("main-content")
            .size_full()
            .p(px(8.0))
            .bg(rgb(TREEMAP_BACKGROUND_COLOR))
            .child(
                canvas(
                    move |bounds, _, _| {
                        let width = bounds.size.width.as_f32().max(0.0);
                        let height = bounds.size.height.as_f32().max(0.0);
                        let viewport = (width.round() as u32, height.round() as u32);

                        if let Some(existing) = cache.borrow().as_ref()
                            && existing.generation == generation
                            && existing.viewport == viewport
                        {
                            return existing.layout.clone();
                        }

                        let layout = build_visible_treemap_layout(
                            &dataset,
                            roots.as_slice(),
                            &expanded_node_refs,
                            width,
                            height,
                            config,
                        );
                        *cache.borrow_mut() = Some(LayoutCache {
                            generation,
                            viewport,
                            layout: layout.clone(),
                        });
                        layout
                    },
                    move |bounds, layout, window, cx| {
                        let selected_treemap_key = selected_treemap_key.clone();
                        paint_treemap(
                            &layout,
                            bounds,
                            &hover_transition,
                            selected_treemap_key.as_ref(),
                            hover_tooltip.as_ref(),
                            show_legend,
                            window,
                            cx,
                        );

                        let move_layout = layout.clone();
                        let move_entity = entity.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                            if block_background_mouse_events {
                                return;
                            }

                            let hovered = hovered_item_for_event(&move_layout, bounds, event);
                            let hover_position =
                                bounds.contains(&event.position).then_some(event.position);
                            move_entity.update(cx, |this, cx| {
                                if this.update_hovered_item(hovered, hover_position, cx) {
                                    cx.notify();
                                }
                            });
                        });

                        let click_layout = layout;
                        let click_entity = entity.clone();
                        let click_selected_treemap_key = selected_treemap_key.clone();
                        window.on_mouse_event(move |event: &MouseDownEvent, _, window, cx| {
                            if block_background_mouse_events {
                                return;
                            }

                            if event.button == MouseButton::Right
                                && bounds.contains(&event.position)
                            {
                                window.prevent_default();
                                cx.stop_propagation();
                                if let Some(item) = item_for_position(
                                    &click_layout,
                                    bounds,
                                    event.position.x,
                                    event.position.y,
                                ) {
                                    click_entity.update(cx, |this, cx| {
                                        this.select_treemap_item(&item, cx);
                                        this.open_file_context_menu(item, event.position, cx)
                                    });
                                } else {
                                    click_entity
                                        .update(cx, |this, cx| this.close_file_context_menu(cx));
                                }
                                return;
                            }

                            if !is_treemap_open_gesture(event, bounds)
                                && !is_treemap_expand_gesture(event, bounds)
                            {
                                return;
                            }

                            window.prevent_default();
                            cx.stop_propagation();

                            if let Some(item) = item_for_position(
                                &click_layout,
                                bounds,
                                event.position.x,
                                event.position.y,
                            ) {
                                if is_treemap_open_gesture(event, bounds) {
                                    let item_was_selected = click_selected_treemap_key.as_ref()
                                        == Some(&item.item_key());
                                    click_entity.update(cx, |this, cx| {
                                        this.cancel_pending_expand();
                                        if item_was_selected {
                                            this.open_item(&item, cx);
                                        } else {
                                            this.select_treemap_item(&item, cx);
                                        }
                                    });
                                } else {
                                    let action = MainView::treemap_single_click_action(
                                        click_selected_treemap_key.as_ref(),
                                        &item,
                                    );
                                    click_entity.update(cx, |this, cx| match action {
                                        TreemapSingleClickAction::SelectOnly => {
                                            this.select_treemap_item(&item, cx);
                                            this.cancel_pending_expand();
                                        }
                                        TreemapSingleClickAction::ExpandSelected => {
                                            this.schedule_item_expansion(item, cx)
                                        }
                                    });
                                }
                            } else if is_treemap_expand_gesture(event, bounds) {
                                click_entity.update(cx, |this, cx| {
                                    this.cancel_pending_expand();
                                    this.clear_treemap_selection(cx);
                                });
                            }
                        });
                    },
                )
                .size_full(),
            )
    }

    fn sunburst_canvas(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let cache = Rc::clone(&self.sunburst_layout_cache);
        let dataset = self.current_dataset.clone();
        let roots = Arc::clone(&self.roots);
        let expanded_node_refs = self.expanded_node_refs.clone();
        let generation = self.scan_generation;
        let config = self.config;
        let hover_transition = self.hover_transition.clone();
        let hover_tooltip = self.hover_tooltip_snapshot();
        let center_label = self.sunburst_center_label();
        let block_background_mouse_events = self.menu_blocks_background_mouse_events();
        let entity = cx.entity();

        div().id("main-content").size_full().p(px(8.0)).child(
            canvas(
                move |bounds, _, _| {
                    let width = bounds.size.width.as_f32().max(0.0);
                    let height = bounds.size.height.as_f32().max(0.0);
                    let viewport = (width.round() as u32, height.round() as u32);

                    if let Some(existing) = cache.borrow().as_ref()
                        && existing.generation == generation
                        && existing.viewport == viewport
                    {
                        return existing.layout.clone();
                    }

                    let layout = build_visible_sunburst_layout(
                        &dataset,
                        roots.as_slice(),
                        &expanded_node_refs,
                        width,
                        height,
                        config,
                    );
                    *cache.borrow_mut() = Some(SunburstLayoutCache {
                        generation,
                        viewport,
                        layout: layout.clone(),
                    });
                    layout
                },
                move |bounds, layout, window, cx| {
                    let layout = Rc::new(layout);
                    paint_sunburst(
                        layout.as_ref(),
                        bounds,
                        &center_label,
                        &hover_transition,
                        hover_tooltip.as_ref(),
                        window,
                        cx,
                    );

                    let move_layout = Rc::clone(&layout);
                    let move_entity = entity.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                        if block_background_mouse_events {
                            return;
                        }

                        let hovered =
                            hovered_sunburst_item_for_event(move_layout.as_ref(), bounds, event);
                        let hover_position =
                            bounds.contains(&event.position).then_some(event.position);
                        move_entity.update(cx, |this, cx| {
                            if this.update_hovered_item(hovered, hover_position, cx) {
                                cx.notify();
                            }
                        });
                    });

                    let click_layout = Rc::clone(&layout);
                    let click_entity = entity.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, _, window, cx| {
                        if block_background_mouse_events {
                            return;
                        }

                        if event.button == MouseButton::Right && bounds.contains(&event.position) {
                            window.prevent_default();
                            cx.stop_propagation();
                            if let Some(item) = sunburst_item_for_position(
                                click_layout.as_ref(),
                                bounds,
                                event.position.x,
                                event.position.y,
                            ) {
                                click_entity.update(cx, |this, cx| {
                                    this.open_file_context_menu(item, event.position, cx)
                                });
                            } else {
                                click_entity
                                    .update(cx, |this, cx| this.close_file_context_menu(cx));
                            }
                            return;
                        }

                        if !is_sunburst_open_gesture(event, bounds)
                            && !is_sunburst_expand_gesture(event, bounds)
                        {
                            return;
                        }

                        if let Some(item) = sunburst_item_for_position(
                            click_layout.as_ref(),
                            bounds,
                            event.position.x,
                            event.position.y,
                        ) {
                            if is_sunburst_open_gesture(event, bounds) {
                                click_entity.update(cx, |this, cx| {
                                    this.cancel_pending_expand();
                                    this.open_item(&item, cx);
                                });
                            } else {
                                click_entity
                                    .update(cx, |this, cx| this.schedule_item_expansion(item, cx));
                            }
                        } else if is_sunburst_expand_gesture(event, bounds) {
                            click_entity.update(cx, |this, _| this.cancel_pending_expand());
                        }
                    });
                },
            )
            .size_full(),
        )
    }

    fn flame_graph_canvas(
        &self,
        cx: &mut Context<Self>,
        direction: FlameGraphDirection,
    ) -> Stateful<Div> {
        let cache = Rc::clone(&self.flame_graph_layout_cache);
        let dataset = self.current_dataset.clone();
        let roots = Arc::clone(&self.roots);
        let expanded_node_refs = self.expanded_node_refs.clone();
        let generation = self.scan_generation;
        let config = self.config;
        let hover_transition = self.hover_transition.clone();
        let hover_tooltip = self.hover_tooltip_snapshot();
        let block_background_mouse_events = self.menu_blocks_background_mouse_events();
        let entity = cx.entity();

        div().id("main-content").size_full().p(px(8.0)).child(
            canvas(
                move |bounds, _, _| {
                    let width = bounds.size.width.as_f32().max(0.0);
                    let height = bounds.size.height.as_f32().max(0.0);
                    let viewport = (width.round() as u32, height.round() as u32);

                    if let Some(existing) = cache.borrow().as_ref()
                        && existing.generation == generation
                        && existing.viewport == viewport
                        && existing.direction == direction
                    {
                        return existing.layout.clone();
                    }

                    let layout = build_visible_flame_graph_layout(
                        &dataset,
                        roots.as_slice(),
                        &expanded_node_refs,
                        width,
                        height,
                        config,
                        direction,
                    );
                    *cache.borrow_mut() = Some(FlameGraphLayoutCache {
                        generation,
                        viewport,
                        direction,
                        layout: layout.clone(),
                    });
                    layout
                },
                move |bounds, layout, window, cx| {
                    let layout = Rc::new(layout);
                    paint_flame_graph(
                        layout.as_ref(),
                        bounds,
                        direction,
                        &hover_transition,
                        hover_tooltip.as_ref(),
                        window,
                        cx,
                    );

                    let move_layout = Rc::clone(&layout);
                    let move_entity = entity.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                        if block_background_mouse_events {
                            return;
                        }

                        let hovered =
                            hovered_flame_graph_item_for_event(move_layout.as_ref(), bounds, event);
                        let hover_position =
                            bounds.contains(&event.position).then_some(event.position);
                        move_entity.update(cx, |this, cx| {
                            if this.update_hovered_item(hovered, hover_position, cx) {
                                cx.notify();
                            }
                        });
                    });

                    let click_layout = Rc::clone(&layout);
                    let click_entity = entity.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, _, window, cx| {
                        if block_background_mouse_events {
                            return;
                        }

                        if event.button == MouseButton::Right && bounds.contains(&event.position) {
                            window.prevent_default();
                            cx.stop_propagation();
                            if let Some(item) = flame_graph_item_for_position(
                                click_layout.as_ref(),
                                bounds,
                                event.position.x,
                                event.position.y,
                            ) {
                                click_entity.update(cx, |this, cx| {
                                    this.open_file_context_menu(item, event.position, cx)
                                });
                            } else {
                                click_entity
                                    .update(cx, |this, cx| this.close_file_context_menu(cx));
                            }
                            return;
                        }

                        if !is_flame_graph_open_gesture(event, bounds)
                            && !is_flame_graph_expand_gesture(event, bounds)
                        {
                            return;
                        }

                        if let Some(item) = flame_graph_item_for_position(
                            click_layout.as_ref(),
                            bounds,
                            event.position.x,
                            event.position.y,
                        ) {
                            if is_flame_graph_open_gesture(event, bounds) {
                                click_entity.update(cx, |this, cx| {
                                    this.cancel_pending_expand();
                                    this.open_item(&item, cx);
                                });
                            } else {
                                click_entity
                                    .update(cx, |this, cx| this.schedule_item_expansion(item, cx));
                            }
                        } else if is_flame_graph_expand_gesture(event, bounds) {
                            click_entity.update(cx, |this, _| this.cancel_pending_expand());
                        }
                    });
                },
            )
            .size_full(),
        )
    }

    fn file_tree_view(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        render_file_tree_view(
            Arc::new(self.visible_file_tree_rows()),
            self.file_tree_scroll_handle.clone(),
            self.file_tree_column_widths,
            self.file_tree_sort,
            self.selected_treemap_key.clone(),
            self.hover_tooltip_snapshot(),
            false,
            if self.search_filter_active() {
                "没有匹配当前搜索过滤的文件树数据"
            } else {
                "此目录没有文件树数据"
            },
            cx,
        )
    }

    fn file_list_view(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        render_file_tree_view(
            self.visible_file_list_rows(),
            self.file_tree_scroll_handle.clone(),
            self.file_tree_column_widths,
            self.file_tree_sort,
            self.selected_treemap_key.clone(),
            self.hover_tooltip_snapshot(),
            true,
            if self.search_filter_active() {
                "没有匹配当前搜索过滤的文件或文件夹"
            } else {
                "没有扫描到文件或文件夹"
            },
            cx,
        )
    }

    fn file_context_menu_layer(
        &self,
        menu: FileContextMenu,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let can_open = self.view_mode != ContentView::FileList
            && location_for_open_item(self.active_roots(), self.current_location(), &menu.item)
                .is_some()
            && menu.item.operation_policy.can_open;
        let can_toggle = self.view_mode != ContentView::FileList
            && is_expandable_item(self.active_roots(), &menu.item)
            && menu.item.operation_policy.can_open;
        let is_expanded = menu
            .item
            .node_ref
            .is_some_and(|node_ref| self.expanded_node_refs.contains(&node_ref));
        let can_reveal = file_manager_path(&menu.item.path).is_some()
            && !menu.item.is_aggregate
            && menu.item.operation_policy.can_reveal_in_explorer;
        let can_copy = !menu.item.path.trim().is_empty() && menu.item.path != "此电脑";

        deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(Edges {
                    top: px(FILE_CONTEXT_MENU_WINDOW_MARGIN),
                    right: px(FILE_CONTEXT_MENU_WINDOW_MARGIN),
                    bottom: px(FILE_CONTEXT_MENU_WINDOW_MARGIN),
                    left: px(FILE_CONTEXT_MENU_WINDOW_MARGIN),
                })
                .child(file_context_menu(
                    menu,
                    can_open,
                    can_toggle,
                    is_expanded,
                    can_reveal,
                    can_copy,
                    cx,
                )),
        )
        .with_priority(2)
    }
}

fn build_current_dataset(input: DatasetBuildInput) -> TreemapDataset {
    if let Some(aggregate) = input.aggregate_chain.last() {
        return TreemapDataset::from_items(
            aggregate.aggregate_items().iter().cloned(),
            aggregate_detail_dataset_config_for(input.config, aggregate),
        );
    }

    let roots = input.roots.as_slice();
    let nodes = if let Some(path) = input.current_path.as_deref() {
        find_node_by_path(roots, path)
            .map(|node| node.children.as_slice())
            .unwrap_or(roots)
    } else {
        roots
    };
    TreemapDataset::from_nodes(nodes, input.config)
}

fn aggregate_detail_dataset_config_for(
    mut config: TreemapConfig,
    aggregate: &TreemapItem,
) -> TreemapConfig {
    if aggregate_detail_has_size_cliff(aggregate, config) {
        config.max_rects = config.aggregate_detail_item_limit.max(1);
    } else {
        config.preserve_all_items = true;
    }
    config
}

fn aggregate_detail_has_size_cliff(aggregate: &TreemapItem, config: TreemapConfig) -> bool {
    let limit = config.aggregate_detail_item_limit.max(1);
    let items = aggregate.aggregate_items();
    if items.len() <= limit {
        return false;
    }

    let mut sizes = items
        .iter()
        .map(|item| item.size)
        .filter(|size| *size > 0)
        .collect::<Vec<_>>();
    if sizes.len() <= limit {
        return false;
    }

    sizes.sort_unstable_by(|lhs, rhs| rhs.cmp(lhs));
    size_ratio_at_least(sizes[0], sizes[1], AGGREGATE_DETAIL_SIZE_CLIFF_RATIO)
        || size_ratio_at_least(
            sizes[limit - 1],
            sizes[limit],
            AGGREGATE_DETAIL_SIZE_CLIFF_RATIO,
        )
}

fn size_ratio_at_least(lhs: u64, rhs: u64, ratio: f64) -> bool {
    rhs > 0 && lhs as f64 / rhs as f64 >= ratio
}

fn status_item_label(item: &TreemapItem) -> String {
    format!("{} ({})", status_item_name(item), format_size(item.size))
}

fn status_item_name(item: &TreemapItem) -> String {
    if item.name.trim().is_empty() {
        path_display_name(&item.path)
    } else {
        item.name.clone()
    }
}

fn find_treemap_item_by_key<'a>(
    items: &'a [TreemapItem],
    key: &ItemKey,
) -> Option<&'a TreemapItem> {
    for item in items {
        if item.item_key() == *key {
            return Some(item);
        }

        if let Some(found) = find_treemap_item_by_key(item.aggregate_items(), key) {
            return Some(found);
        }
    }

    None
}

fn find_node_by_item_key<'a>(roots: &'a [FileNode], key: &ItemKey) -> Option<&'a FileNode> {
    match key {
        ItemKey::Real(node_ref) => roots
            .iter()
            .find_map(|root| find_node_ref_in_tree(root, *node_ref)),
        ItemKey::Virtual(path) => find_node_by_path(roots, path),
    }
}

fn node_path_segments(nodes: &[FileNode], target_path: &str) -> Option<Vec<(String, String)>> {
    let mut segments = Vec::new();
    for node in nodes {
        if collect_node_path_segments(node, target_path, &mut segments) {
            return Some(segments);
        }
    }
    None
}

fn collect_node_path_segments(
    node: &FileNode,
    target_path: &str,
    segments: &mut Vec<(String, String)>,
) -> bool {
    segments.push((node.name.clone(), node.path.clone()));
    if node.path == target_path {
        return true;
    }

    for child in &node.children {
        if collect_node_path_segments(child, target_path, segments) {
            return true;
        }
    }

    segments.pop();
    false
}

fn path_display_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let fallback = if trimmed.is_empty() { path } else { trimmed };

    Path::new(fallback)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn file_context_menu(
    menu: FileContextMenu,
    can_open: bool,
    can_toggle: bool,
    is_expanded: bool,
    can_reveal: bool,
    can_copy: bool,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    let item = menu.item;
    let open_label = if item.is_aggregate {
        "查看聚合明细"
    } else {
        "打开"
    };
    let toggle_label = if is_expanded { "折叠" } else { "展开" };

    div()
        .id("file-context-menu")
        .flex()
        .flex_col()
        .min_w(px(FILE_CONTEXT_MENU_MIN_WIDTH))
        .max_w(px(FILE_CONTEXT_MENU_MAX_WIDTH))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(0xd7dce5))
        .bg(rgb(0xf9fafb))
        .p(px(5.0))
        .text_color(rgb(0x242932))
        .shadow(vec![
            BoxShadow {
                color: hsla(0.0, 0.0, 0.0, 0.15),
                offset: point(px(0.0), px(10.0)),
                blur_radius: px(20.0),
                spread_radius: px(-8.0),
            },
            BoxShadow {
                color: hsla(0.0, 0.0, 0.0, 0.08),
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(2.0),
                spread_radius: px(0.0),
            },
        ])
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
            this.close_file_context_menu(cx);
        }))
        .child(file_context_menu_header(&item))
        .child(file_context_menu_separator("header"))
        .child(file_context_menu_entry(
            "open",
            open_label,
            can_open,
            FileContextMenuAction::Open,
            cx,
        ))
        .child(file_context_menu_entry(
            "toggle",
            toggle_label,
            can_toggle,
            FileContextMenuAction::ToggleExpansion,
            cx,
        ))
        .child(file_context_menu_separator("file-actions"))
        .child(file_context_menu_entry(
            "reveal",
            "在资源管理器中打开",
            can_reveal,
            FileContextMenuAction::RevealInFileManager,
            cx,
        ))
        .child(file_context_menu_entry(
            "copy-path",
            "复制路径",
            can_copy,
            FileContextMenuAction::CopyPath,
            cx,
        ))
}

fn file_context_menu_header(item: &TreemapItem) -> Div {
    let title = if item.name.trim().is_empty() {
        path_display_name(&item.path)
    } else {
        item.name.clone()
    };

    div()
        .flex()
        .flex_col()
        .px(px(8.0))
        .py(px(6.0))
        .gap(px(2.0))
        .max_w(px(FILE_CONTEXT_MENU_MAX_WIDTH - 26.0))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(0x111827))
                .truncate()
                .child(middle_truncate_text(
                    &title,
                    FILE_CONTEXT_MENU_TITLE_MAX_CHARS,
                )),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(rgb(0x7a828f))
                .truncate()
                .child(middle_truncate_text(
                    &context_menu_path_label(item),
                    FILE_CONTEXT_MENU_PATH_MAX_CHARS,
                )),
        )
}

fn file_context_menu_entry(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    action: FileContextMenuAction,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    let entity = cx.entity().downgrade();

    div()
        .id(format!("file-context-menu-item-{id}"))
        .flex()
        .h(px(28.0))
        .items_center()
        .rounded(px(6.0))
        .px(px(8.0))
        .text_size(px(13.0))
        .whitespace_nowrap()
        .child(label)
        .when(enabled, |this| {
            this.cursor(CursorStyle::PointingHand)
                .hover(|style| style.bg(rgb(0xedf1f6)))
                .on_click(move |_, _, cx| {
                    entity
                        .update(cx, |this, cx| {
                            this.execute_file_context_menu_action(action, cx)
                        })
                        .ok();
                })
        })
        .when(!enabled, |this| {
            this.cursor(CursorStyle::Arrow)
                .text_color(rgb(0x9aa3af))
                .opacity(0.58)
        })
}

fn file_context_menu_separator(id: &'static str) -> Stateful<Div> {
    div()
        .id(format!("file-context-menu-separator-{id}"))
        .mx(px(6.0))
        .my(px(4.0))
        .h(px(1.0))
        .bg(rgb(0xe1e5ec))
}

fn context_menu_path_label(item: &TreemapItem) -> String {
    if item.is_aggregate {
        let mut label = format!(
            "聚合 {} 项 · {} · 过小或超出显示上限的项目",
            item.aggregate_count,
            format_size(item.size)
        );
        if let Some(preview) = aggregate_preview_label(item.aggregate_items(), 2) {
            label.push_str(" · 最大: ");
            label.push_str(&preview);
        }
        return label;
    }

    let path = item.path.trim();
    if path.is_empty() {
        format_size(item.size)
    } else {
        path.to_string()
    }
}

fn middle_truncate_text(text: &str, max_chars: usize) -> String {
    let normalized = text.replace(['\r', '\n'], " ");
    let chars: Vec<char> = normalized.chars().collect();
    if max_chars == 0 {
        return String::new();
    }
    if chars.len() <= max_chars {
        return normalized;
    }
    if max_chars <= 3 {
        return "...".chars().take(max_chars).collect();
    }

    let keep_chars = max_chars - 3;
    let prefix_len = keep_chars / 3;
    let suffix_len = keep_chars - prefix_len;
    let mut value = chars.iter().take(prefix_len).collect::<String>();
    value.push_str("...");
    value.push_str(
        &chars[chars.len().saturating_sub(suffix_len)..]
            .iter()
            .collect::<String>(),
    );
    value
}

fn file_manager_path(path: &str) -> Option<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "此电脑" || trimmed.starts_with("classification://") {
        return None;
    }

    if is_windows_drive_root_text(trimmed) {
        return Some(format!("{trimmed}\\"));
    }

    Some(trimmed.to_string())
}

fn is_windows_drive_root_text(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn reveal_path_in_file_manager(path: &str, is_dir: bool) -> std::io::Result<()> {
    let Some(path) = file_manager_path(path) else {
        return Ok(());
    };

    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("explorer.exe");
        if is_dir {
            command.arg(path);
        } else {
            command.arg("/select,").arg(path);
        }
        command.spawn().map(|_| ())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg("-R").arg(path).spawn().map(|_| ())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if Path::new(&path).is_file() {
            Path::new(&path)
                .parent()
                .map(|parent| parent.to_path_buf())
                .unwrap_or_else(|| PathBuf::from(&path))
        } else {
            PathBuf::from(&path)
        };
        Command::new("xdg-open").arg(target).spawn().map(|_| ())
    }
}

fn log_scan_timing(label: &str, elapsed: Duration) {
    eprintln!(
        "[DiskSight scan] {label}: {:.3} ms",
        elapsed.as_secs_f64() * 1000.0
    );
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus_handle = self.ensure_focus_handle(cx);
        let search_input = self.ensure_search_input(window, cx);
        let search_toolbar_state = self.search_toolbar_state();
        if window.focused(cx).is_none() {
            focus_handle.focus(window, cx);
        }

        div()
            .key_context(MAIN_VIEW_CONTEXT)
            .track_focus(&focus_handle)
            .on_action(cx.listener(Self::on_select_folder))
            .on_action(cx.listener(Self::on_scan_all_files))
            .on_action(cx.listener(Self::on_view_treemap))
            .on_action(cx.listener(Self::on_view_classification_treemap))
            .on_action(cx.listener(Self::on_view_sunburst))
            .on_action(cx.listener(Self::on_view_flame_graph))
            .on_action(cx.listener(Self::on_view_icicle_chart))
            .on_action(cx.listener(Self::on_view_bar_chart))
            .on_action(cx.listener(Self::on_view_file_tree))
            .on_action(cx.listener(Self::on_view_file_list))
            .on_action(cx.listener(Self::on_toggle_treemap_legend))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(cx.listener(Self::on_search_next))
            .on_action(cx.listener(Self::on_search_previous))
            .on_action(cx.listener(Self::on_locate_search_result))
            .on_action(cx.listener(Self::on_toggle_search_filter))
            .flex()
            .flex_col()
            .size_full()
            .items_center()
            .bg(rgb(0xffffff))
            .child(window_title_bar(self, focus_handle, cx))
            .child(div().min_h(px(1.0)).h(px(1.0)).w_full().bg(rgb(0xe3e0e7)))
            .child(tool_bar(
                cx,
                self.breadcrumb_segments(),
                search_input,
                search_toolbar_state,
            ))
            .child(div().min_h(px(1.0)).h(px(1.0)).w_full().bg(rgb(0xe3e0e7)))
            .child(self.main_content(cx))
            .child(div().min_h(px(1.0)).h(px(1.0)).w_full().bg(rgb(0xe3e0e7)))
            .child(footer_bar(self))
            .when_some(self.file_context_menu.clone(), |this, menu| {
                this.child(self.file_context_menu_layer(menu, cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench_support::{BenchConfig, BenchStats, elapsed_ms, synthetic_bench_dataset};
    use crate::search::SearchIndex;
    use crate::utils::scan_util::ScanTarget;
    use gpui::{point, px};
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    #[test]
    fn footer_status_uses_all_files_target_while_scanning() {
        let mut view = MainView::new();
        view.scan_state = ScanState::Scanning;
        view.scan_target = Some(ScanTarget::AllFiles);

        assert_eq!(
            view.footer_status_items(),
            vec![FooterStatusItem::new("状态", "正在扫描: 全部文件")]
        );
    }

    #[test]
    fn treemap_legend_option_defaults_on_and_toggles() {
        let mut view = MainView::new();

        assert!(view.treemap_legend_enabled());

        view.toggle_treemap_legend_state();
        assert!(!view.treemap_legend_enabled());

        view.toggle_treemap_legend_state();
        assert!(view.treemap_legend_enabled());
    }

    #[test]
    fn footer_status_includes_scan_elapsed_after_ready() {
        let mut view = MainView::new();
        view.scan_state = ScanState::Ready;
        view.current_path = Some(r"C:\root".to_string());
        view.current_dataset = TreemapDataset::from_items(
            [TreemapItem::new(r"C:\root\a.bin", "a.bin", 1536)],
            view.config,
        );
        view.last_scan_elapsed = Some(Duration::from_millis(1_500));

        let items = view.footer_status_items();

        assert_eq!(
            items.iter().map(|item| item.label).collect::<Vec<_>>(),
            vec!["项目", "大小", "耗时", "选中项", "当前位置"]
        );
        assert!(items.contains(&FooterStatusItem::new("耗时", "1.5 秒")));
        assert!(items.contains(&FooterStatusItem::new("选中项", "未选中")));
    }

    #[test]
    fn footer_status_includes_scan_elapsed_after_failure() {
        let mut view = MainView::new();
        view.scan_state = ScanState::Failed("拒绝访问".to_string());
        view.last_scan_elapsed = Some(Duration::from_millis(240));

        assert_eq!(
            view.footer_status_items(),
            vec![
                FooterStatusItem::new("状态", "扫描失败"),
                FooterStatusItem::new("耗时", "240 ms"),
                FooterStatusItem::new("错误", "拒绝访问"),
            ]
        );
    }

    #[test]
    fn footer_status_includes_selected_current_item() {
        let mut view = MainView::new();
        view.scan_state = ScanState::Ready;
        view.current_path = Some(r"C:\root".to_string());
        view.current_dataset = TreemapDataset::from_items(
            [TreemapItem::new(r"C:\root\a.bin", "a.bin", 1536)],
            view.config,
        );
        view.selected_treemap_key = Some(ItemKey::Virtual(r"C:\root\a.bin".to_string()));

        assert!(
            view.footer_status_items()
                .contains(&FooterStatusItem::new("选中项", "a.bin (1.5 KB)"))
        );
    }

    #[test]
    fn footer_status_reports_view_loading_and_operation_elapsed() {
        let mut view = MainView::new();
        view.scan_state = ScanState::Ready;
        view.roots = Arc::new(vec![test_dir("root", r"C:\root", 100, Vec::new())]);
        view.current_dataset_pending = true;
        view.last_operation_elapsed = Some(OperationTiming {
            kind: OperationKind::View,
            elapsed: Duration::from_millis(42),
        });

        let items = view.footer_status_items();

        assert!(items.contains(&FooterStatusItem::new("状态", "正在准备视图...")));
        assert!(items.contains(&FooterStatusItem::new("操作耗时", "视图 42 ms")));
    }

    #[test]
    fn search_status_reports_refresh_pending() {
        let mut view = MainView::new();
        view.search_query = "notes".to_string();
        view.search_refresh_pending = true;

        assert_eq!(
            view.search_status_item(),
            Some(FooterStatusItem::new("搜索", "notes: 正在搜索"))
        );
    }

    #[test]
    fn deferred_view_change_marks_dataset_pending_without_rebuilding() {
        let mut view = MainView::new();
        view.apply_scan_result(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            vec![test_dir(
                "root",
                r"C:\root",
                100,
                vec![test_file("movie.mkv", r"C:\root\movie.mkv", 100)],
            )],
        );

        assert_eq!(view.current_dataset.original_count, 1);
        assert!(view.apply_content_view_state_deferred(ContentView::Sunburst));

        assert!(view.current_dataset_pending);
        assert_eq!(view.current_dataset.original_count, 0);
    }

    #[test]
    fn search_query_collects_results_and_filter_rebuilds_current_dataset() {
        let mut view = MainView::new();
        view.apply_scan_result(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            vec![search_test_root()],
        );

        assert!(view.set_search_query_state("notes".to_string()));
        view.refresh_search_indexes_now();
        assert_eq!(view.search_results.len(), 1);
        assert_eq!(view.search_results[0].path, r"C:\root\docs\notes.txt");

        view.search_filter_enabled = true;
        view.refresh_search_indexes_now();

        assert!(view.search_filter_active());
        assert_eq!(view.current_dataset.total_size, 10);
        assert_eq!(
            view.current_dataset
                .items
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>(),
            vec![r"C:\root\docs"]
        );
        assert_eq!(
            view.search_toolbar_state(),
            SearchToolbarState {
                query_active: true,
                index_pending: false,
                refresh_pending: false,
                filter_enabled: true,
                filter_active: true,
                result_count: 1,
                visible_count: 1,
                active_match_number: Some(1),
                truncated: false,
                error: None,
            }
        );
    }

    #[test]
    fn locate_search_result_navigates_to_parent_and_selects_match() {
        let mut view = MainView::new();
        view.apply_scan_result(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            vec![search_test_root()],
        );
        view.set_search_query_state("notes".to_string());
        view.refresh_search_indexes_now();

        assert!(view.locate_active_search_result_state());

        assert_eq!(view.current_path.as_deref(), Some(r"C:\root\docs"));
        assert_eq!(
            view.selected_treemap_key,
            Some(ItemKey::Real(node_ref_for_path(
                view.roots.as_slice(),
                r"C:\root\docs\notes.txt"
            )))
        );
        assert!(
            view.expanded_node_refs
                .contains(&node_ref_for_path(view.roots.as_slice(), r"C:\root"))
        );
        assert!(
            view.expanded_node_refs
                .contains(&node_ref_for_path(view.roots.as_slice(), r"C:\root\docs"))
        );
        assert_eq!(
            view.current_dataset
                .items
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>(),
            vec![r"C:\root\docs\notes.txt"]
        );
    }

    #[test]
    fn footer_status_explains_hovered_aggregate_item() {
        let aggregate = test_aggregate_item().hover_snapshot();
        let mut view = MainView::new();
        view.current_dataset = TreemapDataset {
            items: vec![aggregate.clone()],
            total_size: 2_220,
            original_count: 4,
        };
        view.hovered_item = Some(aggregate);

        let items = view.footer_status_items();

        assert!(items.contains(&FooterStatusItem::new("类型", "聚合 4 项")));
        assert!(items.contains(&FooterStatusItem::new("占比", "50.0%")));
        assert!(items.contains(&FooterStatusItem::new(
            "最大项",
            "large 999 B / middle 100 B",
        )));
        assert!(!items.iter().any(|item| item.label == "提示"));
    }

    #[test]
    fn scan_elapsed_is_recorded_after_ready_summary_is_built() {
        let mut view = MainView::new();
        view.prepare_scan(ScanTarget::Folder(PathBuf::from(r"C:\root")));
        view.scan_started_at = Some(Instant::now() - Duration::from_millis(10));

        view.apply_scan_result(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            vec![test_dir(
                "root",
                r"C:\root",
                100,
                vec![test_file("movie.mkv", r"C:\root\movie.mkv", 100)],
            )],
        );

        assert!(matches!(view.scan_state, ScanState::Ready));
        assert!(view.scan_started_at.is_none());
        assert!(view.last_scan_elapsed >= Some(Duration::from_millis(10)));
        assert_eq!(view.current_dataset.original_count, 1);
        assert!(!view.classification_roots_ready);
        assert!(!view.file_tree_stats_ready);
    }

    #[test]
    fn deferred_scan_result_enters_ready_with_dataset_loading() {
        let mut view = MainView::new();
        view.prepare_scan(ScanTarget::Folder(PathBuf::from(r"C:\root")));

        let nodes = vec![test_dir(
            "root",
            r"C:\root",
            100,
            vec![test_file("movie.mkv", r"C:\root\movie.mkv", 100)],
        )];
        let trees = legacy_tree_set_from_roots(&nodes);
        view.apply_scan_result_state(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            trees,
            nodes,
            false,
        );

        assert!(matches!(view.scan_state, ScanState::Ready));
        assert!(view.current_dataset_pending);
        assert_eq!(view.current_dataset.original_count, 0);
        assert_eq!(view.current_path.as_deref(), Some(r"C:\root"));
        assert!(view.last_scan_elapsed.is_some());
    }

    #[test]
    fn treemap_layout_config_preserves_small_aggregate_details() {
        let mut view = MainView::new();
        view.aggregate_chain.push(TreemapItem::aggregate(vec![
            TreemapItem::new("large", "large", 999),
            TreemapItem::new("tiny", "tiny", 1),
        ]));

        let config = view.treemap_layout_config();

        assert!(config.preserve_all_items);
    }

    #[test]
    fn treemap_layout_config_preserves_large_aggregate_details() {
        let mut view = MainView::new();
        view.aggregate_chain.push(TreemapItem::aggregate(
            (0..9)
                .map(|idx| TreemapItem::new(format!("item-{idx}"), idx.to_string(), 1))
                .collect(),
        ));

        let config = view.treemap_layout_config();

        assert!(config.preserve_all_items);
    }

    #[test]
    fn aggregate_detail_dataset_keeps_tail_enterable() {
        let mut view = MainView::new();
        view.aggregate_chain.push(TreemapItem::aggregate(
            std::iter::once(TreemapItem::new("large", "large", 1_000_000_000))
                .chain(
                    (0..10).map(|idx| {
                        TreemapItem::new(format!("tiny-{idx}"), format!("tiny-{idx}"), 1)
                    }),
                )
                .collect(),
        ));

        view.rebuild_current_dataset();

        let limit = view.config.aggregate_detail_item_limit;
        assert_eq!(view.current_dataset.original_count, 11);
        assert_eq!(view.current_dataset.items.len(), limit + 1);

        let tail = view
            .current_dataset
            .items
            .iter()
            .find(|item| item.is_aggregate)
            .expect("detail overflow should remain enterable as a nested aggregate");
        assert_eq!(tail.aggregate_count, 11 - limit);
        assert!(
            tail.aggregate_items()
                .iter()
                .any(|item| item.key == "tiny-9")
        );
    }

    #[test]
    fn aggregate_detail_dataset_keeps_similar_items_flat() {
        let mut view = MainView::new();
        let count = view.config.max_rects + 100;
        view.aggregate_chain.push(TreemapItem::aggregate(
            (0..count)
                .map(|idx| TreemapItem::new(format!("item-{idx}"), format!("item-{idx}"), 1024))
                .collect(),
        ));

        view.rebuild_current_dataset();

        assert_eq!(view.current_dataset.original_count, count);
        assert_eq!(view.current_dataset.items.len(), count);
        assert!(
            view.current_dataset
                .items
                .iter()
                .all(|item| !item.is_aggregate)
        );
    }

    #[test]
    fn treemap_single_click_selects_first_then_expands_when_already_selected() {
        let mut view = MainView::new();
        let item = TreemapItem::new(r"C:\root\docs", "docs", 1);

        assert_eq!(
            MainView::treemap_single_click_action(view.selected_treemap_key.as_ref(), &item),
            TreemapSingleClickAction::SelectOnly
        );

        view.selected_treemap_key = Some(item.item_key());
        assert_eq!(
            MainView::treemap_single_click_action(view.selected_treemap_key.as_ref(), &item),
            TreemapSingleClickAction::ExpandSelected
        );
    }

    #[test]
    fn hover_tooltip_is_hidden_while_any_menu_is_open() {
        let item = TreemapItem::new(r"C:\root\docs", "docs", 1);
        let mut view = MainView::new();
        view.hovered_item = Some(item.clone());
        view.hovered_position = Some(point(px(10.0), px(10.0)));
        view.hovered_since = Some(Instant::now());

        assert!(view.hover_tooltip_snapshot().is_some());

        view.active_title_menu = Some(TitleMenu::File);
        assert!(view.hover_tooltip_snapshot().is_none());

        view.active_title_menu = None;
        view.file_context_menu = Some(FileContextMenu {
            item,
            position: point(px(20.0), px(20.0)),
        });
        assert!(view.hover_tooltip_snapshot().is_none());
    }

    #[test]
    fn hover_tooltip_snapshot_carries_context_size_and_interaction_hint() {
        let aggregate = test_aggregate_item().hover_snapshot();
        let mut view = MainView::new();
        view.current_dataset = TreemapDataset {
            items: vec![aggregate.clone()],
            total_size: 2_220,
            original_count: 4,
        };
        view.hovered_item = Some(aggregate);
        view.hovered_position = Some(point(px(10.0), px(10.0)));
        view.hovered_since = Some(Instant::now());

        let snapshot = view
            .hover_tooltip_snapshot()
            .expect("hovered item should produce tooltip snapshot");

        assert_eq!(snapshot.context_total_size, 2_220);
        assert_eq!(
            snapshot.interaction_hint.as_deref(),
            Some("单击选中；选中后双击查看包含项目")
        );
        assert_eq!(snapshot.item.aggregate_count, 4);
        assert_eq!(snapshot.item.aggregate_items().len(), 3);
    }

    #[test]
    fn restarting_hover_delay_preserves_hover_target() {
        let item = TreemapItem::new(r"C:\root\docs", "docs", 1);
        let position = point(px(10.0), px(10.0));
        let old_since = Instant::now();
        let restarted_since = old_since + Duration::from_millis(TREEMAP_TOOLTIP_DELAY_MS + 1);
        let mut view = MainView::new();
        view.hovered_key = Some(item.item_key());
        view.hovered_item = Some(item.clone());
        view.hovered_position = Some(position);
        view.hovered_since = Some(old_since);
        view.hover_detail_epoch = 7;

        assert!(view.restart_hover_delay_at(restarted_since));

        assert_eq!(view.hovered_key, Some(item.item_key()));
        assert_eq!(
            view.hovered_item.as_ref().map(|item| item.path.as_str()),
            Some(item.path.as_str())
        );
        assert_eq!(view.hovered_position, Some(position));
        assert_eq!(view.hovered_since, Some(restarted_since));
        assert_eq!(view.hover_detail_epoch, 8);
    }

    #[test]
    fn open_menus_block_background_mouse_events() {
        let item = TreemapItem::new(r"C:\root\docs", "docs", 1);
        let mut view = MainView::new();

        assert!(!view.menu_blocks_background_mouse_events());

        view.active_title_menu = Some(TitleMenu::File);
        assert!(view.menu_blocks_background_mouse_events());

        view.active_title_menu = None;
        view.file_context_menu = Some(FileContextMenu {
            item,
            position: point(px(20.0), px(20.0)),
        });
        assert!(view.menu_blocks_background_mouse_events());
    }

    #[test]
    fn context_menu_long_text_uses_middle_truncation() {
        let text = r"C:\very\deep\nested\folder\with\a\long\descriptive\filename.log";

        let truncated = middle_truncate_text(text, 24);

        assert!(truncated.starts_with(r"C:\very"));
        assert!(truncated.ends_with("filename.log"));
        assert!(truncated.contains("..."));
        assert!(truncated.chars().count() <= 24);
    }

    #[test]
    fn context_menu_path_label_explains_aggregate_item() {
        let aggregate = test_aggregate_item().hover_snapshot();

        assert_eq!(
            context_menu_path_label(&aggregate),
            "聚合 4 项 · 1.1 KB · 过小或超出显示上限的项目 · 最大: large 999 B / middle 100 B"
        );
    }

    #[test]
    fn location_state_change_preserves_expanded_node_refs() {
        let mut view = MainView::new();
        view.current_path = Some(r"C:\root".to_string());
        let docs_ref = NodeRef {
            tree_index: 0,
            node_id: 1,
        };
        let media_ref = NodeRef {
            tree_index: 0,
            node_id: 2,
        };
        view.expanded_node_refs = HashSet::from([docs_ref, media_ref]);

        view.apply_location_state(ViewLocation::new(Some(r"C:\root\docs".to_string())));

        assert_eq!(view.current_path.as_deref(), Some(r"C:\root\docs"));
        assert!(view.aggregate_chain.is_empty());
        assert_eq!(
            view.expanded_node_refs,
            HashSet::from([docs_ref, media_ref])
        );
    }

    #[test]
    fn switching_between_file_and_classification_views_restores_each_location() {
        let mut view = MainView::new();
        view.apply_scan_result(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            vec![test_dir(
                "root",
                r"C:\root",
                100,
                vec![
                    test_file("main.dart", r"C:\root\main.dart", 40),
                    test_file("backup.sql", r"C:\root\backup.sql", 60),
                ],
            )],
        );

        assert_eq!(view.current_path.as_deref(), Some(r"C:\root"));
        assert!(view.apply_content_view_state(ContentView::ClassificationTreemap));
        assert_eq!(view.current_path, None);
        assert_eq!(
            view.breadcrumb_segments(),
            vec![BreadcrumbSegment::disabled("全部分类")]
        );

        let code_path = view
            .classification_roots
            .iter()
            .find(|node| node.name == "Code")
            .map(|node| node.path.clone())
            .expect("classification roots should include Code");
        view.apply_location_state(ViewLocation::new(Some(code_path.clone())));

        assert_eq!(
            view.breadcrumb_segments(),
            vec![
                BreadcrumbSegment::root("全部分类"),
                BreadcrumbSegment::new("Code", code_path.clone()),
            ]
        );

        assert!(view.apply_content_view_state(ContentView::Treemap));
        assert_eq!(view.current_path.as_deref(), Some(r"C:\root"));
        assert_eq!(
            view.breadcrumb_segments(),
            vec![BreadcrumbSegment::new("root", r"C:\root")]
        );

        assert!(view.apply_content_view_state(ContentView::ClassificationTreemap));
        assert_eq!(view.current_path.as_deref(), Some(code_path.as_str()));
    }

    #[test]
    fn all_files_scan_result_uses_this_pc_root_and_collapsed_drive_rows() {
        let drive_d = test_dir(
            "D:",
            "D:",
            50,
            vec![test_dir("games", r"D:\games", 50, Vec::new())],
        );
        let mut view = MainView::new();
        view.apply_scan_result(
            ScanTarget::AllFiles,
            vec![
                test_dir(
                    "C:",
                    "C:",
                    100,
                    vec![test_file("pagefile.sys", r"C:\pagefile.sys", 40)],
                ),
                drive_d,
            ],
        );

        assert!(view.apply_content_view_state(ContentView::FileTree));
        let rows = view.visible_file_tree_rows();

        assert_eq!(view.roots.len(), 1);
        assert_eq!(view.roots[0].name, "此电脑");
        assert_eq!(view.roots[0].path, "此电脑");
        assert_eq!(view.roots[0].size, 150);
        assert_eq!(view.current_path.as_deref(), Some("此电脑"));
        assert_eq!(view.current_title(), "此电脑");
        assert_eq!(
            rows.iter()
                .map(|row| (row.name.as_str(), row.depth, row.is_expanded))
                .collect::<Vec<_>>(),
            vec![("C:", 0, false), ("D:", 0, false)]
        );
    }

    #[test]
    fn folder_scan_file_tree_keeps_selected_root_collapsed() {
        let mut view = MainView::new();
        view.apply_scan_result(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            vec![test_dir(
                "root",
                r"C:\root",
                100,
                vec![
                    test_file("movie.mkv", r"C:\root\movie.mkv", 30),
                    test_dir(
                        "docs",
                        r"C:\root\docs",
                        70,
                        vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 40)],
                    ),
                ],
            )],
        );
        view.expanded_node_refs
            .insert(node_ref_for_path(view.roots.as_slice(), r"C:\root\docs"));

        assert!(view.apply_content_view_state(ContentView::FileTree));
        let rows = view.visible_file_tree_rows();

        assert_eq!(view.current_path.as_deref(), Some(r"C:\root"));
        assert_eq!(view.current_dataset.original_count, 2);
        assert_eq!(
            rows.iter()
                .map(|row| (row.name.as_str(), row.depth, row.is_expanded))
                .collect::<Vec<_>>(),
            vec![("root", 0, false)]
        );
        assert_eq!(
            view.file_tree_stats.get(r"C:\root").copied(),
            Some(FileTreeNodeStats {
                items: 3,
                files: 2,
                folders: 1,
            })
        );
    }

    #[test]
    fn file_list_view_flattens_scanned_files_and_folders() {
        let mut view = MainView::new();
        view.apply_scan_result(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            vec![test_dir(
                "root",
                r"C:\root",
                100,
                vec![
                    test_file("movie.mkv", r"C:\root\movie.mkv", 60),
                    test_dir(
                        "docs",
                        r"C:\root\docs",
                        40,
                        vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 40)],
                    ),
                ],
            )],
        );

        assert!(view.apply_content_view_state(ContentView::FileList));
        let rows = view.visible_file_list_rows();

        assert_eq!(view.current_title(), "文件列表");
        assert_eq!(
            view.breadcrumb_segments(),
            vec![BreadcrumbSegment::disabled("文件列表")]
        );
        assert_eq!(
            rows.iter()
                .map(|row| (
                    row.name.as_str(),
                    row.path.as_str(),
                    row.depth,
                    row.has_children
                ))
                .collect::<Vec<_>>(),
            vec![
                ("root", r"C:\root", 0, false),
                ("movie.mkv", r"C:\root\movie.mkv", 0, false),
                ("docs", r"C:\root\docs", 0, false),
                ("notes.txt", r"C:\root\docs\notes.txt", 0, false)
            ]
        );
        assert_eq!(rows.iter().filter(|row| row.is_dir).count(), 2);
        assert_eq!(rows.iter().filter(|row| !row.is_dir).count(), 2);
        assert!(
            view.footer_status_items()
                .contains(&FooterStatusItem::new("项目", "4 个"))
        );
    }

    #[test]
    fn file_list_search_uses_hits_without_ancestor_folders() {
        let mut view = MainView::new();
        view.apply_scan_result(
            ScanTarget::Folder(PathBuf::from(r"C:\root")),
            vec![test_dir(
                "root",
                r"C:\root",
                120,
                vec![
                    test_dir(
                        "bin",
                        r"C:\root\bin",
                        80,
                        vec![test_file("setup.exe", r"C:\root\bin\setup.exe", 80)],
                    ),
                    test_dir(
                        "docs",
                        r"C:\root\docs",
                        40,
                        vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 40)],
                    ),
                ],
            )],
        );
        view.search_filter_enabled = true;
        view.set_search_query_state("ext：exe".to_string());
        view.refresh_search_indexes_now();

        assert!(view.apply_content_view_state(ContentView::FileList));
        let rows = view.visible_file_list_rows();

        assert_eq!(
            rows.iter()
                .map(|row| (row.name.as_str(), row.path.as_str(), row.is_dir))
                .collect::<Vec<_>>(),
            vec![("setup.exe", r"C:\root\bin\setup.exe", false)]
        );
        assert!(
            view.footer_status_items()
                .contains(&FooterStatusItem::new("项目", "1 个"))
        );
    }

    #[ignore]
    #[test]
    fn bench_scan_result_derived_models_synthetic_million_files() {
        let config = BenchConfig::from_env();
        let generation_started = Instant::now();
        let dataset = synthetic_bench_dataset(config.file_count);
        let generation_ms = elapsed_ms(generation_started.elapsed());

        eprintln!(
            "[DiskSight bench] synthetic_generation files={} records={} elapsed_ms={:.3}",
            config.file_count, dataset.expected_records, generation_ms,
        );

        for warmup in 0..config.warmups {
            let timings = run_derived_model_bench_iteration(&dataset);
            eprintln!(
                "[DiskSight bench] derived_models warmup={} input_clone_ms={:.3} scan_result_roots_ms={:.3} rebuild_current_dataset_ms={:.3}",
                warmup + 1,
                timings.input_clone,
                timings.scan_result_roots,
                timings.rebuild_current_dataset,
            );
        }

        let mut samples = DerivedModelBenchSamples::with_capacity(config.runs);
        for _ in 0..config.runs {
            let timings = run_derived_model_bench_iteration(&dataset);
            samples.push(timings);
        }

        samples.print(config.runs);
    }

    #[derive(Debug, Default)]
    struct DerivedModelBenchSamples {
        input_clone: Vec<f64>,
        scan_result_roots: Vec<f64>,
        initial_current_path: Vec<f64>,
        rebuild_current_dataset: Vec<f64>,
        build_classification_index: Vec<f64>,
        export_classification_tree: Vec<f64>,
        classification_tree_to_file_nodes: Vec<f64>,
        build_file_tree_stats: Vec<f64>,
        search_index_build: Vec<f64>,
    }

    impl DerivedModelBenchSamples {
        fn with_capacity(runs: usize) -> Self {
            Self {
                input_clone: Vec::with_capacity(runs),
                scan_result_roots: Vec::with_capacity(runs),
                initial_current_path: Vec::with_capacity(runs),
                rebuild_current_dataset: Vec::with_capacity(runs),
                build_classification_index: Vec::with_capacity(runs),
                export_classification_tree: Vec::with_capacity(runs),
                classification_tree_to_file_nodes: Vec::with_capacity(runs),
                build_file_tree_stats: Vec::with_capacity(runs),
                search_index_build: Vec::with_capacity(runs),
            }
        }

        fn push(&mut self, timings: DerivedModelBenchTimings) {
            self.input_clone.push(timings.input_clone);
            self.scan_result_roots.push(timings.scan_result_roots);
            self.initial_current_path.push(timings.initial_current_path);
            self.rebuild_current_dataset
                .push(timings.rebuild_current_dataset);
            self.build_classification_index
                .push(timings.build_classification_index);
            self.export_classification_tree
                .push(timings.export_classification_tree);
            self.classification_tree_to_file_nodes
                .push(timings.classification_tree_to_file_nodes);
            self.build_file_tree_stats
                .push(timings.build_file_tree_stats);
            self.search_index_build.push(timings.search_index_build);
        }

        fn print(&self, runs: usize) {
            print_bench_stats("input_clone", &self.input_clone, runs);
            print_bench_stats("scan_result_roots", &self.scan_result_roots, runs);
            print_bench_stats("initial_current_path", &self.initial_current_path, runs);
            print_bench_stats(
                "rebuild_current_dataset",
                &self.rebuild_current_dataset,
                runs,
            );
            print_bench_stats(
                "build_classification_index",
                &self.build_classification_index,
                runs,
            );
            print_bench_stats(
                "export_classification_tree",
                &self.export_classification_tree,
                runs,
            );
            print_bench_stats(
                "classification_tree_to_file_nodes",
                &self.classification_tree_to_file_nodes,
                runs,
            );
            print_bench_stats("build_file_tree_stats", &self.build_file_tree_stats, runs);
            print_bench_stats("SearchIndex::build", &self.search_index_build, runs);
        }
    }

    #[derive(Debug, Clone, Copy)]
    struct DerivedModelBenchTimings {
        input_clone: f64,
        scan_result_roots: f64,
        initial_current_path: f64,
        rebuild_current_dataset: f64,
        build_classification_index: f64,
        export_classification_tree: f64,
        classification_tree_to_file_nodes: f64,
        build_file_tree_stats: f64,
        search_index_build: f64,
    }

    fn run_derived_model_bench_iteration(
        dataset: &crate::bench_support::SyntheticBenchDataset,
    ) -> DerivedModelBenchTimings {
        let target = ScanTarget::Folder(PathBuf::from(r"C:\bench"));
        let mut view = MainView::new();

        let started = Instant::now();
        let input = dataset.roots.clone();
        let input_clone = elapsed_ms(started.elapsed());

        let started = Instant::now();
        let roots = scan_result_roots(&target, input);
        let scan_result_roots = elapsed_ms(started.elapsed());

        let started = Instant::now();
        let current_path = view.initial_current_path(&roots);
        let initial_current_path = elapsed_ms(started.elapsed());

        view.scan_target = Some(target);
        view.roots = Arc::new(roots);
        view.filtered_roots = Arc::new(Vec::new());
        view.classification_roots = Arc::new(Vec::new());
        view.classification_roots_ready = false;
        view.classification_roots_preheating = false;
        view.file_tree_stats.clear();
        view.filtered_file_tree_stats.clear();
        view.file_tree_stats_ready = false;
        view.file_tree_stats_pending = false;
        view.search_index = None;
        view.search_index_pending = false;
        view.search_total_matches = 0;
        view.search_visible_matches = 0;
        view.search_truncated = false;
        view.search_error = None;
        view.search_query.clear();
        view.search_filter_enabled = false;
        view.search_results.clear();
        view.search_result_index = None;
        view.scan_state = ScanState::Ready;
        view.file_location = ViewLocation::new(current_path);
        view.classification_location = ViewLocation::new(None);
        view.apply_location_state(view.stored_location_for_view(view.view_mode));

        let started = Instant::now();
        view.rebuild_current_dataset();
        let rebuild_current_dataset = elapsed_ms(started.elapsed());

        let roots = view.roots.as_slice();
        let started = Instant::now();
        let classification_index = build_classification_index(std::hint::black_box(roots));
        let build_classification_index = elapsed_ms(started.elapsed());
        assert_eq!(
            classification_index.tree.file_count,
            dataset.expected_file_count
        );
        assert_eq!(classification_index.tree.value, dataset.expected_total_size);
        assert_eq!(
            classification_index.unknown_extensions.len(),
            dataset.expected_unknown_extensions
        );
        std::hint::black_box(classification_index.tree.file_count);
        std::hint::black_box(classification_index.tree.value);
        std::hint::black_box(classification_index.unknown_extensions.len());

        let started = Instant::now();
        let classification_tree = export_classification_tree(&classification_index);
        let export_classification_tree = elapsed_ms(started.elapsed());
        std::hint::black_box(classification_tree.children.len());

        let started = Instant::now();
        let classification_roots = classification_tree_to_file_nodes(&classification_tree);
        let classification_tree_to_file_nodes = elapsed_ms(started.elapsed());
        std::hint::black_box(classification_roots.len());

        let started = Instant::now();
        let file_tree_stats = build_file_tree_stats(roots);
        let build_file_tree_stats = elapsed_ms(started.elapsed());
        assert!(!file_tree_stats.is_empty());
        std::hint::black_box(file_tree_stats.len());

        let started = Instant::now();
        let search_index = SearchIndex::build(std::hint::black_box(roots));
        let search_index_build = elapsed_ms(started.elapsed());
        let search_output = search_index
            .search("ext:mp4", 1_735_689_600)
            .expect("synthetic dataset should produce searchable records");
        assert!(search_output.total_matches > 0);
        assert!(search_output.total_matches <= dataset.expected_records);
        std::hint::black_box(search_output.total_matches);

        DerivedModelBenchTimings {
            input_clone,
            scan_result_roots,
            initial_current_path,
            rebuild_current_dataset,
            build_classification_index,
            export_classification_tree,
            classification_tree_to_file_nodes,
            build_file_tree_stats,
            search_index_build,
        }
    }

    fn print_bench_stats(name: &str, samples: &[f64], runs: usize) {
        let stats = BenchStats::from_samples(samples);
        eprintln!(
            "[DiskSight bench] derived_models {} stats runs={} min_ms={:.3} max_ms={:.3} avg_ms={:.3} median_ms={:.3}",
            name, runs, stats.min, stats.max, stats.avg, stats.median,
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

    fn search_test_root() -> FileNode {
        test_dir(
            "root",
            r"C:\root",
            30,
            vec![
                test_dir(
                    "docs",
                    r"C:\root\docs",
                    10,
                    vec![test_file("notes.txt", r"C:\root\docs\notes.txt", 10)],
                ),
                test_file("photo.jpg", r"C:\root\photo.jpg", 20),
            ],
        )
    }

    fn test_aggregate_item() -> TreemapItem {
        TreemapItem::aggregate(vec![
            TreemapItem::new("large", "large", 999),
            TreemapItem::new("middle", "middle", 100),
            TreemapItem::new("small", "small", 10),
            TreemapItem::new("tiny", "tiny", 1),
        ])
    }
}
