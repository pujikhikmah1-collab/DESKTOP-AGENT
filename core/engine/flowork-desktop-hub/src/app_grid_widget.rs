use crate::chrome_profile_widget::{self, ChromeProfileWidget};
use crate::desktop_scene::{draw_centered_text, viewport_transform};
use crate::ffi::{
    cairo_arc, cairo_fill, cairo_paint, cairo_restore, cairo_save, cairo_scale,
    cairo_set_source_rgba, cairo_translate, g_object_unref, gdk_cairo_set_source_pixbuf,
    gdk_pixbuf_get_height, gdk_pixbuf_get_width, gdk_pixbuf_new_from_file_at_scale,
    gtk_icon_theme_get_default, gtk_icon_theme_load_icon,
};
use crate::tengah_scene;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::ffi::{c_void, CString, OsString};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

const SLOT_COUNT: usize = 20;
const FIRST_HOVER_ID: usize = 54;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum LaunchTarget {
    ChromeProfile {
        directory: String,
        name: String,
    },
    Application {
        desktop_id: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct AppGridSettings {
    slots: Vec<Option<LaunchTarget>>,
}

struct DesktopApplication {
    desktop_id: String,
    name: String,
    icon: Option<String>,
    path: PathBuf,
}

#[derive(Clone, Copy)]
enum TargetKind {
    ChromeProfile,
    Application,
    Clear,
}

pub(crate) struct AppGridWidget {
    settings_path: PathBuf,
    slots: Vec<Option<LaunchTarget>>,
    slot_bounds: Vec<(f64, f64, f64, f64)>,
    icons: Vec<Option<usize>>,
}

impl AppGridWidget {
    pub(crate) fn new(chrome_profiles: &mut ChromeProfileWidget) -> Result<Self, String> {
        let settings_path = config_path()?;
        let settings = read_settings(&settings_path)?;
        let mut slots = settings.slots;
        if let Err(error) = load_missing_application_icons(&mut slots) {
            eprintln!("Could not restore application grid app icons: {error}");
        }
        load_assigned_profile_avatars(&slots, chrome_profiles);
        let icons = slots.iter().map(load_target_icon).collect();
        Ok(Self {
            settings_path,
            slots,
            slot_bounds: read_slot_bounds()?,
            icons,
        })
    }

    pub(crate) fn fallback(chrome_profiles: &mut ChromeProfileWidget) -> Self {
        let settings_path = config_path().unwrap_or_else(|error| {
            eprintln!("Could not determine application grid settings path: {error}");
            PathBuf::new()
        });
        let mut slots = match read_settings(&settings_path) {
            Ok(settings) => settings.slots,
            Err(error) => {
                eprintln!("Could not load application grid settings: {error}");
                empty_slots()
            }
        };
        if let Err(error) = load_missing_application_icons(&mut slots) {
            eprintln!("Could not restore application grid app icons: {error}");
        }
        load_assigned_profile_avatars(&slots, chrome_profiles);
        let icons = slots.iter().map(load_target_icon).collect();
        let slot_bounds = match read_slot_bounds() {
            Ok(bounds) => bounds,
            Err(error) => {
                eprintln!("Could not load application grid button bounds: {error}");
                Vec::new()
            }
        };
        Self {
            settings_path,
            slots,
            slot_bounds,
            icons,
        }
    }

    pub(crate) unsafe fn draw(
        &self,
        cr: *mut c_void,
        screen_w: i32,
        screen_h: i32,
        chrome_profiles: &ChromeProfileWidget,
    ) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        for (index, bounds) in self.slot_bounds.iter().enumerate() {
            let (x, y, width, height) = *bounds;
            let center_x = x + width * 0.5;
            let Some(target) = self.slots.get(index).and_then(Option::as_ref) else {
                draw_centered_text(
                    cr,
                    "+",
                    center_x,
                    y + height * 0.69,
                    22.0,
                    (0.76, 0.92, 1.0, 0.48),
                    false,
                );
                continue;
            };

            let icon_size = width.min(height - 18.0).min(38.0);
            let icon_center_y = y + 3.0 + icon_size * 0.5;
            let name = match target {
                LaunchTarget::ChromeProfile {
                    directory, name, ..
                } => {
                    if !chrome_profiles.draw_launcher_avatar(
                        cr,
                        directory,
                        center_x,
                        icon_center_y,
                        icon_size,
                    ) {
                        draw_initial_icon(cr, name, center_x, icon_center_y, icon_size);
                    }
                    name
                }
                LaunchTarget::Application { name, .. } => {
                    if let Some(icon) = self.icons.get(index).copied().flatten() {
                        draw_application_icon(cr, icon, center_x, y + 3.0, icon_size);
                    } else {
                        draw_initial_icon(cr, name, center_x, icon_center_y, icon_size);
                    }
                    name
                }
            };
            let label = compact_label(name);
            draw_centered_text(
                cr,
                &label,
                center_x + 0.6,
                y + height - 4.4,
                7.5,
                (0.02, 0.06, 0.09, 0.96),
                true,
            );
            draw_centered_text(
                cr,
                &label,
                center_x,
                y + height - 5.0,
                7.5,
                (0.94, 0.98, 1.0, 1.0),
                true,
            );
        }
        cairo_restore(cr);
    }

    pub(crate) fn pointer_press(
        &mut self,
        button: u32,
        slot: usize,
        chrome_profiles: &mut ChromeProfileWidget,
    ) -> Result<bool, String> {
        if slot >= SLOT_COUNT {
            return Ok(false);
        }
        match button {
            1 => {
                if let Some(target) = self.slots[slot].as_ref() {
                    launch_target(target, chrome_profiles)?;
                } else {
                    self.choose_target(slot, chrome_profiles)?;
                }
                Ok(true)
            }
            3 => {
                self.choose_target(slot, chrome_profiles)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn choose_target(
        &mut self,
        slot: usize,
        chrome_profiles: &mut ChromeProfileWidget,
    ) -> Result<(), String> {
        let current = self.slots[slot].clone();
        let Some(kind) = choose_target_kind(slot, current.as_ref())? else {
            return Ok(());
        };
        let target = match kind {
            TargetKind::Clear => None,
            TargetKind::ChromeProfile => {
                let profiles = chrome_profiles.launcher_profiles();
                if profiles.is_empty() {
                    return Err("No Chrome profiles are available to assign.".to_owned());
                }
                let current_directory = match current.as_ref() {
                    Some(LaunchTarget::ChromeProfile { directory, .. }) => Some(directory.as_str()),
                    _ => None,
                };
                let Some(directory) = choose_chrome_profile(slot, &profiles, current_directory)?
                else {
                    return Ok(());
                };
                chrome_profiles.load_launcher_profile_avatar(&directory)?;
                let (_, name) = profiles
                    .into_iter()
                    .find(|(candidate, _)| candidate == &directory)
                    .ok_or_else(|| {
                        "The selected Chrome profile is no longer available.".to_owned()
                    })?;
                Some(LaunchTarget::ChromeProfile { directory, name })
            }
            TargetKind::Application => {
                let applications = read_desktop_applications()?;
                if applications.is_empty() {
                    return Err("No visible desktop applications were found.".to_owned());
                }
                let current_id = match current.as_ref() {
                    Some(LaunchTarget::Application { desktop_id, .. }) => Some(desktop_id.as_str()),
                    _ => None,
                };
                let Some(desktop_id) = choose_application(slot, &applications, current_id)? else {
                    return Ok(());
                };
                let app = applications
                    .into_iter()
                    .find(|application| application.desktop_id == desktop_id)
                    .ok_or_else(|| "The selected application is no longer available.".to_owned())?;
                Some(LaunchTarget::Application {
                    desktop_id: app.desktop_id,
                    name: app.name,
                    icon: app.icon,
                })
            }
        };
        self.update_slot(slot, target)
    }

    fn update_slot(&mut self, slot: usize, target: Option<LaunchTarget>) -> Result<(), String> {
        let previous = self.slots[slot].clone();
        self.slots[slot] = target;
        if let Err(error) = write_settings(&self.settings_path, &self.slots) {
            self.slots[slot] = previous;
            return Err(error);
        }
        if let Some(icon) = self.icons[slot].take() {
            unsafe { g_object_unref(icon as *mut c_void) };
        }
        self.icons[slot] = load_target_icon(&self.slots[slot]);
        Ok(())
    }
}

impl Drop for AppGridWidget {
    fn drop(&mut self) {
        for icon in self.icons.iter_mut().filter_map(Option::take) {
            unsafe { g_object_unref(icon as *mut c_void) };
        }
    }
}

pub(crate) fn slot_for_hover_id(hover_id: usize) -> Option<usize> {
    let slot = hover_id.checked_sub(FIRST_HOVER_ID)?;
    (slot < SLOT_COUNT).then_some(slot)
}

fn launch_target(
    target: &LaunchTarget,
    chrome_profiles: &ChromeProfileWidget,
) -> Result<(), String> {
    match target {
        LaunchTarget::ChromeProfile { directory, .. } => {
            chrome_profiles.open_profile_directory(directory)
        }
        LaunchTarget::Application {
            desktop_id, name, ..
        } => {
            let application = read_desktop_applications()?
                .into_iter()
                .find(|application| application.desktop_id == *desktop_id)
                .ok_or_else(|| format!("Application is no longer available: {name}"))?;
            let output = Command::new("gio")
                .arg("launch")
                .arg(&application.path)
                .output()
                .map_err(|error| format!("could not launch {name}: {error}"))?;
            if !output.status.success() {
                let details = String::from_utf8_lossy(&output.stderr);
                let details = details.trim();
                return Err(format!(
                    "could not launch {name}: {}",
                    if details.is_empty() {
                        "gio launch returned a failure status"
                    } else {
                        details
                    }
                ));
            }
            Ok(())
        }
    }
}

fn choose_target_kind(
    slot: usize,
    current: Option<&LaunchTarget>,
) -> Result<Option<TargetKind>, String> {
    let current_kind = match current {
        Some(LaunchTarget::ChromeProfile { .. }) => TargetKind::ChromeProfile,
        Some(LaunchTarget::Application { .. }) | None => TargetKind::Application,
    };
    let mut command = Command::new("zenity");
    command.args([
        "--list",
        "--radiolist",
        "--title=Pilih Isi Slot",
        &format!("--text=Pilih jenis isi untuk kotak {}", slot + 1),
        "--hide-header",
        "--print-column=3",
        "--column=",
        "--column=Jenis",
        "--column=Pilihan",
    ]);
    for (kind, label, value) in [
        (TargetKind::ChromeProfile, "Profil Chrome", "chrome_profile"),
        (TargetKind::Application, "Aplikasi", "application"),
        (TargetKind::Clear, "Kosongkan Slot", "clear"),
    ] {
        command
            .arg(if same_kind(kind, current_kind) {
                "TRUE"
            } else {
                "FALSE"
            })
            .arg(label)
            .arg(value);
    }
    let Some(selection) = dialog_selection(&mut command, "slot type chooser")? else {
        return Ok(None);
    };
    match selection.as_str() {
        "chrome_profile" => Ok(Some(TargetKind::ChromeProfile)),
        "application" => Ok(Some(TargetKind::Application)),
        "clear" => Ok(Some(TargetKind::Clear)),
        _ => Err("The slot type chooser returned an unknown option.".to_owned()),
    }
}

fn same_kind(left: TargetKind, right: TargetKind) -> bool {
    matches!(
        (left, right),
        (TargetKind::ChromeProfile, TargetKind::ChromeProfile)
            | (TargetKind::Application, TargetKind::Application)
            | (TargetKind::Clear, TargetKind::Clear)
    )
}

fn choose_chrome_profile(
    slot: usize,
    profiles: &[(String, String)],
    current_directory: Option<&str>,
) -> Result<Option<String>, String> {
    let mut command = Command::new("zenity");
    command.args([
        "--list",
        "--radiolist",
        "--title=Pilih Profil Chrome",
        &format!("--text=Pilih profil Chrome untuk kotak {}", slot + 1),
        "--hide-header",
        "--print-column=3",
        "--column=",
        "--column=Profil",
        "--column=Direktori",
    ]);
    for (directory, name) in profiles {
        command
            .arg(if current_directory == Some(directory.as_str()) {
                "TRUE"
            } else {
                "FALSE"
            })
            .arg(name)
            .arg(directory);
    }
    dialog_selection(&mut command, "Chrome profile chooser")
}

fn choose_application(
    slot: usize,
    applications: &[DesktopApplication],
    current_id: Option<&str>,
) -> Result<Option<String>, String> {
    let mut command = Command::new("zenity");
    command.args([
        "--list",
        "--radiolist",
        "--title=Pilih Aplikasi",
        &format!("--text=Pilih aplikasi untuk kotak {}", slot + 1),
        "--hide-header",
        "--print-column=3",
        "--column=",
        "--column=Aplikasi",
        "--column=ID",
    ]);
    for application in applications {
        command
            .arg(if current_id == Some(application.desktop_id.as_str()) {
                "TRUE"
            } else {
                "FALSE"
            })
            .arg(&application.name)
            .arg(&application.desktop_id);
    }
    dialog_selection(&mut command, "application chooser")
}

fn dialog_selection(command: &mut Command, context: &str) -> Result<Option<String>, String> {
    let output = command
        .output()
        .map_err(|error| format!("could not open {context}: {error}"))?;
    match output.status.code() {
        Some(0) => {
            let selected = String::from_utf8(output.stdout)
                .map_err(|error| format!("{context} returned invalid text: {error}"))?;
            let selected = selected.trim().to_owned();
            if selected.is_empty() {
                return Err(format!("{context} returned an empty selection"));
            }
            Ok(Some(selected))
        }
        Some(1) | Some(5) => Ok(None),
        status => {
            let details = String::from_utf8_lossy(&output.stderr);
            let details = details.trim();
            Err(format!(
                "{context} failed{}: {}",
                status
                    .map(|code| format!(" with status {code}"))
                    .unwrap_or_default(),
                if details.is_empty() {
                    "zenity returned a failure status"
                } else {
                    details
                }
            ))
        }
    }
}

fn read_desktop_applications() -> Result<Vec<DesktopApplication>, String> {
    read_desktop_applications_from_roots(&desktop_application_roots())
}

fn read_desktop_applications_from_roots(
    roots: &[PathBuf],
) -> Result<Vec<DesktopApplication>, String> {
    let mut applications = Vec::new();
    let mut seen_ids = HashSet::new();
    for root in roots {
        let mut files = Vec::new();
        collect_desktop_files(root, &mut files)?;
        files.sort();
        for path in files {
            let Some(desktop_id) = desktop_id_for_path(root, &path) else {
                continue;
            };
            if seen_ids.contains(&desktop_id) {
                continue;
            }
            let contents = match fs::read_to_string(&path) {
                Ok(contents) => contents,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(format!(
                        "could not read desktop application {}: {error}",
                        path.display()
                    ))
                }
            };
            seen_ids.insert(desktop_id.clone());
            if let Some((name, icon)) = parse_desktop_entry(&contents) {
                applications.push(DesktopApplication {
                    desktop_id,
                    name,
                    icon,
                    path,
                });
            }
        }
    }
    applications.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.desktop_id.cmp(&right.desktop_id))
    });
    Ok(applications)
}

