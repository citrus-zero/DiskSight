use crate::components::main_view::{ContentView, MainView};
use crate::{
    CopyFiles, CopyToFolder, CutFiles, Exit, FocusSearch, InvertSelection, LocateSearchResult,
    MoveToFolder, PasteFiles, ScanAllFiles, SearchNext, SearchPrevious, SelectAll, SelectFolder,
    ToggleSearchFilter, ToggleTreemapLegend, ViewBarChart, ViewClassificationTreemap,
    ViewDirectoryTree, ViewFileList, ViewFlameGraph, ViewIcicleChart, ViewSunburst, ViewTreemap,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, BoxShadow, Context, CursorStyle, Div, Edges, FocusHandle, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Rgba, Stateful, StatefulInteractiveElement, Styled,
    Window, WindowControlArea, anchored, deferred, div, hsla, img, point, px, rgb,
};
use gpui_component::ElementExt;
use std::path::PathBuf;

pub(super) const TITLE_MENU_DROPDOWN_GAP: f32 = 6.0;
pub(super) const TITLE_MENU_DROPDOWN_SAFE_TOP: f32 = 40.0;
pub(super) const TITLE_MENU_DROPDOWN_LEFT_MARGIN: f32 = 4.0;
pub(super) const TITLE_MENU_DROPDOWN_WINDOW_MARGIN: f32 = 8.0;
const TITLE_MENU_BUTTON_HEIGHT: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum TitleMenu {
    File,
    Edit,
    View,
    Options,
}

