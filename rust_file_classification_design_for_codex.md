# Rust 磁盘文件分类设计文档

> 目标场景：Windows 磁盘扫描、文件统计、Treemap、旭日图、火焰图、Top-N 图表、清理建议。  
> 核心目标：基于文件扩展名、特殊文件名和路径规则，对大量文件进行快速分类，并输出可聚合、可视化的数据结构。

---

## 1. 背景与目标

我要做一个 Rust 写的磁盘文件可视化工具，已有文件节点结构：

```rust
pub struct FileNode {
    /// 文件名
    pub name: String,
    /// 文件路径
    pub path: String,
    /// 文件大小
    pub size: u64,
    /// 是否是目录
    pub is_dir: bool,
    /// 是否是 NTFS 元文件/元目录结果
    pub is_metadata: bool,
    /// 创建时间 (Unix 时间戳, 秒)
    pub created_time: u32,
    /// 修改时间 (Unix 时间戳, 秒)
    pub modified_time: u32,
    /// 访问时间 (Unix 时间戳, 秒)
    pub accessed_time: u32,
    /// 目录深度
    pub depth: u16,
}
```

现在需要实现一个 **文件分类系统**，用于：

1. 根据扩展名快速分类文件。
2. 根据特殊文件名识别没有普通扩展名的文件。
3. 根据路径识别缓存、开发依赖、游戏资源、系统目录等。
4. 生成适合可视化的分层结构。
5. 支持 300 万级文件数量，分类逻辑必须足够轻量。
6. 将分类结果用于 Treemap、旭日图、火焰图、Top-N 横向条形图、文件大小分布图等。

---

## 2. 推荐依赖

建议使用以下 crate：

```toml
[dependencies]
phf = { version = "0.13", features = ["macros"] }
mime_guess = "2"
```

可选深度识别：

```toml
[dependencies]
infer = "0.19"
```

### 依赖说明

- `phf`：用于生成编译期静态映射表，适合扩展名到分类规则的快速查询。
- `mime_guess`：用于根据扩展名猜测 MIME 类型，可作为兜底分类。
- `infer`：用于读取文件头魔数识别真实文件类型，不建议在全盘扫描时默认启用，只建议用于深度扫描、抽样检测、扩展名伪装检测。

---

## 3. 分类体系总览

分类系统建议采用双维度模型：

```text
FileNode
├── TypeClass  文件类型分类
└── UsageClass 用途/来源分类
```

### 3.1 TypeClass：文件类型分类

用于回答：

- 这是什么类型的文件？
- 是图片、视频、代码、文档还是压缩包？
- 适合做 Treemap / 旭日图 / Top-N 扩展名统计。

### 3.2 UsageClass：用途/来源分类

用于回答：

- 这个文件来自哪里？
- 是否是缓存、构建产物、开发依赖、系统文件、游戏资源？
- 是否可能可以清理？
- 适合做清理建议和风险提示。

例如：

```text
C:/project/node_modules/react/index.js

TypeClass:
Code / SourceCode / JavaScript / js

UsageClass:
DevDependency / node_modules
```

再例如：

```text
C:/Users/xxx/AppData/Local/Temp/a.tmp

TypeClass:
System / CacheFile / tmp

UsageClass:
Cleanable / TemporaryFile
```

---

## 4. TypeClass 分层结构

建议采用 5 层：

```text
Root
└── Category 一级大类
    └── Group 二级类型
        └── Family 三级族
            └── Extension 四级扩展名
                └── File 文件
```

示例：

```text
全部文件
└── Media
    └── Image
        └── RasterImage
            └── png
                └── icon.png
```

---

## 5. 一级分类 PrimaryClass

建议定义：

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

说明：

| 分类 | 说明 |
|---|---|
| Media | 图片、视频、音频、字幕 |
| Document | PDF、Office、电子书、普通文本 |
| Code | 源码、脚本、配置、构建文件 |
| Archive | 压缩包、归档包 |
| Executable | exe、dll、msi、apk、ipa 等 |
| System | Windows 系统文件、快捷方式、系统元数据 |
| Cache | 缓存、临时文件、下载残留 |
| Database | SQLite、本地数据库、SQL dump |
| DataScience | parquet、hdf5、netcdf、matlab、GIS、科研数据 |
| Model | AI 模型文件，如 safetensors、gguf、onnx |
| Font | ttf、otf、woff 等 |
| Design | PSD、AI、CAD、3D、视频工程 |
| Game | 游戏资源、游戏包、存档 |
| DiskImage | iso、img、bin、vhd、vhdx 等 |
| Virtualization | 虚拟机、WSL、Docker、容器层 |
| Security | 证书、密钥、签名 |
| Mail | pst、ost、mbox、eml |
| Backup | bak、backup、old 等 |
| Log | log、dmp、crash、evtx、etl |
| Unknown | 有扩展名但无法识别 |
| NoExtension | 无扩展名文件 |

---

## 6. 详细分类表

### 6.1 Media