fn desktop_application_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let data_home = env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    if let Some(data_home) = data_home {
        roots.push(data_home.join("applications"));
    }

    let data_dirs = env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    roots.extend(env::split_paths(&data_dirs).map(|directory| directory.join("applications")));

    let mut unique_roots = Vec::new();
    for root in roots {
        if !unique_roots.contains(&root) {
            unique_roots.push(root);
        }
    }
    unique_roots
}

fn collect_desktop_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(format!(
                "could not list desktop applications in {}: {error}",
                directory.display()
            ))
        }
    };
    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "could not inspect desktop applications in {}: {error}",
                directory.display()
            )
        })?;
        let file_type = entry.file_type().map_err(|error| {
            format!(
                "could not inspect desktop application {}: {error}",
                entry.path().display()
            )
        })?;
        if file_type.is_dir() {
            collect_desktop_files(&entry.path(), files)?;
        } else if file_type.is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "desktop")
        {
            files.push(entry.path());
        }
    }
    Ok(())
}

fn desktop_id_for_path(root: &Path, path: &Path) -> Option<String> {
    let relative_path = path.strip_prefix(root).ok()?;
    let components = relative_path
        .components()
        .map(|component| match component {
            Component::Normal(value) => value.to_str(),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let relative_id = components.join("-");
    let desktop_id = relative_id.strip_suffix(".desktop")?;
    valid_desktop_id(desktop_id).then(|| desktop_id.to_owned())
}

fn parse_desktop_entry(contents: &str) -> Option<(String, Option<String>)> {
    let mut in_desktop_entry = false;
    let mut app_type = None;
    let mut name = None;
    let mut icon = None;
    let mut hidden = false;
    let mut no_display = false;
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "Type" => app_type = Some(value.trim()),
            "Name" => name = unescape_desktop_value(value.trim()),
            "Icon" => {
                icon = unescape_desktop_value(value.trim())
                    .map(|value| value.trim().to_owned())
                    .filter(|value| !value.is_empty())
            }
            "Hidden" => hidden = value.trim().eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = value.trim().eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    if app_type != Some("Application") || hidden || no_display {
        return None;
    }
    let name = name?;
    let name = one_line_label(&name);
    (!name.is_empty()).then_some((name, icon))
}

fn unescape_desktop_value(value: &str) -> Option<String> {
    let mut result = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            result.push(character);
            continue;
        }
        result.push(match characters.next()? {
            's' => ' ',
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '\\' => '\\',
            _ => return None,
        });
    }
    Some(result)
}

