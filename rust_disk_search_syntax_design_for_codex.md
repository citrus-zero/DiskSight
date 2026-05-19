# 磁盘文件分析系统搜索语法设计文档

> 用途：把本文档直接发给 Codex，让它实现搜索语法解析、AST、过滤器和排序器。  
> 目标项目：Rust 编写的 Windows 磁盘文件分析 / 文件可视化软件。  
> 搜索对象：扫描后的 `FileNode` 以及文件分类结果 `FileClass`。  
> 核心目标：支持普通用户的简单搜索，也支持高级用户进行精准过滤。

---

## 1. 设计目标

搜索语法需要满足：

1. 普通搜索足够简单，例如：

```text
video
```

2. 高级搜索足够强，例如：

```text
ext:mp4 size>1GB modified>=2025-01-01 path:Downloads
```

3. 支持布尔逻辑：

```text
(ext:mp4 OR ext:mkv) size>500MB NOT path:Temp
```

4. 支持磁盘分析特有字段：

```text
category:Media usage:DevDependency is:metadata
```

5. 支持大小、时间、文件属性、路径、分类、扩展名等过滤。
6. 支持排序和限制数量：

```text
type:video size>100MB sort:size desc limit:100
```

7. 解析器应该易于用 Rust 实现。
8. 搜索执行应该适合百万级文件数量。
9. 语法错误要能给出友好提示。

---

## 2. 搜索对象

搜索基于项目中的数据。

---

## 3. 查询语法总览

### 3.1 普通关键词

```text
report
```

含义：

```text
name contains "report" OR path contains "report"
```

默认建议只搜索：

```text
name
path
extension
```

不要默认搜索所有元数据，避免性能浪费。

---

### 3.2 字段查询

```text
name:report
ext:pdf
path:Downloads
drive:C
category:Document
usage:DevDependency
```

---

### 3.3 比较查询

```text
size>100MB
modified>=2025-01-01
created<2024-01-01
depth<=5
confidence>=80
```

---

### 3.4 范围查询

```text
size:100MB..1GB
modified:2025-01-01..2025-12-31
depth:2..5
```

支持开区间：

```text
size:100MB..
size:..1GB
modified:2025-01-01..
modified:..2025-12-31
```

---

### 3.5 布尔逻辑

```text
ext:mp4 OR ext:mkv
ext:mp4 AND size>1GB
NOT path:Temp
(ext:mp4 OR ext:mkv) size>500MB
```

默认空格表示 `AND`：

```text
ext:mp4 size>1GB
```

等价于：

```text
ext:mp4 AND size>1GB
```

---

### 3.6 快捷标签

```text
is:file
is:dir
is:hidden
is:system
is:readonly
is:metadata
is:unknown
is:noext
is:large
is:huge
is:empty
is:cleanable
```

---

### 3.7 排序与数量限制

```text
sort:size desc
sort:modified desc
sort:name asc
limit:100
```

完整示例：

```text
category:Media size>100MB sort:size desc limit:50
```

---

## 4. 字段列表

### 4.1 基础字段

| 字段 | 别名 | 示例 | 说明 |
|---|---|---|---|
| `name` | `n` | `name:report` | 文件名匹配 |
| `path` | `p` | `path:Downloads` | 路径匹配 |
| `ext` | `extension` | `ext:mp4` | 扩展名匹配 |
| `drive` | - | `drive:C` | 盘符 |
| `size` | `s` | `size>1GB` | 文件大小 |
| `depth` | - | `depth<=3` | 目录深度 |
| `id` | `file_id` | `id:123` | 文件 ID |

### 4.2 时间字段

| 字段 | 别名 | 示例 | 说明 |
|---|---|---|---|
| `created` | `ctime` | `created>=2025-01-01` | 创建时间 |
| `modified` | `mtime` | `modified:today` | 修改时间 |
| `accessed` | `atime` | `accessed<2025-01-01` | 访问时间 |
| `changed` | `chtime` | `changed>=2025-01-01` | MFT 变更时间 |

### 4.3 分类字段

