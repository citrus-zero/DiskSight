use super::system_icon::system_icon_for_row;
use super::{FileTreeColumn, FileTreeRow, FileTreeSort, FileTreeSortDirection};
use crate::MainView;
use crate::treemap::{HoverTooltipSnapshot, ItemKey, format_size, paint_hover_tooltip};
use gpui::{
    AnyElement, AppContext, Context, CursorStyle, Div, DragMoveEvent, InteractiveElement,
    IntoElement, ListHorizontalSizingBehavior, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, Render, Stateful, StatefulInteractiveElement, Styled, UniformListScrollHandle,
    Window, canvas, div, img, prelude::FluentBuilder, px, rgb, size, uniform_list,
};
use gpui_component::scroll::{Scrollbar, ScrollbarShow};
use gpui_component::{ElementExt, Icon, IconName, Sizable};
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

const FILE_TREE_ROW_HEIGHT: f32 = 24.0;
const FILE_TREE_HEADER_HEIGHT: f32 = 26.0;
const FILE_TREE_NAME_COL_WIDTH: f32 = 300.0;
const FILE_TREE_PERCENT_COL_WIDTH: f32 = 94.0;
const FILE_TREE_SIZE_COL_WIDTH: f32 = 102.0;
const FILE_TREE_COUNT_COL_WIDTH: f32 = 62.0;
const FILE_TREE_TIME_COL_WIDTH: f32 = 142.0;
const FILE_LIST_PATH_COL_WIDTH: f32 = 420.0;
const FILE_TREE_INDENT_WIDTH: f32 = 16.0;
const FILE_TREE_RESIZE_HANDLE_WIDTH: f32 = 6.0;
const FILE_TREE_SCROLLBAR_WIDTH: f32 = 16.0;
const FILE_TREE_NAME_MIN_COL_WIDTH: f32 = 170.0;
const FILE_TREE_PERCENT_MIN_COL_WIDTH: f32 = 78.0;
const FILE_TREE_SIZE_MIN_COL_WIDTH: f32 = 82.0;
const FILE_TREE_COUNT_MIN_COL_WIDTH: f32 = 52.0;
const FILE_TREE_TIME_MIN_COL_WIDTH: f32 = 118.0;
const FILE_TREE_WIDTH_CHANGE_EPSILON: f32 = 0.5;
const FILE_TREE_PERCENT_DEPTH_COLORS: [u32; 8] = [
    0x3b82f6, 0x10b981, 0xf59e0b, 0x8b5cf6, 0xef4444, 0x14b8a6, 0x6366f1, 0xec4899,
];

impl FileTreeColumn {
    fn index(self) -> usize {
        match self {
            Self::Name => 0,
            Self::Percent => 1,
            Self::Size => 2,
            Self::Items => 3,
            Self::Files => 4,
            Self::Folders => 5,
            Self::Modified => 6,
            Self::Created => 7,
            Self::Accessed => 8,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Name => "名称",
            Self::Percent => "占比",
            Self::Size => "大小",
            Self::Items => "项目",
            Self::Files => "文件",
            Self::Folders => "文件夹",
            Self::Modified => "修改时间",
            Self::Created => "创建时间",
            Self::Accessed => "访问时间",
        }
    }

    fn min_width(self) -> f32 {
        match self {
            Self::Name => FILE_TREE_NAME_MIN_COL_WIDTH,
            Self::Percent => FILE_TREE_PERCENT_MIN_COL_WIDTH,
            Self::Size => FILE_TREE_SIZE_MIN_COL_WIDTH,
            Self::Items | Self::Files | Self::Folders => FILE_TREE_COUNT_MIN_COL_WIDTH,
            Self::Modified | Self::Created | Self::Accessed => FILE_TREE_TIME_MIN_COL_WIDTH,
        }
    }

    fn max_width(self) -> f32 {
        match self {
            Self::Name => 1600.0,
            Self::Percent => 180.0,
            Self::Size => 220.0,
            Self::Items | Self::Files | Self::Folders => 180.0,
            Self::Modified | Self::Created | Self::Accessed => 360.0,
        }
    }

