# MEMORY.md

## 2026-05-18 - 分类树图与文件安全第一阶段

- 依据 `ntfs_file_safety_codex.md` 与 `rust_file_classification_design_for_codex.md` 完成第一阶段落地：保留原文件树图与文件树，新增分类树图作为本轮最终视图重点。
- 文件安全基础已接入扫描数据链路：`FileNode` 记录 MFT record number、NTFS attributes、可选 file identity、父记录有效性与 `FileSafetyInfo`；MFT 解析会读取 `$STANDARD_INFORMATION` 中的 file attributes。
- `file_safety` 模块定义 `SafetyClass`、`SafetyReason`、`OperationPolicy` 与分类优先级，覆盖 NTFS 元文件、保护路径、reparse、offline、system 与 unknown unsafe 等策略。
- `OperationGateway` 作为只读操作前置校验入口：reveal/open 会重新读取 attributes 与 Windows file identity 并重新分类；stored identity 缺失或变化时阻断。删除、移动、复制、重命名等破坏性操作第一阶段只返回安全阻断/未启用错误，不执行真实文件操作。
- 文件分类模块使用 `phf` 规则表与 `mime_guess` fallback，导出 `Root -> Category -> Group -> Family -> Extension` 聚合树；默认排除 `NtfsMetadata` 与 `InvalidOrOrphan`，并保留 `UsageClass` 统计以便后续筛选扩展。
- UI 中 `ContentView` 已区分 `FileTreemap` 与 `ClassificationTreemap`；视图菜单显示“文件树图”和“分类树图”。分类树图复用 treemap 导航，以 `classification://` 虚拟路径表示聚合节点，并禁用资源管理器类真实文件操作。
- 文件节点 tooltip/context menu 会展示安全标记，并通过 `OperationPolicy` 决定 reveal/open 等动作是否可用。
- 验证状态：2026-05-18 运行 `cargo fmt` 与 `cargo test`，结果为 121 passed, 0 failed。当前剩余 9 个 unused warnings，来自既有 treemap hit-test 辅助函数与 color 工具函数。

## 2026-05-18 - Unknown 分类异常修复

- 发现分类树图中 `Unknown` 可能异常膨胀：`.sys`、`.dart`、`.sql` 等常见扩展未进入规则表，导致系统文件、源码、SQL dump 以及其他大体量文件被错误归入 Unknown。
- 修复策略：按分类设计文档补齐规则表，覆盖 Windows 系统文件、常见源码/脚本/配置、数据库与 SQL dump、数据科学、AI 模型、字体、设计、游戏资源、虚拟磁盘/磁盘镜像、证书、邮件、备份和日志扩展。
- 对系统保护但规则未知的文件增加安全兜底：如果 `FileSafetyInfo` 标记为 `SystemProtected`，分类兜底进入 `System/WindowsSystem`，不再作为 Unknown。
- 增加回归测试，确保 `.sys`、`.dart`、`.sql`、`.vmdk` 这类常见大文件扩展不会进入 Unknown 聚合。
- 验证状态：2026-05-18 运行 `cargo fmt` 与 `cargo test`，结果为 122 passed, 0 failed。剩余 9 个 unused warnings 仍为既有辅助函数告警。

## 2026-05-18 - 分类树图面包屑状态隔离修复

- 发现分类树图与文件树图共用 `current_path`/`aggregate_chain`，导致切换视图后分类虚拟路径 `classification://...` 残留在文件树图面包屑和数据定位中。
- 修复策略：为文件视图与分类树图分别保存 `ViewLocation`，切换视图时先保存当前视图位置，再恢复目标视图自己的位置；扫描开始/失败/完成时同步重置或初始化两套位置。
- 分类树图改用专用面包屑：从分类虚拟节点树中查找真实祖先路径，生成可点击的 `全部分类 -> Category -> Group -> ...`，根面包屑使用 `BreadcrumbTarget::Root` 返回分类总览。
- 增加回归测试，覆盖进入分类 `Code` 节点后切回文件树图不会残留分类路径，且再次切回分类树图可恢复分类位置。
- 验证状态：2026-05-18 运行 `cargo fmt` 与 `cargo test`，结果为 123 passed, 0 failed。剩余 9 个 unused warnings 仍为既有辅助函数告警。

## 2026-05-18 - 资源管理器打开恢复

- 发现文件树图“在资源管理器中打开”失效：`OperationGateway` 对所有操作都强制要求 stored file identity，但当前扫描节点的 `file_identity` 仍为 `None`，导致 reveal 在执行前被静默拦截。
- 修复策略：`RevealInExplorer` 作为只读定位操作，缺少 stored identity 时允许通过属性刷新与安全策略校验；如果节点已有 identity，仍会刷新实际 identity 并阻断 mismatch。移动、删除、重命名、复制等写类/破坏性操作继续要求 stored identity。
- 增加回归测试，覆盖 reveal 在 identity 缺失时允许执行前校验，以及 write operation 在 identity 缺失时仍返回 `IdentityMissing`。
- 验证状态：2026-05-18 运行 `cargo fmt` 与 `cargo test`，结果为 124 passed, 0 failed。剩余 9 个 unused warnings 仍为既有辅助函数告警。

## 2026-05-18 - 文件树视图鼠标交互对齐

- 文件树视图的行交互已与文件树图保持一致：左键单击先选中，已选中项再次单击才触发展开/折叠，双击未选中目录先选中，双击已选中目录才进入该目录。
- 文件树视图右键打开上下文菜单前会同步选中该行，行为与文件树图右键选中矩形再弹出菜单一致。
- 文件树视图行渲染接入当前选中 key，选中行显示高亮，文件行也使用可点击光标，和树图中的可交互项保持一致。
- 更新回归测试 `file_tree_row_mouse_action_matches_treemap_selection_rhythm`，覆盖未选中/已选中状态下的单击、双击、右键行为。
- 验证状态：2026-05-18 运行 `cargo fmt` 与 `cargo test`，结果为 124 passed, 0 failed。剩余 9 个 unused warnings 仍为既有辅助函数告警。

## 2026-05-18 - 扫描耗时口径调整

- 扫描耗时从用户触发扫描后开始记录，终点调整为 UI 汇总完成之后，而不是后台扫描返回时立即停止。
- 成功路径现在会在 `scan_result_roots`、分类索引/分类树构建、文件树统计、roots 状态更新、位置恢复和 `current_dataset` 重建完成后调用 `finish_scan_timer()`。
- 失败路径会在失败状态、roots 清理、位置/hover/selection/layout 状态清理完成后再停止计时。
- 增加回归测试 `scan_elapsed_is_recorded_after_ready_summary_is_built`，确保 Ready 状态、treemap dataset 和分类 roots 已完成后才归档耗时。
- 验证状态：2026-05-18 运行 `cargo fmt` 与 `cargo test`，结果为 125 passed, 0 failed。剩余 9 个 unused warnings 仍为既有辅助函数告警。
