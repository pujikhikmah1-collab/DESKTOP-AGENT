use std::collections::HashSet;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::process::Command;

use gio::prelude::*;
use gtk::glib::translate::ToGlibPtr;
use rfd::FileDialog;
use serde::Serialize;
use tauri::Manager;

mod metrics;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppEntry {
    id: String,
    name: String,
    description: String,
    executable: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WallpaperEntry {
    id: String,
    name: String,
    path: String,
    source: String,
    current: bool,
    size_bytes: u64,
    directory: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct XdgFolderEntry {
    id: String,
    label: String,
    path: String,
    exists: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ActionResult {
    ok: bool,
    message: String,
}

fn current_wallpaper() -> Option<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    [
        home.join(".config/niri/wallpaper.conf"),
        home.join(".config/flowork/wallpaper.conf"),
    ]
    .into_iter()
    .find_map(|config| {
        std::fs::read_to_string(config).ok().and_then(|contents| {
            contents
                .lines()
                .find_map(|line| line.strip_prefix("current=").map(str::to_string))
        })
    })
}

fn is_wallpaper(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "gif" | "jpeg" | "jpg" | "png" | "svg" | "webp"
            )
        })
        .unwrap_or(false)
}

#[tauri::command]
fn list_wallpapers() -> Result<Vec<WallpaperEntry>, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "Folder home pengguna tidak ditemukan.".to_string())?;
    let manifest_wallpapers = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(|core| core.join("theme/wallpapers"));
    let installed_wallpapers = PathBuf::from("/opt/floworkos/theme/wallpapers");
    let bundled_wallpapers = if installed_wallpapers.is_dir() {
        installed_wallpapers
    } else {
        manifest_wallpapers.unwrap_or_else(|| PathBuf::from("/opt/floworkos/theme/wallpapers"))
    };
    let pictures = home.join("Pictures");
    let directories = [
        (bundled_wallpapers, "Flowork"),
        (pictures.clone(), "Pictures"),
        (pictures.join("Wallpapers"), "Pictures/Wallpapers"),
        (home.join(".local/share/wallpapers"), "User wallpapers"),
        (PathBuf::from("/usr/share/backgrounds"), "System"),
    ];

    let current = current_wallpaper().and_then(|path| std::fs::canonicalize(path).ok());
    let mut seen = HashSet::new();
    let mut wallpapers = Vec::new();

    for (directory, source) in directories {
        if !directory.exists() {
            continue;
        }
        let entries = std::fs::read_dir(&directory)
            .map_err(|error| format!("Gagal membaca {}: {error}", directory.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("Gagal membaca item wallpaper: {error}"))?;
            let path = entry.path();
            if !path.is_file() || !is_wallpaper(&path) {
                continue;
            }
            let path = std::fs::canonicalize(&path)
                .map_err(|error| format!("Gagal membaca lokasi wallpaper: {error}"))?;
            if !seen.insert(path.clone()) {
                continue;
            }

            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Wallpaper")
                .replace(['_', '-'], " ");
            let name = if stem.chars().all(|character| character.is_ascii_digit()) {
                format!("Wallpaper {stem}")
            } else {
                stem
            };
            let metadata = std::fs::metadata(&path)
                .map_err(|error| format!("Gagal membaca {}: {error}", path.display()))?;
            let path_string = path.to_string_lossy().into_owned();
            wallpapers.push(WallpaperEntry {
                id: path_string.clone(),
                name,
                path: path_string,
                source: source.to_string(),
                current: current.as_ref() == Some(&path),
                size_bytes: metadata.len(),
                directory: directory.to_string_lossy().into_owned(),
            });
        }
    }

    wallpapers.sort_by(|left, right| {
        let left_number = left
            .name
            .strip_prefix("Wallpaper ")
            .and_then(|name| name.parse::<u32>().ok());
        let right_number = right
            .name
            .strip_prefix("Wallpaper ")
            .and_then(|name| name.parse::<u32>().ok());
        match (left_number, right_number) {
            (Some(left), Some(right)) => left.cmp(&right),
            _ => left.name.to_lowercase().cmp(&right.name.to_lowercase()),
        }
    });
    Ok(wallpapers)
}

fn apply_wallpaper(path: &str) -> Result<(), String> {
    let selected = std::fs::canonicalize(path)
        .map_err(|error| format!("Wallpaper tidak dapat dibuka: {error}"))?;
    let is_available = list_wallpapers()?
        .iter()
        .any(|wallpaper| Path::new(&wallpaper.path) == selected);
    if !is_available || !is_wallpaper(&selected) {
        return Err("Wallpaper harus berasal dari folder wallpaper yang terdaftar.".into());
    }

    apply_wallpaper_file(&selected)
}

