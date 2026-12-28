use serde::{Serialize, de::DeserializeOwned};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 把 `key` 转为同目录临时文件路径（仅文件名变化，保证 rename 在同一文件系统内原子生效）。
fn tmp_path(path: &Path) -> PathBuf {
    // 临时文件名带进程内原子序号：防止同进程两个写入并发写同一个 <pid>.tmp 互相截断或 rename 失败
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.{seq}.tmp", std::process::id()));
    path.with_file_name(name)
}

pub(crate) fn bak_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}

/// 原子写入文件：写同目录 `.tmp` -> 旧文件复制为 `.bak` -> rename 替换。
/// 这样即便中途断电或进程崩溃，`template_map.json` 这类已打印字帖的唯一字典也不会被截断成半截 JSON。
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = tmp_path(path);
    fs::write(&tmp, bytes)?;
    if path.exists() {
        // 备份失败不阻断主流程（例如权限或文件刚被移动），但仍尽力保留上一份好数据。
        let _ = fs::copy(path, bak_path(path));
    }
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

pub fn atomic_write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    atomic_write(path, &bytes)
}

/// 优先读正式文件；若正式文件损坏（JSON 解析失败）则尝试 `.bak` 备份。
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let main_err = match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<T>(&bytes) {
            Ok(v) => return Ok(v),
            Err(e) => e.to_string(),
        },
        Err(e) => e.to_string(),
    };
    let bak = bak_path(path);
    if let Ok(bytes) = fs::read(&bak) {
        if let Ok(v) = serde_json::from_slice::<T>(&bytes) {
            return Ok(v);
        }
    }
    Err(format!("无法读取 {}: {}", path.display(), main_err))
}