```text
Media
├── Image
│   ├── RasterImage
│   │   ├── jpg/jpeg
│   │   ├── png
│   │   ├── gif
│   │   ├── bmp
│   │   ├── tiff/tif
│   │   ├── webp
│   │   ├── heic/heif
│   │   └── avif
│   ├── VectorImage
│   │   ├── svg
│   │   ├── eps
│   │   └── emf/wmf
│   ├── RawPhoto
│   │   ├── raw
│   │   ├── cr2/cr3
│   │   ├── nef
│   │   ├── arw
│   │   ├── dng
│   │   ├── raf
│   │   └── rw2
│   └── Icon
│       ├── ico
│       └── icns
│
├── Video
│   ├── CommonVideo
│   │   ├── mp4
│   │   ├── mkv
│   │   ├── mov
│   │   ├── avi
│   │   ├── webm
│   │   ├── flv
│   │   ├── wmv
│   │   └── m4v
│   ├── ProfessionalVideo
│   │   ├── mxf
│   │   ├── mts
│   │   ├── m2ts
│   │   └── ts
│   └── Subtitle
│       ├── srt
│       ├── ass
│       ├── ssa
│       └── vtt
│
└── Audio
    ├── LossyAudio
    │   ├── mp3
    │   ├── aac
    │   ├── m4a
    │   ├── ogg
    │   ├── opus
    │   └── wma
    ├── LosslessAudio
    │   ├── flac
    │   ├── wav
    │   ├── aiff/aif
    │   ├── alac
    │   └── ape
    └── MusicProject
        ├── mid/midi
        ├── flp
        ├── als
        └── logic
```

### 6.2 Document

```text
Document
├── PDF
│   └── pdf
│
├── Office
│   ├── Word
│   │   ├── doc
│   │   ├── docx
│   │   ├── dot
│   │   └── dotx
│   ├── Excel
│   │   ├── xls
│   │   ├── xlsx
│   │   ├── xlsm
│   │   └── csv
│   ├── PowerPoint
│   │   ├── ppt
│   │   ├── pptx
│   │   ├── pps
│   │   └── ppsx
│   └── OpenDocument
│       ├── odt
│       ├── ods
│       └── odp
│
├── Text
│   ├── txt
│   ├── md
│   ├── markdown
│   ├── rtf
│   ├── nfo
│   └── readme
│
└── Ebook
    ├── epub
    ├── mobi
    ├── azw
    ├── azw3
    ├── fb2
    └── djvu
```

注意：

- `log` 建议不要放 Document/Text，而是放到独立的 Log 分类。
- `csv` 默认可以放到 Document/Office/Excel；如果用户开启开发者模式，也可以归到 Database/DataTable。

### 6.3 Code

```text
Code
├── SourceCode
│   ├── Rust
│   │   └── rs
│   ├── CCpp
│   │   ├── c
│   │   ├── h
│   │   ├── cpp
│   │   ├── cxx
│   │   ├── cc
│   │   └── hpp
│   ├── CSharp
│   │   └── cs
│   ├── Java
│   │   ├── java
│   │   └── kt/kts
│   ├── Go
│   │   └── go
│   ├── Python
│   │   ├── py
│   │   ├── pyw
│   │   └── ipynb
│   ├── JavaScript
│   │   ├── js
│   │   ├── jsx
│   │   ├── ts
│   │   └── tsx
│   ├── Web
│   │   ├── html
│   │   ├── htm
│   │   ├── css
│   │   ├── scss
│   │   └── sass
│   ├── PHP
│   │   └── php
│   ├── Ruby
│   │   └── rb
│   └── Swift
│       └── swift
│
├── Script
│   ├── sh
│   ├── bash
│   ├── zsh
│   ├── bat
│   ├── cmd
│   ├── ps1
│   ├── lua
│   └── pl
│
├── Config
│   ├── json
│   ├── jsonc
│   ├── yaml/yml
│   ├── toml
│   ├── ini
│   ├── conf
│   ├── cfg
│   ├── env
│   └── properties
│
├── MarkupData
│   ├── xml
│   ├── xhtml
│   ├── rss
│   └── atom
│
├── BuildProject
│   ├── Cargo.toml
│   ├── Cargo.lock
│   ├── package.json
│   ├── package-lock.json
│   ├── yarn.lock
│   ├── pnpm-lock.yaml
│   ├── build.gradle
│   ├── CMakeLists.txt
│   └── Makefile
│
└── BuildArtifact
    ├── obj
    ├── o
    ├── a
    ├── lib
    ├── pdb
    ├── class
    ├── jar
    ├── wasm
    └── map
```

### 6.4 Archive

```text
Archive
├── CommonArchive
│   ├── zip
│   ├── rar
│   ├── 7z
│   ├── tar
│   ├── gz
│   ├── bz2
│   ├── xz
│   ├── zst
│   └── lz
│
├── CombinedArchive
│   ├── tar.gz/tgz
│   ├── tar.bz2/tbz2
│   ├── tar.xz/txz
│   └── tar.zst
│
├── PackageArchive
│   ├── deb
│   ├── rpm
│   ├── pkg
│   ├── nupkg
│   ├── crate
│   └── gem
│
└── BackupArchive
    ├── bak
    ├── backup
    ├── old
    └── zip.old
```

### 6.5 Executable

```text
Executable
├── WindowsExecutable
│   ├── exe
│   ├── msi
│   ├── com
│   ├── scr
│   └── appx/msix
│
├── DynamicLibrary
│   ├── dll
│   ├── sys
│   ├── ocx
│   ├── so
│   └── dylib
│
├── MobileApp
│   ├── apk
│   ├── aab
│   └── ipa
│
└── Installer
    ├── msi
    ├── msix
    ├── appx
    ├── dmg
    └── pkg
```

### 6.6 System