    fn preferred_width(self) -> f32 {
        match self {
            Self::Name => FILE_TREE_NAME_COL_WIDTH,
            Self::Percent => FILE_TREE_PERCENT_COL_WIDTH,
            Self::Size => FILE_TREE_SIZE_COL_WIDTH,
            Self::Items | Self::Files | Self::Folders => FILE_TREE_COUNT_COL_WIDTH,
            Self::Modified | Self::Created | Self::Accessed => FILE_TREE_TIME_COL_WIDTH,
        }
    }
}

const FILE_TREE_COLUMNS: [FileTreeColumn; 9] = [
    FileTreeColumn::Name,
    FileTreeColumn::Percent,
    FileTreeColumn::Size,
    FileTreeColumn::Items,
    FileTreeColumn::Files,
    FileTreeColumn::Folders,
    FileTreeColumn::Modified,
    FileTreeColumn::Created,
    FileTreeColumn::Accessed,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FileTreeColumnWidths {
    name: f32,
    percent: f32,
    size: f32,
    items: f32,
    files: f32,
    folders: f32,
    modified: f32,
    created: f32,
    accessed: f32,
}

impl Default for FileTreeColumnWidths {
    fn default() -> Self {
        Self {
            name: FILE_TREE_NAME_COL_WIDTH,
            percent: FILE_TREE_PERCENT_COL_WIDTH,
            size: FILE_TREE_SIZE_COL_WIDTH,
            items: FILE_TREE_COUNT_COL_WIDTH,
            files: FILE_TREE_COUNT_COL_WIDTH,
            folders: FILE_TREE_COUNT_COL_WIDTH,
            modified: FILE_TREE_TIME_COL_WIDTH,
            created: FILE_TREE_TIME_COL_WIDTH,
            accessed: FILE_TREE_TIME_COL_WIDTH,
        }
    }
}

impl FileTreeColumnWidths {
    pub(crate) fn width(self, column: FileTreeColumn) -> f32 {
        match column {
            FileTreeColumn::Name => self.name,
            FileTreeColumn::Percent => self.percent,
            FileTreeColumn::Size => self.size,
            FileTreeColumn::Items => self.items,
            FileTreeColumn::Files => self.files,
            FileTreeColumn::Folders => self.folders,
            FileTreeColumn::Modified => self.modified,
            FileTreeColumn::Created => self.created,
            FileTreeColumn::Accessed => self.accessed,
        }
    }

    pub(crate) fn resize(&mut self, column: FileTreeColumn, width: f32) -> bool {
        let clamped_width = width.clamp(column.min_width(), column.max_width());
        let target = self.width_mut(column);

        if (*target - clamped_width).abs() < f32::EPSILON {
            return false;
        }

        *target = clamped_width;
        true
    }

    pub(crate) fn fit_to_available_width(&mut self, available_width: f32) -> bool {
        if available_width <= 0.0 {
            return false;
        }

        let target_width = available_width.max(file_tree_min_total_width());
        let extra_width = target_width - file_tree_min_total_width();
        let preferred_extra = file_tree_preferred_extra_width();
        let mut next = *self;
        let mut assigned_width = 0.0;

        for (index, column) in FILE_TREE_COLUMNS.iter().enumerate() {
            let mut width = column.min_width();
            if preferred_extra > 0.0 {
                width += extra_width * ((column.preferred_width() - column.min_width()).max(0.0))
                    / preferred_extra;
            }

            if index + 1 == FILE_TREE_COLUMNS.len() {
                width = (target_width - assigned_width).max(column.min_width());
            }

            *next.width_mut(*column) = width;
            assigned_width += width;
        }

        if (self.total_width() - next.total_width()).abs() < FILE_TREE_WIDTH_CHANGE_EPSILON {
            return false;
        }

        *self = next;
        true
    }

    fn total_width(self) -> f32 {
        FILE_TREE_COLUMNS
            .iter()
            .map(|column| self.width(*column))
            .sum()
    }

    fn width_mut(&mut self, column: FileTreeColumn) -> &mut f32 {
        match column {
            FileTreeColumn::Name => &mut self.name,
            FileTreeColumn::Percent => &mut self.percent,
            FileTreeColumn::Size => &mut self.size,
            FileTreeColumn::Items => &mut self.items,
            FileTreeColumn::Files => &mut self.files,
            FileTreeColumn::Folders => &mut self.folders,
            FileTreeColumn::Modified => &mut self.modified,
            FileTreeColumn::Created => &mut self.created,
            FileTreeColumn::Accessed => &mut self.accessed,
        }
    }
}

fn file_tree_min_total_width() -> f32 {
    FILE_TREE_COLUMNS
        .iter()
        .map(|column| column.min_width())
        .sum()
}

fn file_tree_preferred_extra_width() -> f32 {
    FILE_TREE_COLUMNS
        .iter()
        .map(|column| (column.preferred_width() - column.min_width()).max(0.0))
        .sum()
}

#[derive(Debug, Clone, Copy)]
struct FileTreeColumnResizeDrag {
    column: FileTreeColumn,
}

struct FileTreeColumnResizePreview;

impl Render for FileTreeColumnResizePreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileTreeRowMouseAction {
    SelectOnly,
    ToggleExpansion,
    OpenDirectory,
    None,
}

pub(crate) fn render_file_tree_view(
    rows: Arc<Vec<FileTreeRow>>,
    scroll_handle: UniformListScrollHandle,
    column_widths: FileTreeColumnWidths,
    sort: FileTreeSort,
    selected_key: Option<ItemKey>,
    hover_tooltip: Option<HoverTooltipSnapshot>,
    show_path_column: bool,
    empty_message: &'static str,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    if rows.is_empty() {
        return empty_file_tree_state(empty_message);
    }

    let row_count = rows.len();
    let rows_for_list = Arc::clone(&rows);
    let selected_key_for_list = selected_key;
    let table_width = file_tree_table_width(column_widths, show_path_column);
    let scroll_content_size = file_tree_scroll_content_size(row_count, table_width);
    let horizontal_offset = scroll_handle.0.borrow().base_handle.offset().x;
    let view = cx.entity();

    div()
        .id("main-content")
        .flex()
        .flex_col()
        .size_full()
        .min_h_0()
        .p(px(8.0))
        .bg(rgb(0xffffff))
        .text_color(rgb(0x1f2937))
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .border(px(1.0))
                .border_color(rgb(0xd6dbe3))
                .on_prepaint(move |bounds, _, cx| {
                    let available_width = bounds.size.width.as_f32()
                        - 2.0
                        - file_list_path_column_width(show_path_column);
                    view.update(cx, |this, cx| {
                        this.initialize_file_tree_column_widths(available_width, cx)
                    })
                })
                .child(
                    div()
                        .ml(horizontal_offset)
                        .w(px(table_width))
                        .child(file_tree_header(column_widths, sort, show_path_column, cx)),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .border_l(px(1.0))
                .border_r(px(1.0))
                .border_b(px(1.0))
                .border_color(rgb(0xd6dbe3))
                .child(
                    uniform_list(
                        "file-tree-rows",
                        row_count,
                        cx.processor(move |_, range: Range<usize>, _, cx| {
                            render_file_tree_range(
                                rows_for_list.as_slice(),
                                range,
                                column_widths,
                                selected_key_for_list.as_ref(),
                                show_path_column,
                                cx,
                            )
                        }),
                    )
                    .size_full()
                    .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                    .track_scroll(&scroll_handle),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .w(px(FILE_TREE_SCROLLBAR_WIDTH))
                        .child(
                            Scrollbar::vertical(&scroll_handle)
                                .id("file-tree-vertical-scrollbar")
                                .scroll_size(scroll_content_size)
                                .scrollbar_show(ScrollbarShow::Always),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(FILE_TREE_SCROLLBAR_WIDTH))
                        .child(
                            Scrollbar::horizontal(&scroll_handle)
                                .id("file-tree-horizontal-scrollbar")
                                .scroll_size(scroll_content_size)
                                .scrollbar_show(ScrollbarShow::Always),
                        ),
                )
                .when_some(hover_tooltip, |this, tooltip| {
                    this.child(file_tree_hover_tooltip_layer(tooltip))
                }),
        )
}