fn valid_desktop_id(desktop_id: &str) -> bool {
    !desktop_id.trim().is_empty()
        && desktop_id
            .chars()
            .all(|character| !character.is_control() && !"/\\".contains(character))
}

fn config_path() -> Result<PathBuf, String> {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine application grid settings directory".to_owned())?;
    Ok(config_home
        .join("floworkos")
        .join("widgets")
        .join("app-grid.json"))
}

fn read_settings(path: &Path) -> Result<AppGridSettings, String> {
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(AppGridSettings {
                slots: empty_slots(),
            })
        }
        Err(error) => {
            return Err(format!(
                "could not read application grid settings {}: {error}",
                path.display()
            ))
        }
    };
    let mut settings: AppGridSettings = serde_json::from_slice(&contents).map_err(|error| {
        format!(
            "could not parse application grid settings {}: {error}",
            path.display()
        )
    })?;
    let mut slots = empty_slots();
    for (index, target) in settings.slots.drain(..).take(SLOT_COUNT).enumerate() {
        if let Some(target) = target.as_ref() {
            validate_target(target, path)?;
        }
        slots[index] = target;
    }
    Ok(AppGridSettings { slots })
}

fn validate_target(target: &LaunchTarget, path: &Path) -> Result<(), String> {
    let valid = match target {
        LaunchTarget::ChromeProfile { directory, .. } => {
            chrome_profile_widget::is_safe_profile_directory(directory)
        }
        LaunchTarget::Application { desktop_id, .. } => valid_desktop_id(desktop_id),
    };
    if !valid {
        return Err(format!(
            "application grid settings contain an invalid launcher in {}",
            path.display()
        ));
    }
    Ok(())
}

