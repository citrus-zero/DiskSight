#![allow(dead_code)]

use super::types::*;
use phf::phf_map;

pub const CAT_MEDIA: CategoryId = CategoryId(1);
pub const CAT_DOCUMENT: CategoryId = CategoryId(2);
pub const CAT_CODE: CategoryId = CategoryId(3);
pub const CAT_ARCHIVE: CategoryId = CategoryId(4);
pub const CAT_EXECUTABLE: CategoryId = CategoryId(5);
pub const CAT_SYSTEM: CategoryId = CategoryId(6);
pub const CAT_CACHE: CategoryId = CategoryId(7);
pub const CAT_DATABASE: CategoryId = CategoryId(8);
pub const CAT_DATASCIENCE: CategoryId = CategoryId(9);
pub const CAT_MODEL: CategoryId = CategoryId(10);
pub const CAT_FONT: CategoryId = CategoryId(11);
pub const CAT_DESIGN: CategoryId = CategoryId(12);
pub const CAT_GAME: CategoryId = CategoryId(13);
pub const CAT_DISK_IMAGE: CategoryId = CategoryId(14);
pub const CAT_VIRTUALIZATION: CategoryId = CategoryId(15);
pub const CAT_SECURITY: CategoryId = CategoryId(16);
pub const CAT_MAIL: CategoryId = CategoryId(17);
pub const CAT_BACKUP: CategoryId = CategoryId(18);
pub const CAT_LOG: CategoryId = CategoryId(19);
pub const CAT_UNKNOWN: CategoryId = CategoryId(20);
pub const CAT_NO_EXTENSION: CategoryId = CategoryId(21);

pub const GROUP_IMAGE: CategoryId = CategoryId(101);
pub const GROUP_VIDEO: CategoryId = CategoryId(102);
pub const GROUP_AUDIO: CategoryId = CategoryId(103);
pub const GROUP_DOCUMENT: CategoryId = CategoryId(201);
pub const GROUP_SOURCE_CODE: CategoryId = CategoryId(301);
pub const GROUP_SCRIPT: CategoryId = CategoryId(302);
pub const GROUP_CONFIG: CategoryId = CategoryId(303);
pub const GROUP_BUILD_PROJECT: CategoryId = CategoryId(304);
pub const GROUP_ARCHIVE: CategoryId = CategoryId(401);
pub const GROUP_EXECUTABLE: CategoryId = CategoryId(501);
pub const GROUP_SYSTEM: CategoryId = CategoryId(601);
pub const GROUP_CACHE: CategoryId = CategoryId(701);
pub const GROUP_DATABASE: CategoryId = CategoryId(801);
pub const GROUP_DATA: CategoryId = CategoryId(901);
pub const GROUP_MODEL: CategoryId = CategoryId(1001);
pub const GROUP_FONT: CategoryId = CategoryId(1101);
pub const GROUP_DESIGN: CategoryId = CategoryId(1201);
pub const GROUP_GAME: CategoryId = CategoryId(1301);
pub const GROUP_DISK_IMAGE: CategoryId = CategoryId(1401);
pub const GROUP_VIRTUALIZATION: CategoryId = CategoryId(1501);
pub const GROUP_SECURITY: CategoryId = CategoryId(1601);
pub const GROUP_MAIL: CategoryId = CategoryId(1701);
pub const GROUP_BACKUP: CategoryId = CategoryId(1801);
pub const GROUP_LOG: CategoryId = CategoryId(1901);
pub const GROUP_UNKNOWN: CategoryId = CategoryId(2001);
pub const GROUP_NO_EXTENSION: CategoryId = CategoryId(2101);

pub const FAMILY_RASTER_IMAGE: CategoryId = CategoryId(10001);
pub const FAMILY_VECTOR_IMAGE: CategoryId = CategoryId(10002);
pub const FAMILY_COMMON_VIDEO: CategoryId = CategoryId(10003);
pub const FAMILY_AUDIO: CategoryId = CategoryId(10004);
pub const FAMILY_DOCUMENT: CategoryId = CategoryId(10005);
pub const FAMILY_RUST: CategoryId = CategoryId(10006);
pub const FAMILY_JAVASCRIPT: CategoryId = CategoryId(10007);
pub const FAMILY_SOURCE_CODE: CategoryId = CategoryId(10008);
pub const FAMILY_CONFIG: CategoryId = CategoryId(10009);
pub const FAMILY_BUILD_PROJECT: CategoryId = CategoryId(10010);
pub const FAMILY_COMMON_ARCHIVE: CategoryId = CategoryId(10011);
pub const FAMILY_COMBINED_ARCHIVE: CategoryId = CategoryId(10012);
pub const FAMILY_EXECUTABLE: CategoryId = CategoryId(10013);
pub const FAMILY_SYSTEM: CategoryId = CategoryId(10014);
pub const FAMILY_CACHE: CategoryId = CategoryId(10015);
pub const FAMILY_DATABASE: CategoryId = CategoryId(10016);
pub const FAMILY_DATA: CategoryId = CategoryId(10017);
pub const FAMILY_ML_MODEL: CategoryId = CategoryId(10018);
pub const FAMILY_FONT: CategoryId = CategoryId(10019);
pub const FAMILY_DESIGN: CategoryId = CategoryId(10020);
pub const FAMILY_GAME: CategoryId = CategoryId(10021);
pub const FAMILY_DISK_IMAGE: CategoryId = CategoryId(10022);
pub const FAMILY_WSL: CategoryId = CategoryId(10023);
pub const FAMILY_SECURITY: CategoryId = CategoryId(10024);
pub const FAMILY_MAIL: CategoryId = CategoryId(10025);
pub const FAMILY_BACKUP: CategoryId = CategoryId(10026);
pub const FAMILY_LOG: CategoryId = CategoryId(10027);
pub const FAMILY_UNKNOWN: CategoryId = CategoryId(10028);
pub const FAMILY_NO_EXTENSION: CategoryId = CategoryId(10029);