```text
System
├── WindowsSystem
│   ├── lnk
│   ├── url
│   ├── ini
│   ├── sys
│   ├── drv
│   ├── cpl
│   └── mui
│
├── Metadata
│   ├── thumbs.db
│   ├── desktop.ini
│   ├── .DS_Store
│   └── directory
│
├── RecycleBin
│   ├── $Recycle.Bin
│   └── RECYCLER
│
└── NtfsMetadata
    ├── $MFT
    ├── $LogFile
    ├── $Bitmap
    ├── $Extend
    └── $Secure
```

### 6.7 Cache

```text
Cache
├── Temporary
│   ├── tmp
│   ├── temp
│   ├── part
│   ├── crdownload
│   └── download
│
├── BrowserCache
│   ├── Chrome Cache
│   ├── Edge Cache
│   ├── Firefox Cache
│   └── Chromium Cache
│
├── AppCache
│   ├── Electron Cache
│   ├── Shader Cache
│   ├── Thumbnail Cache
│   └── Crash Cache
│
└── DevCache
    ├── node_modules
    ├── target
    ├── .gradle
    ├── .m2
    ├── .cargo
    ├── .npm
    ├── .pnpm-store
    ├── .yarn
    ├── __pycache__
    ├── .venv
    ├── venv
    ├── dist
    ├── build
    ├── .next
    ├── .nuxt
    └── .turbo
```

### 6.8 Database

```text
Database
├── LocalDatabase
│   ├── db
│   ├── sqlite
│   ├── sqlite3
│   ├── mdb
│   └── accdb
│
├── SqlDump
│   ├── sql
│   └── dump
│
├── DataWarehouse
│   ├── parquet
│   ├── orc
│   ├── avro
│   └── arrow
│
├── DataTable
│   ├── csv
│   ├── tsv
│   └── feather
│
└── IndexData
    ├── idx
    ├── index
    ├── db-shm
    └── db-wal
```

### 6.9 DataScience

```text
DataScience
├── HDF
│   ├── hdf
│   ├── hdf5
│   └── h5
│
├── NetCDF
│   ├── nc
│   └── cdf
│
├── Matlab
│   └── mat
│
├── GIS
│   ├── shp
│   ├── shx
│   ├── dbf
│   ├── geojson
│   ├── kml
│   ├── kmz
│   └── geotiff
│
└── Medical
    ├── dcm
    └── dicom
```

### 6.10 Model

```text
Model
├── MachineLearningModel
│   ├── pt
│   ├── pth
│   ├── onnx
│   ├── safetensors
│   ├── ckpt
│   ├── gguf
│   ├── tflite
│   └── pb
│
└── EmbeddingIndex
    ├── faiss
    ├── index
    └── ann
```

### 6.11 Font

```text
Font
├── DesktopFont
│   ├── ttf
│   ├── otf
│   ├── ttc
│   └── fon
│
└── WebFont
    ├── woff
    ├── woff2
    └── eot
```

### 6.12 Design

```text
Design
├── ImageDesign
│   ├── psd
│   ├── psb
│   ├── ai
│   ├── xd
│   ├── sketch
│   ├── fig
│   └── afdesign
│
├── CAD
│   ├── dwg
│   ├── dxf
│   ├── step
│   ├── stp
│   ├── iges
│   └── igs
│
├── ThreeD
│   ├── blend
│   ├── obj
│   ├── fbx
│   ├── glb
│   ├── gltf
│   ├── stl
│   ├── dae
│   └── 3ds
│
└── VideoProject
    ├── prproj
    ├── aep
    ├── veg
    └── drp
```

### 6.13 Game

```text
Game
├── GamePackage
│   ├── pak
│   ├── vpk
│   ├── wad
│   ├── big
│   ├── bundle
│   ├── asset
│   └── assets
│
├── GameSave
│   ├── sav
│   ├── save
│   ├── dat
│   └── profile
│
├── Unity
│   ├── unity
│   ├── unitypackage
│   ├── asset
│   └── prefab
│
└── Unreal
    ├── uasset
    ├── umap
    ├── pak
    └── uproject
```

注意：

- `dat`、`bin`、`asset`、`bundle` 都比较暧昧。
- 如果路径包含 Steam、Epic Games、Games、AppData/LocalLow，可以提高 Game 置信度。

### 6.14 DiskImage

```text
DiskImage
├── OpticalImage
│   ├── iso
│   ├── cue
│   ├── bin
│   └── mdf/mds
│
├── VirtualDisk
│   ├── vhd
│   ├── vhdx
│   ├── vmdk
│   ├── vdi
│   └── qcow2
│
└── ContainerImage
    ├── img
    ├── raw
    └── squashfs
```

### 6.15 Virtualization

```text
Virtualization
├── VirtualMachine
│   ├── vhd
│   ├── vhdx
│   ├── vmdk
│   ├── vdi
│   └── qcow2
│
├── Wsl
│   └── ext4.vhdx
│
├── Docker
│   ├── overlay2
│   ├── docker layer
│   └── container cache
│
└── Infrastructure
    ├── tf
    ├── tfvars
    ├── hcl
    ├── Dockerfile
    ├── docker-compose.yml
    └── compose.yaml
```

### 6.16 Security