fn write_settings(path: &Path, slots: &[Option<LaunchTarget>]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("invalid application grid settings path: {}", path.display()))?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "could not create application grid settings directory {}: {error}",
            parent.display()
        )
    })?;
    let settings = AppGridSettings {
        slots: slots.to_vec(),
    };
    let contents = serde_json::to_vec_pretty(&settings)
        .map_err(|error| format!("could not serialize application grid settings: {error}"))?;
    let temporary_path = temporary_settings_path(path);
    fs::write(&temporary_path, contents).map_err(|error| {
        format!(
            "could not write application grid settings {}: {error}",
            temporary_path.display()
        )
    })?;
    fs::rename(&temporary_path, path).map_err(|error| {
        format!(
            "could not save application grid settings {}: {error}",
            path.display()
        )
    })
}

fn temporary_settings_path(path: &Path) -> PathBuf {
    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);
    let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("app-grid.json");
    path.with_file_name(format!(".{file_name}.{}.{}.tmp", std::process::id(), id))
}

fn empty_slots() -> Vec<Option<LaunchTarget>> {
    vec![None; SLOT_COUNT]
}

fn load_target_icon(target: &Option<LaunchTarget>) -> Option<usize> {
    match target {
        Some(LaunchTarget::Application {
            icon: Some(icon), ..
        }) => load_application_icon(icon),
        _ => None,
    }
}