| 字段 | 别名 | 示例 | 说明 |
|---|---|---|---|
| `category` | `cat`, `type` | `category:Media` | 一级分类 |
| `group` | - | `group:Video` | 二级类型 |
| `family` | - | `family:RasterImage` | 三级族 |
| `usage` | - | `usage:DevDependency` | 用途分类 |
| `confidence` | - | `confidence>=80` | 分类置信度 |

### 4.4 属性字段

推荐支持 `is:` 语法：

```text
is:file
is:dir
is:hidden
is:system
is:readonly
is:archive
is:metadata
is:unknown
is:noext
is:empty
is:large
is:huge
is:cleanable
```

也可以支持字段写法：

```text
hidden:true
system:false
readonly:true
dir:true
metadata:false
```

---

## 5. 操作符

### 5.1 匹配操作符

| 写法 | 含义 |
|---|---|
| `field:value` | 包含 / 等于，取决于字段 |
| `field=value` | 精确等于 |
| `field!=value` | 不等于 |
| `field~value` | 模糊匹配 |
| `field:/regex/` | 正则匹配 |
| `field:*abc*` | 通配符匹配 |

### 5.2 比较操作符

| 写法 | 含义 |
|---|---|
| `size>100MB` | 大于 |
| `size>=100MB` | 大于等于 |
| `size<1GB` | 小于 |
| `size<=1GB` | 小于等于 |
| `modified>=2025-01-01` | 时间大于等于 |

### 5.3 范围操作符

```text
size:100MB..1GB
modified:2025-01-01..2025-12-31
depth:2..5
```

---

## 6. 字符串匹配规则

### 6.1 默认大小写不敏感

```text
name:Report
```

应匹配：

```text
report.pdf
REPORT.pdf
MonthlyReport.pdf
```

### 6.2 引号

当值中有空格时，使用双引号：

```text
name:"Project Report"
path:"Program Files"
```

### 6.3 转义字符

支持：

```text
\"
\\
\:
\(
\)
```

示例：

```text
name:"hello \"world\".txt"
```

### 6.4 通配符

```text
name:*.jpg
name:report*
path:*Downloads*
```

规则：

| 符号 | 含义 |
|---|---|
| `*` | 任意长度字符 |
| `?` | 单个字符 |

### 6.5 正则

```text
name:/^IMG_\d+\.jpg$/
path:/node_modules\/.+\/dist/
```

正则作为可选高级功能：

- 使用 Rust `regex` crate。
- 只在用户明确使用 `/.../` 时启用。
- 避免在普通搜索中启用正则，防止百万文件搜索变慢。

---

## 7. 大小语法

支持单位：

```text
B
KB
MB
GB
TB
KiB
MiB
GiB
TiB
```

建议：

- `KB` = 1000
- `KiB` = 1024
- `MB` = 1000^2
- `MiB` = 1024^2
- 用户不写单位时默认字节。

示例：

```text
size>100MB
size>=1GiB
size:10MB..500MB
size=0
```

快捷写法：

```text
is:empty      => size=0
is:large      => size>=100MB
is:huge       => size>=1GB
```

---

## 8. 时间语法

### 8.1 日期格式

支持：

```text
YYYY
YYYY-MM
YYYY-MM-DD
YYYY-MM-DD HH:mm
YYYY-MM-DD HH:mm:ss
```

示例：

```text
modified>=2025
modified>=2025-01
modified>=2025-01-01
modified>="2025-01-01 12:00"
```

### 8.2 相对时间

支持：

```text
today
yesterday
this-week
last-week
this-month
last-month
this-year
last-year
```

示例：

```text
modified:today
modified:this-week
created:last-month
```

### 8.3 最近时间

推荐支持：

```text
modified:within(7d)
accessed:within(24h)
created:older_than(1y)
```

时间单位：

```text
s
m
h
d
w
mo
y
```

---

## 9. 分类语法

分类来自文件分类系统：

```rust
pub enum PrimaryClass {
    Media,
    Document,
    Code,
    Archive,
    Executable,
    System,
    Cache,
    Database,
    DataScience,
    Model,
    Font,
    Design,
    Game,
    DiskImage,
    Virtualization,
    Security,
    Mail,
    Backup,
    Log,
    Unknown,
    NoExtension,
}
```

