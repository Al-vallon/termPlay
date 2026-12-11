//! `termplay install` / `termplay uninstall`.
//!
//! Install copies the current binary and the available `mpv` / `yt-dlp`
//! executables into a prefix, then writes a launcher that exports
//! `MPV_PATH` and `YT_DLP_PATH`. Uninstall removes only those files.
//!
//! Prefix and file names follow the host OS:
//! - Linux and macOS: `~/.local`, POSIX launcher `bin/termplay`, binary `bin/termPlay`
//! - Windows: `%LOCALAPPDATA%\termPlay`, launcher `bin/termplay.cmd`, binary `bin/termPlay.exe`
//!
//! A manifest under `share/termplay` lists every installed file. Uninstall
//! refuses paths that leave the prefix. No shell is used to copy or delete.

use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const MANIFEST_NAME: &str = "MANIFEST";
const MANIFEST_MAGIC: &str = "termplay-install-v1";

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HostOs {
    Unix,
    Windows,
}

fn current_os() -> HostOs {
    if cfg!(windows) {
        HostOs::Windows
    } else {
        HostOs::Unix
    }
}

struct InstallLayout {
    prefix: PathBuf,
    bin_dir: PathBuf,
    data_dir: PathBuf,
    tools_dir: PathBuf,
    app_path: PathBuf,
    launcher_path: PathBuf,
    manifest_path: PathBuf,
}

fn layout_for(prefix: PathBuf, os: HostOs) -> InstallLayout {
    let bin_dir = prefix.join("bin");
    let data_dir = prefix.join("share").join("termplay");
    let tools_dir = data_dir.join("bin");
    let (app_name, launcher_name) = match os {
        HostOs::Windows => ("termPlay.exe", "termplay.cmd"),
        HostOs::Unix => ("termPlay", "termplay"),
    };
    InstallLayout {
        app_path: bin_dir.join(app_name),
        launcher_path: bin_dir.join(launcher_name),
        manifest_path: data_dir.join(MANIFEST_NAME),
        tools_dir,
        data_dir,
        bin_dir,
        prefix,
    }
}

struct ToolEnv {
    mpv: PathBuf,
    ytdlp: PathBuf,
    app: PathBuf,
    lib_dir: Option<PathBuf>,
    python_path: Option<PathBuf>,
}

