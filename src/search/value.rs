use super::ast::SearchError;
use chrono::{Datelike, Duration, Local, LocalResult, NaiveDate, NaiveDateTime, TimeZone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimeValue {
    Point(u32),
    Range {
        start: Option<u32>,
        end: Option<u32>,
    },
}

pub(crate) fn parse_size(input: &str, position: usize) -> Result<u64, SearchError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(SearchError::new(
            "缺少大小值",
            position,
            Some("可以写 size>100MB 或 size:10MB..1GB".to_string()),
        ));
    }

    let number_end = trimmed
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit() || *ch == '.')
        .map(|(idx, ch)| idx + ch.len_utf8())
        .last()
        .unwrap_or(0);
    if number_end == 0 {
        return Err(SearchError::new(
            format!("无效大小值 {trimmed}"),
            position,
            Some("大小需要数字开头，例如 100MB".to_string()),
        ));
    }

    let number: f64 = trimmed[..number_end].parse().map_err(|_| {
        SearchError::new(
            format!("无效大小值 {trimmed}"),
            position,
            Some("大小需要数字开头，例如 100MB".to_string()),
        )
    })?;
    let unit = trimmed[number_end..].trim();
    let multiplier = match unit.to_ascii_lowercase().as_str() {
        "" | "b" => 1f64,
        "kb" => 1_000f64,
        "mb" => 1_000_000f64,
        "gb" => 1_000_000_000f64,
        "tb" => 1_000_000_000_000f64,
        "kib" => 1024f64,
        "mib" => 1024f64.powi(2),
        "gib" => 1024f64.powi(3),
        "tib" => 1024f64.powi(4),
        _ => {
            return Err(SearchError::new(
                format!("不支持的大小单位 {unit}"),
                position,
                Some("支持 B/KB/MB/GB/TB/KiB/MiB/GiB/TiB".to_string()),
            ));
        }
    };

    Ok((number * multiplier).round().clamp(0.0, u64::MAX as f64) as u64)
}

pub(crate) fn parse_i64(input: &str, position: usize) -> Result<i64, SearchError> {
    input.trim().parse::<i64>().map_err(|_| {
        SearchError::new(
            format!("无效数字 {input}"),
            position,
            Some("这里需要一个整数".to_string()),
        )
    })
}

pub(crate) fn parse_duration(input: &str, position: usize) -> Result<u32, SearchError> {
    let trimmed = input.trim();
    let number_end = trimmed
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit())
        .map(|(idx, ch)| idx + ch.len_utf8())
        .last()
        .unwrap_or(0);
    if number_end == 0 {
        return Err(SearchError::new(
            format!("无效时间长度 {trimmed}"),
            position,
            Some("可以写 within(7d) 或 older_than(30d)".to_string()),
        ));
    }

    let amount = trimmed[..number_end].parse::<u64>().map_err(|_| {
        SearchError::new(
            format!("无效时间长度 {trimmed}"),
            position,
            Some("可以写 within(7d) 或 older_than(30d)".to_string()),
        )
    })?;
    let unit = &trimmed[number_end..].to_ascii_lowercase();
    let seconds = match unit.as_str() {
        "s" => amount,
        "m" => amount.saturating_mul(60),
        "h" => amount.saturating_mul(60 * 60),
        "d" => amount.saturating_mul(24 * 60 * 60),
        "w" => amount.saturating_mul(7 * 24 * 60 * 60),
        "mo" => amount.saturating_mul(30 * 24 * 60 * 60),
        "y" => amount.saturating_mul(365 * 24 * 60 * 60),
        _ => {
            return Err(SearchError::new(
                format!("不支持的时间单位 {unit}"),
                position,
                Some("支持 s/m/h/d/w/mo/y".to_string()),
            ));
        }
    };
    Ok(seconds.min(u32::MAX as u64) as u32)
}

pub(crate) fn parse_time_point(input: &str, now: u32, position: usize) -> Result<u32, SearchError> {
    match parse_time_value(input, now, position)? {
        TimeValue::Point(point) => Ok(point),
        TimeValue::Range { start, .. } => start.ok_or_else(|| {
            SearchError::new(
                format!("{input} 不能作为比较时间"),
                position,
                Some("比较时间可以写 modified>=2025-01-01".to_string()),
            )
        }),
    }
}

pub(crate) fn parse_time_range(
    input: &str,
    now: u32,
    position: usize,
) -> Result<TimeValue, SearchError> {
    parse_time_value(input, now, position)
}