### 9.1 分类查询

```text
category:Media
category:Document
category:Code
category:Archive
category:Executable
category:Cache
category:Model
category:Virtualization
```

支持别名：

```text
type:video
type:image
type:audio
type:pdf
type:code
```

其中：

```text
type:video => group:Video
type:image => group:Image
type:audio => group:Audio
```

### 9.2 用途查询

```text
usage:DevDependency
usage:BuildArtifact
usage:TemporaryFile
usage:BrowserCache
usage:GameData
usage:WslData
usage:DockerData
usage:RecycleBin
```

### 9.3 清理相关快捷语法

```text
is:cleanable
```

等价于：

```text
usage:TemporaryFile OR usage:BrowserCache OR usage:BuildArtifact OR usage:RecycleBin
```

---

## 10. 扩展名语法

### 10.1 单扩展名

```text
ext:mp4
ext:.mp4
```

两者等价。

### 10.2 多扩展名

支持：

```text
ext:(jpg png webp)
```

等价于：

```text
ext:jpg OR ext:png OR ext:webp
```

也支持：

```text
ext:jpg,png,webp
```

### 10.3 复合扩展名

```text
ext:tar.gz
ext:db-wal
ext:ext4.vhdx
```

---

## 11. 布尔逻辑

### 11.1 操作符

```text
AND
OR
NOT
-
()
```

### 11.2 默认 AND

```text
ext:mp4 size>1GB
```

等价于：

```text
ext:mp4 AND size>1GB
```

### 11.3 NOT 简写

```text
-path:Temp
-ext:tmp
```

等价于：

```text
NOT path:Temp
NOT ext:tmp
```

### 11.4 优先级

从高到低：

```text
()
NOT / -
AND / 空格
OR
```

示例：

```text
ext:mp4 OR ext:mkv size>1GB
```

应该解析为：

```text
ext:mp4 OR (ext:mkv AND size>1GB)
```

建议在 UI 中提示用户使用括号：

```text
(ext:mp4 OR ext:mkv) size>1GB
```

---

## 12. 排序语法

支持：

```text
sort:size
sort:size desc
sort:size asc
sort:modified desc
sort:name asc
sort:created desc
sort:extension asc
```

字段：

```text
name
path
size
created
modified
accessed
changed
extension
category
usage
depth
```

推荐默认：

```text
sort:size desc
```

对于普通关键词搜索，也可以默认：

```text
score desc, size desc
```

---

## 13. 限制与分页

```text
limit:100
offset:200
```

示例：

```text
category:Media sort:size desc limit:100
```

如果 UI 自己做分页，也可以只支持 `limit`。

---

## 14. 推荐快捷查询

### 14.1 大文件

```text
is:large
```

等价于：

```text
size>=100MB
```

### 14.2 超大文件

```text
is:huge
```

等价于：

```text
size>=1GB
```

### 14.3 空文件

```text
is:empty
```

等价于：

```text
size=0
```

### 14.4 可清理文件

```text
is:cleanable
```

等价于：

```text
usage:TemporaryFile OR usage:BrowserCache OR usage:BuildArtifact OR usage:RecycleBin
```

### 14.5 未知类型

```text
is:unknown
```

等价于：

```text
category:Unknown
```

### 14.6 无扩展名

```text
is:noext
```

等价于：

```text
category:NoExtension
```

### 14.7 NTFS 元数据

```text
is:metadata
```

等价于：

```text
metadata:true
```

---

## 15. 示例查询

### 15.1 查找所有大视频

```text
type:video size>1GB sort:size desc
```

### 15.2 查找下载目录里的压缩包

```text
path:Downloads category:Archive
```

### 15.3 查找最近修改的 Rust 文件

```text
ext:rs modified:within(7d)
```

### 15.4 查找 node_modules 中的大文件

```text
path:node_modules size>10MB sort:size desc
```

或：

```text
usage:DevDependency size>10MB sort:size desc
```

### 15.5 查找可清理缓存

```text
is:cleanable sort:size desc
```

