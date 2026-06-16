use super::ast::*;
use super::index::SearchRecord;
use crate::file_classification::{PrimaryClass, UsageClass};
use crate::file_safety::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM};

pub(crate) fn matches_query(expr: &Expr, record: &SearchRecord, path: &str) -> bool {
    match expr {
        Expr::True => true,
        Expr::Term(term) => matches_term(term, record, path),
        Expr::Not(expr) => !matches_query(expr, record, path),
        Expr::And(exprs) => exprs.iter().all(|expr| matches_query(expr, record, path)),
        Expr::Or(exprs) => exprs.iter().any(|expr| matches_query(expr, record, path)),
    }
}

pub(crate) fn matches_term(term: &Term, record: &SearchRecord, path: &str) -> bool {
    match term {
        Term::Keyword(value) => {
            contains_ci(&record.name, value)
                || contains_ci(path, value)
                || eq_ci(&record.extension, normalize_ext(value).as_str())
        }
        Term::Field { field, op, value } => matches_field(*field, *op, value, record, path),
        Term::Compare { field, op, value } => matches_compare(*field, *op, value, record),
        Term::Range { field, start, end } => {
            matches_range(*field, start.as_ref(), end.as_ref(), record)
        }
        Term::Is(flag) => matches_is(*flag, record),
    }
}

pub(crate) fn contains_ci(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if text.contains(needle) {
        return true;
    }
    if text.is_ascii() && needle.is_ascii() {
        return ascii_contains_ci(text.as_bytes(), needle.as_bytes());
    }
    text.to_lowercase().contains(&needle.to_lowercase())
}

pub(crate) fn eq_ci(lhs: &str, rhs: &str) -> bool {
    lhs.eq_ignore_ascii_case(rhs)
        || (!lhs.is_ascii() || !rhs.is_ascii()) && lhs.to_lowercase() == rhs.to_lowercase()
}

pub(crate) fn normalize_ext(value: &str) -> String {
    value.trim().trim_start_matches('.').to_ascii_lowercase()
}

fn ascii_contains_ci(text: &[u8], needle: &[u8]) -> bool {
    if needle.len() > text.len() {
        return false;
    }
    text.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle)
            .all(|(lhs, rhs)| lhs.eq_ignore_ascii_case(rhs))
    })
}

fn matches_field(
    field: Field,
    op: MatchOp,
    value: &Value,
    record: &SearchRecord,
    path: &str,
) -> bool {
    if let Value::StringList(values) = value {
        let matched = values.iter().any(|value| {
            matches_field(
                field,
                MatchOp::Equals,
                &Value::Text(value.clone()),
                record,
                path,
            )
        });
        return match op {
            MatchOp::NotEquals => !matched,
            _ => matched,
        };
    }

    let matched = match field {
        Field::Name => text_op(&record.name, op, value),
        Field::Path => text_op(path, op, value),
        Field::Extension => ext_op(&record.extension, op, value),
        Field::Drive => drive_op(record.drive, op, value),
        Field::Category => class_op(record.primary, op, value),
        Field::Group => group_op(record, op, value),
        Field::Family => text_option_op(record.family, op, value),
        Field::Usage => usage_op(record.usage, op, value),
        Field::Hidden => bool_op(
            record.file_attributes & FILE_ATTRIBUTE_HIDDEN != 0,
            op,
            value,
        ),
        Field::System => bool_op(
            record.file_attributes & FILE_ATTRIBUTE_SYSTEM != 0,
            op,
            value,
        ),
        Field::Readonly => bool_op(
            record.file_attributes & FILE_ATTRIBUTE_READONLY != 0,
            op,
            value,
        ),
        Field::Directory => bool_op(record.is_dir, op, value),
        Field::Metadata => bool_op(record.is_metadata, op, value),
        Field::Size
        | Field::Depth
        | Field::FileId
        | Field::Created
        | Field::Modified
        | Field::Accessed
        | Field::Confidence => matches_compare(field, compare_from_match(op), value, record),
    };
    if op == MatchOp::NotEquals {
        !matched
    } else {
        matched
    }
}