fn parse_time_value(input: &str, now: u32, position: usize) -> Result<TimeValue, SearchError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(SearchError::new(
            "缺少时间值",
            position,
            Some("可以写 modified>=2025-01-01 或 modified:within(7d)".to_string()),
        ));
    }

    let now_dt = local_from_unix(now);
    let today = now_dt.date_naive();
    match trimmed.to_ascii_lowercase().as_str() {
        "today" => return Ok(date_range(today, today + Duration::days(1))),
        "yesterday" => {
            let start = today - Duration::days(1);
            return Ok(date_range(start, today));
        }
        "this-week" => {
            let start = today - Duration::days(today.weekday().num_days_from_monday() as i64);
            return Ok(date_range(start, start + Duration::days(7)));
        }
        "last-week" => {
            let this_start = today - Duration::days(today.weekday().num_days_from_monday() as i64);
            return Ok(date_range(this_start - Duration::days(7), this_start));
        }
        "this-month" => {
            let start = ymd(today.year(), today.month(), 1, position)?;
            let end = add_month(start, position)?;
            return Ok(date_range(start, end));
        }
        "last-month" => {
            let this_start = ymd(today.year(), today.month(), 1, position)?;
            let start = add_months(this_start, -1, position)?;
            return Ok(date_range(start, this_start));
        }
        "this-year" => {
            let start = ymd(today.year(), 1, 1, position)?;
            let end = ymd(today.year() + 1, 1, 1, position)?;
            return Ok(date_range(start, end));
        }
        "last-year" => {
            let start = ymd(today.year() - 1, 1, 1, position)?;
            let end = ymd(today.year(), 1, 1, position)?;
            return Ok(date_range(start, end));
        }
        _ => {}
    }

    parse_absolute_time(trimmed, position)
}

fn parse_absolute_time(input: &str, position: usize) -> Result<TimeValue, SearchError> {
    if input.len() == 4 && input.chars().all(|ch| ch.is_ascii_digit()) {
        let year = input.parse::<i32>().unwrap_or_default();
        let start = ymd(year, 1, 1, position)?;
        let end = ymd(year + 1, 1, 1, position)?;
        return Ok(date_range(start, end));
    }

    if input.len() == 7 && input.as_bytes().get(4) == Some(&b'-') {
        let year = input[..4]
            .parse::<i32>()
            .map_err(|_| invalid_time(input, position))?;
        let month = input[5..7]
            .parse::<u32>()
            .map_err(|_| invalid_time(input, position))?;
        let start = ymd(year, month, 1, position)?;
        let end = add_month(start, position)?;
        return Ok(date_range(start, end));
    }

    if input.len() == 10 && input.as_bytes().get(4) == Some(&b'-') {
        let date = NaiveDate::parse_from_str(input, "%Y-%m-%d")
            .map_err(|_| invalid_time(input, position))?;
        return Ok(date_range(date, date + Duration::days(1)));
    }

    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(input, fmt) {
            return Ok(TimeValue::Point(local_timestamp(dt, position)?));
        }
    }

    Err(invalid_time(input, position))
}

fn invalid_time(input: &str, position: usize) -> SearchError {
    SearchError::new(
        format!("无效时间 {input}"),
        position,
        Some("支持 YYYY、YYYY-MM、YYYY-MM-DD、YYYY-MM-DD HH:mm 和 within(7d)".to_string()),
    )
}

fn date_range(start: NaiveDate, exclusive_end: NaiveDate) -> TimeValue {
    let start_ts = local_timestamp(start.and_hms_opt(0, 0, 0).unwrap(), 0).unwrap_or(0);
    let end_ts = local_timestamp(exclusive_end.and_hms_opt(0, 0, 0).unwrap(), 0)
        .unwrap_or(0)
        .saturating_sub(1);
    TimeValue::Range {
        start: Some(start_ts),
        end: Some(end_ts),
    }
}

fn ymd(year: i32, month: u32, day: u32, position: usize) -> Result<NaiveDate, SearchError> {
    NaiveDate::from_ymd_opt(year, month, day).ok_or_else(|| {
        SearchError::new(
            "无效日期",
            position,
            Some("请使用有效日期，例如 2025-01-01".to_string()),
        )
    })
}

fn add_month(date: NaiveDate, position: usize) -> Result<NaiveDate, SearchError> {
    add_months(date, 1, position)
}

fn add_months(date: NaiveDate, delta: i32, position: usize) -> Result<NaiveDate, SearchError> {
    let mut year = date.year();
    let mut month = date.month() as i32 + delta;
    while month <= 0 {
        year -= 1;
        month += 12;
    }
    while month > 12 {
        year += 1;
        month -= 12;
    }
    ymd(year, month as u32, 1, position)
}

fn local_from_unix(ts: u32) -> chrono::DateTime<Local> {
    match Local.timestamp_opt(ts as i64, 0) {
        LocalResult::Single(dt) => dt,
        LocalResult::Ambiguous(dt, _) => dt,
        LocalResult::None => Local::now(),
    }
}

fn local_timestamp(dt: NaiveDateTime, position: usize) -> Result<u32, SearchError> {
    let resolved = match Local.from_local_datetime(&dt) {
        LocalResult::Single(dt) => dt,
        LocalResult::Ambiguous(dt, _) => dt,
        LocalResult::None => {
            return Err(SearchError::new(
                "无效本地时间",
                position,
                Some("请避开夏令时跳变时间".to_string()),
            ));
        }
    };
    let ts = resolved.timestamp();
    Ok(ts.clamp(0, u32::MAX as i64) as u32)
}