pub const EXT_DYNAMIC: CategoryId = CategoryId(50_000);

macro_rules! rule {
    ($ext:literal, $cat:ident, $group:ident, $family:ident, $cat_name:literal, $group_name:literal, $family_name:literal, $primary:ident, $confidence:literal) => {
        ExtensionRule {
            ext: $ext,
            category: $cat,
            group: $group,
            family: $family,
            extension: EXT_DYNAMIC,
            category_name: $cat_name,
            group_name: $group_name,
            family_name: $family_name,
            primary: PrimaryClass::$primary,
            confidence: $confidence,
        }
    };
}

macro_rules! name_rule {
    ($cat:ident, $group:ident, $family:ident, $cat_name:literal, $group_name:literal, $family_name:literal, $ext_name:literal, $primary:ident, $confidence:literal) => {
        FileNameRule {
            category: $cat,
            group: $group,
            family: $family,
            extension: EXT_DYNAMIC,
            category_name: $cat_name,
            group_name: $group_name,
            family_name: $family_name,
            extension_name: $ext_name,
            primary: PrimaryClass::$primary,
            confidence: $confidence,
        }
    };
}

pub static EXT_RULES: phf::Map<&'static str, ExtensionRule> = phf_map! {
    "jpg" => rule!("jpg", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 95),
    "jpeg" => rule!("jpeg", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 95),
    "png" => rule!("png", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 95),
    "gif" => rule!("gif", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 95),
    "bmp" => rule!("bmp", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 90),
    "tiff" => rule!("tiff", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 90),
    "tif" => rule!("tif", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 90),
    "webp" => rule!("webp", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 95),
    "heic" => rule!("heic", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 90),
    "heif" => rule!("heif", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 90),
    "avif" => rule!("avif", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "RasterImage", Media, 90),
    "svg" => rule!("svg", CAT_MEDIA, GROUP_IMAGE, FAMILY_VECTOR_IMAGE, "Media", "Image", "VectorImage", Media, 90),
    "eps" => rule!("eps", CAT_MEDIA, GROUP_IMAGE, FAMILY_VECTOR_IMAGE, "Media", "Image", "VectorImage", Media, 80),
    "emf" => rule!("emf", CAT_MEDIA, GROUP_IMAGE, FAMILY_VECTOR_IMAGE, "Media", "Image", "VectorImage", Media, 80),
    "wmf" => rule!("wmf", CAT_MEDIA, GROUP_IMAGE, FAMILY_VECTOR_IMAGE, "Media", "Image", "VectorImage", Media, 80),
    "ico" => rule!("ico", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "Icon", Media, 90),
    "icns" => rule!("icns", CAT_MEDIA, GROUP_IMAGE, FAMILY_RASTER_IMAGE, "Media", "Image", "Icon", Media, 90),
    "mp4" => rule!("mp4", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "CommonVideo", Media, 95),
    "mkv" => rule!("mkv", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "CommonVideo", Media, 95),
    "mov" => rule!("mov", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "CommonVideo", Media, 95),
    "avi" => rule!("avi", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "CommonVideo", Media, 90),
    "webm" => rule!("webm", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "CommonVideo", Media, 90),
    "flv" => rule!("flv", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "CommonVideo", Media, 80),
    "wmv" => rule!("wmv", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "CommonVideo", Media, 85),
    "m4v" => rule!("m4v", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "CommonVideo", Media, 85),
    "mxf" => rule!("mxf", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "ProfessionalVideo", Media, 85),
    "mts" => rule!("mts", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "ProfessionalVideo", Media, 80),
    "m2ts" => rule!("m2ts", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "ProfessionalVideo", Media, 80),
    "srt" => rule!("srt", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "Subtitle", Media, 80),
    "ass" => rule!("ass", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "Subtitle", Media, 75),
    "ssa" => rule!("ssa", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "Subtitle", Media, 75),
    "vtt" => rule!("vtt", CAT_MEDIA, GROUP_VIDEO, FAMILY_COMMON_VIDEO, "Media", "Video", "Subtitle", Media, 75),
    "mp3" => rule!("mp3", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "Audio", Media, 95),
    "flac" => rule!("flac", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "Audio", Media, 95),
    "wav" => rule!("wav", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "Audio", Media, 95),
    "aac" => rule!("aac", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "LossyAudio", Media, 90),
    "m4a" => rule!("m4a", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "LossyAudio", Media, 90),
    "ogg" => rule!("ogg", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "LossyAudio", Media, 85),
    "opus" => rule!("opus", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "LossyAudio", Media, 85),
    "wma" => rule!("wma", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "LossyAudio", Media, 80),
    "aiff" => rule!("aiff", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "LosslessAudio", Media, 85),
    "aif" => rule!("aif", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "LosslessAudio", Media, 85),
    "ape" => rule!("ape", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "LosslessAudio", Media, 80),
    "mid" => rule!("mid", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "MusicProject", Media, 75),
    "midi" => rule!("midi", CAT_MEDIA, GROUP_AUDIO, FAMILY_AUDIO, "Media", "Audio", "MusicProject", Media, 75),
    "pdf" => rule!("pdf", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "PDF", "PDF", Document, 95),
    "doc" => rule!("doc", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "Word", Document, 90),
    "docx" => rule!("docx", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "Word", Document, 95),
    "dot" => rule!("dot", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "Word", Document, 80),
    "dotx" => rule!("dotx", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "Word", Document, 85),
    "xls" => rule!("xls", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "Excel", Document, 90),
    "xlsx" => rule!("xlsx", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "Excel", Document, 95),
    "xlsm" => rule!("xlsm", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "Excel", Document, 90),
    "ppt" => rule!("ppt", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "PowerPoint", Document, 90),
    "pptx" => rule!("pptx", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "PowerPoint", Document, 95),
    "pps" => rule!("pps", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "PowerPoint", Document, 80),
    "ppsx" => rule!("ppsx", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "PowerPoint", Document, 85),
    "odt" => rule!("odt", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "OpenDocument", Document, 85),
    "ods" => rule!("ods", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "OpenDocument", Document, 85),
    "odp" => rule!("odp", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "OpenDocument", Document, 85),
    "txt" => rule!("txt", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Text", "Text", Document, 85),
    "md" => rule!("md", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Text", "Markdown", Document, 85),
    "markdown" => rule!("markdown", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Text", "Markdown", Document, 85),
    "rtf" => rule!("rtf", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Text", "RichText", Document, 85),
    "nfo" => rule!("nfo", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Text", "Text", Document, 70),
    "epub" => rule!("epub", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Ebook", "Ebook", Document, 90),
    "mobi" => rule!("mobi", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Ebook", "Ebook", Document, 85),
    "azw" => rule!("azw", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Ebook", "Ebook", Document, 80),
    "azw3" => rule!("azw3", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Ebook", "Ebook", Document, 85),
    "fb2" => rule!("fb2", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Ebook", "Ebook", Document, 80),
    "djvu" => rule!("djvu", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Ebook", "Ebook", Document, 80),
    "rs" => rule!("rs", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_RUST, "Code", "SourceCode", "Rust", Code, 95),
    "c" => rule!("c", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "CCpp", Code, 90),
    "h" => rule!("h", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "CCpp", Code, 90),
    "cpp" => rule!("cpp", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "CCpp", Code, 90),
    "cxx" => rule!("cxx", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "CCpp", Code, 85),
    "cc" => rule!("cc", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "CCpp", Code, 85),
    "hpp" => rule!("hpp", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "CCpp", Code, 85),
    "cs" => rule!("cs", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "CSharp", Code, 90),
    "js" => rule!("js", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_JAVASCRIPT, "Code", "SourceCode", "JavaScript", Code, 90),
    "jsx" => rule!("jsx", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_JAVASCRIPT, "Code", "SourceCode", "JavaScript", Code, 90),
    "ts" => rule!("ts", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_JAVASCRIPT, "Code", "SourceCode", "JavaScript", Code, 90),
    "tsx" => rule!("tsx", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_JAVASCRIPT, "Code", "SourceCode", "JavaScript", Code, 90),
    "d.ts" => rule!("d.ts", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_JAVASCRIPT, "Code", "SourceCode", "TypeScriptDeclaration", Code, 95),
    "min.js" => rule!("min.js", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_JAVASCRIPT, "Code", "SourceCode", "MinifiedJavaScript", Code, 85),
    "py" => rule!("py", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Python", Code, 90),
    "pyw" => rule!("pyw", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Python", Code, 85),
    "ipynb" => rule!("ipynb", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "PythonNotebook", Code, 85),
    "java" => rule!("java", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Java", Code, 90),
    "kt" => rule!("kt", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Kotlin", Code, 90),
    "kts" => rule!("kts", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Kotlin", Code, 85),
    "go" => rule!("go", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Go", Code, 90),
    "dart" => rule!("dart", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Dart", Code, 90),
    "html" => rule!("html", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Web", Code, 85),
    "htm" => rule!("htm", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Web", Code, 85),
    "css" => rule!("css", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Web", Code, 85),
    "scss" => rule!("scss", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Web", Code, 85),
    "sass" => rule!("sass", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Web", Code, 85),
    "php" => rule!("php", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "PHP", Code, 85),
    "rb" => rule!("rb", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Ruby", Code, 85),
    "swift" => rule!("swift", CAT_CODE, GROUP_SOURCE_CODE, FAMILY_SOURCE_CODE, "Code", "SourceCode", "Swift", Code, 85),
    "sh" => rule!("sh", CAT_CODE, GROUP_SCRIPT, FAMILY_SOURCE_CODE, "Code", "Script", "Shell", Code, 85),
    "bash" => rule!("bash", CAT_CODE, GROUP_SCRIPT, FAMILY_SOURCE_CODE, "Code", "Script", "Shell", Code, 85),
    "zsh" => rule!("zsh", CAT_CODE, GROUP_SCRIPT, FAMILY_SOURCE_CODE, "Code", "Script", "Shell", Code, 85),
    "bat" => rule!("bat", CAT_CODE, GROUP_SCRIPT, FAMILY_SOURCE_CODE, "Code", "Script", "Batch", Code, 85),
    "cmd" => rule!("cmd", CAT_CODE, GROUP_SCRIPT, FAMILY_SOURCE_CODE, "Code", "Script", "Batch", Code, 85),
    "ps1" => rule!("ps1", CAT_CODE, GROUP_SCRIPT, FAMILY_SOURCE_CODE, "Code", "Script", "PowerShell", Code, 85),
    "lua" => rule!("lua", CAT_CODE, GROUP_SCRIPT, FAMILY_SOURCE_CODE, "Code", "Script", "Lua", Code, 85),
    "pl" => rule!("pl", CAT_CODE, GROUP_SCRIPT, FAMILY_SOURCE_CODE, "Code", "Script", "Perl", Code, 80),
    "json" => rule!("json", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 85),
    "jsonc" => rule!("jsonc", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 85),
    "yaml" => rule!("yaml", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 85),
    "yml" => rule!("yml", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 85),
    "toml" => rule!("toml", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 85),
    "ini" => rule!("ini", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 75),
    "conf" => rule!("conf", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 75),
    "cfg" => rule!("cfg", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 75),
    "env" => rule!("env", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Env", Code, 80),
    "properties" => rule!("properties", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Config", Code, 80),
    "xml" => rule!("xml", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "MarkupData", "XML", Code, 75),
    "xhtml" => rule!("xhtml", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "MarkupData", "XML", Code, 75),
    "rss" => rule!("rss", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "MarkupData", "XML", Code, 75),
    "atom" => rule!("atom", CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "MarkupData", "XML", Code, 75),
    "tf" => rule!("tf", CAT_VIRTUALIZATION, GROUP_VIRTUALIZATION, FAMILY_CONFIG, "Virtualization", "Infrastructure", "Terraform", Virtualization, 85),
    "tfvars" => rule!("tfvars", CAT_VIRTUALIZATION, GROUP_VIRTUALIZATION, FAMILY_CONFIG, "Virtualization", "Infrastructure", "Terraform", Virtualization, 85),
    "hcl" => rule!("hcl", CAT_VIRTUALIZATION, GROUP_VIRTUALIZATION, FAMILY_CONFIG, "Virtualization", "Infrastructure", "HCL", Virtualization, 85),
    "obj" => rule!("obj", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 70),
    "o" => rule!("o", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 70),
    "a" => rule!("a", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 70),
    "lib" => rule!("lib", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 75),
    "pdb" => rule!("pdb", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 75),
    "class" => rule!("class", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 75),
    "jar" => rule!("jar", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 80),
    "wasm" => rule!("wasm", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 80),
    "map" => rule!("map", CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildArtifact", "BuildArtifact", Code, 60),
    "zip" => rule!("zip", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 95),
    "rar" => rule!("rar", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 95),
    "7z" => rule!("7z", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 95),
    "tar" => rule!("tar", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 95),
    "gz" => rule!("gz", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 85),
    "bz2" => rule!("bz2", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 85),
    "xz" => rule!("xz", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 85),
    "zst" => rule!("zst", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 85),
    "lz" => rule!("lz", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "CommonArchive", "CommonArchive", Archive, 75),
    "tar.gz" => rule!("tar.gz", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMBINED_ARCHIVE, "Archive", "CommonArchive", "CombinedArchive", Archive, 98),
    "tgz" => rule!("tgz", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMBINED_ARCHIVE, "Archive", "CommonArchive", "CombinedArchive", Archive, 95),
    "tar.bz2" => rule!("tar.bz2", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMBINED_ARCHIVE, "Archive", "CommonArchive", "CombinedArchive", Archive, 95),
    "tbz2" => rule!("tbz2", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMBINED_ARCHIVE, "Archive", "CommonArchive", "CombinedArchive", Archive, 95),
    "tar.xz" => rule!("tar.xz", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMBINED_ARCHIVE, "Archive", "CommonArchive", "CombinedArchive", Archive, 95),
    "txz" => rule!("txz", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMBINED_ARCHIVE, "Archive", "CommonArchive", "CombinedArchive", Archive, 95),
    "tar.zst" => rule!("tar.zst", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMBINED_ARCHIVE, "Archive", "CommonArchive", "CombinedArchive", Archive, 95),
    "deb" => rule!("deb", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "PackageArchive", "PackageArchive", Archive, 85),
    "rpm" => rule!("rpm", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "PackageArchive", "PackageArchive", Archive, 85),
    "pkg" => rule!("pkg", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "PackageArchive", "PackageArchive", Archive, 80),
    "nupkg" => rule!("nupkg", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "PackageArchive", "PackageArchive", Archive, 85),
    "crate" => rule!("crate", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "PackageArchive", "PackageArchive", Archive, 85),
    "gem" => rule!("gem", CAT_ARCHIVE, GROUP_ARCHIVE, FAMILY_COMMON_ARCHIVE, "Archive", "PackageArchive", "PackageArchive", Archive, 85),
    "exe" => rule!("exe", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "WindowsExecutable", "WindowsExecutable", Executable, 95),
    "dll" => rule!("dll", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "DynamicLibrary", "DynamicLibrary", Executable, 95),
    "msi" => rule!("msi", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "Installer", "Installer", Executable, 95),
    "com" => rule!("com", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "WindowsExecutable", "WindowsExecutable", Executable, 85),
    "scr" => rule!("scr", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "WindowsExecutable", "WindowsExecutable", Executable, 85),
    "appx" => rule!("appx", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "Installer", "Installer", Executable, 85),
    "msix" => rule!("msix", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "Installer", "Installer", Executable, 85),
    "ocx" => rule!("ocx", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "DynamicLibrary", "DynamicLibrary", Executable, 85),
    "so" => rule!("so", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "DynamicLibrary", "DynamicLibrary", Executable, 85),
    "dylib" => rule!("dylib", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "DynamicLibrary", "DynamicLibrary", Executable, 85),
    "apk" => rule!("apk", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "MobileApp", "MobileApp", Executable, 85),
    "aab" => rule!("aab", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "MobileApp", "MobileApp", Executable, 85),
    "ipa" => rule!("ipa", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "MobileApp", "MobileApp", Executable, 85),
    "dmg" => rule!("dmg", CAT_EXECUTABLE, GROUP_EXECUTABLE, FAMILY_EXECUTABLE, "Executable", "Installer", "Installer", Executable, 80),
    "lnk" => rule!("lnk", CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "Shortcut", System, 90),
    "url" => rule!("url", CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "Shortcut", System, 80),
    "sys" => rule!("sys", CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "WindowsSystem", System, 95),
    "drv" => rule!("drv", CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "WindowsSystem", System, 85),
    "cpl" => rule!("cpl", CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "WindowsSystem", System, 85),
    "mui" => rule!("mui", CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "WindowsSystem", System, 80),
    "tmp" => rule!("tmp", CAT_CACHE, GROUP_CACHE, FAMILY_CACHE, "Cache", "Temporary", "Temporary", Cache, 90),
    "temp" => rule!("temp", CAT_CACHE, GROUP_CACHE, FAMILY_CACHE, "Cache", "Temporary", "Temporary", Cache, 85),
    "cache" => rule!("cache", CAT_CACHE, GROUP_CACHE, FAMILY_CACHE, "Cache", "CacheFile", "CacheFile", Cache, 80),
    "part" => rule!("part", CAT_CACHE, GROUP_CACHE, FAMILY_CACHE, "Cache", "PartialDownload", "PartialDownload", Cache, 80),
    "download" => rule!("download", CAT_CACHE, GROUP_CACHE, FAMILY_CACHE, "Cache", "PartialDownload", "PartialDownload", Cache, 75),
    "crdownload" => rule!("crdownload", CAT_CACHE, GROUP_CACHE, FAMILY_CACHE, "Cache", "PartialDownload", "PartialDownload", Cache, 80),
    "db" => rule!("db", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "LocalDatabase", "LocalDatabase", Database, 80),
    "sqlite" => rule!("sqlite", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "LocalDatabase", "SQLite", Database, 95),
    "sqlite3" => rule!("sqlite3", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "LocalDatabase", "SQLite", Database, 95),
    "mdb" => rule!("mdb", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "LocalDatabase", "AccessDatabase", Database, 85),
    "accdb" => rule!("accdb", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "LocalDatabase", "AccessDatabase", Database, 85),
    "sql" => rule!("sql", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "SqlDump", "SqlDump", Database, 90),
    "dump" => rule!("dump", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "SqlDump", "SqlDump", Database, 75),
    "db-wal" => rule!("db-wal", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "IndexData", "IndexData", Database, 85),
    "db-shm" => rule!("db-shm", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "IndexData", "IndexData", Database, 85),
    "sqlite-wal" => rule!("sqlite-wal", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "IndexData", "IndexData", Database, 85),
    "sqlite-shm" => rule!("sqlite-shm", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "IndexData", "IndexData", Database, 85),
    "idx" => rule!("idx", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "IndexData", "IndexData", Database, 65),
    "index" => rule!("index", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "IndexData", "IndexData", Database, 65),
    "csv" => rule!("csv", CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Office", "Excel", Document, 80),
    "tsv" => rule!("tsv", CAT_DATABASE, GROUP_DATA, FAMILY_DATA, "Database", "DataTable", "DataTable", Database, 75),
    "feather" => rule!("feather", CAT_DATABASE, GROUP_DATA, FAMILY_DATA, "Database", "DataTable", "DataTable", Database, 85),
    "parquet" => rule!("parquet", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "DataWarehouse", "DataWarehouse", DataScience, 95),
    "orc" => rule!("orc", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "DataWarehouse", "DataWarehouse", DataScience, 85),
    "avro" => rule!("avro", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "DataWarehouse", "DataWarehouse", DataScience, 85),
    "arrow" => rule!("arrow", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "DataWarehouse", "DataWarehouse", DataScience, 85),
    "hdf" => rule!("hdf", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "HDF", "HDF", DataScience, 85),
    "hdf5" => rule!("hdf5", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "HDF", "HDF", DataScience, 85),
    "h5" => rule!("h5", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "HDF", "HDF", DataScience, 85),
    "nc" => rule!("nc", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "NetCDF", "NetCDF", DataScience, 80),
    "cdf" => rule!("cdf", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "NetCDF", "NetCDF", DataScience, 80),
    "mat" => rule!("mat", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "Matlab", "Matlab", DataScience, 80),
    "shp" => rule!("shp", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "GIS", "GIS", DataScience, 80),
    "shx" => rule!("shx", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "GIS", "GIS", DataScience, 80),
    "dbf" => rule!("dbf", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "GIS", "GIS", DataScience, 80),
    "geojson" => rule!("geojson", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "GIS", "GIS", DataScience, 80),
    "kml" => rule!("kml", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "GIS", "GIS", DataScience, 75),
    "kmz" => rule!("kmz", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "GIS", "GIS", DataScience, 75),
    "geotiff" => rule!("geotiff", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "GIS", "GIS", DataScience, 80),
    "dcm" => rule!("dcm", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "Medical", "Medical", DataScience, 80),
    "dicom" => rule!("dicom", CAT_DATASCIENCE, GROUP_DATA, FAMILY_DATA, "DataScience", "Medical", "Medical", DataScience, 80),
    "pt" => rule!("pt", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "MachineLearningModel", "MachineLearningModel", Model, 90),
    "pth" => rule!("pth", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "MachineLearningModel", "MachineLearningModel", Model, 90),
    "safetensors" => rule!("safetensors", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "MachineLearningModel", "MachineLearningModel", Model, 95),
    "ckpt" => rule!("ckpt", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "MachineLearningModel", "MachineLearningModel", Model, 90),
    "gguf" => rule!("gguf", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "MachineLearningModel", "MachineLearningModel", Model, 95),
    "onnx" => rule!("onnx", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "MachineLearningModel", "MachineLearningModel", Model, 95),
    "tflite" => rule!("tflite", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "MachineLearningModel", "MachineLearningModel", Model, 90),
    "pb" => rule!("pb", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "MachineLearningModel", "MachineLearningModel", Model, 80),
    "faiss" => rule!("faiss", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "EmbeddingIndex", "EmbeddingIndex", Model, 85),
    "ann" => rule!("ann", CAT_MODEL, GROUP_MODEL, FAMILY_ML_MODEL, "Model", "EmbeddingIndex", "EmbeddingIndex", Model, 75),
    "ttf" => rule!("ttf", CAT_FONT, GROUP_FONT, FAMILY_FONT, "Font", "DesktopFont", "DesktopFont", Font, 95),
    "otf" => rule!("otf", CAT_FONT, GROUP_FONT, FAMILY_FONT, "Font", "DesktopFont", "DesktopFont", Font, 95),
    "ttc" => rule!("ttc", CAT_FONT, GROUP_FONT, FAMILY_FONT, "Font", "DesktopFont", "DesktopFont", Font, 90),
    "fon" => rule!("fon", CAT_FONT, GROUP_FONT, FAMILY_FONT, "Font", "DesktopFont", "DesktopFont", Font, 80),
    "woff" => rule!("woff", CAT_FONT, GROUP_FONT, FAMILY_FONT, "Font", "WebFont", "WebFont", Font, 90),
    "woff2" => rule!("woff2", CAT_FONT, GROUP_FONT, FAMILY_FONT, "Font", "WebFont", "WebFont", Font, 90),
    "eot" => rule!("eot", CAT_FONT, GROUP_FONT, FAMILY_FONT, "Font", "WebFont", "WebFont", Font, 85),
    "psd" => rule!("psd", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ImageDesign", "ImageDesign", Design, 95),
    "psb" => rule!("psb", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ImageDesign", "ImageDesign", Design, 90),
    "ai" => rule!("ai", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ImageDesign", "ImageDesign", Design, 85),
    "xd" => rule!("xd", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ImageDesign", "ImageDesign", Design, 85),
    "sketch" => rule!("sketch", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ImageDesign", "ImageDesign", Design, 85),
    "fig" => rule!("fig", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ImageDesign", "ImageDesign", Design, 75),
    "afdesign" => rule!("afdesign", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ImageDesign", "ImageDesign", Design, 85),
    "dwg" => rule!("dwg", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "CAD", "CAD", Design, 90),
    "dxf" => rule!("dxf", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "CAD", "CAD", Design, 85),
    "step" => rule!("step", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "CAD", "CAD", Design, 85),
    "stp" => rule!("stp", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "CAD", "CAD", Design, 85),
    "iges" => rule!("iges", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "CAD", "CAD", Design, 80),
    "igs" => rule!("igs", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "CAD", "CAD", Design, 80),
    "blend" => rule!("blend", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ThreeD", "ThreeD", Design, 95),
    "fbx" => rule!("fbx", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ThreeD", "ThreeD", Design, 85),
    "glb" => rule!("glb", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ThreeD", "ThreeD", Design, 85),
    "gltf" => rule!("gltf", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ThreeD", "ThreeD", Design, 85),
    "stl" => rule!("stl", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ThreeD", "ThreeD", Design, 85),
    "dae" => rule!("dae", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ThreeD", "ThreeD", Design, 80),
    "3ds" => rule!("3ds", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "ThreeD", "ThreeD", Design, 80),
    "prproj" => rule!("prproj", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "VideoProject", "VideoProject", Design, 85),
    "aep" => rule!("aep", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "VideoProject", "VideoProject", Design, 85),
    "veg" => rule!("veg", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "VideoProject", "VideoProject", Design, 80),
    "drp" => rule!("drp", CAT_DESIGN, GROUP_DESIGN, FAMILY_DESIGN, "Design", "VideoProject", "VideoProject", Design, 80),
    "pak" => rule!("pak", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GamePackage", "GamePackage", Game, 80),
    "vpk" => rule!("vpk", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GamePackage", "GamePackage", Game, 80),
    "wad" => rule!("wad", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GamePackage", "GamePackage", Game, 75),
    "big" => rule!("big", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GamePackage", "GamePackage", Game, 65),
    "bundle" => rule!("bundle", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GamePackage", "GamePackage", Game, 65),
    "asset" => rule!("asset", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "Unity", "Unity", Game, 65),
    "assets" => rule!("assets", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GamePackage", "GamePackage", Game, 65),
    "sav" => rule!("sav", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GameSave", "GameSave", Game, 75),
    "save" => rule!("save", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GameSave", "GameSave", Game, 70),
    "dat" => rule!("dat", CAT_DATABASE, GROUP_DATABASE, FAMILY_DATABASE, "Database", "ApplicationData", "ApplicationData", Database, 45),
    "profile" => rule!("profile", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "GameSave", "GameSave", Game, 60),
    "unity" => rule!("unity", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "Unity", "Unity", Game, 80),
    "unitypackage" => rule!("unitypackage", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "Unity", "Unity", Game, 85),
    "prefab" => rule!("prefab", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "Unity", "Unity", Game, 75),
    "uasset" => rule!("uasset", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "Unreal", "Unreal", Game, 85),
    "umap" => rule!("umap", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "Unreal", "Unreal", Game, 85),
    "uproject" => rule!("uproject", CAT_GAME, GROUP_GAME, FAMILY_GAME, "Game", "Unreal", "Unreal", Game, 85),
    "iso" => rule!("iso", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "OpticalImage", "OpticalImage", DiskImage, 95),
    "cue" => rule!("cue", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "OpticalImage", "OpticalImage", DiskImage, 75),
    "bin" => rule!("bin", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "OpticalImage", "OpticalImage", DiskImage, 55),
    "mdf" => rule!("mdf", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "OpticalImage", "OpticalImage", DiskImage, 80),
    "mds" => rule!("mds", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "OpticalImage", "OpticalImage", DiskImage, 75),
    "vhd" => rule!("vhd", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "VirtualDisk", "VirtualDisk", DiskImage, 95),
    "vhdx" => rule!("vhdx", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "VirtualDisk", "VirtualDisk", DiskImage, 95),
    "vmdk" => rule!("vmdk", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "VirtualDisk", "VirtualDisk", DiskImage, 95),
    "vdi" => rule!("vdi", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "VirtualDisk", "VirtualDisk", DiskImage, 95),
    "qcow2" => rule!("qcow2", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "VirtualDisk", "VirtualDisk", DiskImage, 95),
    "avhdx" => rule!("avhdx", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "VirtualDisk", "VirtualDisk", DiskImage, 90),
    "img" => rule!("img", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "ContainerImage", "ContainerImage", DiskImage, 80),
    "raw" => rule!("raw", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "ContainerImage", "ContainerImage", DiskImage, 65),
    "squashfs" => rule!("squashfs", CAT_DISK_IMAGE, GROUP_DISK_IMAGE, FAMILY_DISK_IMAGE, "DiskImage", "ContainerImage", "ContainerImage", DiskImage, 90),
    "ext4.vhdx" => rule!("ext4.vhdx", CAT_VIRTUALIZATION, GROUP_VIRTUALIZATION, FAMILY_WSL, "Virtualization", "Wsl", "Wsl", Virtualization, 98),
    "crt" => rule!("crt", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Certificate", "Certificate", Security, 90),
    "cer" => rule!("cer", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Certificate", "Certificate", Security, 90),
    "der" => rule!("der", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Certificate", "Certificate", Security, 85),
    "pem" => rule!("pem", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Certificate", "Certificate", Security, 90),
    "key" => rule!("key", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "PrivateKey", "PrivateKey", Security, 90),
    "ppk" => rule!("ppk", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "PrivateKey", "PrivateKey", Security, 85),
    "asc" => rule!("asc", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "PrivateKey", "PrivateKey", Security, 75),
    "pfx" => rule!("pfx", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Keystore", "Keystore", Security, 90),
    "p12" => rule!("p12", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Keystore", "Keystore", Security, 90),
    "jks" => rule!("jks", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Keystore", "Keystore", Security, 85),
    "keystore" => rule!("keystore", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Keystore", "Keystore", Security, 85),
    "sig" => rule!("sig", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Signature", "Signature", Security, 75),
    "gpg" => rule!("gpg", CAT_SECURITY, GROUP_SECURITY, FAMILY_SECURITY, "Security", "Signature", "Signature", Security, 75),
    "pst" => rule!("pst", CAT_MAIL, GROUP_MAIL, FAMILY_MAIL, "Mail", "Mailbox", "Mailbox", Mail, 95),
    "ost" => rule!("ost", CAT_MAIL, GROUP_MAIL, FAMILY_MAIL, "Mail", "Mailbox", "Mailbox", Mail, 95),
    "mbox" => rule!("mbox", CAT_MAIL, GROUP_MAIL, FAMILY_MAIL, "Mail", "Mailbox", "Mailbox", Mail, 85),
    "eml" => rule!("eml", CAT_MAIL, GROUP_MAIL, FAMILY_MAIL, "Mail", "Message", "Message", Mail, 80),
    "msg" => rule!("msg", CAT_MAIL, GROUP_MAIL, FAMILY_MAIL, "Mail", "Message", "Message", Mail, 80),
    "emlx" => rule!("emlx", CAT_MAIL, GROUP_MAIL, FAMILY_MAIL, "Mail", "Message", "Message", Mail, 80),
    "bak" => rule!("bak", CAT_BACKUP, GROUP_BACKUP, FAMILY_BACKUP, "Backup", "SimpleBackup", "SimpleBackup", Backup, 80),
    "backup" => rule!("backup", CAT_BACKUP, GROUP_BACKUP, FAMILY_BACKUP, "Backup", "SimpleBackup", "SimpleBackup", Backup, 80),
    "old" => rule!("old", CAT_BACKUP, GROUP_BACKUP, FAMILY_BACKUP, "Backup", "SimpleBackup", "SimpleBackup", Backup, 75),
    "orig" => rule!("orig", CAT_BACKUP, GROUP_BACKUP, FAMILY_BACKUP, "Backup", "SimpleBackup", "SimpleBackup", Backup, 70),
    "wbcat" => rule!("wbcat", CAT_BACKUP, GROUP_BACKUP, FAMILY_BACKUP, "Backup", "SystemBackup", "SystemBackup", Backup, 80),
    "tib" => rule!("tib", CAT_BACKUP, GROUP_BACKUP, FAMILY_BACKUP, "Backup", "SystemBackup", "SystemBackup", Backup, 85),
    "mrimg" => rule!("mrimg", CAT_BACKUP, GROUP_BACKUP, FAMILY_BACKUP, "Backup", "SystemBackup", "SystemBackup", Backup, 85),
    "log" => rule!("log", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "PlainLog", "PlainLog", Log, 90),
    "trace" => rule!("trace", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "PlainLog", "PlainLog", Log, 80),
    "out" => rule!("out", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "PlainLog", "PlainLog", Log, 65),
    "dmp" => rule!("dmp", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "CrashDump", "CrashDump", Log, 90),
    "mdmp" => rule!("mdmp", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "CrashDump", "CrashDump", Log, 85),
    "crash" => rule!("crash", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "CrashDump", "CrashDump", Log, 80),
    "etl" => rule!("etl", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "Diagnostic", "Diagnostic", Log, 85),
    "evtx" => rule!("evtx", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "Diagnostic", "Diagnostic", Log, 85),
    "wer" => rule!("wer", CAT_LOG, GROUP_LOG, FAMILY_LOG, "Log", "Diagnostic", "Diagnostic", Log, 80),
};

pub static FILE_NAME_RULES: phf::Map<&'static str, FileNameRule> = phf_map! {
    "makefile" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "BuildProject", "Makefile", Code, 95),
    "dockerfile" => name_rule!(CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Docker", "Dockerfile", Code, 95),
    "docker-compose.yml" => name_rule!(CAT_VIRTUALIZATION, GROUP_VIRTUALIZATION, FAMILY_CONFIG, "Virtualization", "Infrastructure", "Docker", "docker-compose.yml", Virtualization, 95),
    "docker-compose.yaml" => name_rule!(CAT_VIRTUALIZATION, GROUP_VIRTUALIZATION, FAMILY_CONFIG, "Virtualization", "Infrastructure", "Docker", "docker-compose.yaml", Virtualization, 95),
    "compose.yml" => name_rule!(CAT_VIRTUALIZATION, GROUP_VIRTUALIZATION, FAMILY_CONFIG, "Virtualization", "Infrastructure", "Docker", "compose.yml", Virtualization, 90),
    "compose.yaml" => name_rule!(CAT_VIRTUALIZATION, GROUP_VIRTUALIZATION, FAMILY_CONFIG, "Virtualization", "Infrastructure", "Docker", "compose.yaml", Virtualization, 90),
    "license" => name_rule!(CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Text", "Text", "license", Document, 80),
    "readme" => name_rule!(CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Text", "Text", "readme", Document, 80),
    "changelog" => name_rule!(CAT_DOCUMENT, GROUP_DOCUMENT, FAMILY_DOCUMENT, "Document", "Text", "Text", "changelog", Document, 80),
    "thumbs.db" => name_rule!(CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "Metadata", "Metadata", "thumbs.db", System, 95),
    "desktop.ini" => name_rule!(CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "Metadata", "Metadata", "desktop.ini", System, 95),
    ".ds_store" => name_rule!(CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "Metadata", "Metadata", ".DS_Store", System, 95),
    "pagefile.sys" => name_rule!(CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "PagingFile", "pagefile.sys", System, 100),
    "hiberfil.sys" => name_rule!(CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "HibernationFile", "hiberfil.sys", System, 100),
    "swapfile.sys" => name_rule!(CAT_SYSTEM, GROUP_SYSTEM, FAMILY_SYSTEM, "System", "WindowsSystem", "PagingFile", "swapfile.sys", System, 100),
    ".gitignore" => name_rule!(CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Git", ".gitignore", Code, 90),
    ".gitattributes" => name_rule!(CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Git", ".gitattributes", Code, 90),
    ".env" => name_rule!(CAT_CODE, GROUP_CONFIG, FAMILY_CONFIG, "Code", "Config", "Env", ".env", Code, 90),
    "cargo.lock" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "Rust", "Cargo.lock", Code, 95),
    "cargo.toml" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "Rust", "Cargo.toml", Code, 95),
    "cmakelists.txt" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "BuildProject", "CMakeLists.txt", Code, 95),
    "build.gradle" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "BuildProject", "build.gradle", Code, 95),
    "settings.gradle" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "BuildProject", "settings.gradle", Code, 90),
    "pom.xml" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "BuildProject", "pom.xml", Code, 90),
    "package.json" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "JavaScript", "package.json", Code, 95),
    "package-lock.json" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "JavaScript", "package-lock.json", Code, 95),
    "yarn.lock" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "JavaScript", "yarn.lock", Code, 95),
    "pnpm-lock.yaml" => name_rule!(CAT_CODE, GROUP_BUILD_PROJECT, FAMILY_BUILD_PROJECT, "Code", "BuildProject", "JavaScript", "pnpm-lock.yaml", Code, 95),
};

pub static COMPOUND_EXTENSIONS: &[&str] = &[
    "tar.gz",
    "tar.bz2",
    "tar.xz",
    "tar.zst",
    "tgz",
    "tbz2",
    "txz",
    "min.js",
    "d.ts",
    "db-wal",
    "db-shm",
    "sqlite-wal",
    "sqlite-shm",
    "ext4.vhdx",
];

pub static PATH_RULES: &[PathRule] = &[
    PathRule {
        pattern: "node_modules",
        usage: UsageClass::DevDependency,
        primary_override: Some(PrimaryClass::Cache),
        category_override: None,
        confidence_boost: 10,
    },
    PathRule {
        pattern: "target/debug",
        usage: UsageClass::BuildArtifact,
        primary_override: Some(PrimaryClass::Cache),
        category_override: None,
        confidence_boost: 10,
    },
    PathRule {
        pattern: "target/release",
        usage: UsageClass::BuildArtifact,
        primary_override: Some(PrimaryClass::Cache),
        category_override: None,
        confidence_boost: 10,
    },
    PathRule {
        pattern: "appdata/local/temp",
        usage: UsageClass::TemporaryFile,
        primary_override: Some(PrimaryClass::Cache),
        category_override: Some(("Cache", CAT_CACHE)),
        confidence_boost: 15,
    },
    PathRule {
        pattern: "$recycle.bin",
        usage: UsageClass::RecycleBin,
        primary_override: Some(PrimaryClass::System),
        category_override: Some(("System", CAT_SYSTEM)),
        confidence_boost: 20,
    },
    PathRule {
        pattern: "steam/steamapps",
        usage: UsageClass::GameData,
        primary_override: Some(PrimaryClass::Game),
        category_override: Some(("Game", CAT_GAME)),
        confidence_boost: 15,
    },
    PathRule {
        pattern: "localstate/ext4.vhdx",
        usage: UsageClass::WslData,
        primary_override: Some(PrimaryClass::Virtualization),
        category_override: Some(("Virtualization", CAT_VIRTUALIZATION)),
        confidence_boost: 20,
    },
    PathRule {
        pattern: "docker/overlay2",
        usage: UsageClass::DockerData,
        primary_override: Some(PrimaryClass::Virtualization),
        category_override: Some(("Virtualization", CAT_VIRTUALIZATION)),
        confidence_boost: 15,
    },
    PathRule {
        pattern: "docker-desktop",
        usage: UsageClass::DockerData,
        primary_override: Some(PrimaryClass::Virtualization),
        category_override: Some(("Virtualization", CAT_VIRTUALIZATION)),
        confidence_boost: 15,
    },
    PathRule {
        pattern: "virtualbox vms",
        usage: UsageClass::VirtualMachineData,
        primary_override: Some(PrimaryClass::Virtualization),
        category_override: Some(("Virtualization", CAT_VIRTUALIZATION)),
        confidence_boost: 15,
    },
    PathRule {
        pattern: "vmware",
        usage: UsageClass::VirtualMachineData,
        primary_override: Some(PrimaryClass::Virtualization),
        category_override: Some(("Virtualization", CAT_VIRTUALIZATION)),
        confidence_boost: 15,
    },
];

pub fn unknown_class(ext: impl Into<String>) -> FileClass {
    FileClass {
        category: CAT_UNKNOWN,
        group: GROUP_UNKNOWN,
        family: FAMILY_UNKNOWN,
        extension: EXT_DYNAMIC,
        primary: PrimaryClass::Unknown,
        usage: UsageClass::Unknown,
        category_name: "Unknown",
        group_name: "Unknown",
        family_name: "Unknown",
        extension_name: ext.into(),
        confidence: 0,
        path_adjusted: false,
        filename_matched: false,
        compound_ext_matched: false,
    }
}

pub fn no_extension_class() -> FileClass {
    FileClass {
        category: CAT_NO_EXTENSION,
        group: GROUP_NO_EXTENSION,
        family: FAMILY_NO_EXTENSION,
        extension: EXT_DYNAMIC,
        primary: PrimaryClass::NoExtension,
        usage: UsageClass::Unknown,
        category_name: "NoExtension",
        group_name: "NoExtension",
        family_name: "NoExtension",
        extension_name: "[no extension]".to_string(),
        confidence: 60,
        path_adjusted: false,
        filename_matched: false,
        compound_ext_matched: false,
    }
}