/// `termplay install [--prefix PATH] [--vendor]`.
///
/// `--prefix` defaults to `TERMPLAY_INSTALL_PREFIX`, then to `~/.local` on
/// Linux and macOS, or `%LOCALAPPDATA%\termPlay` on Windows.
pub fn run(args: &[String]) -> Result<(), InstallError> {
    let os = current_os();
    let vendor = args.iter().any(|a| a == "--vendor");
    if vendor && os == HostOs::Windows {
        return Err(InstallError::Verify(
            "--vendor is unsupported on Windows".into(),
        ));
    }
    let prefix = absolute_prefix(parse_prefix(args)?)?;
    ensure_prefix_safe(&prefix)?;
    let layout = layout_for(prefix, os);
    for dir in [&layout.bin_dir, &layout.tools_dir] {
        std::fs::create_dir_all(dir)?;
    }

    let exe = std::env::current_exe()?;
    copy_file(&exe, &layout.app_path)?;
    set_executable(&layout.app_path);

    let mpv_src = find_tool("mpv", "MPV_PATH")?;
    let ytdlp_src = find_tool("yt-dlp", "YT_DLP_PATH")?;
    let mpv_dst = layout.tools_dir.join(file_name_of(&mpv_src)?);
    let ytdlp_dst = layout.tools_dir.join(file_name_of(&ytdlp_src)?);
    copy_file(&mpv_src, &mpv_dst)?;
    copy_file(&ytdlp_src, &ytdlp_dst)?;
    set_executable(&mpv_dst);
    set_executable(&ytdlp_dst);

    let mut lib_dir = None;
    let mut python_path = None;
    if vendor {
        let dir = layout.tools_dir.join("lib");
        std::fs::create_dir_all(&dir)?;
        for lib in crate::vendor::shared_libraries(&mpv_dst)? {
            if let Some(name) = lib.file_name() {
                std::fs::copy(&lib, dir.join(name))?;
            }
        }
        lib_dir = Some(dir);
        if let Some(pkg) = crate::vendor::yt_dlp_package() {
            let dst = layout.tools_dir.join("pylib").join("yt_dlp");
            crate::vendor::copy_tree(&pkg, &dst)?;
            python_path = Some(layout.tools_dir.join("pylib"));
        } else {
            println!("note: yt_dlp Python package not found; system copy used");
        }
    }

    verify_version(&mpv_dst, "mpv", lib_dir.as_deref())?;
    verify_version(&ytdlp_dst, "yt-dlp", None)?;

    let tool_env = ToolEnv {
        mpv: mpv_dst.clone(),
        ytdlp: ytdlp_dst.clone(),
        app: layout.app_path.clone(),
        lib_dir: lib_dir.clone(),
        python_path,
    };
    let launcher = render_launcher(os, &tool_env)?;
    std::fs::write(&layout.launcher_path, launcher)?;
    set_executable(&layout.launcher_path);

    let mut files = vec![layout.app_path.clone(), layout.launcher_path.clone()];
    collect_files(&layout.data_dir, &mut files)?;
    write_manifest(&layout, &files)?;

    println!("termPlay installed");
    println!("  prefix:   {}", layout.prefix.display());
    println!("  launcher: {}", layout.launcher_path.display());
    println!("  mpv:      {}", mpv_dst.display());
    println!("  yt-dlp:   {}", ytdlp_dst.display());
    println!(
        "  uninstall: termplay uninstall --prefix {}",
        layout.prefix.display()
    );
    if vendor {
        println!("note: kernel/glibc loader + python3 interpreter remain host dependencies.");
    } else {
        println!("note: mpv shared libraries + python/yt_dlp runtime remain system dependencies.");
    }
    Ok(())
}

/// `termplay uninstall [--prefix PATH]`. Same prefix rules as install.
/// Removes only files recorded for this prefix. Idempotent.
pub fn uninstall(args: &[String]) -> Result<(), InstallError> {
    let prefix = absolute_prefix(parse_prefix(args)?)?;
    ensure_prefix_safe(&prefix)?;
    let layout = layout_for(prefix, current_os());
    let removed = purge_install(&layout)?;
    if removed.is_empty() {
        println!(
            "termPlay is not installed under {}",
            layout.prefix.display()
        );
        return Ok(());
    }
    println!("termPlay uninstalled");
    println!("  prefix: {}", layout.prefix.display());
    println!("  files:  {}", removed.len());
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
    default_prefix(current_os())
}

fn default_prefix(os: HostOs) -> Result<PathBuf, InstallError> {
    let home = match os {
        HostOs::Windows => std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")),
        HostOs::Unix => std::env::var_os("HOME"),
    };
    let local = std::env::var_os("LOCALAPPDATA");
    default_prefix_from(
        os,
        home.as_deref().map(Path::new),
        local.as_deref().map(Path::new),
    )
}

fn default_prefix_from(
    os: HostOs,
    home: Option<&Path>,
    local_app_data: Option<&Path>,
) -> Result<PathBuf, InstallError> {
    match os {
        HostOs::Windows => {
            if let Some(local) = local_app_data.filter(|path| !path.as_os_str().is_empty()) {
                return Ok(local.join("termPlay"));
            }
            let home = home.ok_or_else(|| {
                InstallError::Missing("LOCALAPPDATA", "set LOCALAPPDATA or use --prefix".into())
            })?;
            Ok(home.join("AppData").join("Local").join("termPlay"))
        }
        HostOs::Unix => {
            let home = home
                .ok_or_else(|| InstallError::Missing("HOME", "set HOME or use --prefix".into()))?;
            Ok(home.join(".local"))
        }
    }
}

