use crate::components::main_view::{FooterStatusItem, MainView};
use crate::utils::breadcrumb_util::{BreadcrumbSegment, BreadcrumbSegmentKind};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px, rgb,
};
use gpui_component::{
    Icon, IconName, Sizable,
    input::{Input, InputState},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchToolbarState {
    pub(crate) query_active: bool,
    pub(crate) index_pending: bool,
    pub(crate) refresh_pending: bool,
    pub(crate) filter_enabled: bool,
    pub(crate) filter_active: bool,
    pub(crate) result_count: usize,
    pub(crate) visible_count: usize,
    pub(crate) active_match_number: Option<usize>,
    pub(crate) truncated: bool,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchToolbarCommand {
    ToggleFilter,
    Previous,
    Next,
    Locate,
}

pub(super) fn tool_bar(
    cx: &mut Context<MainView>,
    breadcrumb_segments: Vec<BreadcrumbSegment>,
    search_input: Entity<InputState>,
    search_state: SearchToolbarState,
) -> impl IntoElement {
    div()
        .id("tool-bar")
        .flex()
        .flex_row()
        .w_full()
        .h(px(40.0))
        .items_center()
        .px(px(4.0))
        .gap_1()
        .child(breadcrumb_nav(breadcrumb_segments, cx))
        .child(search_controls(search_input, search_state, cx))
}

fn breadcrumb_nav(segments: Vec<BreadcrumbSegment>, cx: &mut Context<MainView>) -> Stateful<Div> {
    let entity = cx.entity().downgrade();
    let last_index = segments.len().saturating_sub(1);
    let mut items =
        Vec::<gpui::AnyElement>::with_capacity(segments.len().saturating_mul(2).saturating_sub(1));

    for (index, segment) in segments.into_iter().enumerate() {
        if index > 0 {
            items.push(
                div()
                    .id(("breadcrumb-separator", index))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_none()
                    .size(px(16.0))
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .size(px(13.0))
                            .text_color(rgb(0x98a2b3)),
                    )
                    .into_any_element(),
            );
        }

        let disabled = segment.target.is_none() || index == last_index;
        let kind = segment.kind;
        let target = segment.target;
        let text_color = if kind == BreadcrumbSegmentKind::Aggregate {
            rgb(0x344054)
        } else if index == last_index {
            rgb(0x1f2937)
        } else if disabled {
            rgb(0x667085)
        } else {
            rgb(0x475467)
        };

        let item = div()
            .id(("breadcrumb-item", index))
            .flex()
            .items_center()
            .h(px(24.0))
            .max_w(px(180.0))
            .px(px(6.0))
            .rounded(px(4.0))
            .text_size(px(13.0))
            .text_color(text_color)
            .truncate()
            .when(kind == BreadcrumbSegmentKind::Aggregate, |this| {
                this.py(px(1.0))
                    .border_1()
                    .border_color(rgb(0xd0d5dd))
                    .bg(rgb(0xf2f4f7))
            })
            .child(segment.label);

        let item = match (disabled, target) {
            (false, Some(target)) => {
                let entity = entity.clone();
                item.cursor_pointer()
                    .hover(move |style| {
                        let style = style.bg(rgb(0xeaf2ff)).text_color(rgb(0x1d4ed8));
                        if kind == BreadcrumbSegmentKind::Aggregate {
                            style.border_color(rgb(0xb6c5dc))
                        } else {
                            style
                        }
                    })
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(move |_, _, cx| {
                        let target = target.clone();
                        entity
                            .update(cx, |this, cx| {
                                this.navigate_to_breadcrumb_target(target, cx)
                            })
                            .ok();
                    })
            }
            _ => item,
        };

        items.push(item.into_any_element());
    }

    div()
        .id("breadcrumb-nav")
        .flex()
        .flex_1()
        .h_full()
        .items_center()
        .overflow_hidden()
        .child(
            div()
                .id("breadcrumb-list")
                .flex()
                .items_center()
                .gap(px(2.0))
                .min_w(px(0.0))
                .overflow_hidden()
                .children(items),
        )
}

fn search_controls(
    search_input: Entity<InputState>,
    state: SearchToolbarState,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    let has_results = state.result_count > 0;
    let status = search_status_text(&state);

    div()
        .id("search-controls")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .id("search-input-wrap")
                .w(px(268.0))
                .h(px(30.0))
                .child(
                    Input::new(&search_input)
                        .cleanable(true)
                        .prefix(
                            Icon::new(IconName::Search)
                                .xsmall()
                                .text_color(rgb(0x667085)),
                        )
                        .w_full()
                        .h_full(),
                ),
        )
        .child(
            div()
                .id("search-status")
                .flex()
                .items_center()
                .justify_center()
                .min_w(px(54.0))
                .h(px(24.0))
                .px(px(6.0))
                .rounded(px(4.0))
                .bg(if state.filter_active {
                    rgb(0xe8f2ff)
                } else {
                    rgb(0xf2f4f7)
                })
                .text_size(px(12.0))
                .text_color(if state.query_active && state.result_count == 0 {
                    rgb(0xb42318)
                } else if state.filter_active {
                    rgb(0x1d4ed8)
                } else {
                    rgb(0x475467)
                })
                .child(status),
        )
        .child(search_toolbar_button(
            "search-filter",
            "icons/settings-2.svg",
            "过滤",
            true,
            state.filter_enabled,
            SearchToolbarCommand::ToggleFilter,
            cx,
        ))
        .child(search_toolbar_button(
            "search-prev",
            "icons/chevron-left.svg",
            "上一项",
            has_results,
            false,
            SearchToolbarCommand::Previous,
            cx,
        ))
        .child(search_toolbar_button(
            "search-next",
            "icons/chevron-right.svg",
            "下一项",
            has_results,
            false,
            SearchToolbarCommand::Next,
            cx,
        ))
        .child(search_toolbar_button(
            "search-locate",
            "icons/map.svg",
            "定位",
            has_results,
            false,
            SearchToolbarCommand::Locate,
            cx,
        ))
}