fn matches_compare(field: Field, op: CompareOp, value: &Value, record: &SearchRecord) -> bool {
    let lhs = match numeric_field(field, record) {
        Some(value) => value,
        None => return false,
    };
    let rhs = match numeric_value(value) {
        Some(value) => value,
        None => return false,
    };
    match op {
        CompareOp::Eq => lhs == rhs,
        CompareOp::Ne => lhs != rhs,
        CompareOp::Gt => lhs > rhs,
        CompareOp::Gte => lhs >= rhs,
        CompareOp::Lt => lhs < rhs,
        CompareOp::Lte => lhs <= rhs,
    }
}

fn matches_range(
    field: Field,
    start: Option<&Value>,
    end: Option<&Value>,
    record: &SearchRecord,
) -> bool {
    let Some(value) = numeric_field(field, record) else {
        return false;
    };
    if let Some(start) = start.and_then(numeric_value)
        && value < start
    {
        return false;
    }
    if let Some(end) = end.and_then(numeric_value)
        && value > end
    {
        return false;
    }
    true
}

fn matches_is(flag: IsFlag, record: &SearchRecord) -> bool {
    match flag {
        IsFlag::File => !record.is_dir,
        IsFlag::Dir => record.is_dir,
        IsFlag::Hidden => record.file_attributes & FILE_ATTRIBUTE_HIDDEN != 0,
        IsFlag::System => record.file_attributes & FILE_ATTRIBUTE_SYSTEM != 0,
        IsFlag::Readonly => record.file_attributes & FILE_ATTRIBUTE_READONLY != 0,
        IsFlag::Metadata => record.is_metadata,
        IsFlag::Unknown => record.primary == Some(PrimaryClass::Unknown),
        IsFlag::NoExt => {
            !record.is_dir
                && (record.extension.is_empty()
                    || record.primary == Some(PrimaryClass::NoExtension))
        }
        IsFlag::Empty => record.size == 0,
        IsFlag::Large => record.size >= 100_000_000,
        IsFlag::Huge => record.size >= 1_000_000_000,
        IsFlag::Cleanable => matches!(
            record.usage,
            Some(UsageClass::TemporaryFile)
                | Some(UsageClass::BrowserCache)
                | Some(UsageClass::BuildArtifact)
                | Some(UsageClass::RecycleBin)
        ),
    }
}

fn text_op(text: &str, op: MatchOp, value: &Value) -> bool {
    let Some(value) = text_value(value) else {
        return false;
    };
    match op {
        MatchOp::Contains => contains_ci(text, value),
        MatchOp::Equals | MatchOp::NotEquals => eq_ci(text, value),
    }
}

fn text_option_op(text: Option<&str>, op: MatchOp, value: &Value) -> bool {
    text.map(|text| text_op(text, op, value)).unwrap_or(false)
}

fn drive_op(drive: Option<char>, _op: MatchOp, value: &Value) -> bool {
    let Some(drive) = drive else {
        return false;
    };
    let Some(value) = text_value(value) else {
        return false;
    };
    let value = value.trim().trim_end_matches(':');
    let mut chars = value.chars();
    let Some(requested) = chars.next() else {
        return false;
    };
    chars.next().is_none()
        && requested.is_ascii_alphabetic()
        && requested.to_ascii_uppercase() == drive
}

fn ext_op(ext: &str, op: MatchOp, value: &Value) -> bool {
    let Some(value) = text_value(value) else {
        return false;
    };
    let normalized = normalize_ext(value);
    match op {
        MatchOp::Contains => eq_ci(ext, &normalized),
        MatchOp::Equals | MatchOp::NotEquals => eq_ci(ext, &normalized),
    }
}

fn class_op(primary: Option<PrimaryClass>, op: MatchOp, value: &Value) -> bool {
    let Some(primary) = primary else {
        return false;
    };
    let Some(value) = text_value(value) else {
        return false;
    };
    let matched = primary_name(primary).eq_ignore_ascii_case(value);
    match op {
        MatchOp::Contains => matched || contains_ci(primary_name(primary), value),
        MatchOp::Equals | MatchOp::NotEquals => matched,
    }
}