pub(crate) fn file_tree_row_mouse_action(
    row: &FileTreeRow,
    event: &MouseDownEvent,
    selected_key: Option<&ItemKey>,
) -> FileTreeRowMouseAction {
    if event.button != MouseButton::Left {
        return FileTreeRowMouseAction::None;
    }

    let row_key = item_key_for_row(row);
    let is_selected = selected_key == Some(&row_key);

    if event.click_count >= 2 && row.is_dir {
        return if is_selected {
            FileTreeRowMouseAction::OpenDirectory
        } else {
            FileTreeRowMouseAction::SelectOnly
        };
    }

    if event.click_count == 1 && row.has_children {
        return if is_selected {
            FileTreeRowMouseAction::ToggleExpansion
        } else {
            FileTreeRowMouseAction::SelectOnly
        };
    }

    if event.click_count == 1 {
        return FileTreeRowMouseAction::SelectOnly;
    }

    FileTreeRowMouseAction::None
}

fn empty_file_tree_state(message: impl Into<String>) -> Stateful<Div> {
    div()
        .id("main-content")
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .text_color(rgb(0x666666))
        .text_size(px(14.0))
        .child(message.into())
}

fn file_tree_scroll_content_size(row_count: usize, table_width: f32) -> gpui::Size<gpui::Pixels> {
    size(px(table_width), px(row_count as f32 * FILE_TREE_ROW_HEIGHT))
}