```text
Security
├── Certificate
│   ├── crt
│   ├── cer
│   ├── der
│   └── pem
│
├── PrivateKey
│   ├── key
│   ├── ppk
│   └── asc
│
├── Keystore
│   ├── pfx
│   ├── p12
│   ├── jks
│   └── keystore
│
└── Signature
    ├── sig
    ├── asc
    └── gpg
```

### 6.17 Mail

```text
Mail
├── Mailbox
│   ├── pst
│   ├── ost
│   ├── mbox
│   └── eml
│
└── Message
    ├── msg
    └── emlx
```

### 6.18 Backup

```text
Backup
├── SimpleBackup
│   ├── bak
│   ├── backup
│   ├── old
│   └── orig
│
├── PhoneBackup
│   ├── iTunes backup
│   └── Android backup
│
└── SystemBackup
    ├── wbcat
    ├── tib
    └── mrimg
```

### 6.19 Log

```text
Log
├── PlainLog
│   ├── log
│   ├── trace
│   └── out
│
├── CrashDump
│   ├── dmp
│   ├── mdmp
│   ├── dump
│   └── crash
│
└── Diagnostic
    ├── etl
    ├── evtx
    └── wer
```

---

## 7. UsageClass 设计

用途分类主要靠路径规则，而不是扩展名。

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UsageClass {
    Normal,
    UserDocument,
    SystemFile,
    TemporaryFile,
    BrowserCache,
    AppCache,
    DevDependency,
    BuildArtifact,
    GameData,
    VirtualMachineData,
    WslData,
    DockerData,
    RecycleBin,
    BackupData,
    MailData,
    Cleanable,
    Unknown,
}
```

### 7.1 常见路径规则

```text
AppData/Local/Temp              => TemporaryFile / Cleanable
Windows/Temp                    => TemporaryFile / Cleanable
$Recycle.Bin                    => RecycleBin / Cleanable
node_modules                    => DevDependency
target/debug                    => BuildArtifact
target/release                  => BuildArtifact
.gradle                         => DevDependency
.m2                             => DevDependency
.cargo                          => DevDependency
.npm                            => DevDependency
.pnpm-store                     => DevDependency
.yarn                           => DevDependency
__pycache__                     => BuildArtifact / Cleanable
.venv                           => DevDependency
venv                            => DevDependency
dist                            => BuildArtifact
build                           => BuildArtifact
.next                           => BuildArtifact
.nuxt                           => BuildArtifact
.turbo                          => BuildArtifact
Steam/steamapps                 => GameData
Epic Games                      => GameData
AppData/LocalLow                => GameData
Google/Chrome/User Data         => BrowserCache
Microsoft/Edge/User Data        => BrowserCache
Mozilla/Firefox                 => BrowserCache
DockerDesktop                   => DockerData
docker/overlay2                 => DockerData
LocalState/ext4.vhdx            => WslData
VirtualBox VMs                  => VirtualMachineData
VMware                          => VirtualMachineData
```

---

## 8. Rust 数据结构设计

### 8.1 分类 ID

为减少内存占用，分类节点建议使用小整数 ID。

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CategoryId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CategoryLevel {
    Root,
    Category,
    Group,
    Family,
    Extension,
}
```

### 8.2 分类节点

```rust
#[derive(Debug)]
pub struct CategoryNode {
    pub id: CategoryId,
    pub parent: Option<CategoryId>,
    pub level: CategoryLevel,

    /// 显示名称，例如 "图片"、"视频"、"PDF"
    pub name: &'static str,

    /// 程序内部使用，例如 "media.image.raster"
    pub key: &'static str,

    /// 可选图标，例如 "image"、"video"、"code"
    pub icon: &'static str,

    /// UI 颜色分组，不在核心逻辑里写死具体颜色
    pub color_group: &'static str,
}
```

### 8.3 文件分类结果

```rust
#[derive(Debug, Clone, Copy)]
pub struct FileClass {
    pub category: CategoryId,
    pub group: CategoryId,
    pub family: CategoryId,
    pub extension: CategoryId,

    pub primary: PrimaryClass,
    pub usage: UsageClass,

    /// 置信度：0~100
    pub confidence: u8,

    /// 是否由路径规则修正过
    pub path_adjusted: bool,

    /// 是否由特殊文件名规则识别
    pub filename_matched: bool,

    /// 是否由复合扩展名规则识别
    pub compound_ext_matched: bool,
}
```

### 8.4 扩展名规则

```rust
pub struct ExtensionRule {
    pub ext: &'static str,

    pub category: CategoryId,
    pub group: CategoryId,
    pub family: CategoryId,
    pub extension: CategoryId,

    pub primary: PrimaryClass,
    pub confidence: u8,
}
```

### 8.5 文件名规则

```rust
pub struct FileNameRule {
    pub name: &'static str,
    pub class: FileClass,
}
```

### 8.6 路径规则

```rust
pub struct PathRule {
    pub pattern: &'static str,
    pub usage: UsageClass,
    pub primary_override: Option<PrimaryClass>,
    pub confidence_boost: u8,
}
```

---

## 9. 分类流程

分类优先级建议如下：

```text
FileNode
  ↓
1. NTFS 元文件 / is_metadata
  ↓
2. 目录处理
  ↓
3. 特殊文件名规则
  ↓
4. 路径规则
  ↓
5. 复合扩展名规则
  ↓
6. 普通扩展名规则
  ↓
7. mime_guess 兜底
  ↓
8. NoExtension / Unknown
```

### 9.1 伪代码