impl TitleMenu {
    fn id(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Edit => "edit",
            Self::View => "view",
            Self::Options => "options",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::File => "文件",
            Self::Edit => "编辑",
            Self::View => "视图",
            Self::Options => "选项",
        }
    }

    fn min_width(self) -> f32 {
        match self {
            Self::File | Self::View | Self::Options => 184.0,
            Self::Edit => 232.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleMenuCommand {
    SelectFolder,
    ScanAllFiles,
    Exit,
    CutFiles,
    CopyFiles,
    PasteFiles,
    CopyToFolder,
    MoveToFolder,
    SelectAll,
    InvertSelection,
    FocusSearch,
    SearchNext,
    SearchPrevious,
    LocateSearchResult,
    ToggleSearchFilter,
    ViewTreemap,
    ViewSunburst,
    ViewFlameGraph,
    ViewIcicleChart,
    ViewBarChart,
    ViewClassificationTreemap,
    ViewDirectoryTree,
    ViewFileList,
    ToggleTreemapLegend,
}

impl TitleMenuCommand {
    fn dispatch(self, window: &mut Window, cx: &mut App) {
        match self {
            Self::SelectFolder => window.dispatch_action(Box::new(SelectFolder), cx),
            Self::ScanAllFiles => window.dispatch_action(Box::new(ScanAllFiles), cx),
            Self::Exit => window.dispatch_action(Box::new(Exit), cx),
            Self::CutFiles => window.dispatch_action(Box::new(CutFiles), cx),
            Self::CopyFiles => window.dispatch_action(Box::new(CopyFiles), cx),
            Self::PasteFiles => window.dispatch_action(Box::new(PasteFiles), cx),
            Self::CopyToFolder => window.dispatch_action(Box::new(CopyToFolder), cx),
            Self::MoveToFolder => window.dispatch_action(Box::new(MoveToFolder), cx),
            Self::SelectAll => window.dispatch_action(Box::new(SelectAll), cx),
            Self::InvertSelection => window.dispatch_action(Box::new(InvertSelection), cx),
            Self::FocusSearch => window.dispatch_action(Box::new(FocusSearch), cx),
            Self::SearchNext => window.dispatch_action(Box::new(SearchNext), cx),
            Self::SearchPrevious => window.dispatch_action(Box::new(SearchPrevious), cx),
            Self::LocateSearchResult => window.dispatch_action(Box::new(LocateSearchResult), cx),
            Self::ToggleSearchFilter => window.dispatch_action(Box::new(ToggleSearchFilter), cx),
            Self::ViewTreemap => window.dispatch_action(Box::new(ViewTreemap), cx),
            Self::ViewSunburst => window.dispatch_action(Box::new(ViewSunburst), cx),
            Self::ViewFlameGraph => window.dispatch_action(Box::new(ViewFlameGraph), cx),
            Self::ViewIcicleChart => window.dispatch_action(Box::new(ViewIcicleChart), cx),
            Self::ViewBarChart => window.dispatch_action(Box::new(ViewBarChart), cx),
            Self::ViewClassificationTreemap => {
                window.dispatch_action(Box::new(ViewClassificationTreemap), cx)
            }
            Self::ViewDirectoryTree => window.dispatch_action(Box::new(ViewDirectoryTree), cx),
            Self::ViewFileList => window.dispatch_action(Box::new(ViewFileList), cx),
            Self::ToggleTreemapLegend => window.dispatch_action(Box::new(ToggleTreemapLegend), cx),
        }
    }

    fn shortcut(self) -> Option<&'static str> {
        #[cfg(target_os = "macos")]
        {
            match self {
                Self::SelectFolder => Some("Cmd+O"),
                Self::Exit => Some("Cmd+Q"),
                Self::CutFiles => Some("Cmd+X"),
                Self::CopyFiles => Some("Cmd+C"),
                Self::PasteFiles => Some("Cmd+V"),
                Self::CopyToFolder => Some("Cmd+Shift+C"),
                Self::MoveToFolder => Some("Cmd+Shift+M"),
                Self::SelectAll => Some("Cmd+A"),
                Self::InvertSelection => Some("Cmd+Shift+I"),
                Self::FocusSearch => Some("Cmd+F"),
                Self::SearchNext => Some("Cmd+G"),
                Self::SearchPrevious => Some("Cmd+Shift+G"),
                Self::ToggleSearchFilter => Some("Cmd+Shift+F"),
                Self::ViewTreemap => Some("Cmd+1"),
                Self::ViewSunburst => Some("Cmd+2"),
                Self::ViewFlameGraph => Some("Cmd+3"),
                Self::ViewIcicleChart => Some("Cmd+4"),
                Self::ViewBarChart => Some("Cmd+5"),
                Self::ViewClassificationTreemap => Some("Cmd+6"),
                Self::ViewDirectoryTree => Some("Cmd+7"),
                Self::ViewFileList => Some("Cmd+8"),
                Self::ScanAllFiles | Self::LocateSearchResult | Self::ToggleTreemapLegend => None,
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            match self {
                Self::SelectFolder => Some("Ctrl+O"),
                Self::Exit => Some("Alt+F4"),
                Self::CutFiles => Some("Ctrl+X"),
                Self::CopyFiles => Some("Ctrl+C"),
                Self::PasteFiles => Some("Ctrl+V"),
                Self::CopyToFolder => Some("Ctrl+Shift+C"),
                Self::MoveToFolder => Some("Ctrl+Shift+M"),
                Self::SelectAll => Some("Ctrl+A"),
                Self::InvertSelection => Some("Ctrl+Shift+I"),
                Self::FocusSearch => Some("Ctrl+F"),
                Self::SearchNext => Some("F3"),
                Self::SearchPrevious => Some("Shift+F3"),
                Self::ToggleSearchFilter => Some("Ctrl+Shift+F"),
                Self::ViewTreemap => Some("Ctrl+1"),
                Self::ViewSunburst => Some("Ctrl+2"),
                Self::ViewFlameGraph => Some("Ctrl+3"),
                Self::ViewIcicleChart => Some("Ctrl+4"),
                Self::ViewBarChart => Some("Ctrl+5"),
                Self::ViewClassificationTreemap => Some("Ctrl+6"),
                Self::ViewDirectoryTree => Some("Ctrl+7"),
                Self::ViewFileList => Some("Ctrl+8"),
                Self::ScanAllFiles | Self::LocateSearchResult | Self::ToggleTreemapLegend => None,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TitleMenuItem {
    label: &'static str,
    command: TitleMenuCommand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleMenuEntry {
    Item(TitleMenuItem),
    Separator,
}

const FILE_TITLE_MENU_ENTRIES: &[TitleMenuEntry] = &[
    TitleMenuEntry::Item(TitleMenuItem {
        label: "选择文件夹",
        command: TitleMenuCommand::SelectFolder,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "全部文件",
        command: TitleMenuCommand::ScanAllFiles,
    }),
    TitleMenuEntry::Separator,
    TitleMenuEntry::Item(TitleMenuItem {
        label: "退出",
        command: TitleMenuCommand::Exit,
    }),
];

const EDIT_TITLE_MENU_ENTRIES: &[TitleMenuEntry] = &[
    TitleMenuEntry::Item(TitleMenuItem {
        label: "剪切",
        command: TitleMenuCommand::CutFiles,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "复制",
        command: TitleMenuCommand::CopyFiles,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "粘贴",
        command: TitleMenuCommand::PasteFiles,
    }),
    TitleMenuEntry::Separator,
    TitleMenuEntry::Item(TitleMenuItem {
        label: "复制到文件夹",
        command: TitleMenuCommand::CopyToFolder,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "移动到文件夹",
        command: TitleMenuCommand::MoveToFolder,
    }),
    TitleMenuEntry::Separator,
    TitleMenuEntry::Item(TitleMenuItem {
        label: "全选",
        command: TitleMenuCommand::SelectAll,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "反选",
        command: TitleMenuCommand::InvertSelection,
    }),
    TitleMenuEntry::Separator,
    TitleMenuEntry::Item(TitleMenuItem {
        label: "查找",
        command: TitleMenuCommand::FocusSearch,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "下一个结果",
        command: TitleMenuCommand::SearchNext,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "上一个结果",
        command: TitleMenuCommand::SearchPrevious,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "定位结果",
        command: TitleMenuCommand::LocateSearchResult,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "过滤匹配项",
        command: TitleMenuCommand::ToggleSearchFilter,
    }),
];

const VIEW_TITLE_MENU_ENTRIES: &[TitleMenuEntry] = &[
    TitleMenuEntry::Item(TitleMenuItem {
        label: "文件树图",
        command: TitleMenuCommand::ViewTreemap,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "分类树图",
        command: TitleMenuCommand::ViewClassificationTreemap,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "旭日图",
        command: TitleMenuCommand::ViewSunburst,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "火焰图",
        command: TitleMenuCommand::ViewFlameGraph,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "冰柱图",
        command: TitleMenuCommand::ViewIcicleChart,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "柱状图",
        command: TitleMenuCommand::ViewBarChart,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "文件树",
        command: TitleMenuCommand::ViewDirectoryTree,
    }),
    TitleMenuEntry::Item(TitleMenuItem {
        label: "文件列表",
        command: TitleMenuCommand::ViewFileList,
    }),
];

const OPTIONS_TITLE_MENU_ENTRIES: &[TitleMenuEntry] = &[TitleMenuEntry::Item(TitleMenuItem {
    label: "右上角卡片提示",
    command: TitleMenuCommand::ToggleTreemapLegend,
})];

pub(super) fn window_title_bar(
    view: &MainView,
    main_focus_handle: FocusHandle,
    cx: &mut Context<MainView>,
) -> impl IntoElement {
    div()
        .id("title-bar")
        .flex()
        .flex_row()
        .w_full()
        .py(px(4.0))
        .items_center()
        .justify_between()
        .px(px(4.0))
        .bg(rgb(0xf0f3f9))
        .child(
            div()
                .id("title-bar-left")
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(title_menu_control(
                    TitleMenu::File,
                    view.active_title_menu,
                    view.view_mode,
                    view.treemap_legend_enabled(),
                    view.search_filter_enabled(),
                    view.title_menu_dropdown_position(TitleMenu::File),
                    main_focus_handle.clone(),
                    cx,
                ))
                // .child(title_menu_control(
                //     TitleMenu::Edit,
                //     view.active_title_menu,
                //     view.view_mode,
                //     view.treemap_legend_enabled(),
                //     view.search_filter_enabled(),
                //     view.title_menu_dropdown_position(TitleMenu::Edit),
                //     main_focus_handle.clone(),
                //     cx,
                // ))
                .child(title_menu_control(
                    TitleMenu::View,
                    view.active_title_menu,
                    view.view_mode,
                    view.treemap_legend_enabled(),
                    view.search_filter_enabled(),
                    view.title_menu_dropdown_position(TitleMenu::View),
                    main_focus_handle.clone(),
                    cx,
                ))
                .child(title_menu_control(
                    TitleMenu::Options,
                    view.active_title_menu,
                    view.view_mode,
                    view.treemap_legend_enabled(),
                    view.search_filter_enabled(),
                    view.title_menu_dropdown_position(TitleMenu::Options),
                    main_focus_handle,
                    cx,
                )),
        )
        .child(
            div()
                .id("drag")
                .size_full()
                .window_control_area(WindowControlArea::Drag)
                .cursor(CursorStyle::OpenHand),
        )
        .child(
            div()
                .flex()
                .flex_row_reverse()
                .h_full()
                .items_center()
                .gap(px(2.0))
                .child(
                    icon_asset_button("close", "close.svg", 16.0, rgb(0xe81123))
                        .window_control_area(WindowControlArea::Close),
                )
                .child(
                    icon_asset_button("max", "max.svg", 16.0, rgb(0xd6dbe0))
                        .window_control_area(WindowControlArea::Max),
                )
                .child(
                    icon_asset_button("min", "min.svg", 16.0, rgb(0xd6dbe0))
                        .window_control_area(WindowControlArea::Min),
                ),
        )
}
/// 标题菜单控制
/// 用于显示标题菜单按钮和下拉菜单
fn title_menu_control(
    menu: TitleMenu,
    active_menu: Option<TitleMenu>,
    view_mode: ContentView,
    show_treemap_legend: bool,
    search_filter_enabled: bool,
    dropdown_position: gpui::Point<gpui::Pixels>,
    main_focus_handle: FocusHandle,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    let is_open = active_menu == Some(menu);

    div()
        .id(format!("title-menu-control-{}", menu.id()))
        .relative()
        .flex()
        .items_center()
        .child(title_menu_button(menu, is_open, cx))
        .when(is_open, |this| {
            this.child(
                deferred(
                    anchored()
                        .position(dropdown_position)
                        .snap_to_window_with_margin(Edges {
                            top: px(TITLE_MENU_DROPDOWN_SAFE_TOP),
                            right: px(TITLE_MENU_DROPDOWN_WINDOW_MARGIN),
                            bottom: px(TITLE_MENU_DROPDOWN_WINDOW_MARGIN),
                            left: px(TITLE_MENU_DROPDOWN_LEFT_MARGIN),
                        })
                        .child(title_dropdown_menu(
                            menu,
                            view_mode,
                            show_treemap_legend,
                            search_filter_enabled,
                            main_focus_handle,
                            cx,
                        )),
                )
                .with_priority(1),
            )
        })
}
/// 标题菜单按钮
fn title_menu_button(menu: TitleMenu, is_open: bool, cx: &mut Context<MainView>) -> Stateful<Div> {
    let entity = cx.entity().downgrade();

    div()
        .id(format!("title-menu-button-{}", menu.id()))
        .flex()
        .h(px(TITLE_MENU_BUTTON_HEIGHT))
        .min_w(px(56.0))
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .rounded(px(6.0))
        .px(px(10.0))
        .text_size(px(13.0))
        .text_color(rgb(0x2c313a))
        .cursor_pointer()
        .when(is_open, |this| {
            this.bg(rgb(0xe7ebf2)).shadow(vec![BoxShadow {
                color: hsla(0.0, 0.0, 0.0, 0.08),
                offset: point(px(0.0), px(1.0)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
            }])
        })
        .when(!is_open, |this| this.hover(|style| style.bg(rgb(0xe4e9ed))))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered {
                this.switch_title_menu_on_hover(menu, cx);
            }
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.toggle_title_menu(menu, cx);
        }))
        .on_prepaint(move |bounds, _, cx| {
            entity
                .update(cx, |this, _| {
                    this.update_title_menu_button_bounds(menu, bounds);
                })
                .ok();
        })
        .child(menu.label())
}
/// 标题菜单下拉菜单
fn title_dropdown_menu(
    menu: TitleMenu,
    view_mode: ContentView,
    show_treemap_legend: bool,
    search_filter_enabled: bool,
    main_focus_handle: FocusHandle,
    cx: &mut Context<MainView>,
) -> Stateful<Div> {
    div()
        .id(format!("title-dropdown-menu-{}", menu.id()))
        .flex()
        .flex_col()
        .min_w(px(menu.min_width()))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(0xd7dce5))
        .bg(rgb(0xf9fafb))
        .p(px(5.0))
        .shadow(vec![
            BoxShadow {
                color: hsla(0.0, 0.0, 0.0, 0.14),
                offset: point(px(0.0), px(8.0)),
                blur_radius: px(18.0),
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
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
            if event.position.y <= px(TITLE_MENU_DROPDOWN_SAFE_TOP) {
                return;
            }

            this.close_title_menu(cx);
        }))
        .children(
            title_menu_entries(menu)
                .iter()
                .enumerate()
                .map(|(index, entry)| {
                    title_menu_entry(
                        menu,
                        index,
                        *entry,
                        view_mode,
                        show_treemap_legend,
                        search_filter_enabled,
                        main_focus_handle.clone(),
                        cx,
                    )
                }),
        )
}

fn title_menu_entries(menu: TitleMenu) -> &'static [TitleMenuEntry] {
    match menu {
        TitleMenu::File => FILE_TITLE_MENU_ENTRIES,
        TitleMenu::Edit => EDIT_TITLE_MENU_ENTRIES,
        TitleMenu::View => VIEW_TITLE_MENU_ENTRIES,
        TitleMenu::Options => OPTIONS_TITLE_MENU_ENTRIES,
    }
}

fn title_menu_entry(
    menu: TitleMenu,
    index: usize,
    entry: TitleMenuEntry,
    view_mode: ContentView,
    show_treemap_legend: bool,
    search_filter_enabled: bool,
    main_focus_handle: FocusHandle,
    cx: &mut Context<MainView>,
) -> gpui::AnyElement {
    match entry {
        TitleMenuEntry::Separator => div()
            .id(format!("title-menu-separator-{}-{index}", menu.id()))
            .mx(px(6.0))
            .my(px(4.0))
            .h(px(1.0))
            .bg(rgb(0xe1e5ec))
            .into_any_element(),
        TitleMenuEntry::Item(item) => {
            let selected = title_menu_item_selected(
                item.command,
                view_mode,
                show_treemap_legend,
                search_filter_enabled,
            );
            let shortcut = item.command.shortcut();

            div()
                .id(format!("title-menu-item-{}-{index}", menu.id()))
                .flex()
                .h(px(28.0))
                .items_center()
                .justify_between()
                .gap(px(18.0))
                .rounded(px(6.0))
                .px(px(8.0))
                .text_size(px(13.0))
                .text_color(rgb(0x242932))
                .cursor_pointer()
                .when(selected, |this| {
                    this.bg(rgb(0xe8eef8)).text_color(rgb(0x111827))
                })
                .when(!selected, |this| {
                    this.hover(|style| style.bg(rgb(0xedf1f6)))
                })
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click({
                    let entity = cx.entity().downgrade();
                    let command = item.command;
                    let main_focus_handle = main_focus_handle.clone();
                    move |_, window, cx| {
                        main_focus_handle.focus(window, cx);
                        entity.update(cx, |this, cx| this.close_title_menu(cx)).ok();
                        command.dispatch(window, cx);
                    }
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(
                            div()
                                .w(px(10.0))
                                .text_center()
                                .text_size(px(11.0))
                                .text_color(rgb(0x2563eb))
                                .child(if selected { "•" } else { "" }),
                        )
                        .child(item.label),
                )
                .when_some(shortcut, |this, shortcut| {
                    this.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgb(0x7a828f))
                            .child(shortcut),
                    )
                })
                .into_any_element()
        }
    }
}

fn title_menu_item_selected(
    command: TitleMenuCommand,
    view_mode: ContentView,
    show_treemap_legend: bool,
    search_filter_enabled: bool,
) -> bool {
    match command {
        TitleMenuCommand::ViewTreemap => view_mode == ContentView::Treemap,
        TitleMenuCommand::ViewClassificationTreemap => {
            view_mode == ContentView::ClassificationTreemap
        }
        TitleMenuCommand::ViewSunburst => view_mode == ContentView::Sunburst,
        TitleMenuCommand::ViewFlameGraph => view_mode == ContentView::FlameGraph,
        TitleMenuCommand::ViewIcicleChart => view_mode == ContentView::IcicleChart,
        TitleMenuCommand::ViewBarChart => view_mode == ContentView::BarChart,
        TitleMenuCommand::ViewDirectoryTree => view_mode == ContentView::FileTree,
        TitleMenuCommand::ViewFileList => view_mode == ContentView::FileList,
        TitleMenuCommand::ToggleTreemapLegend => show_treemap_legend,
        TitleMenuCommand::ToggleSearchFilter => search_filter_enabled,
        _ => false,
    }
}

/// 工具栏

fn icon_asset_button(
    id: &'static str,
    asset: &'static str,
    icon_size: f32,
    hover_bg: Rgba,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(4.0))
        .hover(move |s| s.bg(hover_bg))
        .child(
            img(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join(asset))
            .size(px(icon_size)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_files_menu_action_is_distinct_from_select_all() {
        assert_ne!(
            std::any::TypeId::of::<ScanAllFiles>(),
            std::any::TypeId::of::<SelectAll>()
        );
    }

    #[test]
    fn treemap_legend_menu_item_reflects_option_state() {
        assert!(title_menu_item_selected(
            TitleMenuCommand::ToggleTreemapLegend,
            ContentView::Treemap,
            true,
            false,
        ));
        assert!(!title_menu_item_selected(
            TitleMenuCommand::ToggleTreemapLegend,
            ContentView::Treemap,
            false,
            false,
        ));
    }

    #[test]
    fn search_filter_menu_item_reflects_enabled_state() {
        assert!(title_menu_item_selected(
            TitleMenuCommand::ToggleSearchFilter,
            ContentView::Treemap,
            true,
            true,
        ));
        assert!(!title_menu_item_selected(
            TitleMenuCommand::ToggleSearchFilter,
            ContentView::Treemap,
            true,
            false,
        ));
    }

    #[test]
    fn file_list_menu_item_reflects_view_state() {
        assert!(title_menu_item_selected(
            TitleMenuCommand::ViewFileList,
            ContentView::FileList,
            true,
            false,
        ));
        assert!(!title_menu_item_selected(
            TitleMenuCommand::ViewFileList,
            ContentView::FileTree,
            true,
            false,
        ));
    }
}