### 15.6 查找 WSL 虚拟磁盘

```text
ext:ext4.vhdx OR usage:WslData
```

### 15.7 查找 AI 模型文件

```text
category:Model sort:size desc
```

### 15.8 查找大于 1GB 的压缩包和镜像

```text
(category:Archive OR category:DiskImage) size>1GB sort:size desc
```

### 15.9 查找系统目录外的 exe

```text
ext:exe NOT path:Windows sort:size desc
```

### 15.10 查找未知扩展名的大文件

```text
is:unknown size>100MB sort:size desc
```

---

## 16. 语法 AST 设计

### 16.1 Query 结构

```rust
#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub expr: Expr,
    pub sort: Vec<SortSpec>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}
```

### 16.2 表达式

```rust
#[derive(Debug, Clone)]
pub enum Expr {
    True,
    Term(Term),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
}
```

### 16.3 Term

```rust
#[derive(Debug, Clone)]
pub enum Term {
    Keyword(String),

    Field {
        field: Field,
        op: MatchOp,
        value: Value,
    },

    Compare {
        field: Field,
        op: CompareOp,
        value: Value,
    },

    Range {
        field: Field,
        start: Option<Value>,
        end: Option<Value>,
    },

    Is(IsFlag),
}
```

### 16.4 Field

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Path,
    Extension,
    Drive,
    Size,
    Depth,
    FileId,

    Created,
    Modified,
    Accessed,
    Changed,

    Category,
    Group,
    Family,
    Usage,
    Confidence,

    Hidden,
    System,
    Readonly,
    Directory,
    Metadata,
}
```

### 16.5 操作符

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchOp {
    Contains,
    Equals,
    NotEquals,
    Fuzzy,
    Regex,
    Wildcard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareOp {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
}
```

### 16.6 Value

```rust
#[derive(Debug, Clone)]
pub enum Value {
    Text(String),
    StringList(Vec<String>),
    Number(i64),
    SizeBytes(u64),
    Timestamp(u32),
    Bool(bool),
    Duration(RelativeDuration),
}
```

### 16.7 Sort

```rust
#[derive(Debug, Clone)]
pub struct SortSpec {
    pub field: SortField,
    pub order: SortOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortField {
    Name,
    Path,
    Size,
    Created,
    Modified,
    Accessed,
    Extension,
    Category,
    Usage,
    Depth,
    Score,
}
```

---

## 17. Tokenizer 设计

### 17.1 Token 类型

```rust
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Ident(String),
    String(String),
    Regex(String),

    Colon,
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    Tilde,

    Range,      // ..
    LParen,
    RParen,
    Comma,

    And,
    Or,
    Not,
    Minus,

    End,
}
```

### 17.2 词法规则

- 空白分隔 token。
- 双引号内保留空格。
- `/.../` 识别为 Regex。
- `AND`、`OR`、`NOT` 大小写不敏感。
- `-field:value` 等价于 `NOT field:value`。
- `size>=100MB` 应被拆成：
  - `Ident("size")`
  - `Gte`
  - `Ident("100MB")`

---

## 18. Parser 设计

建议使用 Pratt Parser 或递归下降。

优先级：

```text
OR       precedence 1
AND      precedence 2
NOT      precedence 3
TERM     precedence 4
```

### 18.1 解析入口

```rust
pub fn parse_search_query(input: &str) -> Result<SearchQuery, SearchError>;
```

### 18.2 错误类型

```rust
#[derive(Debug, Clone)]
pub struct SearchError {
    pub message: String,
    pub position: usize,
    pub hint: Option<String>,
}
```

示例错误：

```text
输入：
size>

错误：
size 缺少比较值

建议：
可以写 size>100MB 或 size:10MB..1GB
```

---

## 19. Evaluator 设计

### 19.1 评估接口

```rust
pub struct SearchContext<'a> {
    pub node: &'a FileNode,
    pub class: &'a FileClass,
}

pub fn matches_query(query: &SearchQuery, ctx: &SearchContext) -> bool;
```

### 19.2 Keyword 匹配

```rust
Term::Keyword("report")
```