```rust
pub fn classify_file(node: &FileNode) -> FileClass {
    // 1. NTFS 元数据优先
    if node.is_metadata {
        return class_ntfs_metadata(node);
    }

    // 2. 目录单独处理
    if node.is_dir {
        return class_directory(node);
    }

    // 3. 特殊文件名，例如 Dockerfile、Makefile、Cargo.lock
    if let Some(class) = classify_by_file_name(&node.name) {
        return apply_path_rule_if_needed(node, class);
    }

    // 4. 复合扩展名，例如 tar.gz、db-wal、d.ts
    if let Some(ext) = compound_extension(&node.name) {
        if let Some(rule) = EXT_RULES.get(ext) {
            let class = rule.to_class(true);
            return apply_path_rule_if_needed(node, class);
        }
    }

    // 5. 普通扩展名
    if let Some(ext) = normal_extension(&node.name) {
        if let Some(rule) = EXT_RULES.get(ext) {
            let class = rule.to_class(false);
            return apply_path_rule_if_needed(node, class);
        }
    }

    // 6. mime_guess 兜底
    if let Some(class) = classify_by_mime_guess(&node.name) {
        return apply_path_rule_if_needed(node, class);
    }

    // 7. 无扩展名
    if !node.name.contains('.') {
        return apply_path_rule_if_needed(node, class_no_extension());
    }

    // 8. 未知
    apply_path_rule_if_needed(node, class_unknown())
}
```

---

## 10. 特殊文件名规则

需要支持大小写不敏感匹配，统一转小写后查询。

```rust
use phf::phf_map;

static FILE_NAME_RULES: phf::Map<&'static str, FileClass> = phf_map! {
    "makefile" => CLASS_CODE_BUILD,
    "dockerfile" => CLASS_CODE_CONFIG,
    "license" => CLASS_DOCUMENT_TEXT,
    "readme" => CLASS_DOCUMENT_TEXT,
    "changelog" => CLASS_DOCUMENT_TEXT,
    ".gitignore" => CLASS_CODE_CONFIG,
    ".gitattributes" => CLASS_CODE_CONFIG,
    ".env" => CLASS_CODE_CONFIG,
    "cargo.lock" => CLASS_CODE_BUILD,
    "cargo.toml" => CLASS_CODE_BUILD,
    "package.json" => CLASS_CODE_BUILD,
    "package-lock.json" => CLASS_CODE_BUILD,
    "yarn.lock" => CLASS_CODE_BUILD,
    "pnpm-lock.yaml" => CLASS_CODE_BUILD,
    "tsconfig.json" => CLASS_CODE_CONFIG,
    "vite.config.ts" => CLASS_CODE_CONFIG,
    "webpack.config.js" => CLASS_CODE_CONFIG,
};
```

---

## 11. 复合扩展名规则

普通 `Path::extension()` 只能取最后一段，例如：

```text
archive.tar.gz => gz
```

但实际更应该识别为：

```text
tar.gz
```

建议支持：

```rust
static COMPOUND_EXTENSIONS: &[&str] = &[
    "tar.gz",
    "tar.bz2",
    "tar.xz",
    "tar.zst",
    "tgz",
    "tbz2",
    "txz",
    "min.js",
    "d.ts",
    "test.ts",
    "spec.ts",
    "db-wal",
    "db-shm",
    "sqlite-wal",
    "sqlite-shm",
    "ext4.vhdx",
];
```

实现建议：

```rust
pub fn compound_extension(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();

    for ext in COMPOUND_EXTENSIONS {
        let suffix = format!(".{}", ext);
        if lower.ends_with(&suffix) {
            return Some(*ext);
        }
    }

    None
}
```

性能优化：

- 不要在热路径中频繁 `format!`。
- 可以预先存储带点后缀，例如 `.tar.gz`。
- 或者按最后几个 `.` 位置解析，而不是遍历所有复合扩展名。

---

## 12. 路径规则建议

路径规则不要太多，优先保留高价值规则。

```rust
static PATH_RULES: &[PathRule] = &[
    PathRule {
        pattern: "node_modules",
        usage: UsageClass::DevDependency,
        primary_override: Some(PrimaryClass::Cache),
        confidence_boost: 10,
    },
    PathRule {
        pattern: "target/debug",
        usage: UsageClass::BuildArtifact,
        primary_override: Some(PrimaryClass::Cache),
        confidence_boost: 10,
    },
    PathRule {
        pattern: "target/release",
        usage: UsageClass::BuildArtifact,
        primary_override: Some(PrimaryClass::Cache),
        confidence_boost: 10,
    },
    PathRule {
        pattern: "appdata/local/temp",
        usage: UsageClass::TemporaryFile,
        primary_override: Some(PrimaryClass::Cache),
        confidence_boost: 15,
    },
    PathRule {
        pattern: "$recycle.bin",
        usage: UsageClass::RecycleBin,
        primary_override: Some(PrimaryClass::System),
        confidence_boost: 20,
    },
    PathRule {
        pattern: "steam/steamapps",
        usage: UsageClass::GameData,
        primary_override: Some(PrimaryClass::Game),
        confidence_boost: 15,
    },
    PathRule {
        pattern: "localstate/ext4.vhdx",
        usage: UsageClass::WslData,
        primary_override: Some(PrimaryClass::Virtualization),
        confidence_boost: 20,
    },
];
```

路径归一化建议：

