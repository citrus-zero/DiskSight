#[cfg(test)]
mod bench_support;
mod components;
mod file_classification;
mod file_safety;
mod file_tree;
mod flamegraph;
mod ntfs;
mod platform;
mod search;
mod sunburst;
mod treemap;
mod utils;

use crate::components::MainView;
use gpui::{App, AppContext, Bounds, KeyBinding, WindowBounds, WindowOptions, actions, px, size};
use gpui_component::Root;

actions!(
    app,
    [
        SelectFolder,
        ScanAllFiles,
        SelectAll,
        Exit,
        CutFiles,
        CopyFiles,
        PasteFiles,
        CopyToFolder,
        MoveToFolder,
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
        ToggleTreemapLegend
    ]
);

fn bind_menu_shortcuts(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-o", SelectFolder, None),
        KeyBinding::new("cmd-a", SelectAll, None),
        KeyBinding::new("cmd-q", Exit, None),
        KeyBinding::new("cmd-x", CutFiles, None),
        KeyBinding::new("cmd-c", CopyFiles, None),
        KeyBinding::new("cmd-v", PasteFiles, None),
        KeyBinding::new("cmd-shift-c", CopyToFolder, None),
        KeyBinding::new("cmd-shift-m", MoveToFolder, None),
        KeyBinding::new("cmd-shift-i", InvertSelection, None),
        KeyBinding::new("cmd-f", FocusSearch, None),
        KeyBinding::new("cmd-g", SearchNext, None),
        KeyBinding::new("cmd-shift-g", SearchPrevious, None),
        KeyBinding::new("cmd-shift-f", ToggleSearchFilter, None),
        KeyBinding::new("cmd-1", ViewTreemap, None),
        KeyBinding::new("cmd-2", ViewSunburst, None),
        KeyBinding::new("cmd-3", ViewFlameGraph, None),
        KeyBinding::new("cmd-4", ViewIcicleChart, None),
        KeyBinding::new("cmd-5", ViewBarChart, None),
        KeyBinding::new("cmd-6", ViewClassificationTreemap, None),
        KeyBinding::new("cmd-7", ViewDirectoryTree, None),
        KeyBinding::new("cmd-8", ViewFileList, None),
    ]);

    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-o", SelectFolder, None),
        KeyBinding::new("ctrl-a", SelectAll, None),
        KeyBinding::new("alt-f4", Exit, None),
        KeyBinding::new("ctrl-x", CutFiles, None),
        KeyBinding::new("ctrl-c", CopyFiles, None),
        KeyBinding::new("ctrl-v", PasteFiles, None),
        KeyBinding::new("ctrl-shift-c", CopyToFolder, None),
        KeyBinding::new("ctrl-shift-m", MoveToFolder, None),
        KeyBinding::new("ctrl-shift-i", InvertSelection, None),
        KeyBinding::new("ctrl-f", FocusSearch, None),
        KeyBinding::new("f3", SearchNext, None),
        KeyBinding::new("shift-f3", SearchPrevious, None),
        KeyBinding::new("ctrl-shift-f", ToggleSearchFilter, None),
        KeyBinding::new("ctrl-1", ViewTreemap, None),
        KeyBinding::new("ctrl-2", ViewSunburst, None),
        KeyBinding::new("ctrl-3", ViewFlameGraph, None),
        KeyBinding::new("ctrl-4", ViewIcicleChart, None),
        KeyBinding::new("ctrl-5", ViewBarChart, None),
        KeyBinding::new("ctrl-6", ViewClassificationTreemap, None),
        KeyBinding::new("ctrl-7", ViewDirectoryTree, None),
        KeyBinding::new("ctrl-8", ViewFileList, None),
    ]);
}

fn register_menu_actions(cx: &mut App) {
    cx.on_action(|_: &SelectAll, _: &mut App| {});
    cx.on_action(|_: &CutFiles, _: &mut App| {});
    cx.on_action(|_: &CopyFiles, _: &mut App| {});
    cx.on_action(|_: &PasteFiles, _: &mut App| {});
    cx.on_action(|_: &CopyToFolder, _: &mut App| {});
    cx.on_action(|_: &MoveToFolder, _: &mut App| {});
    cx.on_action(|_: &InvertSelection, _: &mut App| {});
    cx.on_action(|_: &FocusSearch, _: &mut App| {});
    cx.on_action(|_: &SearchNext, _: &mut App| {});
    cx.on_action(|_: &SearchPrevious, _: &mut App| {});
    cx.on_action(|_: &LocateSearchResult, _: &mut App| {});
    cx.on_action(|_: &ToggleSearchFilter, _: &mut App| {});
    cx.on_action(|_: &ViewTreemap, _: &mut App| {});
    cx.on_action(|_: &ViewSunburst, _: &mut App| {});
    cx.on_action(|_: &ViewFlameGraph, _: &mut App| {});
    cx.on_action(|_: &ViewIcicleChart, _: &mut App| {});
    cx.on_action(|_: &ViewBarChart, _: &mut App| {});
    cx.on_action(|_: &ViewClassificationTreemap, _: &mut App| {});
    cx.on_action(|_: &ViewDirectoryTree, _: &mut App| {});
    cx.on_action(|_: &ViewFileList, _: &mut App| {});
    cx.on_action(|_: &ToggleTreemapLegend, _: &mut App| {});
    cx.on_action(|_: &Exit, cx: &mut App| {
        cx.quit();
    });
}
/// 初始化 Rayon 全局线程池
fn init_rayon() {
    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get() + 2)
        .unwrap_or(4);
    rayon::ThreadPoolBuilder::new()
        .num_threads(num_threads)
        .stack_size(4 * 1024 * 1024)
        .build_global()
        .ok();
}
fn main() {
    init_rayon();
    let app = gpui_platform::application().with_assets(gpui_component_assets::Assets);

    app.run(move |cx| {
        gpui_component::init(cx);
        bind_menu_shortcuts(cx);
        register_menu_actions(cx);

        let bounds = Bounds::centered(None, size(px(1920.0), px(1080.0)), cx);
        let window = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            is_resizable: true,
            ..Default::default()
        };
        cx.spawn(async move |cx| {
            cx.open_window(window, |window, cx| {
                let view = cx.new(|_| MainView::new());
                cx.new(|cx| Root::new(view, window, cx))
            })
            .expect("Failed to open window");
        })
        .detach();
    });
}
