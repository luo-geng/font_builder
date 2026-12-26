use std::time::{SystemTime, UNIX_EPOCH};

/// 返回 `(YYYYMMDD, RFC3339 UTC 字符串)`，基于系统时钟，不额外引入 chrono 依赖。
pub fn now_stamp() -> (String, String) {
    format_unix(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
}

fn format_unix(secs: u64) -> (String, String) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant 的 civil_from_days 算法：公历天数转 (年, 月, 日)。
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if mo <= 2 { y + 1 } else { y };
    (
        format!("{year:04}{mo:02}{d:02}"),
        format!("{year:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_epoch_dates() {
        assert_eq!(format_unix(0), ("19700101".into(), "1970-01-01T00:00:00Z".into()));
        // 2026-12-26 00:00:00 UTC = 20813 天
        let (d, iso) = format_unix(20813 * 86_400);
        assert_eq!(d, "20261226");
        assert!(iso.starts_with("2026-12-26T00:00:00"));
    }
}