fn absolute_prefix(prefix: PathBuf) -> Result<PathBuf, InstallError> {
    let prefix = if prefix.is_absolute() {
        prefix
    } else {
        std::env::current_dir()?.join(prefix)
    };
    Ok(normalize(&prefix))
}

fn ensure_prefix_safe(prefix: &Path) -> Result<(), InstallError> {
    let mut normal = 0;
    for component in prefix.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {}
            Component::Normal(_) => normal += 1,
            Component::CurDir | Component::ParentDir => {
                return Err(InstallError::Verify(
                    "install prefix must not contain '.' or '..'".into(),
                ));
            }
        }
    }
    if normal == 0 {
        return Err(InstallError::Verify(
            "refusing to use a filesystem root as the install prefix".into(),
        ));
    }
    Ok(())
}

fn find_tool(name: &'static str, env_key: &str) -> Result<PathBuf, InstallError> {
    if let Ok(p) = std::env::var(env_key) {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
    }
    let paths = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&paths) {
        for candidate in tool_file_names(name) {
            let path = dir.join(&candidate);
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    Err(InstallError::Missing(
        name,
        format!("install {name} or set {env_key}; no silent install is performed"),
    ))
}

fn tool_file_names(name: &str) -> Vec<String> {
    if current_os() == HostOs::Windows {
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            name.to_string(),
        ]
    } else {
        vec![name.to_string()]
    }
}

fn file_name_of(path: &Path) -> Result<String, InstallError> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty() && name != "." && name != "..")
        .ok_or_else(|| {
            InstallError::Verify(format!("cannot use {} as a file name", path.display()))
        })
}

fn copy_file(src: &Path, dst: &Path) -> Result<(), InstallError> {
    std::fs::copy(src, dst)?;
    Ok(())
}

#[cfg(unix)]
fn set_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o111);
        let _ = std::fs::set_permissions(path, perms);
    }
}
#[cfg(not(unix))]
fn set_executable(_path: &Path) {}

fn verify_version(bin: &Path, name: &str, libdir: Option<&Path>) -> Result<(), InstallError> {
    let mut cmd = Command::new(bin); // no shell
    cmd.arg("--version");
    if let Some(dir) = libdir {
        cmd.env(shared_lib_env_key(HostOs::Unix, std::env::consts::OS), dir);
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
    let version = String::from_utf8_lossy(&out.stdout);
    println!("  {} {}", name, version.lines().next().unwrap_or("").trim());
    Ok(())
}

fn shared_lib_env_key(os: HostOs, target_os: &str) -> &'static str {
    match os {
        HostOs::Windows => "PATH",
        HostOs::Unix if target_os == "macos" => "DYLD_LIBRARY_PATH",
        HostOs::Unix => "LD_LIBRARY_PATH",
    }
}

fn render_launcher(os: HostOs, env: &ToolEnv) -> Result<String, InstallError> {
    match os {
        HostOs::Unix => Ok(render_unix_launcher(
            env,
            shared_lib_env_key(os, std::env::consts::OS),
        )),
        HostOs::Windows => render_windows_launcher(env),
    }
}

fn render_unix_launcher(env: &ToolEnv, lib_key: &str) -> String {
    let mut script = String::from("#!/bin/sh\n");
    script.push_str(&format!(
        "export MPV_PATH={}\nexport YT_DLP_PATH={}\n",
        shell_quote(&env.mpv.to_string_lossy()),
        shell_quote(&env.ytdlp.to_string_lossy()),
    ));
    if let Some(lib) = &env.lib_dir {
        script.push_str(&format!(
            "export {lib_key}={}\n",
            shell_quote(&lib.to_string_lossy())
        ));
    }
    if let Some(python) = &env.python_path {
        script.push_str(&format!(
            "export PYTHONPATH={}\n",
            shell_quote(&python.to_string_lossy())
        ));
    }
    script.push_str(&format!(
        "exec {} \"$@\"\n",
        shell_quote(&env.app.to_string_lossy())
    ));
    script
}