默认匹配：

```text
name contains report
OR path contains report
OR extension == report
```

### 19.3 字段匹配

```rust
fn matches_field(field: Field, op: MatchOp, value: &Value, ctx: &SearchContext) -> bool;
```

### 19.4 比较匹配

```rust
fn matches_compare(field: Field, op: CompareOp, value: &Value, ctx: &SearchContext) -> bool;
```

### 19.5 范围匹配

```rust
fn matches_range(field: Field, start: Option<&Value>, end: Option<&Value>, ctx: &SearchContext) -> bool;
```

---

## 20. 索引与性能建议

### 20.1 第一版：线性扫描

对 300 万文件，简单过滤可以先线性扫描：

```rust
nodes.iter()
    .zip(classes.iter())
    .filter(|(node, class)| matches_query(&query, &SearchContext { node, class }))
```

只要每次搜索不在 UI 主线程执行，第一版可以接受。

### 20.2 后续优化

可以建立索引：

```rust
pub struct SearchIndex {
    pub by_ext: HashMap<String, Vec<u32>>,
    pub by_category: HashMap<PrimaryClass, Vec<u32>>,
    pub by_usage: HashMap<UsageClass, Vec<u32>>,
    pub by_drive: HashMap<char, Vec<u32>>,
    pub by_size_sorted: Vec<u32>,
    pub by_modified_sorted: Vec<u32>,
}
```

优化策略：

1. 如果查询中有 `ext:xxx`，先从扩展名索引取候选集。
2. 如果查询中有 `category:xxx`，先从分类索引取候选集。
3. 如果查询中有 `size>xxx`，使用按大小排序索引。
4. 最后对候选集执行完整 AST 过滤。

### 20.3 不建议第一版做全文索引

不建议一开始实现倒排全文索引。原因：

- 文件路径数量巨大。
- 内存占用高。
- 更新复杂。
- 对磁盘可视化工具来说，字段过滤更重要。

---

## 21. 查询规范化

解析前建议做：

```text
1. 去除首尾空白
2. 保留引号内原文
3. 字段名转小写
4. 操作符标准化
5. 布尔关键字大小写不敏感
```

不要直接把整个输入转小写，否则引号里的大小写会丢失。

---

## 22. 字段别名

建议支持：

```text
n       => name
p       => path
s       => size
mtime   => modified
ctime   => created
atime   => accessed
chtime  => changed
cat     => category
type    => category/group alias
extension => ext
file_id => id
```

---

## 23. 中文别名，可选

如果产品面向中文用户，可以支持中文字段：

```text
名称:报告
路径:下载
扩展名:pdf
大小>100MB
修改时间:今天
分类:媒体
用途:缓存
```

对应关系：

| 中文 | 英文字段 |
|---|---|
| 名称 | name |
| 路径 | path |
| 扩展名 | ext |
| 大小 | size |
| 创建时间 | created |
| 修改时间 | modified |
| 访问时间 | accessed |
| 分类 | category |
| 用途 | usage |
| 深度 | depth |

第一版可以不做中文字段，避免 parser 复杂化。

---

## 24. UI 提示建议

搜索框 placeholder：

```text
搜索文件名，或输入 ext:mp4 size>1GB modified:within(7d)
```

搜索帮助示例：

```text
图片：type:image
大视频：type:video size>1GB
最近修改：modified:within(7d)
可清理：is:cleanable
压缩包：category:Archive
未知大文件：is:unknown size>100MB
```

语法错误提示：

```text
无法解析 size>
是不是想输入 size>100MB？
```

---

## 25. 最小可用版本 MVP

第一版建议只实现：

```text
关键词
field:value
size 比较
time 比较
AND / OR / NOT
括号
is:xxx
sort
limit
```

第一版字段：

```text
name
path
ext
size
created
modified
accessed
category
usage
is
sort
limit
```

第一版不用实现：

```text
regex
fuzzy
中文字段
offset
复杂索引
```

---

## 26. 推荐实现顺序

### 阶段 1：基础数据结构

实现：

- `SearchQuery`
- `Expr`
- `Term`
- `Field`
- `Value`
- `SortSpec`
- `SearchError`

