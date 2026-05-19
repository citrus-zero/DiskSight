pub(crate) fn preferred_path_separator(path: &str) -> char {
    if has_windows_drive_prefix(path) || path.contains('\\') {
        '\\'
    } else {
        '/'
    }
}

/// 检查路径是否为Windows驱动器路径
fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// 检查路径文本是否相同
pub(crate) fn same_path_text(lhs: &str, rhs: &str) -> bool {
    normalized_path_text(lhs).eq_ignore_ascii_case(&normalized_path_text(rhs))
}

/// 归一化路径文本
fn normalized_path_text(path: &str) -> String {
    let mut normalized = path.trim().replace('/', "\\");
    while normalized.len() > 1 && normalized.ends_with('\\') {
        normalized.pop();
    }
    normalized
}