fn render_windows_launcher(env: &ToolEnv) -> Result<String, InstallError> {
    for path in [&env.mpv, &env.ytdlp, &env.app]
        .into_iter()
        .chain(env.lib_dir.as_ref())
        .chain(env.python_path.as_ref())
    {
        ensure_cmd_safe(path)?;
    }
    let mut script = String::from("@echo off\r\nsetlocal\r\n");
    script.push_str(&cmd_set("MPV_PATH", &env.mpv.to_string_lossy()));
    script.push_str(&cmd_set("YT_DLP_PATH", &env.ytdlp.to_string_lossy()));
    if let Some(lib) = &env.lib_dir {
        let escaped = lib.to_string_lossy().replace('%', "%%");
        script.push_str(&format!("set \"PATH={escaped};%PATH%\"\r\n"));
    }
    if let Some(python) = &env.python_path {
        script.push_str(&cmd_set("PYTHONPATH", &python.to_string_lossy()));
    }
    let app = env.app.to_string_lossy().replace('%', "%%");
    script.push_str(&format!("\"{app}\" %*\r\n"));
    Ok(script)
}

fn cmd_set(key: &str, value: &str) -> String {
    let value = value.replace('%', "%%");
    format!("set \"{key}={value}\"\r\n")
}

fn ensure_cmd_safe(path: &Path) -> Result<(), InstallError> {
    let text = path.to_string_lossy();
    if text.contains('"') || text.contains('\n') || text.contains('\r') {
        return Err(InstallError::Verify(format!(
            "path cannot be quoted for cmd: {text}"
        )));
    }
    Ok(())
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn purge_install(layout: &InstallLayout) -> Result<Vec<PathBuf>, InstallError> {
    if link_exists(&layout.manifest_path) {
        return purge_manifest(layout);
    }
    purge_legacy(layout)
}

fn purge_manifest(layout: &InstallLayout) -> Result<Vec<PathBuf>, InstallError> {
    let rels = read_manifest(&layout.manifest_path)?;
    let mut targets = Vec::with_capacity(rels.len());
    for rel in &rels {
        targets.push(resolve_manifest_entry(&layout.prefix, rel)?);
    }
    for path in &targets {
        if link_exists(path) && std::fs::symlink_metadata(path)?.is_dir() {
            return Err(InstallError::Verify(format!(
                "manifest entry is a directory: {}",
                path.display()
            )));
        }
    }
    let mut removed = Vec::new();
    for path in targets {
        if link_exists(&path) {
            std::fs::remove_file(&path)?;
            removed.push(path);
        }
    }
    if link_exists(&layout.manifest_path) {
        std::fs::remove_file(&layout.manifest_path)?;
        removed.push(layout.manifest_path.clone());
    }
    remove_empty_parents(layout, &removed)?;
    Ok(removed)
}

fn purge_legacy(layout: &InstallLayout) -> Result<Vec<PathBuf>, InstallError> {
    // One prefix can hold either the POSIX names or the Windows names,
    // depending on which OS performed the install.
    let layouts = [
        layout_for(layout.prefix.clone(), HostOs::Unix),
        layout_for(layout.prefix.clone(), HostOs::Windows),
    ];
    let data_ours = looks_like_data_dir(&layouts[0].data_dir);
    let launchers_ours: Vec<bool> = layouts
        .iter()
        .map(|candidate| is_our_launcher(&candidate.launcher_path))
        .collect();
    if !data_ours && launchers_ours.iter().all(|ours| !ours) {
        return Ok(Vec::new());
    }
    let mut removed = Vec::new();
    for (candidate, ours) in layouts.iter().zip(launchers_ours) {
        if ours {
            std::fs::remove_file(&candidate.launcher_path)?;
            removed.push(candidate.launcher_path.clone());
        }
        if (ours || data_ours) && link_exists(&candidate.app_path) {
            std::fs::remove_file(&candidate.app_path)?;
            removed.push(candidate.app_path.clone());
        }
    }
    if data_ours {
        collect_files(&layouts[0].data_dir, &mut removed)?;
        std::fs::remove_dir_all(&layouts[0].data_dir)?;
    }
    remove_empty_parents(&layouts[0], &removed)?;
    Ok(removed)
}

fn read_manifest(path: &Path) -> Result<Vec<String>, InstallError> {
    let text = std::fs::read_to_string(path)?;
    let mut lines = text.lines();
    match lines.next() {
        Some(MANIFEST_MAGIC) => {}
        _ => {
            return Err(InstallError::Verify("unrecognized install manifest".into()));
        }
    }
    Ok(lines
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

fn resolve_manifest_entry(prefix: &Path, rel: &str) -> Result<PathBuf, InstallError> {
    if rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') || rel.contains('\0') {
        return Err(InstallError::Verify(format!(
            "refusing manifest path: {rel}"
        )));
    }
    let mut full = prefix.to_path_buf();
    for part in rel.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            return Err(InstallError::Verify(format!(
                "refusing manifest path: {rel}"
            )));
        }
        full.push(part);
    }
    if !contained(prefix, &full) {
        return Err(InstallError::Verify(format!(
            "refusing manifest path: {rel}"
        )));
    }
    Ok(full)
}