fn load_assigned_profile_avatars(
    slots: &[Option<LaunchTarget>],
    chrome_profiles: &mut ChromeProfileWidget,
) {
    for target in slots.iter().flatten() {
        if let LaunchTarget::ChromeProfile { directory, .. } = target {
            if let Err(error) = chrome_profiles.load_launcher_profile_avatar(directory) {
                eprintln!("Could not load application grid Chrome profile avatar: {error}");
            }
        }
    }
}

fn load_missing_application_icons(slots: &mut [Option<LaunchTarget>]) -> Result<(), String> {
    let has_legacy_assignments = slots
        .iter()
        .flatten()
        .any(|target| matches!(target, LaunchTarget::Application { icon: None, .. }));
    if !has_legacy_assignments {
        return Ok(());
    }

    let applications = read_desktop_applications()?;
    fill_missing_application_icons(slots, &applications);
    Ok(())
}

fn fill_missing_application_icons(
    slots: &mut [Option<LaunchTarget>],
    applications: &[DesktopApplication],
) {
    for target in slots.iter_mut().flatten() {
        if let LaunchTarget::Application {
            desktop_id, icon, ..
        } = target
        {
            if icon.is_none() {
                *icon = applications
                    .iter()
                    .find(|application| application.desktop_id == *desktop_id)
                    .and_then(|application| application.icon.clone());
            }
        }
    }
}

