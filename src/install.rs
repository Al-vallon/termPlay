//! `termplay install` — self-contained local installation.
//!
//! Copies current termPlay binary + available `mpv`/`yt-dlp` into a prefix,
//! writes a launcher exporting `MPV_PATH`/`YT_DLP_PATH`, verifies versions.
//! **No shell for the application itself.** No silent `dnf`; no vendored OS
//! libraries. Limits: mpv dynamic libs and yt-dlp/python must exist on host.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug)]
pub enum InstallError {
    Io(std::io::Error),
    Missing(&'static str, String),
    Verify(String),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstallError::Io(e) => write!(f, "io: {e}"),
            InstallError::Missing(n, h) => write!(f, "{n} not found ({h})"),
            InstallError::Verify(m) => write!(f, "verify failed: {m}"),
        }
    }
}
impl std::error::Error for InstallError {}
impl From<crate::vendor::VendorError> for InstallError {
    fn from(e: crate::vendor::VendorError) -> Self {
        InstallError::Verify(e.to_string())
    }
}
impl From<std::io::Error> for InstallError {
    fn from(e: std::io::Error) -> Self {
        InstallError::Io(e)
    }
}

/// `termplay install [--prefix PATH]`. `--prefix` defaults to `~/.local`
/// or `TERMPLAY_INSTALL_PREFIX`.
pub fn run(args: &[String]) -> Result<(), InstallError> {
    let vendor = args.iter().any(|a| a == "--vendor");
    let prefix = parse_prefix(args)?;
    let bin_dir = prefix.join("bin");
    let data_dir = prefix.join("share").join("termplay");
    let tools_dir = data_dir.join("bin");
    for d in [&bin_dir, &tools_dir] {
        std::fs::create_dir_all(d)?;
    }

    let exe = std::env::current_exe()?;
    let app_dst = bin_dir.join("termPlay");
    copy_file(&exe, &app_dst)?;
    set_executable(&app_dst);

    let mpv_src = find_tool("mpv", "MPV_PATH")?;
    let ytdlp_src = find_tool("yt-dlp", "YT_DLP_PATH")?;
    let mpv_dst = tools_dir.join("mpv");
    let ytdlp_dst = tools_dir.join("yt-dlp");
    copy_file(&mpv_src, &mpv_dst)?;
    copy_file(&ytdlp_src, &ytdlp_dst)?;
    set_executable(&mpv_dst);
    set_executable(&ytdlp_dst);

    let mut vendor_env = String::new();
    let mut mpv_libdir: Option<PathBuf> = None;
    if vendor {
        let libdir = tools_dir.join("lib");
        std::fs::create_dir_all(&libdir)?;
        for lib in crate::vendor::shared_libraries(&mpv_dst)? {
            if let Some(name) = lib.file_name() {
                std::fs::copy(&lib, libdir.join(name))?;
            }
        }
        mpv_libdir = Some(libdir.clone());
        vendor_env.push_str(&format!(
            "export LD_LIBRARY_PATH={}\n",
            shell_quote(&libdir.to_string_lossy())
        ));
        if let Some(pkg) = crate::vendor::yt_dlp_package() {
            let dst = tools_dir.join("pylib").join("yt_dlp");
            crate::vendor::copy_tree(&pkg, &dst)?;
            let pylib = tools_dir.join("pylib");
            vendor_env.push_str(&format!(
                "export PYTHONPATH={}\n",
                shell_quote(&pylib.to_string_lossy())
            ));
        } else {
            println!("note: yt_dlp Python package not found; system copy used");
        }
    }

    verify_version(&mpv_dst, "mpv", mpv_libdir.as_deref())?;
    verify_version(&ytdlp_dst, "yt-dlp", None)?;

    // Launcher (POSIX sh exec only; app never uses a shell).
    let launcher = bin_dir.join("termplay");
    std::fs::write(
        &launcher,
        format!(
            "#!/bin/sh\nexport MPV_PATH={}\nexport YT_DLP_PATH={}\n{}exec {} \"$@\"\n",
            shell_quote(&mpv_dst.to_string_lossy()),
            shell_quote(&ytdlp_dst.to_string_lossy()),
            vendor_env,
            shell_quote(&app_dst.to_string_lossy()),
        ),
    )?;
    set_executable(&launcher);

    println!("termPlay installed");
    println!("  launcher: {}", launcher.display());
    println!("  mpv:      {}", mpv_dst.display());
    println!("  yt-dlp:   {}", ytdlp_dst.display());
    if vendor {
        println!("note: kernel/glibc loader + python3 interpreter remain host dependencies.");
    } else {
        println!("note: mpv shared libraries + python/yt_dlp runtime remain system dependencies.");
    }
    Ok(())
}

fn parse_prefix(args: &[String]) -> Result<PathBuf, InstallError> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--prefix" {
            return Ok(PathBuf::from(it.next().ok_or_else(|| {
                InstallError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "--prefix requires a path",
                ))
            })?));
        }
    }
    if let Ok(p) = std::env::var("TERMPLAY_INSTALL_PREFIX")
        && !p.is_empty()
    {
        return Ok(PathBuf::from(p));
    }
    let home = std::env::var_os("HOME")
        .ok_or_else(|| InstallError::Missing("HOME", "set HOME or use --prefix".into()))?;
    Ok(PathBuf::from(home).join(".local"))
}

fn find_tool(name: &'static str, env_key: &str) -> Result<PathBuf, InstallError> {
    if let Ok(p) = std::env::var(env_key) {
        let p = PathBuf::from(p);
        if p.exists() {
            return Ok(p);
        }
    }
    // PATH lookup, no shell.
    let paths = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&paths) {
        let p = dir.join(name);
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(InstallError::Missing(
        name,
        format!("install {name} or set {env_key}; no silent install is performed"),
    ))
}

fn copy_file(src: &Path, dst: &Path) -> Result<(), InstallError> {
    std::fs::copy(src, dst)?;
    Ok(())
}

#[cfg(unix)]
fn set_executable(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(p) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o111);
        let _ = std::fs::set_permissions(p, perms);
    }
}
#[cfg(not(unix))]
fn set_executable(_p: &Path) {}

fn verify_version(bin: &Path, name: &str, libdir: Option<&Path>) -> Result<(), InstallError> {
    let mut cmd = Command::new(bin); // no shell
    cmd.arg("--version");
    if let Some(d) = libdir {
        cmd.env("LD_LIBRARY_PATH", d);
    }
    let out = cmd
        .output()
        .map_err(|e| InstallError::Verify(format!("{name}: {e}")))?;
    if !out.status.success() {
        return Err(InstallError::Verify(format!(
            "{name}: exit {}",
            out.status.code().unwrap_or(-1)
        )));
    }
    let v = String::from_utf8_lossy(&out.stdout);
    println!("  {} {}", name, v.lines().next().unwrap_or("").trim());
    Ok(())
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_from_arg() {
        let p = parse_prefix(&["--prefix".into(), "/tmp/x".into()]).unwrap();
        assert_eq!(p, PathBuf::from("/tmp/x"));
    }

    #[test]
    fn shell_quote_escapes() {
        assert_eq!(shell_quote("/a/b"), "'/a/b'");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }
}
