use std::path::{Path, PathBuf};

#[path = "src/icon_art.rs"]
mod icon_art;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon_art.rs");

    generate_icon();

    // MSVC builds link WebView2LoaderStatic; the GNU toolchain links the DLL
    // import library, so the loader has to sit next to the executable.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        return;
    }

    let Some(profile_dir) = profile_dir() else {
        return;
    };
    let destination = profile_dir.join("WebView2Loader.dll");
    if destination.is_file() {
        return;
    }

    let Some(loader) = find_loader(&profile_dir) else {
        println!(
            "cargo:warning=WebView2Loader.dll was not found. Copy the x64 loader next to the executable."
        );
        return;
    };

    if let Err(err) = std::fs::copy(&loader, &destination) {
        println!(
            "cargo:warning=failed to copy {} to {}: {err}",
            loader.display(),
            destination.display()
        );
    }
}

/// Writes a generated `icon.ico` to `OUT_DIR` and embeds it into the Windows
/// executable. The window and tray icons are generated from the same code at
/// runtime, so no image files are ever shipped.
fn generate_icon() {
    let Some(out_dir) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let icon_path = out_dir.join("icon.ico");
    if let Err(err) = std::fs::write(&icon_path, icon_art::build_ico()) {
        println!(
            "cargo:warning=failed to write {}: {err}",
            icon_path.display()
        );
        return;
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut resource = winres::WindowsResource::new();
    resource.set_icon(&icon_path.to_string_lossy());
    resource.set("FileDescription", "Zapret 2 GUI — обход DPI-блокировок");
    resource.set("ProductName", "Zapret 2 GUI");
    resource.set("LegalCopyright", "MIT License");
    resource.set_language(0x0419); // ru-RU
                                   // A missing Windows SDK (rc.exe) must not break the build: the generated
                                   // icon is still used for the window and tray at runtime.
    if let Err(err) = resource.compile() {
        println!("cargo:warning=could not embed the executable icon: {err}");
    }
}

fn profile_dir() -> Option<PathBuf> {
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR")?);
    // target/<profile>/build/<package>/<hash>/out -> target/<profile>
    out_dir
        .ancestors()
        .find(|path| path.file_name().and_then(|name| name.to_str()) == Some("build"))
        .and_then(Path::parent)
        .map(Path::to_path_buf)
}

fn find_loader(profile_dir: &Path) -> Option<PathBuf> {
    // A previous build of webview2-com-sys already placed the DLL in OUT_DIR.
    let build_dir = profile_dir.join("build");
    if let Ok(entries) = std::fs::read_dir(&build_dir) {
        for entry in entries.flatten() {
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("webview2-com-sys-")
            {
                continue;
            }
            let candidate = entry
                .path()
                .join("out")
                .join("x64")
                .join("WebView2Loader.dll");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // Fall back to the crate source in the cargo registry.
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".cargo"))
        })?;
    let registry_src = cargo_home.join("registry").join("src");
    let sources = std::fs::read_dir(registry_src).ok()?;
    for source in sources.flatten() {
        let dir = source.path();
        let Ok(crates) = std::fs::read_dir(&dir) else {
            continue;
        };
        for krate in crates.flatten() {
            if !krate
                .file_name()
                .to_string_lossy()
                .starts_with("webview2-com-sys-")
            {
                continue;
            }
            let candidate = krate.path().join("x64").join("WebView2Loader.dll");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