fn load_application_icon(icon: &str) -> Option<usize> {
    let icon_name = match CString::new(icon) {
        Ok(icon_name) => icon_name,
        Err(error) => {
            eprintln!("Invalid application icon reference {icon:?}: {error}");
            return None;
        }
    };
    let pixbuf = unsafe {
        if Path::new(icon).is_absolute() {
            gdk_pixbuf_new_from_file_at_scale(icon_name.as_ptr(), 48, 48, 1, ptr::null_mut())
        } else {
            let theme = gtk_icon_theme_get_default();
            if theme.is_null() {
                ptr::null_mut()
            } else {
                gtk_icon_theme_load_icon(theme, icon_name.as_ptr(), 48, 0, ptr::null_mut())
            }
        }
    };
    if pixbuf.is_null() {
        eprintln!("Could not load application icon {icon:?}");
        None
    } else {
        Some(pixbuf as usize)
    }
}

unsafe fn draw_application_icon(
    cr: *mut c_void,
    pixbuf: usize,
    center_x: f64,
    top_y: f64,
    size: f64,
) {
    let pixbuf = pixbuf as *mut c_void;
    let width = gdk_pixbuf_get_width(pixbuf).max(1) as f64;
    let height = gdk_pixbuf_get_height(pixbuf).max(1) as f64;
    let scale = size / width.max(height);
    cairo_save(cr);
    cairo_translate(
        cr,
        center_x - width * scale * 0.5,
        top_y + (size - height * scale) * 0.5,
    );
    cairo_scale(cr, scale, scale);
    gdk_cairo_set_source_pixbuf(cr, pixbuf, 0.0, 0.0);
    cairo_paint(cr);
    cairo_restore(cr);
}