fn apply_wallpaper_file(path: &Path) -> Result<(), String> {
    let helper = Path::new("/usr/local/bin/flowork-wallpaper-settings");
    if !helper.is_file() {
        return Err("Pengelola wallpaper Flowork tidak ditemukan.".to_string());
    }
    let output = Command::new(helper)
        .arg("--apply")
        .arg(path)
        .output()
        .map_err(|error| format!("Gagal menjalankan pengelola wallpaper: {error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() {
            format!(
                "Pengelola wallpaper keluar dengan status {}.",
                output.status
            )
        } else {
            detail
        });
    }
    Ok(())
}

#[tauri::command]
fn set_wallpaper(path: String) -> Result<(), String> {
    apply_wallpaper(&path)
}

#[tauri::command]
fn list_apps() -> Vec<AppEntry> {
    let mut ids = HashSet::new();
    let mut apps = gio::AppInfo::all()
        .into_iter()
        .filter(|app| app.should_show())
        .filter_map(|app| {
            let id = app.id()?.to_string();
            let name = app.display_name().to_string();

            if name.trim().is_empty() || !ids.insert(id.clone()) {
                return None;
            }

            Some(AppEntry {
                id,
                name,
                description: app
                    .description()
                    .map(|description| description.to_string())
                    .unwrap_or_default(),
                executable: app
                    .executable()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            })
        })
        .collect::<Vec<_>>();

    apps.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    apps
}

#[tauri::command]
fn launch_app(app_id: String) -> Result<(), String> {
    let app = gio::AppInfo::all()
        .into_iter()
        .find(|app| app.should_show() && app.id().as_deref() == Some(app_id.as_str()))
        .ok_or_else(|| format!("Aplikasi dengan ID “{app_id}” tidak ditemukan."))?;

    app.launch(&[], None::<&gio::AppLaunchContext>)
        .map_err(|error| format!("Gagal membuka {}: {error}", app.display_name()))
}

fn resolve_user_folder(home: &Path, folder_id: &str, user_dirs: &str) -> Result<PathBuf, String> {
    if folder_id == "home" {
        return Ok(home.to_path_buf());
    }

    let (key, fallback) = match folder_id {
        "desktop" | "desktops" => ("XDG_DESKTOP_DIR", "Desktop"),
        "documents" => ("XDG_DOCUMENTS_DIR", "Documents"),
        "downloads" => ("XDG_DOWNLOAD_DIR", "Downloads"),
        "music" => ("XDG_MUSIC_DIR", "Music"),
        "pictures" => ("XDG_PICTURES_DIR", "Pictures"),
        "projects" => ("XDG_PROJECTS_DIR", "Projects"),
        "videos" => ("XDG_VIDEOS_DIR", "Videos"),
        _ => return Err(format!("ID folder tidak didukung: {folder_id}")),
    };

    let configured = user_dirs.lines().find_map(|line| {
        let (configured_key, value) = line.trim().split_once('=')?;
        (configured_key == key).then(|| value.trim().trim_matches('"'))
    });

    let path = match configured {
        Some(value) => match value.strip_prefix("$HOME") {
            Some(relative) => home.join(relative.trim_start_matches('/')),
            None => {
                let path = PathBuf::from(value);
                if path.is_absolute() {
                    path
                } else {
                    home.join(path)
                }
            }
        },
        None => home.join(fallback),
    };
    Ok(path)
}

fn read_user_dirs(home: &Path) -> Result<String, String> {
    let config_path = home.join(".config/user-dirs.dirs");
    match std::fs::read_to_string(&config_path) {
        Ok(contents) => Ok(contents),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!(
            "Gagal membaca konfigurasi folder {}: {error}",
            config_path.display()
        )),
    }
}

fn user_folder_path(folder_id: &str) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "Folder home pengguna tidak ditemukan.".to_string())?;
    let user_dirs = read_user_dirs(&home)?;
    let folder = resolve_user_folder(&home, folder_id, &user_dirs)?;
    if !folder.is_dir() {
        return Err(format!("Folder tidak ditemukan: {}", folder.display()));
    }
    Ok(folder)
}

#[tauri::command]
fn list_xdg_folders() -> Result<Vec<XdgFolderEntry>, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "Folder home pengguna tidak ditemukan.".to_string())?;
    let user_dirs = read_user_dirs(&home)?;
    let folders = [
        ("documents", "Documents"),
        ("downloads", "Downloads"),
        ("pictures", "Pictures"),
        ("projects", "Projects"),
        ("videos", "Videos"),
        ("music", "Music"),
    ];

    folders
        .into_iter()
        .map(|(id, label)| {
            let path = resolve_user_folder(&home, id, &user_dirs)?;
            Ok(XdgFolderEntry {
                id: id.to_string(),
                label: label.to_string(),
                exists: path.is_dir(),
                path: path.to_string_lossy().into_owned(),
            })
        })
        .collect()
}

