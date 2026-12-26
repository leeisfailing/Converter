//! Resolve bundled/development tools once without launching version probes.
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(windows)]
fn executable(name: &str) -> Cow<'_, str> {
    Cow::Owned(format!("{name}.exe"))
}

#[cfg(not(windows))]
fn executable(name: &str) -> Cow<'_, str> {
    Cow::Borrowed(name)
}

pub fn project_root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().unwrap()
            .parent().unwrap()
            .to_path_buf()
    })
}

// Tauri removes the target triple when it installs an externalBin. The source
// files retain it, so development builds must consider both names.
fn sidecar_filename(name: &str) -> Option<String> {
    let arch = if cfg!(target_arch = "x86_64") { "x86_64" }
        else if cfg!(target_arch = "aarch64") { "aarch64" }
        else if cfg!(target_arch = "x86") { "i686" }
        else { return None };
    let platform = if cfg!(target_os = "windows") {
        if cfg!(target_env = "gnu") { "pc-windows-gnu" } else { "pc-windows-msvc" }
    } else if cfg!(target_os = "macos") {
        "apple-darwin"
    } else if cfg!(target_os = "linux") {
        if cfg!(target_env = "musl") { "unknown-linux-musl" } else { "unknown-linux-gnu" }
    } else { return None };
    Some(format!("{name}-{arch}-{platform}{}", if cfg!(windows) { ".exe" } else { "" }))
}

fn tool_roots() -> &'static [PathBuf] {
    static ROOTS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    ROOTS.get_or_init(|| {
        let mut roots = Vec::with_capacity(8);
        if let Some(dir) = std::env::current_exe().ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        {
            roots.push(dir.clone());
        }
        #[cfg(target_os = "linux")]
        roots.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("bin/linux"));
        roots.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("bin"));
        roots
    })
}

fn find_in_roots(name: &str, roots: &[PathBuf]) -> Option<PathBuf> {
    let exe = executable(name);
    let mut names = vec![exe.into_owned()];
    if let Some(sidecar) = sidecar_filename(name) { names.push(sidecar); }
    roots.iter().flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

fn resolve(name: &str) -> String {
    let mut roots = tool_roots().to_vec();
    if let Some(path) = std::env::var_os("PATH") {
        roots.extend(std::env::split_paths(&path));
    }
    #[cfg(target_os = "linux")]
    if matches!(name, "ffmpeg" | "ffprobe") {
        if let Some(path) = find_in_roots(&format!("converter-{name}"), &roots) {
            return path.to_string_lossy().into_owned();
        }
    }
    find_in_roots(name, &roots)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| executable(name).into_owned())
}

pub fn ffmpeg() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| resolve("ffmpeg"))
}

pub fn ffprobe() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| resolve("ffprobe"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_installed_name_and_target_suffixed_source_name() {
        let root = tempfile::tempdir().unwrap();
        let Some(sidecar) = sidecar_filename("ffmpeg") else { return };
        let source = root.path().join(&sidecar);
        std::fs::write(&source, []).unwrap();
        let roots = [root.path().to_path_buf()];
        assert_eq!(find_in_roots("ffmpeg", &roots), Some(source));
        let installed = root.path().join(executable("ffmpeg").as_ref());
        std::fs::write(&installed, []).unwrap();
        assert_eq!(find_in_roots("ffmpeg", &roots), Some(installed));
    }

    #[test]
    fn installed_root_wins_over_later_development_root() {
        let installed = tempfile::tempdir().unwrap();
        let development = tempfile::tempdir().unwrap();
        let bundled = installed.path().join(executable("ffprobe").as_ref());
        std::fs::write(&bundled, []).unwrap();
        std::fs::write(development.path().join(executable("ffprobe").as_ref()), []).unwrap();
        assert_eq!(find_in_roots("ffprobe", &[installed.path().into(), development.path().into()]), Some(bundled));
    }
}