unsafe fn draw_initial_icon(cr: *mut c_void, label: &str, center_x: f64, center_y: f64, size: f64) {
    cairo_save(cr);
    cairo_arc(
        cr,
        center_x,
        center_y,
        size * 0.44,
        0.0,
        std::f64::consts::TAU,
    );
    cairo_set_source_rgba(cr, 0.16, 0.52, 0.68, 0.9);
    cairo_fill(cr);
    let initial = label
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    draw_centered_text(
        cr,
        &initial,
        center_x,
        center_y + size * 0.2,
        size * 0.52,
        (0.96, 0.99, 1.0, 1.0),
        true,
    );
    cairo_restore(cr);
}

fn read_slot_bounds() -> Result<Vec<(f64, f64, f64, f64)>, String> {
    tengah_scene::hover_layer_bounds(FIRST_HOVER_ID..FIRST_HOVER_ID + SLOT_COUNT).map(|bounds| {
        bounds
            .into_iter()
            .map(|(x, y, width, height)| (x as f64, y as f64, width as f64, height as f64))
            .collect()
    })
}

fn one_line_label(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn compact_label(value: &str) -> String {
    let value = one_line_label(value);
    let characters = value.chars().collect::<Vec<_>>();
    if characters.len() <= 9 {
        return value;
    }
    characters.iter().take(7).collect::<String>() + ".."
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time should be after Unix epoch")
                .as_nanos();
            let path = env::temp_dir().join(format!(
                "flowork-app-grid-test-{}-{timestamp}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("test directory should be created");
            Self(path)
        }

        fn settings_path(&self) -> PathBuf {
            self.0.join("app-grid.json")
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_settings_create_twenty_empty_slots() {
        let directory = TestDirectory::new();
        let settings = read_settings(&directory.settings_path()).unwrap();

        assert_eq!(settings.slots.len(), SLOT_COUNT);
        assert!(settings.slots.iter().all(Option::is_none));
    }

    #[test]
    fn settings_round_trip_mixed_launcher_types() {
        let directory = TestDirectory::new();
        let path = directory.settings_path();
        let mut slots = empty_slots();
        slots[2] = Some(LaunchTarget::ChromeProfile {
            directory: "Profile 2".to_owned(),
            name: "Work".to_owned(),
        });
        slots[17] = Some(LaunchTarget::Application {
            desktop_id: "org.example.Editor".to_owned(),
            name: "Editor".to_owned(),
            icon: Some("org.example.Editor".to_owned()),
        });

        write_settings(&path, &slots).unwrap();
        let loaded = read_settings(&path).unwrap();

        assert_eq!(loaded.slots, slots);
    }

    #[test]
    fn legacy_application_settings_without_icon_remain_loadable() {
        let directory = TestDirectory::new();
        let path = directory.settings_path();
        fs::write(
            &path,
            r#"{"slots":[{"kind":"application","desktop_id":"org.example.Editor","name":"Editor"}]}"#,
        )
        .unwrap();

        let loaded = read_settings(&path).unwrap();
        assert_eq!(
            loaded.slots[0],
            Some(LaunchTarget::Application {
                desktop_id: "org.example.Editor".to_owned(),
                name: "Editor".to_owned(),
                icon: None,
            })
        );
    }

    #[test]
    fn legacy_application_assignments_recover_icons_from_the_catalog() {
        let mut slots = empty_slots();
        slots[0] = Some(LaunchTarget::Application {
            desktop_id: "org.example.Editor".to_owned(),
            name: "Editor".to_owned(),
            icon: None,
        });
        let applications = vec![DesktopApplication {
            desktop_id: "org.example.Editor".to_owned(),
            name: "Editor".to_owned(),
            icon: Some("/usr/share/icons/editor.png".to_owned()),
            path: PathBuf::from("/usr/share/applications/editor.desktop"),
        }];

        fill_missing_application_icons(&mut slots, &applications);

        assert_eq!(
            slots[0],
            Some(LaunchTarget::Application {
                desktop_id: "org.example.Editor".to_owned(),
                name: "Editor".to_owned(),
                icon: Some("/usr/share/icons/editor.png".to_owned()),
            })
        );
    }

    #[test]
    fn settings_reject_unsafe_desktop_ids() {
        let directory = TestDirectory::new();
        let path = directory.settings_path();
        fs::write(
            &path,
            r#"{"slots":[{"kind":"application","desktop_id":"../bad","name":"Bad"}]}"#,
        )
        .unwrap();

        assert!(read_settings(&path).is_err());
    }

    #[test]
    fn settings_reject_unsafe_chrome_profile_directories() {
        let directory = TestDirectory::new();
        let path = directory.settings_path();
        fs::write(
            &path,
            r#"{"slots":[{"kind":"chrome_profile","directory":"../Default","name":"Bad"}]}"#,
        )
        .unwrap();

        assert!(read_settings(&path).is_err());
    }

    #[test]
    fn desktop_entry_parser_filters_hidden_entries_and_decodes_names() {
        let visible = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=Audio\\sPlayer\nIcon=multimedia-player\nExec=player\n",
        );
        let hidden =
            parse_desktop_entry("[Desktop Entry]\nType=Application\nName=Hidden\nNoDisplay=true\n");

        assert_eq!(
            visible,
            Some((
                "Audio Player".to_owned(),
                Some("multimedia-player".to_owned())
            ))
        );
        assert_eq!(hidden, None);
    }

    #[test]
    fn nested_desktop_files_get_a_stable_desktop_id() {
        let root = Path::new("/usr/share/applications");
        let path = root.join("Utilities/My Player.desktop");

        assert_eq!(
            desktop_id_for_path(root, &path).as_deref(),
            Some("Utilities-My Player")
        );
    }

    #[test]
    fn application_catalog_honors_user_entries_and_hidden_overrides() {
        let directory = TestDirectory::new();
        let user_root = directory.0.join("user");
        let system_root = directory.0.join("system");
        let user_utilities = user_root.join("Utilities");
        let system_utilities = system_root.join("Utilities");
        fs::create_dir_all(&user_utilities).unwrap();
        fs::create_dir_all(&system_utilities).unwrap();
        fs::write(
            user_utilities.join("editor.desktop"),
            "[Desktop Entry]\nType=Application\nName=User Editor\nIcon=user-editor\n",
        )
        .unwrap();
        fs::write(
            system_utilities.join("editor.desktop"),
            "[Desktop Entry]\nType=Application\nName=System Editor\n",
        )
        .unwrap();
        fs::write(
            user_root.join("hidden.desktop"),
            "[Desktop Entry]\nType=Application\nName=Hidden\nHidden=true\n",
        )
        .unwrap();
        fs::write(
            system_root.join("hidden.desktop"),
            "[Desktop Entry]\nType=Application\nName=Should Stay Hidden\n",
        )
        .unwrap();

        let applications = read_desktop_applications_from_roots(&[user_root, system_root]).unwrap();

        assert_eq!(applications.len(), 1);
        assert_eq!(applications[0].desktop_id, "Utilities-editor");
        assert_eq!(applications[0].name, "User Editor");
        assert_eq!(applications[0].icon.as_deref(), Some("user-editor"));
    }

    #[test]
    fn grid_draw_bounds_follow_the_manifest_slot_order() {
        let bounds = read_slot_bounds().unwrap();

        assert_eq!(bounds.len(), SLOT_COUNT);
        assert_eq!(bounds[0], (1347.0, 439.0, 65.0, 62.0));
        assert_eq!(bounds[19], (1633.0, 698.0, 64.0, 63.0));
    }

    #[test]
    fn hover_ids_map_only_the_twenty_grid_buttons() {
        assert_eq!(slot_for_hover_id(FIRST_HOVER_ID), Some(0));
        assert_eq!(slot_for_hover_id(FIRST_HOVER_ID + SLOT_COUNT - 1), Some(19));
        assert_eq!(slot_for_hover_id(FIRST_HOVER_ID - 1), None);
        assert_eq!(slot_for_hover_id(FIRST_HOVER_ID + SLOT_COUNT), None);
    }
}