#[tauri::command]
fn open_xdg_folder(id: String) -> ActionResult {
    let folder = match user_folder_path(&id) {
        Ok(folder) => folder,
        Err(message) => return ActionResult { ok: false, message },
    };
    let Some(app) = gio::AppInfo::all()
        .into_iter()
        .find(|app| app.id().as_deref() == Some("flowork-files.desktop"))
    else {
        return ActionResult {
            ok: false,
            message: "Aplikasi Flowork Files tidak ditemukan.".to_string(),
        };
    };

    match app.launch(
        &[gio::File::for_path(&folder)],
        None::<&gio::AppLaunchContext>,
    ) {
        Ok(()) => ActionResult {
            ok: true,
            message: format!("Membuka {} di Flowork Files.", folder.display()),
        },
        Err(error) => ActionResult {
            ok: false,
            message: format!("Gagal membuka {}: {error}", folder.display()),
        },
    }
}

fn choose_wallpaper_dialog() -> Result<Option<String>, String> {
    let Some(path) = FileDialog::new()
        .add_filter("Wallpaper", &["png", "jpg", "jpeg", "webp", "gif", "svg"])
        .pick_file()
    else {
        return Ok(None);
    };

    apply_wallpaper_file(&path)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
fn choose_wallpaper() -> Result<Option<String>, String> {
    choose_wallpaper_dialog()
}

fn run_cli() -> Result<bool, String> {
    let mut args = std::env::args().skip(1);
    let Some(option) = args.next() else {
        return Ok(false);
    };

    match option.as_str() {
        "--list-apps" => {
            let json = serde_json::to_string(&list_apps())
                .map_err(|error| format!("Gagal menyusun daftar aplikasi: {error}"))?;
            println!("{json}");
            Ok(true)
        }
        "--launch-app" => {
            let app_id = args
                .next()
                .ok_or_else(|| "ID aplikasi wajib diberikan.".to_string())?;
            launch_app(app_id)?;
            Ok(true)
        }
        "--open-folder" => {
            let id = args
                .next()
                .ok_or_else(|| "ID folder wajib diberikan.".to_string())?;
            let result = open_xdg_folder(id);
            let json = serde_json::to_string(&result)
                .map_err(|error| format!("Gagal menyusun hasil pembukaan folder: {error}"))?;
            println!("{json}");
            Ok(true)
        }
        "--list-folders" => {
            let json = serde_json::to_string(&list_xdg_folders()?)
                .map_err(|error| format!("Gagal menyusun daftar folder: {error}"))?;
            println!("{json}");
            Ok(true)
        }
        "--system-metrics" => {
            let json = serde_json::to_string(&metrics::snapshot_for_cli())
                .map_err(|error| format!("Gagal menyusun metrik sistem: {error}"))?;
            println!("{json}");
            Ok(true)
        }
        "--list-wallpapers" => {
            let json = serde_json::to_string(&list_wallpapers()?)
                .map_err(|error| format!("Gagal menyusun daftar wallpaper: {error}"))?;
            println!("{json}");
            Ok(true)
        }
        "--set-wallpaper" => {
            let path = args
                .next()
                .ok_or_else(|| "Lokasi wallpaper wajib diberikan.".to_string())?;
            apply_wallpaper(&path)?;
            Ok(true)
        }
        "--choose-wallpaper" => {
            let selected = choose_wallpaper_dialog()?;
            let json = serde_json::to_string(&selected)
                .map_err(|error| format!("Gagal menyusun hasil pemilihan wallpaper: {error}"))?;
            println!("{json}");
            Ok(true)
        }
        "--help" | "-h" => {
            println!(
                "Flowork Search [--list-apps | --launch-app <ID> | --list-folders | --open-folder <ID> | --system-metrics | --list-wallpapers | --set-wallpaper <PATH> | --choose-wallpaper]"
            );
            Ok(true)
        }
        _ => Err(format!("Opsi tidak dikenal: {option}")),
    }
}

fn configure_wayland_background_layer(window: &gtk::ApplicationWindow) -> Result<(), String> {
    const LAYER_BOTTOM: c_int = 1;
    const EDGE_LEFT: c_int = 0;
    const EDGE_RIGHT: c_int = 1;
    const EDGE_TOP: c_int = 2;
    const EDGE_BOTTOM: c_int = 3;
    const KEYBOARD_ON_DEMAND: c_int = 2;

    let library_name = CString::new("libgtk-layer-shell.so.0").expect("library name is valid");
    let library = unsafe { libc::dlopen(library_name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if library.is_null() {
        let error = unsafe { libc::dlerror() };
        let detail = if error.is_null() {
            "unknown loader error".to_owned()
        } else {
            unsafe { CStr::from_ptr(error) }
                .to_string_lossy()
                .into_owned()
        };
        return Err(format!("GTK layer-shell could not be loaded: {detail}"));
    }

    macro_rules! layer_shell_symbol {
        ($name:literal, $kind:ty) => {{
            let name = CString::new($name).expect("symbol name is valid");
            let symbol = unsafe { libc::dlsym(library, name.as_ptr()) };
            if symbol.is_null() {
                return Err(format!("GTK layer-shell symbol {} is unavailable", $name));
            }
            unsafe { std::mem::transmute::<*mut c_void, $kind>(symbol) }
        }};
    }

    type IsSupported = unsafe extern "C" fn() -> c_int;
    type InitForWindow = unsafe extern "C" fn(*mut c_void);
    type SetLayer = unsafe extern "C" fn(*mut c_void, c_int);
    type SetAnchor = unsafe extern "C" fn(*mut c_void, c_int, c_int);
    type SetKeyboardMode = unsafe extern "C" fn(*mut c_void, c_int);
    type SetExclusiveZone = unsafe extern "C" fn(*mut c_void, c_int);
    type SetNamespace = unsafe extern "C" fn(*mut c_void, *const c_char);

    let is_supported: IsSupported = layer_shell_symbol!("gtk_layer_is_supported", IsSupported);
    if unsafe { is_supported() } == 0 {
        return Err("the compositor does not support GTK layer-shell".to_owned());
    }
    let init_for_window: InitForWindow =
        layer_shell_symbol!("gtk_layer_init_for_window", InitForWindow);
    let set_layer: SetLayer = layer_shell_symbol!("gtk_layer_set_layer", SetLayer);
    let set_anchor: SetAnchor = layer_shell_symbol!("gtk_layer_set_anchor", SetAnchor);
    let set_keyboard_mode: SetKeyboardMode =
        layer_shell_symbol!("gtk_layer_set_keyboard_mode", SetKeyboardMode);
    let set_exclusive_zone: SetExclusiveZone =
        layer_shell_symbol!("gtk_layer_set_exclusive_zone", SetExclusiveZone);
    let set_namespace: SetNamespace = layer_shell_symbol!("gtk_layer_set_namespace", SetNamespace);

    let window: *mut gtk::ffi::GtkApplicationWindow = window.to_glib_none().0;
    let window = window as *mut c_void;
    unsafe {
        init_for_window(window);
        set_layer(window, LAYER_BOTTOM);
        for edge in [EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, EDGE_BOTTOM] {
            set_anchor(window, edge, 1);
        }
        set_keyboard_mode(window, KEYBOARD_ON_DEMAND);
        set_exclusive_zone(window, 0);
        let namespace = CString::new("flowork-theme").expect("layer namespace is valid");
        set_namespace(window, namespace.as_ptr());
    }
    Ok(())
}

fn main() {
    match run_cli() {
        Ok(true) => return,
        Ok(false) => {}
        Err(error) => {
            eprintln!("flowork-search: {error}");
            std::process::exit(1);
        }
    }

    tauri::Builder::default()
        .manage(metrics::MetricsState::new())
        .invoke_handler(tauri::generate_handler![
            list_apps,
            launch_app,
            list_xdg_folders,
            open_xdg_folder,
            metrics::get_system_metrics,
            choose_wallpaper,
            list_wallpapers,
            set_wallpaper
        ])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .ok_or_else(|| std::io::Error::other("Flowork desktop window was not created"))?;

            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                let gtk_window = window.gtk_window()?;
                configure_wayland_background_layer(&gtk_window).map_err(std::io::Error::other)?;
            } else {
                window.set_fullscreen(true)?;
            }
            window.show()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Flowork Search gagal dijalankan");
}

#[cfg(test)]
mod tests {
    use super::resolve_user_folder;
    use std::path::Path;

    #[test]
    fn resolves_xdg_folder_using_configured_home_path() {
        let home = Path::new("/home/test-user");
        let user_dirs = r#"XDG_DOCUMENTS_DIR="$HOME/Work Documents""#;

        assert_eq!(
            resolve_user_folder(home, "documents", user_dirs).unwrap(),
            home.join("Work Documents")
        );
    }

    #[test]
    fn rejects_folder_ids_outside_the_allowlist() {
        let error = resolve_user_folder(Path::new("/home/test-user"), "../../etc", "").unwrap_err();

        assert!(error.contains("tidak didukung"));
    }
}