fn render_file_tree_range(
    rows: &[FileTreeRow],
    range: Range<usize>,
    column_widths: FileTreeColumnWidths,
    selected_key: Option<&ItemKey>,
    show_path_column: bool,
    cx: &mut Context<MainView>,
) -> Vec<Stateful<Div>> {
    range
        .filter_map(|index| {
            rows.get(index).cloned().map(|row| {
                let row_key = item_key_for_row(&row);
                let is_selected = selected_key == Some(&row_key);
                file_tree_row(index, row, column_widths, is_selected, show_path_column, cx)
            })
        })
        .collect()
}

fn item_key_for_row(row: &FileTreeRow) -> ItemKey {
    row.node_ref
        .map(ItemKey::Real)
        .unwrap_or_else(|| ItemKey::Virtual(row.path.clone()))
}

fn file_tree_header(
    column_widths: FileTreeColumnWidths,
    sort: FileTreeSort,
    show_path_column: bool,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    let mut cells = Vec::with_capacity(FILE_TREE_COLUMNS.len() + usize::from(show_path_column));
    for column in FILE_TREE_COLUMNS {
        cells.push(file_tree_header_cell(column, column_widths, sort, cx).into_any_element());
        if column == FileTreeColumn::Name && show_path_column {
            cells.push(file_tree_path_header_cell().into_any_element());
        }
    }

    div()
        .id("file-tree-header")
        .flex()
        .w(px(file_tree_table_width(column_widths, show_path_column)))
        .h(px(FILE_TREE_HEADER_HEIGHT))
        .items_center()
        .bg(rgb(0xf1f3f6))
        .text_size(px(12.0))
        .text_color(rgb(0x4b5563))
        .children(cells)
}

fn file_tree_path_header_cell() -> Stateful<Div> {
    div()
        .id("file-list-path-header-cell")
        .w(px(FILE_LIST_PATH_COL_WIDTH))
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .border_l(px(1.0))
        .border_color(rgb(0xd6dbe3))
        .px(px(8.0))
        .whitespace_nowrap()
        .child(div().flex_1().truncate().text_left().child("路径"))
}

