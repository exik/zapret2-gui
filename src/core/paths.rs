use std::path::{Path, PathBuf};

/// Resolves all directories used by zapret.
///
/// During development `cargo run` is executed from the repository root, while
/// a shipped build keeps `bin/`, `lists/`, `lua/` and `utils/` next to the exe.
/// `ZAPRET2_ROOT` is also honoured (used when the app re-launches itself with
/// UAC so the elevated process keeps pointing at the same installation).
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
    pub bin: PathBuf,
    pub lists: PathBuf,
    pub lua: PathBuf,
    pub utils: PathBuf,
    pub strategies: PathBuf,
    pub settings_file: PathBuf,
    pub test_results_file: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let mut candidates: Vec<PathBuf> = Vec::new();

        if let Ok(root) = std::env::var("ZAPRET2_ROOT") {
            if !root.trim().is_empty() {
                candidates.push(PathBuf::from(root));
            }
        }

        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.to_path_buf());
            }
        }

        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd);
        }

        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

        let root = candidates
            .into_iter()
            .find(|dir| dir.join("bin").join("winws2.exe").is_file())
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(Path::to_path_buf))
            })
            .unwrap_or_else(|| PathBuf::from("."));

        Self::from_root(root)
    }

    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let gui_data = root.join("gui_data");
        Self {
            bin: root.join("bin"),
            lists: root.join("lists"),
            lua: root.join("lua"),
            utils: root.join("utils"),
            strategies: root.join("strategies"),
            settings_file: gui_data.join("settings.json"),
            test_results_file: gui_data.join("last_test_results.json"),
            root,
        }
    }

    pub fn winws(&self) -> PathBuf {
        self.bin.join("winws2.exe")
    }

    pub fn is_installed(&self) -> bool {
        self.winws().is_file()
    }

}