```rust
pub fn normalize_path_for_match(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}
```

注意：

- 全盘扫描时不要对每个文件做太复杂的正则。
- 优先使用小写字符串 contains。
- 路径规则数量控制在几十条。
- 如果路径规则越来越多，可以考虑构建 Trie 或 Aho-Corasick。

---

## 13. 静态扩展名表实现示例

示例只列部分，实际实现时应覆盖文档中的分类表。

```rust
use phf::phf_map;

static EXT_RULES: phf::Map<&'static str, ExtensionRule> = phf_map! {
    // Image
    "jpg" | "jpeg" => ExtensionRule {
        ext: "jpg",
        category: CAT_MEDIA,
        group: GROUP_IMAGE,
        family: FAMILY_RASTER_IMAGE,
        extension: EXT_JPG,
        primary: PrimaryClass::Media,
        confidence: 95,
    },
    "png" => ExtensionRule {
        ext: "png",
        category: CAT_MEDIA,
        group: GROUP_IMAGE,
        family: FAMILY_RASTER_IMAGE,
        extension: EXT_PNG,
        primary: PrimaryClass::Media,
        confidence: 95,
    },
    "webp" => ExtensionRule {
        ext: "webp",
        category: CAT_MEDIA,
        group: GROUP_IMAGE,
        family: FAMILY_RASTER_IMAGE,
        extension: EXT_WEBP,
        primary: PrimaryClass::Media,
        confidence: 95,
    },

    // Video
    "mp4" => ExtensionRule {
        ext: "mp4",
        category: CAT_MEDIA,
        group: GROUP_VIDEO,
        family: FAMILY_COMMON_VIDEO,
        extension: EXT_MP4,
        primary: PrimaryClass::Media,
        confidence: 95,
    },
    "mkv" => ExtensionRule {
        ext: "mkv",
        category: CAT_MEDIA,
        group: GROUP_VIDEO,
        family: FAMILY_COMMON_VIDEO,
        extension: EXT_MKV,
        primary: PrimaryClass::Media,
        confidence: 95,
    },

    // Code
    "rs" => ExtensionRule {
        ext: "rs",
        category: CAT_CODE,
        group: GROUP_SOURCE_CODE,
        family: FAMILY_RUST,
        extension: EXT_RS,
        primary: PrimaryClass::Code,
        confidence: 95,
    },
    "js" => ExtensionRule {
        ext: "js",
        category: CAT_CODE,
        group: GROUP_SOURCE_CODE,
        family: FAMILY_JAVASCRIPT,
        extension: EXT_JS,
        primary: PrimaryClass::Code,
        confidence: 90,
    },
    "ts" => ExtensionRule {
        ext: "ts",
        category: CAT_CODE,
        group: GROUP_SOURCE_CODE,
        family: FAMILY_JAVASCRIPT,
        extension: EXT_TS,
        primary: PrimaryClass::Code,
        confidence: 90,
    },

    // Archive
    "zip" => ExtensionRule {
        ext: "zip",
        category: CAT_ARCHIVE,
        group: GROUP_COMMON_ARCHIVE,
        family: FAMILY_COMMON_ARCHIVE,
        extension: EXT_ZIP,
        primary: PrimaryClass::Archive,
        confidence: 95,
    },
    "7z" => ExtensionRule {
        ext: "7z",
        category: CAT_ARCHIVE,
        group: GROUP_COMMON_ARCHIVE,
        family: FAMILY_COMMON_ARCHIVE,
        extension: EXT_7Z,
        primary: PrimaryClass::Archive,
        confidence: 95,
    },

    // AI model
    "safetensors" => ExtensionRule {
        ext: "safetensors",
        category: CAT_MODEL,
        group: GROUP_ML_MODEL,
        family: FAMILY_ML_MODEL,
        extension: EXT_SAFETENSORS,
        primary: PrimaryClass::Model,
        confidence: 95,
    },
    "gguf" => ExtensionRule {
        ext: "gguf",
        category: CAT_MODEL,
        group: GROUP_ML_MODEL,
        family: FAMILY_ML_MODEL,
        extension: EXT_GGUF,
        primary: PrimaryClass::Model,
        confidence: 95,
    },

    // Virtualization
    "vhdx" => ExtensionRule {
        ext: "vhdx",
        category: CAT_DISK_IMAGE,
        group: GROUP_VIRTUAL_DISK,
        family: FAMILY_VIRTUAL_DISK,
        extension: EXT_VHDX,
        primary: PrimaryClass::DiskImage,
        confidence: 95,
    },
};
```

---

## 14. MIME guess 兜底

`mime_guess` 只根据扩展名猜测，不读取文件内容。它适合作为兜底，但不要把它当成真实文件校验。

```rust
pub fn classify_by_mime_guess(name: &str) -> Option<FileClass> {
    let mime = mime_guess::from_path(name).first_or_octet_stream();

    match mime.type_().as_str() {
        "image" => Some(CLASS_MEDIA_IMAGE_UNKNOWN),
        "video" => Some(CLASS_MEDIA_VIDEO_UNKNOWN),
        "audio" => Some(CLASS_MEDIA_AUDIO_UNKNOWN),
        "text" => Some(CLASS_DOCUMENT_TEXT),
        "font" => Some(CLASS_FONT_UNKNOWN),
        "application" => match mime.subtype().as_str() {
            "pdf" => Some(CLASS_DOCUMENT_PDF),
            "zip" | "gzip" | "x-7z-compressed" | "x-rar-compressed" | "x-tar" => {
                Some(CLASS_ARCHIVE_UNKNOWN)
            }
            _ => None,
        },
        _ => None,
    }
}
```