fn file_tree_header_cell(
    column: FileTreeColumn,
    column_widths: FileTreeColumnWidths,
    sort: FileTreeSort,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    div()
        .id(("file-tree-header-cell", column.index()))
        .relative()
        .w(px(column_widths.width(column)))
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .justify_between()
        .pl(px(8.0))
        .pr(px(FILE_TREE_RESIZE_HANDLE_WIDTH + 4.0))
        .when(column != FileTreeColumn::Name, |this| {
            this.border_l(px(1.0))
        })
        .border_color(rgb(0xd6dbe3))
        .whitespace_nowrap()
        .child(
            div()
                .flex_1()
                .truncate()
                .map(|this| {
                    if column == FileTreeColumn::Name {
                        this.text_left()
                    } else {
                        this.text_right()
                    }
                })
                .child(column.label()),
        )
        .child(file_tree_sort_button(column, sort, cx))
        .child(file_tree_resize_handle(column, cx))
}

fn file_tree_sort_button(
    column: FileTreeColumn,
    sort: FileTreeSort,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    let is_active = sort.column == column;
    let icon = if is_active {
        match sort.direction {
            FileTreeSortDirection::Ascending => IconName::SortAscending,
            FileTreeSortDirection::Descending => IconName::SortDescending,
        }
    } else {
        IconName::ChevronsUpDown
    };
    let icon_color = if is_active {
        rgb(0x1d4ed8)
    } else {
        rgb(0x6b7280)
    };

    div()
        .id(("file-tree-sort", column.index()))
        .flex_none()
        .size(px(18.0))
        .ml(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.0))
        .cursor(CursorStyle::PointingHand)
        .opacity(if is_active { 1.0 } else { 0.55 })
        .hover(|style| style.bg(rgb(0xdde7f5)).opacity(1.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.set_file_tree_sort(column, cx);
            }),
        )
        .child(Icon::new(icon).xsmall().text_color(icon_color))
}

fn file_tree_row(
    index: usize,
    row: FileTreeRow,
    column_widths: FileTreeColumnWidths,
    is_selected: bool,
    show_path_column: bool,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    let row_for_click = row.clone();
    let row_for_context_menu = row.clone();
    let row_for_hover = row.clone();
    let row_hover_path = row.path.clone();
    let row_bg = if is_selected {
        rgb(0xdbeafe)
    } else if index % 2 == 0 {
        rgb(0xffffff)
    } else {
        rgb(0xf8fafc)
    };
    let text_color = if row.is_metadata {
        rgb(0x6b7280)
    } else {
        rgb(0x1f2937)
    };
    div()
        .id(("file-tree-row", index))
        .flex()
        .w(px(file_tree_table_width(column_widths, show_path_column)))
        .flex_none()
        .h(px(FILE_TREE_ROW_HEIGHT))
        .items_center()
        .bg(row_bg)
        .text_size(px(12.0))
        .text_color(text_color)
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgb(0xeaf2ff)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                this.handle_file_tree_row_mouse_down(&row_for_click, event, cx)
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                this.open_file_tree_row_context_menu(&row_for_context_menu, event.position, cx);
            }),
        )
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            this.update_file_tree_row_hover(&row_for_hover, event.position, cx)
        }))
        .on_hover(cx.listener(move |this, hovering: &bool, _, cx| {
            if !*hovering {
                this.clear_file_tree_row_hover(&row_hover_path, cx);
            }
        }))
        .child(file_tree_name_cell(
            &row,
            column_widths.width(FileTreeColumn::Name),
        ))
        .when(show_path_column, |this| {
            this.child(file_tree_path_cell(row.path.clone()))
        })
        .child(file_tree_percent_cell(
            row.percent_of_parent,
            row.depth,
            column_widths.width(FileTreeColumn::Percent),
        ))
        .child(file_tree_value_cell(
            format_size(row.size),
            column_widths.width(FileTreeColumn::Size),
        ))
        .child(file_tree_value_cell(
            format_count(row.items),
            column_widths.width(FileTreeColumn::Items),
        ))
        .child(file_tree_value_cell(
            format_count(row.files),
            column_widths.width(FileTreeColumn::Files),
        ))
        .child(file_tree_value_cell(
            format_count(row.folders),
            column_widths.width(FileTreeColumn::Folders),
        ))
        .child(file_tree_value_cell(
            format_timestamp_compact(row.modified_time),
            column_widths.width(FileTreeColumn::Modified),
        ))
        .child(file_tree_value_cell(
            format_timestamp_compact(row.created_time),
            column_widths.width(FileTreeColumn::Created),
        ))
        .child(file_tree_value_cell(
            format_timestamp_compact(row.accessed_time),
            column_widths.width(FileTreeColumn::Accessed),
        ))
}