fn write_manifest(layout: &InstallLayout, files: &[PathBuf]) -> Result<(), InstallError> {
    let mut rels = Vec::new();
    for file in files {
        if file == &layout.manifest_path {
            continue;
        }
        rels.push(relative_to_prefix(&layout.prefix, file)?);
    }
    rels.sort();
    rels.dedup();
    let mut body = String::from(MANIFEST_MAGIC);
    body.push('\n');
    for rel in &rels {
        body.push_str(rel);
        body.push('\n');
    }
    if let Some(parent) = layout.manifest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&layout.manifest_path, body)?;
    Ok(())
}

fn relative_to_prefix(prefix: &Path, path: &Path) -> Result<String, InstallError> {
    let prefix = normalize(prefix);
    let path = normalize(path);
    if !contained(&prefix, &path) {
        return Err(InstallError::Verify(format!(
            "refusing to record path outside the prefix: {}",
            path.display()
        )));
    }
    let rel = path
        .strip_prefix(&prefix)
        .map_err(|e| InstallError::Verify(e.to_string()))?;
    let mut parts = Vec::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            _ => {
                return Err(InstallError::Verify(
                    "install manifest entry must be a relative file path".into(),
                ));
            }
        }
    }
    Ok(parts.join("/"))
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), InstallError> {
    if !link_exists(dir) {
        return Ok(());
    }
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        out.push(dir.to_path_buf());
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() || meta.is_file() {
            out.push(path);
        } else if meta.is_dir() {
            collect_files(&path, out)?;
        }
    }
    Ok(())
}

fn remove_empty_parents(layout: &InstallLayout, removed: &[PathBuf]) -> Result<(), InstallError> {
    let mut dirs = Vec::new();
    for path in removed {
        let mut current = path.parent().map(Path::to_path_buf);
        while let Some(dir) = current {
            if dir == layout.prefix {
                if may_remove_prefix(&dir) && !dirs.iter().any(|existing| existing == &dir) {
                    dirs.push(dir);
                }
                break;
            }
            if !contained(&layout.prefix, &dir) {
                break;
            }
            if !dirs.iter().any(|existing| existing == &dir) {
                dirs.push(dir.clone());
            }
            current = dir.parent().map(Path::to_path_buf);
        }
    }
    dirs.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
    for dir in dirs {
        if link_exists(&dir) {
            let _ = std::fs::remove_dir(&dir);
        }
    }
    Ok(())
}