fn search_status_text(state: &SearchToolbarState) -> String {
    if !state.query_active {
        return "搜索".to_string();
    }
    if state.error.is_some() {
        return "语法错误".to_string();
    }
    if state.index_pending {
        return "索引中".to_string();
    }
    if state.refresh_pending {
        return "搜索中".to_string();
    }
    if state.result_count == 0 {
        return "0 项".to_string();
    }

    match state.active_match_number {
        Some(index) if state.truncated => format!("{index}/{}+", state.visible_count),
        Some(index) => format!("{index}/{}", state.result_count),
        None if state.truncated => format!("{}/{} 项", state.visible_count, state.result_count),
        None => format!("{} 项", state.result_count),
    }
}

fn search_toolbar_button(
    id: &'static str,
    icon_path: &'static str,
    label: &'static str,
    enabled: bool,
    selected: bool,
    command: SearchToolbarCommand,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .h(px(28.0))
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(if selected {
            rgb(0x9bb8e8)
        } else {
            rgb(0xd6dbe3)
        })
        .bg(if selected {
            rgb(0xeaf2ff)
        } else {
            rgb(0xffffff)
        })
        .px(px(7.0))
        .text_size(px(12.0))
        .text_color(if selected {
            rgb(0x1d4ed8)
        } else {
            rgb(0x344054)
        })
        .child(
            Icon::empty()
                .path(icon_path)
                .xsmall()
                .text_color(if selected {
                    rgb(0x1d4ed8)
                } else {
                    rgb(0x667085)
                }),
        )
        .child(label)
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(rgb(0xedf4ff)).border_color(rgb(0xbdd0ee)))
                .on_click(cx.listener(move |this, _, _, cx| match command {
                    SearchToolbarCommand::ToggleFilter => this.toggle_search_filter(cx),
                    SearchToolbarCommand::Previous => this.go_to_previous_search_result(cx),
                    SearchToolbarCommand::Next => this.go_to_next_search_result(cx),
                    SearchToolbarCommand::Locate => this.locate_active_search_result(cx),
                }))
        })
        .when(!enabled, |this| {
            this.cursor(gpui::CursorStyle::Arrow)
                .opacity(0.46)
                .text_color(rgb(0x98a2b3))
        })
}

pub(super) fn footer_bar(view: &MainView) -> impl IntoElement {
    let items = view.footer_status_items();

    div()
        .id("footer-bar")
        .flex()
        .w_full()
        .h(px(40.0))
        .items_center()
        .px(px(8.0))
        .gap(px(10.0))
        .overflow_hidden()
        .text_color(rgb(0x344054))
        .text_size(px(12.0))
        .children(
            items
                .into_iter()
                .enumerate()
                .map(|(index, item)| footer_status_item(index, item)),
        )
}

fn footer_status_item(index: usize, item: FooterStatusItem) -> Stateful<Div> {
    let fixed_width = footer_status_item_fixed_width(item.label);
    div()
        .id(("footer-status-item", index))
        .flex()
        .items_center()
        .min_w(px(0.0))
        .gap(px(4.0))
        .whitespace_nowrap()
        .when_some(fixed_width, |this, width| this.flex_none().w(px(width)))
        .when(fixed_width.is_none(), |this| this.max_w(px(520.0)))
        .child(
            div()
                .flex_none()
                .text_color(rgb(0x667085))
                .child(format!("{}:", item.label)),
        )
        .child(
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_color(rgb(0x1f2937))
                .child(item.value),
        )
}

fn footer_status_item_fixed_width(label: &str) -> Option<f32> {
    match label {
        "项目" => Some(82.0),
        "大小" => Some(118.0),
        "占比" => Some(86.0),
        "类型" => Some(112.0),
        "属性" => Some(126.0),
        "耗时" => Some(96.0),
        "操作耗时" => Some(126.0),
        _ => None,
    }
}

pub(super) fn empty_state(message: impl Into<String>) -> Stateful<Div> {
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