fn file_tree_table_width(column_widths: FileTreeColumnWidths, show_path_column: bool) -> f32 {
    column_widths.total_width() + file_list_path_column_width(show_path_column)
}

fn file_list_path_column_width(show_path_column: bool) -> f32 {
    if show_path_column {
        FILE_LIST_PATH_COL_WIDTH
    } else {
        0.0
    }
}

fn file_tree_hover_tooltip_layer(tooltip: HoverTooltipSnapshot) -> Div {
    div()
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .left_0()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    paint_hover_tooltip(&tooltip, bounds, Instant::now(), window, cx);
                },
            )
            .size_full(),
        )
}

fn file_tree_resize_handle(column: FileTreeColumn, cx: &mut Context<MainView>) -> Stateful<Div> {
    div()
        .id(("file-tree-column-resize", column.index()))
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .w(px(FILE_TREE_RESIZE_HANDLE_WIDTH))
        .cursor(CursorStyle::ResizeColumn)
        .hover(|style| style.bg(rgb(0xb8c7da)))
        .on_drag_move(cx.listener(
            move |this, event: &DragMoveEvent<FileTreeColumnResizeDrag>, _, cx| {
                let drag = event.drag(cx);
                if drag.column != column {
                    return;
                }

                let current_width = this.file_tree_column_widths.width(column);
                let delta = event.event.position.x - event.bounds.right();
                this.resize_file_tree_column(column, (px(current_width) + delta).as_f32(), cx);
            },
        ))
        .on_drag(FileTreeColumnResizeDrag { column }, |drag, _, _, cx| {
            let _ = drag;
            cx.stop_propagation();
            cx.new(|_| FileTreeColumnResizePreview)
        })
}

fn file_tree_name_cell(row: &FileTreeRow, width: f32) -> Div {
    let indent = row.depth as f32 * FILE_TREE_INDENT_WIDTH + 6.0;
    let chevron = if row.has_children {
        Icon::new(if row.is_expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
        .xsmall()
        .text_color(rgb(0x4b5563))
    } else {
        Icon::empty().xsmall()
    };
    div()
        .flex()
        .items_center()
        .w(px(width))
        .flex_none()
        .h_full()
        .pl(px(indent))
        .pr(px(8.0))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.0))
                .flex_none()
                .child(chevron),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.0))
                .ml(px(2.0))
                .flex_none()
                .child(file_tree_type_icon(row)),
        )
        .child(
            div()
                .ml(px(6.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .truncate()
                .child(row.name.clone()),
        )
}

fn file_tree_type_icon(row: &FileTreeRow) -> AnyElement {
    if let Some(icon) = system_icon_for_row(row) {
        img(icon).size(px(16.0)).into_any_element()
    } else {
        let type_icon = if row.is_dir {
            if row.is_expanded {
                IconName::FolderOpen
            } else {
                IconName::FolderClosed
            }
        } else {
            IconName::File
        };
        let icon_color = if row.is_dir {
            rgb(0xc28b17)
        } else {
            rgb(0x64748b)
        };

        Icon::new(type_icon)
            .small()
            .text_color(icon_color)
            .into_any_element()
    }
}

fn file_tree_percent_cell(percent: f64, depth: usize, width: f32) -> Div {
    let track_width = (width - 68.0).clamp(28.0, 86.0);
    let fill_width = (percent.clamp(0.0, 100.0) as f32 / 100.0) * track_width;
    let fill_color = file_tree_percent_fill_color(depth);

    div()
        .w(px(width))
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(6.0))
        .px(px(7.0))
        .border_l(px(1.0))
        .border_color(rgb(0xe5e7eb))
        .child(
            div()
                .w(px(42.0))
                .text_right()
                .whitespace_nowrap()
                .child(format_percent(percent)),
        )
        .child(
            div()
                .w(px(track_width))
                .h(px(7.0))
                .bg(rgb(0xe5e7eb))
                .child(div().h_full().w(px(fill_width)).bg(rgb(fill_color))),
        )
}

