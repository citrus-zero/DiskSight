# DiskSight

DiskSight 是一款高性能的磁盘空间可视化分析工具，专为 Windows 平台设计。它通过多种直观的图表和视图，帮助你快速找出磁盘中的空间占用大户，支持交互式目录导航和高级文件搜索。

## 主要特性

- **多种可视化图表**：树图、旭日图、火焰图、冰柱图、柱状图、分类树图等
- **高性能扫描**：基于 NTFS MFT（主文件表）直接读取，扫描速度极快
- **交互式导航**：点击图表中的任意区域即可下钻到子目录
- **高级搜索**：支持丰富的查询语法，可按文件名、大小、时间等条件筛选
- **文件分类**：按文件类型（媒体、文档、代码、压缩包等）自动分类统计
- **文件操作**：支持复制、移动、剪切等文件操作
- **面包屑导航**：清晰的路径导航，快速返回上级目录

## 可视化视图

### 树图 (Treemap)

通过矩形块的大小直观展示文件/文件夹的占用空间，颜色区分不同类型。

![树图](assets/image/文件树图.png)

### 旭日图 (Sunburst)

环形层级图，从中心向外辐射展示目录结构，适合观察层级关系。

![旭日图](assets/image/旭日图.png)

### 火焰图 (Flame Graph)

水平条形图展示目录层级，宽度代表占用空间大小，适合分析深层目录结构。

![火焰图](assets/image/火焰图.png)

### 冰柱图 (Icicle Chart)

垂直条形图展示目录层级，高度代表占用空间大小，是火焰图的垂直版本。

![冰柱图](assets/image/冰柱图.png)

### 分类树图 (Classification Treemap)

按文件类型分类展示空间占用，快速了解各类文件（图片、视频、文档等）的占比。

![分类树图](assets/image/分类树图.png)

### 文件树 (Directory Tree)

传统的目录树形结构，附带大小条形图，支持排序和交互。

![文件树](assets/image/文件树.png)

### 文件列表 (File List)

扁平化的文件列表视图，支持按名称、大小、修改时间等多列排序。

![文件列表](assets/image/文件列表.png)

## 技术栈

- **语言**：Rust (Edition 2024)
- **GUI 框架**：GPUI (Zed 编辑器同款框架)
- **UI 组件**：gpui-component
- **并行计算**：Rayon
- **平台**：Windows (基于 Win32 API 和 NTFS 原生解析)

## 核心架构

### NTFS 引擎

直接读取 NTFS 主文件表（MFT），无需通过 Windows API 逐个遍历文件，大幅提升扫描速度：

- 使用 `DeviceIoControl` 获取卷布局信息
- 异步 IOCP 读取 MFT 记录
- 多线程并行解析文件记录
- 路径缓存和字符串池优化内存使用

### 搜索系统

- 基于 AST 的查询解析器
- 支持复杂的布尔逻辑和字段过滤
- 实时索引和增量更新

#### 搜索语法示例

| 语法 | 说明 |
|------|------|
| `report` | 关键词搜索（匹配文件名或路径） |
| `name:report` | 按文件名包含匹配 |
| `path:Downloads` | 按路径包含匹配 |
| `ext:mp4` | 按扩展名匹配（支持 `ext:(jpg png webp)` 多值列表） |
| `size>100MB` | 按大小比较（支持 `> >= < <=`） |
| `size:100MB..1GB` | 按大小范围筛选（支持 `..` 开/闭区间） |
| `modified>=2025-01-01` | 按修改时间比较 |
| `modified:today` | 相对时间：`today` / `yesterday` / `this-week` / `last-week` / `this-month` / `last-month` / `this-year` / `last-year` |
| `modified:within(7d)` | 最近 N 天内（支持 `s/m/h/d/w/mo/y`） |
| `modified:older_than(30d)` | 超过 N 天前 |
| `category:Media` | 按一级分类匹配 |
| `type:video` | 按二级类型匹配（`video` / `image` / `audio` / `pdf` / `code`） |
| `usage:DevDependency` | 按用途分类匹配 |
| `is:file` / `is:dir` | 文件类型筛选 |
| `is:hidden` / `is:system` / `is:readonly` | 文件属性筛选 |
| `is:large`（≥100MB） / `is:huge`（≥1GB） / `is:empty` | 大小快捷标签 |
| `is:cleanable` | 可清理文件（缓存/临时文件/构建产物等） |
| `is:unknown` / `is:noext` | 未知类型 / 无扩展名 |
| `drive:C` | 按盘符筛选 |
| `depth<=3` | 按目录深度筛选 |
| `(ext:mp4 OR ext:mkv) size>500MB` | 布尔逻辑：`AND` / `OR` / `NOT` / `-` 取反 / `()` 分组 |
| `sort:size desc` | 排序（支持 `asc` / `desc`，默认按字段决定） |
| `limit:100` | 限制结果数量 |

完整示例：

```text
category:Media size>100MB sort:size desc limit:50
(ext:mp4 OR ext:mkv) size>1GB NOT path:Temp
path:node_modules is:cleanable sort:size desc
```

### 文件分类

- 按文件扩展名自动分类到预定义类别
- 支持媒体、文档、代码、压缩包、可执行文件等 20+ 类别
- 可导出分类统计结果

## 快捷键

| 快捷键 | 功能 |
|--------|------|
| `Ctrl + O` | 选择文件夹 |
| `Ctrl + F` | 聚焦搜索框 |
| `F3` | 搜索下一个 |
| `Shift + F3` | 搜索上一个 |
| `Ctrl + 1` | 树图视图 |
| `Ctrl + 2` | 旭日图视图 |
| `Ctrl + 3` | 火焰图视图 |
| `Ctrl + 4` | 冰柱图视图 |
| `Ctrl + 5` | 柱状图视图 |
| `Ctrl + 6` | 分类树图视图 |
| `Ctrl + 7` | 文件树视图 |
| `Ctrl + 8` | 文件列表视图 |
| `Ctrl + A` | 全选 |
| `Ctrl + X` | 剪切 |
| `Ctrl + C` | 复制 |
| `Ctrl + V` | 粘贴 |
| `Alt + F4` | 退出 |

## 构建

```bash
cargo build --release
```

## 运行

```bash
cargo run --release
```

## 许可证

本项目采用 [MIT 许可证](LICENSE) 开源。