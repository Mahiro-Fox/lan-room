//! 启动日志与 panic 落盘。
//!
//! Release 构建使用 `panic = "abort"`，且窗口程序没有控制台，崩溃时看不到任何信息；
//! 这里把 panic 和启动期的关键错误写进配置目录，方便用户回传现场。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

/// 日志超过这个大小就在下次写入时重建，避免长期运行无限增长
const MAX_BYTES: u64 = 512 * 1024;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init() {
    install_panic_hook();
    info(&format!(
        "==== LanRoom {} 启动 ({}-{}) ====",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
}

pub fn info(text: &str) {
    write("INFO", text);
}

pub fn error(text: &str) {
    eprintln!("[lanroom] {text}");
    write("ERROR", text);
}

fn install_panic_hook() {
    let fallback = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "非字符串 panic 负载".to_string());
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "未知位置".to_string());
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        error(&format!("panic @ {location} [{name}] {payload}"));
        fallback(info);
    }));
}

fn log_path() -> &'static PathBuf {
    LOG_PATH.get_or_init(|| {
        // 与 tauri.conf.json 的 identifier 一致，和 settings.json 放在同一个目录
        let dir = std::env::var_os("APPDATA")
            .map(|p| PathBuf::from(p))
            .unwrap_or_else(std::env::temp_dir)
            .join("com.mahirofox.lanroom");
        let _ = fs::create_dir_all(&dir);
        dir.join("lanroom.log")
    })
}

fn write(level: &str, text: &str) {
    let path = log_path();
    if fs::metadata(path).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let _ = fs::remove_file(path);
    }
    let line = format!("{} [{level}] {text}\n", timestamp());
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 与 net::fill 的时区假设保持一致
    let local = secs + 8 * 3600;
    let days = (local / 86_400) as i64;
    let today = local % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} +08:00",
        today / 3600,
        today % 3600 / 60,
        today % 60
    )
}

/// 把「1970-01-01 起的天数」换成公历年月日（Howard Hinnant 的算法）
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (year + (month <= 2) as i64, month, day)
}