fn file_tree_percent_fill_color(depth: usize) -> u32 {
    FILE_TREE_PERCENT_DEPTH_COLORS[depth % FILE_TREE_PERCENT_DEPTH_COLORS.len()]
}

fn file_tree_value_cell(value: String, width: f32) -> Div {
    div()
        .w(px(width))
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .justify_end()
        .px(px(8.0))
        .border_l(px(1.0))
        .border_color(rgb(0xe5e7eb))
        .whitespace_nowrap()
        .child(value)
}

fn file_tree_path_cell(path: String) -> Div {
    div()
        .w(px(FILE_LIST_PATH_COL_WIDTH))
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .px(px(8.0))
        .border_l(px(1.0))
        .border_color(rgb(0xe5e7eb))
        .overflow_hidden()
        .text_color(rgb(0x475467))
        .child(
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .truncate()
                .child(path),
        )
}

fn format_percent(percent: f64) -> String {
    format!("{:.1}%", percent)
}

fn format_count(count: usize) -> String {
    let mut reversed = String::new();
    for (index, ch) in count.to_string().chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            reversed.push(',');
        }
        reversed.push(ch);
    }
    reversed.chars().rev().collect()
}

fn format_timestamp_compact(timestamp: u32) -> String {
    if timestamp == 0 {
        return "-".to_string();
    }

    use chrono::{DateTime, Datelike, Local, Timelike, Utc};

    DateTime::<Utc>::from_timestamp(timestamp as i64, 0)
        .map(|dt| dt.with_timezone(&Local))
        .map(|dt| {
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                dt.year(),
                dt.month(),
                dt.day(),
                dt.hour(),
                dt.minute()
            )
        })
        .unwrap_or_else(|| "-".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_tree_row_mouse_action_matches_treemap_selection_rhythm() {
        let mut event = MouseDownEvent {
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        };
        let folder = test_file_tree_row(true, true);

        assert_eq!(
            file_tree_row_mouse_action(&folder, &event, None),
            FileTreeRowMouseAction::SelectOnly
        );
        assert_eq!(
            file_tree_row_mouse_action(&folder, &event, Some(&item_key_for_row(&folder))),
            FileTreeRowMouseAction::ToggleExpansion
        );

        event.click_count = 2;
        assert_eq!(
            file_tree_row_mouse_action(&folder, &event, None),
            FileTreeRowMouseAction::SelectOnly
        );
        assert_eq!(
            file_tree_row_mouse_action(&folder, &event, Some(&item_key_for_row(&folder))),
            FileTreeRowMouseAction::OpenDirectory
        );

        let empty_folder = test_file_tree_row(true, false);
        assert_eq!(
            file_tree_row_mouse_action(&empty_folder, &event, None),
            FileTreeRowMouseAction::SelectOnly
        );
        assert_eq!(
            file_tree_row_mouse_action(
                &empty_folder,
                &event,
                Some(&item_key_for_row(&empty_folder))
            ),
            FileTreeRowMouseAction::OpenDirectory
        );

        event.click_count = 1;
        let file = test_file_tree_row(false, false);
        assert_eq!(
            file_tree_row_mouse_action(&file, &event, None),
            FileTreeRowMouseAction::SelectOnly
        );

        event.button = MouseButton::Right;
        assert_eq!(
            file_tree_row_mouse_action(&folder, &event, Some(&item_key_for_row(&folder))),
            FileTreeRowMouseAction::None
        );
    }

    #[test]
    fn file_tree_column_widths_resize_with_bounds_and_total_width() {
        let mut widths = FileTreeColumnWidths::default();
        let original_total_width = widths.total_width();

        assert_eq!(widths.width(FileTreeColumn::Name), FILE_TREE_NAME_COL_WIDTH);
        assert_eq!(widths.width(FileTreeColumn::Size), FILE_TREE_SIZE_COL_WIDTH);
        assert_eq!(
            widths.width(FileTreeColumn::Modified),
            FILE_TREE_TIME_COL_WIDTH
        );

        assert!(widths.resize(FileTreeColumn::Size, 40.0));
        assert_eq!(
            widths.width(FileTreeColumn::Size),
            FileTreeColumn::Size.min_width()
        );
        assert!(widths.total_width() < original_total_width);

        assert!(widths.resize(FileTreeColumn::Name, 520.0));
        assert_eq!(widths.width(FileTreeColumn::Name), 520.0);
        assert_eq!(
            widths.total_width(),
            FILE_TREE_PERCENT_COL_WIDTH
                + FileTreeColumn::Size.min_width()
                + FILE_TREE_COUNT_COL_WIDTH * 3.0
                + FILE_TREE_TIME_COL_WIDTH * 3.0
                + 520.0
        );
    }

    #[test]
    fn file_tree_column_widths_fit_to_available_width_with_proportions() {
        let mut widths = FileTreeColumnWidths::default();

        assert!(widths.fit_to_available_width(1400.0));

        assert!((widths.total_width() - 1400.0).abs() < FILE_TREE_WIDTH_CHANGE_EPSILON);
        assert!(widths.width(FileTreeColumn::Name) > FILE_TREE_NAME_COL_WIDTH);
        assert!(widths.width(FileTreeColumn::Modified) > FILE_TREE_TIME_COL_WIDTH);
    }

    #[test]
    fn file_tree_column_widths_use_minimum_width_when_view_is_too_narrow() {
        let mut widths = FileTreeColumnWidths::default();

        assert!(widths.fit_to_available_width(300.0));

        assert!(
            (widths.total_width() - file_tree_min_total_width()).abs()
                < FILE_TREE_WIDTH_CHANGE_EPSILON
        );
        for column in FILE_TREE_COLUMNS {
            assert_eq!(widths.width(column), column.min_width());
        }
    }

    #[test]
    fn file_tree_scroll_content_size_uses_rows_for_vertical_scrollbar() {
        let content_size = file_tree_scroll_content_size(25, 720.0);

        assert_eq!(content_size.width, px(720.0));
        assert_eq!(content_size.height, px(FILE_TREE_ROW_HEIGHT * 25.0));
    }

    #[test]
    fn percent_fill_color_varies_by_depth_and_cycles() {
        assert_ne!(
            file_tree_percent_fill_color(0),
            file_tree_percent_fill_color(1)
        );
        assert_ne!(
            file_tree_percent_fill_color(1),
            file_tree_percent_fill_color(2)
        );
        assert_eq!(
            file_tree_percent_fill_color(FILE_TREE_PERCENT_DEPTH_COLORS.len()),
            file_tree_percent_fill_color(0)
        );
    }

    fn test_file_tree_row(is_dir: bool, has_children: bool) -> FileTreeRow {
        FileTreeRow {
            node_ref: None,
            name: "docs".to_string(),
            path: r"C:\root\docs".to_string(),
            size: 100,
            modified_time: 1_700_000_000,
            created_time: 1_690_000_000,
            accessed_time: 1_710_000_000,
            percent_of_parent: 1.0,
            items: 1,
            files: 1,
            folders: if has_children { 1 } else { 0 },
            depth: 0,
            is_dir,
            is_metadata: false,
            safety_class: crate::file_safety::SafetyClass::Normal,
            operation_policy: crate::file_safety::policy_for(
                crate::file_safety::SafetyClass::Normal,
            ),
            has_children,
            is_expanded: false,
        }
    }
}
