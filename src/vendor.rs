//! Vendoring helper for `termplay install --vendor`.
//! Copies mpv + transitive shared libraries (via `ldd`) and the `yt_dlp`
//! Python package into the install prefix. No shell for the app; `ldd` and
//! `python3 -c` are invoked as argv. Kernel/glibc + python3 stay host deps.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub enum VendorError {
    Io(std::io::Error),
    Command(String),
}

impl fmt::Display for VendorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VendorError::Io(e) => write!(f, "io: {e}"),
            VendorError::Command(m) => write!(f, "command: {m}"),
        }
    }
}
impl std::error::Error for VendorError {}
impl From<std::io::Error> for VendorError {
    fn from(e: std::io::Error) -> Self {
        VendorError::Io(e)
    }
}

/// Parse `ldd` lines `name => /abs/path (0x…)`; skip in-memory/loader entries.
pub fn shared_libraries(binary: &Path) -> Result<Vec<PathBuf>, VendorError> {
    let out = Command::new("ldd") // no shell
        .arg(binary)
        .output()
        .map_err(|e| VendorError::Command(format!("ldd: {e}")))?;
    if !out.status.success() {
        return Err(VendorError::Command("ldd failed".into()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut libs = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some((_, rest)) = line.split_once("=>") {
            let p = rest.split_whitespace().next().unwrap_or("");
            if p.starts_with('/')
                && Path::new(p).exists()
                && !libs.iter().any(|x| x == Path::new(p))
            {
                libs.push(PathBuf::from(p));
            }
        }
    }
    Ok(libs)
}

/// Locate installed `yt_dlp` Python package dir via python3 argv.
pub fn yt_dlp_package() -> Option<PathBuf> {
    let out = Command::new("python3") // no shell
        .args([
            "-c",
            "import os, yt_dlp; print(os.path.dirname(yt_dlp.__file__))",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if p.is_empty() {
        None
    } else {
        Some(PathBuf::from(p))
    }
}

/// Recursively copy a directory tree.
pub fn copy_tree(src: &Path, dst: &Path) -> Result<(), VendorError> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&from, &to)?;
        } else if entry.file_type()?.is_file() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    #[test]
    fn parse_ldd_line_format() {
        // Parsing logic is inline in shared_libraries; verify a typical string shape.
        let line = "libavcodec.so.62 => /usr/lib64/libavcodec.so.62 (0x00007f)";
        let (_, rest) = line.split_once("=>").unwrap();
        let p = rest.split_whitespace().next().unwrap();
        assert_eq!(p, "/usr/lib64/libavcodec.so.62");
        assert!(p.starts_with('/'));
    }
}