### 阶段 2：词法分析

实现：

```rust
pub fn tokenize(input: &str) -> Result<Vec<Token>, SearchError>;
```

### 阶段 3：语法分析

实现：

```rust
pub fn parse_search_query(input: &str) -> Result<SearchQuery, SearchError>;
```

### 阶段 4：值解析

实现：

```rust
pub fn parse_size(input: &str) -> Result<u64, SearchError>;
pub fn parse_time(input: &str, now: u32) -> Result<TimeValue, SearchError>;
pub fn parse_duration(input: &str) -> Result<RelativeDuration, SearchError>;
```

### 阶段 5：执行过滤

实现：

```rust
pub fn matches_query(query: &SearchQuery, node: &FileNode, class: &FileClass) -> bool;
```

### 阶段 6：搜索接口

实现：

```rust
pub struct SearchResult {
    pub file_id: u32,
    pub score: f32,
}

pub fn search_files(
    nodes: &[FileNode],
    classes: &[FileClass],
    input: &str,
    now: u32,
) -> Result<Vec<SearchResult>, SearchError>;
```

### 阶段 7：排序与 limit

实现：

```rust
pub fn sort_results(
    results: &mut [SearchResult],
    query: &SearchQuery,
    nodes: &[FileNode],
    classes: &[FileClass],
);
```

---

## 27. 单元测试

至少测试：

### 27.1 普通关键词

```text
report
```

应匹配：

```text
report.pdf
monthly_report.docx
```

### 27.2 扩展名

```text
ext:mp4
```

应匹配：

```text
movie.mp4
```

不应匹配：

```text
movie.mkv
```

### 27.3 大小

```text
size>100MB
```

应匹配大于 100MB 的文件。

### 27.4 时间

```text
modified:within(7d)
```

应匹配最近 7 天修改的文件。

### 27.5 布尔

```text
(ext:mp4 OR ext:mkv) size>1GB
```

应匹配大于 1GB 的 mp4/mkv。

### 27.6 NOT

```text
ext:exe NOT path:Windows
```

应排除 Windows 路径下的 exe。

### 27.7 is

```text
is:dir
is:file
is:hidden
is:metadata
```

应正确匹配属性。

### 27.8 分类

```text
category:Media
usage:DevDependency
```

应正确匹配 `FileClass`。

### 27.9 排序

```text
type:video sort:size desc limit:10
```

应返回最大的 10 个视频文件。

---

## 28. 示例最终效果

输入：

```text
(type:video OR ext:mkv) size>500MB modified:within(1y) NOT path:Temp sort:size desc limit:100
```

含义：

```text
查找：
- 视频类型文件，或者扩展名为 mkv
- 文件大小大于 500MB
- 最近一年修改过
- 路径不包含 Temp
- 按大小倒序
- 最多返回 100 个
```

---

## 29. Codex 实现请求

请根据本文档实现一个 Rust 搜索语法模块，模块路径建议：

```text
src/
└── search/
    ├── mod.rs
    ├── ast.rs
    ├── tokenizer.rs
    ├── parser.rs
    ├── value.rs
    ├── evaluator.rs
    ├── sorter.rs
    └── tests.rs
```

要求：

1. 搜索语法支持关键词、字段、比较、范围、布尔逻辑、括号。
2. 支持 `name`、`path`、`ext`、`size`、`created`、`modified`、`accessed`、`category`、`usage` 等字段。
3. 支持 `is:file`、`is:dir`、`is:hidden`、`is:system`、`is:readonly`、`is:metadata`、`is:unknown`、`is:noext`、`is:cleanable`。
4. 支持 `sort` 和 `limit`。
5. 支持大小单位 KB/MB/GB/TB/KiB/MiB/GiB/TiB。
6. 支持时间 `YYYY-MM-DD` 和 `within(7d)`、`older_than(30d)`。
7. 不要在第一版实现复杂全文索引。
8. 第一版可以线性扫描，但不能阻塞 UI 主线程。
9. 错误信息需要包含位置和提示。
10. 添加完整单元测试。