---

## 15. 聚合统计结构

为了可视化，需要边扫描边聚合。

```rust
#[derive(Debug, Default, Clone)]
pub struct CategoryStats {
    pub file_count: u64,
    pub dir_count: u64,
    pub total_size: u64,

    pub created_min: Option<u32>,
    pub created_max: Option<u32>,
    pub modified_min: Option<u32>,
    pub modified_max: Option<u32>,

    pub largest_file_id: Option<u32>,
    pub largest_file_size: u64,
}
```

分类索引：

```rust
pub struct ClassificationIndex {
    pub by_category: Vec<CategoryStats>,
    pub by_group: Vec<CategoryStats>,
    pub by_family: Vec<CategoryStats>,
    pub by_extension: Vec<CategoryStats>,
    pub by_usage: Vec<CategoryStats>,
}
```

更新统计：

```rust
pub fn update_stats(index: &mut ClassificationIndex, node: &FileNode, class: FileClass) {
    let size = node.size;

    update_one(&mut index.by_category[class.category.0 as usize], node, size);
    update_one(&mut index.by_group[class.group.0 as usize], node, size);
    update_one(&mut index.by_family[class.family.0 as usize], node, size);
    update_one(&mut index.by_extension[class.extension.0 as usize], node, size);

    // UsageClass 如果用 enum，可以转 usize
    update_one(&mut index.by_usage[class.usage as usize], node, size);
}

fn update_one(stats: &mut CategoryStats, node: &FileNode, size: u64) {
    if node.is_dir {
        stats.dir_count += 1;
    } else {
        stats.file_count += 1;
    }

    stats.total_size += size;

    stats.created_min = Some(stats.created_min.map_or(node.created_time, |v| v.min(node.created_time)));
    stats.created_max = Some(stats.created_max.map_or(node.created_time, |v| v.max(node.created_time)));
    stats.modified_min = Some(stats.modified_min.map_or(node.modified_time, |v| v.min(node.modified_time)));
    stats.modified_max = Some(stats.modified_max.map_or(node.modified_time, |v| v.max(node.modified_time)));

    if size > stats.largest_file_size {
        stats.largest_file_size = size;
        stats.largest_file_id = Some(node.file_id);
    }
}
```

---

## 16. 面向可视化的输出结构

建议导出统一树节点：

```rust
#[derive(Debug, Clone)]
pub struct VizNode {
    pub id: String,
    pub name: String,
    pub value: u64,
    pub file_count: u64,
    pub children: Vec<VizNode>,
}
```

### 16.1 Treemap 默认层级

```text
Root
└── Category
    └── Group
        └── Family
            └── Extension
```

### 16.2 旭日图默认层级

```text
Root / Category / Group / Family / Extension
```

### 16.3 火焰图/冰柱图模式

支持两个模式：

```text
路径模式:
C: / Users / xxx / Downloads / file.zip

分类模式:
Root / Archive / CommonArchive / zip
```

### 16.4 Top-N 横向条形图

支持维度：

```text
Top Extensions by Size
Top Categories by Size
Top Folders by Size
Top File Names by Size
Top UsageClass by Size
```

---

## 17. Unknown 反馈机制

不要追求一开始覆盖所有扩展名，而是要设计 Unknown 统计面板。

建议输出：

```rust
#[derive(Debug, Default)]
pub struct UnknownExtensionStats {
    pub ext: String,
    pub file_count: u64,
    pub total_size: u64,
    pub example_file_id: Option<u32>,
}
```

排序优先级：

```text
1. total_size DESC
2. file_count DESC
```

这样用户可以看到：

```text
未知扩展名 .abc，占用 12.3GB，包含 139 个文件
```

后续可以把这些扩展名补进规则表。

---

## 18. 用户自定义规则

建议预留用户自定义分类：

```rust
#[derive(Debug, Clone)]
pub struct UserRule {
    pub pattern: String,
    pub match_kind: UserRuleMatchKind,
    pub primary: PrimaryClass,
    pub usage: Option<UsageClass>,
}

#[derive(Debug, Clone, Copy)]
pub enum UserRuleMatchKind {
    Extension,
    FileName,
    PathContains,
}
```

自定义规则优先级建议：

```text
用户规则 > 内置特殊规则 > 内置路径规则 > 扩展名规则 > MIME 兜底 > Unknown
```

---

## 19. 性能建议

目标：300 万文件级别不卡顿。

### 19.1 不建议

- 不要默认读取文件内容。
- 不要对每个文件跑大量正则。
- 不要给每个文件存多份路径字符串。
- 不要为每个文件都分配复杂的分类树对象。
- 不要在热路径中频繁创建临时 String。

### 19.2 建议

- 扩展名分类使用 `phf` 静态表。
- 分类结果用小整数 ID。
- 文件节点和分类结果分离存储。
- 扫描时边分类边聚合。
- UI 只渲染聚合结果，文件列表使用虚拟滚动。
- 路径规则控制在几十条。
- 深度识别 `infer` 只在用户主动触发或抽样时使用。

### 19.3 推荐存储形态

```rust
pub struct FileClassIndex {
    pub file_id_to_class: Vec<FileClass>,
}
```