fn may_remove_prefix(prefix: &Path) -> bool {
    prefix.file_name().is_some_and(|name| name == "termPlay")
}

fn looks_like_data_dir(data_dir: &Path) -> bool {
    let bin = data_dir.join("bin");
    ["mpv", "mpv.exe", "yt-dlp", "yt-dlp.exe"]
        .iter()
        .any(|name| link_exists(&bin.join(name)))
}

fn is_our_launcher(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    let head: String = text.chars().take(800).collect();
    head.contains("MPV_PATH=") && head.contains("YT_DLP_PATH=")
}

fn link_exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn contained(prefix: &Path, path: &Path) -> bool {
    let prefix = normalize(prefix);
    let path = normalize(path);
    path.starts_with(&prefix) && path != prefix
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_from_arg() {
        let prefix = parse_prefix(&["--prefix".into(), "/tmp/x".into()]).unwrap();
        assert_eq!(prefix, PathBuf::from("/tmp/x"));
    }

    #[test]
    fn shell_quote_escapes() {
        assert_eq!(shell_quote("/a/b"), "'/a/b'");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }

    #[test]
    fn default_prefixes_follow_the_os() {
        let home = Path::new("/home/ada");
        let local = Path::new("/Users/ada/AppData/Local");
        assert_eq!(
            default_prefix_from(HostOs::Unix, Some(home), Some(local)).unwrap(),
            PathBuf::from("/home/ada/.local")
        );
        assert_eq!(
            default_prefix_from(HostOs::Windows, Some(home), Some(local)).unwrap(),
            local.join("termPlay")
        );
        assert_eq!(
            default_prefix_from(HostOs::Windows, Some(home), None).unwrap(),
            PathBuf::from("/home/ada/AppData/Local/termPlay")
        );
        assert!(default_prefix_from(HostOs::Unix, None, None).is_err());
    }

    #[test]
    fn layout_names_follow_the_os() {
        let prefix = PathBuf::from("/tmp/termPlay");
        let unix = layout_for(prefix.clone(), HostOs::Unix);
        assert_eq!(unix.launcher_path.file_name().unwrap(), "termplay");
        assert_eq!(unix.app_path.file_name().unwrap(), "termPlay");
        let windows = layout_for(prefix, HostOs::Windows);
        assert_eq!(windows.launcher_path.file_name().unwrap(), "termplay.cmd");
        assert_eq!(windows.app_path.file_name().unwrap(), "termPlay.exe");
    }

    #[test]
    fn library_path_follows_the_os() {
        assert_eq!(shared_lib_env_key(HostOs::Unix, "linux"), "LD_LIBRARY_PATH");
        assert_eq!(
            shared_lib_env_key(HostOs::Unix, "macos"),
            "DYLD_LIBRARY_PATH"
        );
        assert_eq!(shared_lib_env_key(HostOs::Windows, "windows"), "PATH");
    }

    #[test]
    fn launchers_export_tool_paths() {
        let env = ToolEnv {
            mpv: PathBuf::from("/opt/termPlay/mpv"),
            ytdlp: PathBuf::from("/opt/termPlay/yt-dlp"),
            app: PathBuf::from("/opt/termPlay/termPlay"),
            lib_dir: Some(PathBuf::from("/opt/termPlay/lib")),
            python_path: Some(PathBuf::from("/opt/termPlay/pylib")),
        };
        let unix = render_unix_launcher(&env, "LD_LIBRARY_PATH");
        assert!(unix.starts_with("#!/bin/sh\n"));
        assert!(unix.contains("export MPV_PATH='/opt/termPlay/mpv'\n"));
        assert!(unix.contains("export LD_LIBRARY_PATH='/opt/termPlay/lib'\n"));
        assert!(unix.contains("exec '/opt/termPlay/termPlay' \"$@\"\n"));
        let macos = render_unix_launcher(&env, "DYLD_LIBRARY_PATH");
        assert!(macos.contains("export DYLD_LIBRARY_PATH='/opt/termPlay/lib'\n"));

        let windows = render_windows_launcher(&ToolEnv {
            mpv: PathBuf::from(r"C:\Users\ada\AppData\Local\termPlay\bin\mpv.exe"),
            ytdlp: PathBuf::from(r"C:\Users\ada\AppData\Local\termPlay\bin\yt-dlp.exe"),
            app: PathBuf::from(r"C:\Users\ada\AppData\Local\termPlay\bin\termPlay.exe"),
            lib_dir: None,
            python_path: None,
        })
        .unwrap();
        assert!(windows.contains("set \"MPV_PATH="));
        assert!(windows.contains("set \"YT_DLP_PATH="));
        assert!(windows.contains("%*\r\n"));
        assert!(!windows.contains("%%"));
    }

    #[test]
    fn windows_launcher_escapes_percent() {
        let windows = render_windows_launcher(&ToolEnv {
            mpv: PathBuf::from(r"C:\a%b\mpv.exe"),
            ytdlp: PathBuf::from(r"C:\a%b\yt-dlp.exe"),
            app: PathBuf::from(r"C:\a%b\termPlay.exe"),
            lib_dir: None,
            python_path: None,
        })
        .unwrap();
        assert!(windows.contains(r"C:\a%%b\mpv.exe"));
        assert!(!windows.contains("C:\\a%b\\"));
    }

    #[test]
    fn filesystem_root_is_refused() {
        assert!(ensure_prefix_safe(Path::new("/")).is_err());
        assert!(ensure_prefix_safe(Path::new("/tmp/termPlay")).is_ok());
    }

    #[test]
    fn normalize_drops_parent_segments() {
        assert_eq!(
            normalize(Path::new("/tmp/a/../../etc")),
            PathBuf::from("/etc")
        );
    }

    #[test]
    fn manifest_uninstall_removes_owned_files_only() {
        let root = scratch("manifest");
        let prefix = root.join("local");
        let layout = layout_for(prefix, HostOs::Unix);
        std::fs::create_dir_all(&layout.bin_dir).unwrap();
        std::fs::create_dir_all(&layout.tools_dir).unwrap();
        std::fs::write(&layout.app_path, b"app").unwrap();
        std::fs::write(&layout.launcher_path, b"launcher").unwrap();
        std::fs::write(layout.tools_dir.join("mpv"), b"mpv").unwrap();
        let unrelated = layout.bin_dir.join("other");
        std::fs::write(&unrelated, b"keep").unwrap();
        let share_other = layout.prefix.join("share").join("other");
        std::fs::create_dir_all(&share_other).unwrap();
        std::fs::write(share_other.join("file"), b"keep").unwrap();
        write_manifest(
            &layout,
            &[
                layout.app_path.clone(),
                layout.launcher_path.clone(),
                layout.tools_dir.join("mpv"),
            ],
        )
        .unwrap();

        let removed = purge_install(&layout).unwrap();
        assert!(removed.len() >= 4);
        assert!(!layout.app_path.exists());
        assert!(!layout.launcher_path.exists());
        assert!(!layout.data_dir.exists());
        assert!(unrelated.exists());
        assert!(share_other.join("file").exists());
        assert!(layout.prefix.exists());
        let again = purge_install(&layout).unwrap();
        assert!(again.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn manifest_rejects_paths_outside_the_prefix() {
        let root = scratch("escape");
        let prefix = root.join("local");
        let layout = layout_for(prefix, HostOs::Unix);
        std::fs::create_dir_all(&layout.bin_dir).unwrap();
        std::fs::create_dir_all(&layout.data_dir).unwrap();
        std::fs::write(&layout.app_path, b"app").unwrap();
        let outside = root.join("secret");
        std::fs::write(&outside, b"secret").unwrap();
        std::fs::write(
            &layout.manifest_path,
            "termplay-install-v1\nbin/termPlay\n../secret\n",
        )
        .unwrap();

        let err = purge_install(&layout).unwrap_err();
        assert!(err.to_string().contains("refusing"));
        assert!(layout.app_path.exists());
        assert_eq!(std::fs::read(&outside).unwrap(), b"secret");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn legacy_uninstall_keeps_unrelated_files() {
        let root = scratch("legacy");
        let prefix = root.join("local");
        let layout = layout_for(prefix, HostOs::Unix);
        std::fs::create_dir_all(&layout.bin_dir).unwrap();
        std::fs::create_dir_all(&layout.tools_dir).unwrap();
        std::fs::write(&layout.app_path, b"app").unwrap();
        std::fs::write(
            &layout.launcher_path,
            b"#!/bin/sh\nexport MPV_PATH=/opt/mpv\nexport YT_DLP_PATH=/opt/yt-dlp\n",
        )
        .unwrap();
        std::fs::write(layout.tools_dir.join("mpv"), b"mpv").unwrap();
        let unrelated = layout.bin_dir.join("other");
        std::fs::write(&unrelated, b"keep").unwrap();

        purge_install(&layout).unwrap();
        assert!(!layout.launcher_path.exists());
        assert!(!layout.app_path.exists());
        assert!(!layout.data_dir.exists());
        assert!(unrelated.exists());
        assert!(layout.prefix.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn legacy_uninstall_also_clears_the_other_os_names() {
        let root = scratch("cross");
        let prefix = root.join("local");
        let unix = layout_for(prefix.clone(), HostOs::Unix);
        std::fs::create_dir_all(&unix.bin_dir).unwrap();
        std::fs::create_dir_all(&unix.tools_dir).unwrap();
        std::fs::write(&unix.app_path, b"app").unwrap();
        std::fs::write(
            &unix.launcher_path,
            b"#!/bin/sh\nexport MPV_PATH=/opt/mpv\nexport YT_DLP_PATH=/opt/yt-dlp\n",
        )
        .unwrap();
        std::fs::write(unix.tools_dir.join("mpv"), b"mpv").unwrap();
        let windows = layout_for(prefix, HostOs::Windows);

        purge_install(&windows).unwrap();
        assert!(!unix.launcher_path.exists());
        assert!(!unix.app_path.exists());
        assert!(!unix.data_dir.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn foreign_launcher_is_left_in_place() {
        let root = scratch("foreign");
        let layout = layout_for(root.join("local"), HostOs::Unix);
        std::fs::create_dir_all(&layout.bin_dir).unwrap();
        std::fs::write(&layout.launcher_path, b"#!/bin/sh\necho hi\n").unwrap();
        std::fs::write(&layout.app_path, b"app").unwrap();
        let removed = purge_install(&layout).unwrap();
        assert!(removed.is_empty());
        assert!(layout.launcher_path.exists());
        assert!(layout.app_path.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_dedicated_prefix_is_removed() {
        let root = scratch("dedicated");
        let prefix = root.join("termPlay");
        let layout = layout_for(prefix.clone(), HostOs::Windows);
        std::fs::create_dir_all(&layout.bin_dir).unwrap();
        std::fs::create_dir_all(&layout.tools_dir).unwrap();
        std::fs::write(&layout.app_path, b"app").unwrap();
        std::fs::write(&layout.launcher_path, b"@echo off\r\n").unwrap();
        std::fs::write(layout.tools_dir.join("mpv.exe"), b"mpv").unwrap();
        write_manifest(
            &layout,
            &[
                layout.app_path.clone(),
                layout.launcher_path.clone(),
                layout.tools_dir.join("mpv.exe"),
            ],
        )
        .unwrap();

        purge_install(&layout).unwrap();
        assert!(!prefix.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    fn scratch(label: &str) -> PathBuf {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("uninstall-tests")
            .join(format!(
                "{label}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }
}