fn group_op(record: &SearchRecord, op: MatchOp, value: &Value) -> bool {
    let Some(value) = text_value(value) else {
        return false;
    };
    match value.to_ascii_lowercase().as_str() {
        "video" => record.group.is_some_and(|group| eq_ci(group, "Video")),
        "image" => record.group.is_some_and(|group| eq_ci(group, "Image")),
        "audio" => record.group.is_some_and(|group| eq_ci(group, "Audio")),
        "pdf" => record.group.is_some_and(|group| eq_ci(group, "PDF")),
        "code" => record.primary == Some(PrimaryClass::Code),
        _ => {
            let value = Value::Text(value.to_string());
            text_option_op(record.group, op, &value) || class_op(record.primary, op, &value)
        }
    }
}

fn usage_op(usage: Option<UsageClass>, op: MatchOp, value: &Value) -> bool {
    let Some(usage) = usage else {
        return false;
    };
    let Some(value) = text_value(value) else {
        return false;
    };
    let name = usage_name(usage);
    match op {
        MatchOp::Contains => contains_ci(name, value),
        MatchOp::Equals | MatchOp::NotEquals => eq_ci(name, value),
    }
}

fn bool_op(lhs: bool, op: MatchOp, value: &Value) -> bool {
    let Value::Bool(rhs) = value else {
        return false;
    };
    match op {
        MatchOp::Contains | MatchOp::Equals | MatchOp::NotEquals => lhs == *rhs,
    }
}

fn compare_from_match(op: MatchOp) -> CompareOp {
    match op {
        MatchOp::NotEquals => CompareOp::Ne,
        _ => CompareOp::Eq,
    }
}

pub(crate) fn numeric_field(field: Field, record: &SearchRecord) -> Option<i128> {
    match field {
        Field::Size => Some(record.size as i128),
        Field::Depth => Some(record.depth as i128),
        Field::FileId => Some(record.id as i128),
        Field::Created => Some(record.created_time as i128),
        Field::Modified => Some(record.modified_time as i128),
        Field::Accessed => Some(record.accessed_time as i128),
        Field::Confidence => record.confidence.map(i128::from),
        _ => None,
    }
}

fn numeric_value(value: &Value) -> Option<i128> {
    match value {
        Value::Number(value) => Some(*value as i128),
        Value::SizeBytes(value) => Some(*value as i128),
        Value::Timestamp(value) => Some(*value as i128),
        _ => None,
    }
}

fn text_value(value: &Value) -> Option<&str> {
    match value {
        Value::Text(value) => Some(value),
        _ => None,
    }
}

pub(crate) fn primary_name(primary: PrimaryClass) -> &'static str {
    match primary {
        PrimaryClass::Media => "Media",
        PrimaryClass::Document => "Document",
        PrimaryClass::Code => "Code",
        PrimaryClass::Archive => "Archive",
        PrimaryClass::Executable => "Executable",
        PrimaryClass::System => "System",
        PrimaryClass::Cache => "Cache",
        PrimaryClass::Database => "Database",
        PrimaryClass::DataScience => "DataScience",
        PrimaryClass::Model => "Model",
        PrimaryClass::Font => "Font",
        PrimaryClass::Design => "Design",
        PrimaryClass::Game => "Game",
        PrimaryClass::DiskImage => "DiskImage",
        PrimaryClass::Virtualization => "Virtualization",
        PrimaryClass::Security => "Security",
        PrimaryClass::Mail => "Mail",
        PrimaryClass::Backup => "Backup",
        PrimaryClass::Log => "Log",
        PrimaryClass::Unknown => "Unknown",
        PrimaryClass::NoExtension => "NoExtension",
    }
}

pub(crate) fn usage_name(usage: UsageClass) -> &'static str {
    match usage {
        UsageClass::Normal => "Normal",
        UsageClass::UserDocument => "UserDocument",
        UsageClass::SystemFile => "SystemFile",
        UsageClass::TemporaryFile => "TemporaryFile",
        UsageClass::BrowserCache => "BrowserCache",
        UsageClass::AppCache => "AppCache",
        UsageClass::DevDependency => "DevDependency",
        UsageClass::BuildArtifact => "BuildArtifact",
        UsageClass::GameData => "GameData",
        UsageClass::VirtualMachineData => "VirtualMachineData",
        UsageClass::WslData => "WslData",
        UsageClass::DockerData => "DockerData",
        UsageClass::RecycleBin => "RecycleBin",
        UsageClass::BackupData => "BackupData",
        UsageClass::MailData => "MailData",
        UsageClass::Cleanable => "Cleanable",
        UsageClass::Unknown => "Unknown",
    }
}