即：

```text
FileNode 原始数据一份
分类结果单独一份
聚合统计单独一份
```

---

## 20. 实现任务清单

请 Codex 按以下步骤实现。

### 阶段 1：基础类型

实现：

- `PrimaryClass`
- `UsageClass`
- `CategoryId`
- `CategoryLevel`
- `CategoryNode`
- `FileClass`
- `ExtensionRule`
- `PathRule`
- `CategoryStats`
- `ClassificationIndex`

### 阶段 2：分类规则表

实现：

- `EXT_RULES`
- `FILE_NAME_RULES`
- `COMPOUND_EXTENSIONS`
- `PATH_RULES`

要求：

- 使用 `phf_map!`
- 扩展名统一小写匹配
- 文件名统一小写匹配
- 路径统一 `\` 到 `/`，并转小写

### 阶段 3：分类函数

实现：

```rust
pub fn classify_file(node: &FileNode) -> FileClass;
pub fn classify_by_file_name(name: &str) -> Option<FileClass>;
pub fn compound_extension(name: &str) -> Option<&'static str>;
pub fn normal_extension(name: &str) -> Option<String>;
pub fn classify_by_extension(ext: &str) -> Option<FileClass>;
pub fn classify_by_mime_guess(name: &str) -> Option<FileClass>;
pub fn apply_path_rule_if_needed(node: &FileNode, class: FileClass) -> FileClass;
```

### 阶段 4：聚合函数

实现：

```rust
pub fn update_stats(index: &mut ClassificationIndex, node: &FileNode, class: FileClass);
pub fn build_classification_index(nodes: &[FileNode]) -> ClassificationIndex;
```

### 阶段 5：可视化导出

实现：

```rust
pub fn export_type_tree(index: &ClassificationIndex) -> VizNode;
pub fn export_usage_tree(index: &ClassificationIndex) -> VizNode;
pub fn export_top_extensions(index: &ClassificationIndex, limit: usize) -> Vec<TopItem>;
pub fn export_top_usage(index: &ClassificationIndex, limit: usize) -> Vec<TopItem>;
```

### 阶段 6：测试

至少添加测试：

1. `foo.png` => Media / Image / RasterImage / png
2. `movie.mkv` => Media / Video / CommonVideo / mkv
3. `main.rs` => Code / SourceCode / Rust / rs
4. `archive.tar.gz` => Archive / CombinedArchive / tar.gz
5. `Dockerfile` => Code / Config
6. `Makefile` => Code / BuildProject
7. `Cargo.lock` => Code / BuildProject
8. `model.safetensors` => Model / MachineLearningModel
9. `ubuntu.ext4.vhdx` => Virtualization / Wsl 或 DiskImage / VirtualDisk
10. `C:/project/node_modules/react/index.js` => TypeClass Code，UsageClass DevDependency
11. `C:/Users/a/AppData/Local/Temp/a.tmp` => UsageClass TemporaryFile
12. 无扩展名文件 => NoExtension
13. 未知扩展名 `.abcxyz` => Unknown

---

## 21. 覆盖率目标

该分类系统目标覆盖：

```text
普通 Windows 用户：80% ~ 95% 常见文件类型
程序员电脑：85% ~ 95% 常见文件类型
游戏玩家电脑：75% ~ 90% 常见文件类型
专业设计 / 科研 / 企业工作站：60% ~ 85%
```

注意：这些是经验目标，不是严格统计。

真正产品中应重点关注：

```text
1. 大文件是否识别准确
2. 常见文件是否归类合理
3. 缓存 / 临时文件 / 构建产物是否能识别
4. Unknown 是否可解释
5. 用户是否可以自定义规则
```

---

## 22. 最终实现原则

核心原则：

```text
扩展名分类要快
路径规则要少而准
Unknown 要可统计
用户规则要可覆盖默认规则
深度识别不要默认全盘开启
分类结果要能直接服务可视化
```

最终期望：

```text
Root
└── Category
    └── Group
        └── Family
            └── Extension
```

同时每个文件还带有：

```text
UsageClass
```

这样既能做文件类型统计，也能做清理建议。

---

## 23. 建议模块结构

建议 Codex 生成如下 Rust 模块：

```text
src/
├── file_classification/
│   ├── mod.rs
│   ├── types.rs
│   ├── rules.rs
│   ├── classifier.rs
│   ├── stats.rs
│   ├── export.rs
│   └── tests.rs
```

### mod.rs

```rust
pub mod types;
pub mod rules;
pub mod classifier;
pub mod stats;
pub mod export;

pub use types::*;
pub use classifier::*;
pub use stats::*;
pub use export::*;
```

---

## 24. Codex 实现请求

请根据本文档实现一个 Rust 文件分类模块，要求：

1. 代码可编译。
2. 使用 `phf` 实现静态规则表。
3. 使用 `mime_guess` 作为扩展名兜底。
4. 不默认读取文件内容。
5. 分类函数需要足够轻量，适合数百万文件。
6. 支持 TypeClass 和 UsageClass 双分类。
7. 支持复合扩展名。
8. 支持特殊文件名。
9. 支持路径规则修正。
10. 支持聚合统计和可视化导出。
11. 添加单元测试覆盖主要场景。
12. 保留后续接入 `infer` 深度识别的接口，但不要默认启用。

请优先实现可运行版本，再逐步补全扩展名规则。
