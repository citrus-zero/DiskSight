use std::time::Duration;

#[cfg(test)]
use std::path::PathBuf;

pub(crate) fn format_scan_elapsed(elapsed: Duration) -> String {
    let millis = elapsed.as_millis();
    if millis < 1_000 {
        format!("{millis} ms")
    } else if millis < 60_000 {
        format!("{:.1} 秒", elapsed.as_secs_f64())
    } else {
        let total_seconds = elapsed.as_secs();
        let minutes = total_seconds / 60;
        let seconds = total_seconds % 60;
        format!("{minutes} 分 {seconds} 秒")
    }
}

#[cfg(test)]
fn selected_folder_message(path: Option<&PathBuf>) -> String {
    path.map(|path| format!("已选择文件夹: {}", path.display()))
        .unwrap_or_else(|| "未选择文件夹".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn selected_folder_message_prints_the_selected_path() {
        let path = PathBuf::from(r"C:\tmp");

        assert_eq!(
            selected_folder_message(Some(&path)),
            format!("已选择文件夹: {}", path.display())
        );
    }

    #[test]
    fn selected_folder_message_handles_empty_selection() {
        assert_eq!(selected_folder_message(None), "未选择文件夹");
    }

    #[test]
    fn scan_elapsed_format_uses_readable_units() {
        assert_eq!(format_scan_elapsed(Duration::from_millis(42)), "42 ms");
        assert_eq!(format_scan_elapsed(Duration::from_millis(1_250)), "1.2 秒");
        assert_eq!(format_scan_elapsed(Duration::from_secs(125)), "2 分 5 秒");
    }
}
