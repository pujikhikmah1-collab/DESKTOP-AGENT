use crate::desktop_scene::{draw_centered_text, viewport_transform};
use crate::ffi::*;
use crate::widget_geometry::{point_in_polygon, Point, QuadLayout};
use std::cmp::Ordering;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const PANEL_WIDTH: f64 = 774.0;
const PANEL_HEIGHT: f64 = 80.0;
const BALLS: [BallPlacement; 9] = [
    BallPlacement {
        x: 0.0,
        y: 11.0,
        width: 67.0,
        height: 69.0,
    },
    BallPlacement {
        x: 87.0,
        y: 12.0,
        width: 67.0,
        height: 70.0,
    },
    BallPlacement {
        x: 174.0,
        y: 12.0,
        width: 67.0,
        height: 70.0,
    },
    BallPlacement {
        x: 261.0,
        y: 11.0,
        width: 68.0,
        height: 70.0,
    },
    BallPlacement {
        x: 348.0,
        y: 10.0,
        width: 68.0,
        height: 71.0,
    },
    BallPlacement {
        x: 436.0,
        y: 8.0,
        width: 67.0,
        height: 72.0,
    },
    BallPlacement {
        x: 524.0,
        y: 6.0,
        width: 68.0,
        height: 73.0,
    },
    BallPlacement {
        x: 613.0,
        y: 3.0,
        width: 70.0,
        height: 74.0,
    },
    BallPlacement {
        x: 703.0,
        y: 0.0,
        width: 71.0,
        height: 75.0,
    },
];
const PROFILE_SLOT_COUNT: usize = BALLS.len();
const MAX_PINNED_PROFILES: usize = PROFILE_SLOT_COUNT;
const DEFAULT_LAYOUT: QuadLayout = QuadLayout {
    width: PANEL_WIDTH,
    height: PANEL_HEIGHT,
    corners: [
        Point {
            x: 1399.0,
            y: 280.0,
        },
        Point {
            x: 2173.0,
            y: 280.0,
        },
        Point {
            x: 2173.0,
            y: 360.0,
        },
        Point {
            x: 1399.0,
            y: 360.0,
        },
    ],
};

#[derive(Clone, Copy)]
struct BallPlacement {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Open(usize),
    Select(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ChromeProfile {
    directory: String,
    name: String,
    avatar_path: Option<PathBuf>,
    avatar_surface: Option<usize>,
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
struct WidgetSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    profile_directory: Option<String>,
    pinned_profiles: Vec<String>,
    #[serde(default)]
    profile_slots: Vec<Option<String>>,
    layout: Option<QuadLayout>,
    #[serde(default)]
    profile_positions: Vec<ProfilePosition>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
struct ProfilePosition {
    directory: String,
    x: f64,
    y: f64,
}

pub(crate) struct ChromeProfileWidget {
    settings_path: PathBuf,
    layout: QuadLayout,
    profiles: Vec<ChromeProfile>,
    profile_slots: Vec<Option<String>>,
    plus_surface: Option<usize>,
    pressed: Option<Action>,
    hovered: Option<Action>,
}

impl ChromeProfileWidget {
    pub(crate) fn new() -> Result<Self, String> {
        let home = home_directory()?;
        let chrome_directory = home.join(".config/google-chrome");
        let settings_path = settings_path()?;
        let mut profiles = read_profiles(&chrome_directory)?;
        let settings = read_settings(&settings_path)?;
        let layout = DEFAULT_LAYOUT.validate()?;
        let profile_slots = valid_profile_slots(&settings.profile_slots, &profiles);
        load_profile_avatars(&mut profiles, &profile_slots)?;
        let plus_surface = load_profile_plus_surface();
        Ok(Self {
            settings_path,
            layout,
            profiles,
            profile_slots,
            plus_surface,
            pressed: None,
            hovered: None,
        })
    }

    pub(crate) fn fallback() -> Self {
        let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let chrome_directory = home.join(".config/google-chrome");
        let settings_path = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("flowork/chrome-profile-widget.json");
        let mut profiles = match read_profiles(&chrome_directory) {
            Ok(profiles) => profiles,
            Err(error) => {
                eprintln!("Could not list Chrome profiles: {error}");
                Vec::new()
            }
        };
        let settings = match read_settings(&settings_path) {
            Ok(settings) => settings,
            Err(error) => {
                eprintln!("Could not load Chrome profile widget settings: {error}");
                WidgetSettings::default()
            }
        };
        let profile_slots = valid_profile_slots(&settings.profile_slots, &profiles);
        if let Err(error) = load_profile_avatars(&mut profiles, &profile_slots) {
            eprintln!("Could not load pinned Chrome profile avatars: {error}");
        }
        Self {
            settings_path,
            layout: DEFAULT_LAYOUT,
            profiles,
            profile_slots,
            plus_surface: load_profile_plus_surface(),
            pressed: None,
            hovered: None,
        }
    }

    pub(crate) fn input_rectangle(&self) -> (i32, i32, i32, i32) {
        self.layout.input_rectangle()
    }

    pub(crate) fn launcher_profiles(&self) -> Vec<(String, String)> {
        self.profiles
            .iter()
            .map(|profile| (profile.directory.clone(), profile.name.clone()))
            .collect()
    }

    pub(crate) fn load_launcher_profile_avatar(&mut self, directory: &str) -> Result<(), String> {
        let profile = self
            .profiles
            .iter_mut()
            .find(|profile| profile.directory == directory)
            .ok_or_else(|| "The selected Chrome profile is no longer available".to_owned())?;
        load_profile_avatar(profile)
    }

    pub(crate) unsafe fn draw_launcher_avatar(
        &self,
        cr: *mut c_void,
        directory: &str,
        center_x: f64,
        center_y: f64,
        size: f64,
    ) -> bool {
        let Some(profile) = self
            .profiles
            .iter()
            .find(|profile| profile.directory == directory)
        else {
            return false;
        };
        let placement = BallPlacement {
            x: center_x - size * 0.5,
            y: center_y - size * 0.5,
            width: size,
            height: size,
        };
        draw_profile_avatar(cr, profile, placement);
        draw_profile_glass(cr, placement);
        true
    }

    pub(crate) fn open_profile_directory(&self, directory: &str) -> Result<(), String> {
        if !is_safe_profile_directory(directory)
            || !self
                .profiles
                .iter()
                .any(|profile| profile.directory == directory)
        {
            return Err("The selected Chrome profile is no longer available".to_owned());
        }
        Command::new("google-chrome")
            .arg(format!("--profile-directory={directory}"))
            .spawn()
            .map_err(|error| format!("could not open Chrome profile: {error}"))?;
        Ok(())
    }

    pub(crate) unsafe fn draw(&self, cr: *mut c_void, screen_w: i32, screen_h: i32) {
        cairo_save(cr);
        viewport_transform(screen_w, screen_h).apply(cr);
        cairo_transform(cr, &self.layout.content_transform());

        let hovered = self.hovered.or(self.pressed);
        for (ball_index, placement) in BALLS.iter().enumerate() {
            if hovered.map(action_ball_index) == Some(ball_index) {
                draw_ball_glow(cr, *placement);
            }
            if let Some(profile) = self.profile_for_slot(ball_index) {
                draw_profile_avatar(cr, profile, *placement);
                draw_profile_glass(cr, *placement);
            } else {
                draw_plus_ball(cr, self.plus_surface, *placement);
            }
        }

        if let Some(action) = hovered {
            if let Some((placement, label)) = self.hover_label(action) {
                let center_x = placement.x + placement.width * 0.5;
                let label_y = placement.y - 7.0;
                let label = truncate_label(&label, 32);
                draw_centered_text(
                    cr,
                    &label,
                    center_x + 1.0,
                    label_y + 1.0,
                    13.0,
                    (0.04, 0.12, 0.18, 0.96),
                    true,
                );
                draw_centered_text(
                    cr,
                    &label,
                    center_x,
                    label_y,
                    13.0,
                    (0.84, 0.97, 1.0, 1.0),
                    true,
                );
            }
        }
        cairo_restore(cr);
    }

    pub(crate) fn pointer_press(
        &mut self,
        button: u32,
        x: f64,
        y: f64,
        screen_w: i32,
        screen_h: i32,
    ) -> bool {
        let pointer = logical_point(x, y, screen_w, screen_h);
        let local = point_in_polygon(self.layout.corners, pointer)
            .then(|| self.layout.local_point(pointer))
            .flatten();
        let action = local.and_then(|(local_x, local_y)| {
            action_at(
                local_x,
                local_y,
                button,
                &self.profiles,
                &self.profile_slots,
            )
        });
        if button == 3 {
            match action {
                Some(Action::Select(slot)) => {
                    if let Err(error) = self.choose_profile(slot) {
                        eprintln!("Could not change Chrome profile: {error}");
                    }
                    return true;
                }
                _ => return false,
            }
        }
        if button != 1 {
            return false;
        }
        if let Some(action) = action {
            self.pressed = Some(action);
            self.hovered = Some(action);
            return true;
        }
        false
    }

    pub(crate) fn pointer_motion(&mut self, x: f64, y: f64, screen_w: i32, screen_h: i32) -> bool {
        let pointer = logical_point(x, y, screen_w, screen_h);
        let hovered = point_in_polygon(self.layout.corners, pointer)
            .then(|| self.layout.local_point(pointer))
            .flatten()
            .and_then(|(local_x, local_y)| {
                action_at(local_x, local_y, 1, &self.profiles, &self.profile_slots)
            });
        let changed = self.hovered != hovered;
        self.hovered = hovered;
        changed
    }

    pub(crate) fn pointer_leave(&mut self) -> bool {
        let changed = self.hovered.take().is_some();
        self.pressed = None;
        changed
    }

    pub(crate) fn pointer_release(&mut self) -> Result<bool, String> {
        let Some(pressed) = self.pressed.take() else {
            return Ok(false);
        };
        if self.hovered != Some(pressed) {
            return Ok(true);
        }
        match pressed {
            Action::Open(slot) => self.open_profile(slot)?,
            Action::Select(slot) => self.choose_profile(slot)?,
        }
        Ok(true)
    }

    fn open_profile(&self, slot: usize) -> Result<(), String> {
        let directory = self
            .profile_slots
            .get(slot)
            .and_then(Option::as_ref)
            .ok_or_else(|| "The selected Chrome profile is no longer available".to_owned())?;
        self.open_profile_directory(directory)
    }

    fn choose_profile(&mut self, slot: usize) -> Result<(), String> {
        if slot >= PROFILE_SLOT_COUNT || slot >= self.profile_slots.len() {
            return Ok(());
        }
        if self.profile_slots[slot].is_none()
            && self.profile_slots.iter().flatten().count() >= MAX_PINNED_PROFILES
        {
            return Ok(());
        }
        let current_directory = self.profile_slots[slot].as_deref();
        let candidates = self
            .profiles
            .iter()
            .filter(|profile| {
                !self
                    .profile_slots
                    .iter()
                    .enumerate()
                    .any(|(other_slot, directory)| {
                        other_slot != slot
                            && directory.as_deref() == Some(profile.directory.as_str())
                    })
            })
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return Ok(());
        }

        let mut command = Command::new("zenity");
        command.args([
            "--list",
            "--radiolist",
            "--title=Choose Chrome Profile",
            "--text=Pilih profil Chrome untuk bola ini",
            "--hide-header",
            "--print-column=3",
            "--column=",
            "--column=Profile",
            "--column=Directory",
        ]);
        for profile in &candidates {
            command
                .arg(if current_directory == Some(profile.directory.as_str()) {
                    "TRUE"
                } else {
                    "FALSE"
                })
                .arg(&profile.name)
                .arg(&profile.directory);
        }
        let output = command
            .output()
            .map_err(|error| format!("could not open profile chooser: {error}"))?;
        if !output.status.success() {
            return Ok(());
        }
        let directory = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if let Some(profile_index) = candidates
            .iter()
            .position(|profile| profile.directory == directory)
        {
            load_profile_avatar(&mut self.profiles[profile_index])?;
            let previous_slots = self.profile_slots.clone();
            self.profile_slots[slot] = Some(directory);
            if let Err(error) = self.write_settings() {
                self.profile_slots = previous_slots;
                return Err(error);
            }
            self.hovered = Some(Action::Open(slot));
        }
        Ok(())
    }

    fn write_settings(&self) -> Result<(), String> {
        let existing_settings = read_settings(&self.settings_path)?;
        let pinned_profiles = self.profile_slots.iter().flatten().cloned().collect();
        write_settings(
            &self.settings_path,
            &WidgetSettings {
                profile_directory: None,
                pinned_profiles,
                profile_slots: self.profile_slots.clone(),
                layout: existing_settings.layout,
                profile_positions: existing_settings.profile_positions,
            },
        )
    }

    fn profile_for_slot(&self, slot: usize) -> Option<&ChromeProfile> {
        let directory = self.profile_slots.get(slot)?.as_ref()?;
        self.profiles
            .iter()
            .find(|profile| &profile.directory == directory)
    }

    fn hover_label(&self, action: Action) -> Option<(BallPlacement, String)> {
        match action {
            Action::Select(slot) => Some((BALLS[slot], "Pilih profil".to_owned())),
            Action::Open(slot) => self
                .profile_for_slot(slot)
                .map(|profile| (BALLS[slot], profile.name.clone())),
        }
    }
}

fn home_directory() -> Result<PathBuf, String> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "could not determine the home directory for Chrome profiles".to_owned())
}

fn config_home() -> Result<PathBuf, String> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "could not determine Chrome profile widget settings directory".to_owned())
}

fn read_profiles(chrome_directory: &Path) -> Result<Vec<ChromeProfile>, String> {
    let local_state_path = chrome_directory.join("Local State");
    let contents = match fs::read(&local_state_path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!(
                "could not read Chrome profile metadata {}: {error}",
                local_state_path.display()
            ))
        }
    };
    let state: serde_json::Value = serde_json::from_slice(&contents).map_err(|error| {
        format!(
            "could not parse Chrome profile metadata {}: {error}",
            local_state_path.display()
        )
    })?;
    let info_cache = state
        .get("profile")
        .and_then(|profile| profile.get("info_cache"))
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| {
            format!(
                "Chrome profile metadata is missing profile.info_cache: {}",
                local_state_path.display()
            )
        })?;

    let mut profiles = Vec::new();
    for (directory, details) in info_cache {
        if !is_safe_profile_directory(directory)
            || directory == "System Profile"
            || directory == "Guest Profile"
        {
            continue;
        }
        match fs::metadata(chrome_directory.join(directory)) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!(
                    "could not inspect Chrome profile {}: {error}",
                    chrome_directory.join(directory).display()
                ))
            }
        }
        let name = details
            .get("name")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(directory)
            .replace(['\n', '\r'], " ");
        profiles.push(ChromeProfile {
            directory: directory.clone(),
            name,
            avatar_path: Some(
                chrome_directory
                    .join(directory)
                    .join("Google Profile Picture.png"),
            ),
            avatar_surface: None,
        });
    }
    profiles.sort_by(|left, right| profile_order(&left.directory, &right.directory));
    Ok(profiles)
}

fn valid_profile_slots(
    slots: &[Option<String>],
    profiles: &[ChromeProfile],
) -> Vec<Option<String>> {
    let mut valid_slots = vec![None; PROFILE_SLOT_COUNT];
    let mut assigned_profiles = Vec::with_capacity(MAX_PINNED_PROFILES);
    for (slot, directory) in slots.iter().take(PROFILE_SLOT_COUNT).enumerate() {
        let Some(directory) = directory.as_ref() else {
            continue;
        };
        if assigned_profiles.len() >= MAX_PINNED_PROFILES
            || assigned_profiles.contains(directory)
            || !profiles
                .iter()
                .any(|profile| &profile.directory == directory)
        {
            continue;
        }
        valid_slots[slot] = Some(directory.clone());
        assigned_profiles.push(directory.clone());
    }
    valid_slots
}

fn load_profile_avatars(
    profiles: &mut [ChromeProfile],
    profile_slots: &[Option<String>],
) -> Result<(), String> {
    for profile in profiles.iter_mut().filter(|profile| {
        profile_slots
            .iter()
            .flatten()
            .any(|directory| directory == &profile.directory)
    }) {
        load_profile_avatar(profile)?;
    }
    Ok(())
}

fn load_profile_avatar(profile: &mut ChromeProfile) -> Result<(), String> {
    if profile.avatar_surface.is_some() {
        return Ok(());
    }
    let Some(path) = profile.avatar_path.as_ref() else {
        return Ok(());
    };
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => match crate::desktop_scene::load_png_surface(path) {
            Ok(surface) => profile.avatar_surface = Some(surface),
            Err(error) => {
                eprintln!(
                    "Could not load Chrome profile avatar {}: {error}",
                    path.display()
                );
            }
        },
        Ok(_) => eprintln!("Chrome profile avatar is not a file: {}", path.display()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "could not inspect Chrome profile avatar {}: {error}",
                path.display()
            ))
        }
    }
    Ok(())
}

fn profile_order(left: &str, right: &str) -> Ordering {
    fn key(directory: &str) -> (u8, u32, &str) {
        if directory == "Default" {
            (0, 0, directory)
        } else if let Some(number) = directory
            .strip_prefix("Profile ")
            .and_then(|number| number.parse::<u32>().ok())
        {
            (1, number, directory)
        } else {
            (2, 0, directory)
        }
    }
    key(left).cmp(&key(right))
}

pub(crate) fn is_safe_profile_directory(directory: &str) -> bool {
    let mut components = Path::new(directory).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn settings_path() -> Result<PathBuf, String> {
    Ok(config_home()?.join("flowork/chrome-profile-widget.json"))
}

fn read_settings(path: &Path) -> Result<WidgetSettings, String> {
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(WidgetSettings::default())
        }
        Err(error) => {
            return Err(format!(
                "could not read Chrome profile widget settings {}: {error}",
                path.display()
            ))
        }
    };
    let mut settings: WidgetSettings = serde_json::from_slice(&contents).map_err(|error| {
        format!(
            "could not parse Chrome profile widget settings {}: {error}",
            path.display()
        )
    })?;
    if let Some(directory) = settings.profile_directory.take() {
        settings.pinned_profiles.push(directory);
    }
    let mut profile_slots = vec![None; PROFILE_SLOT_COUNT];
    if settings.profile_slots.is_empty() {
        for (slot, directory) in settings
            .pinned_profiles
            .drain(..)
            .take(MAX_PINNED_PROFILES)
            .enumerate()
        {
            profile_slots[slot] = Some(directory);
        }
    } else {
        for (slot, directory) in settings
            .profile_slots
            .drain(..)
            .take(PROFILE_SLOT_COUNT)
            .enumerate()
        {
            profile_slots[slot] = directory;
        }
        for directory in settings.pinned_profiles.drain(..) {
            if profile_slots
                .iter()
                .flatten()
                .any(|existing| existing == &directory)
            {
                continue;
            }
            if let Some(slot) = profile_slots.iter().position(Option::is_none) {
                profile_slots[slot] = Some(directory);
            }
        }
    }
    let mut unique_profiles = Vec::with_capacity(MAX_PINNED_PROFILES);
    for slot in &mut profile_slots {
        if let Some(directory) = slot {
            if !is_safe_profile_directory(directory) {
                return Err(format!(
                    "Chrome profile widget settings contain an invalid profile directory: {}",
                    path.display()
                ));
            }
            if unique_profiles.contains(directory) {
                *slot = None;
            } else if unique_profiles.len() >= MAX_PINNED_PROFILES {
                *slot = None;
            } else {
                unique_profiles.push(directory.clone());
            }
        }
    }
    settings.pinned_profiles = profile_slots.iter().flatten().cloned().collect();
    settings.profile_slots = profile_slots;
    if settings
        .pinned_profiles
        .iter()
        .any(|directory| !is_safe_profile_directory(directory))
    {
        return Err(format!(
            "Chrome profile widget settings contain an invalid profile directory: {}",
            path.display()
        ));
    }
    if settings
        .profile_positions
        .iter()
        .any(|position| !is_safe_profile_directory(&position.directory))
    {
        return Err(format!(
            "Chrome profile widget settings contain an invalid profile position: {}",
            path.display()
        ));
    }
    if let Some(layout) = settings.layout {
        settings.layout = Some(layout.validate()?);
    }
    Ok(settings)
}

fn write_settings(path: &Path, settings: &WidgetSettings) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| {
        format!(
            "invalid Chrome profile widget settings path: {}",
            path.display()
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "could not create Chrome profile widget settings directory {}: {error}",
            parent.display()
        )
    })?;
    let contents = serde_json::to_vec_pretty(settings)
        .map_err(|error| format!("could not serialize Chrome profile widget settings: {error}"))?;
    fs::write(path, contents).map_err(|error| {
        format!(
            "could not save Chrome profile widget settings {}: {error}",
            path.display()
        )
    })
}

fn action_at(
    x: f64,
    y: f64,
    button: u32,
    profiles: &[ChromeProfile],
    profile_slots: &[Option<String>],
) -> Option<Action> {
    let assigned_count = profile_slots.iter().flatten().count();
    for (slot, placement) in BALLS.iter().enumerate() {
        if !ball_contains(*placement, x, y) {
            continue;
        }
        let profile_directory = profile_slots.get(slot)?.as_ref();
        if profile_directory.is_none() {
            return (assigned_count < MAX_PINNED_PROFILES).then_some(Action::Select(slot));
        }
        if button == 3 {
            return Some(Action::Select(slot));
        }
        if profiles
            .iter()
            .any(|profile| Some(&profile.directory) == profile_directory)
        {
            return Some(Action::Open(slot));
        }
        return None;
    }
    None
}

fn action_ball_index(action: Action) -> usize {
    match action {
        Action::Open(slot) | Action::Select(slot) => slot,
    }
}

fn ball_contains(ball: BallPlacement, x: f64, y: f64) -> bool {
    let normalized_x = (x - (ball.x + ball.width * 0.5)) / (ball.width * 0.5);
    let normalized_y = (y - (ball.y + ball.height * 0.5)) / (ball.height * 0.5);
    normalized_x.powi(2) + normalized_y.powi(2) <= 1.0
}

fn logical_point(x: f64, y: f64, screen_w: i32, screen_h: i32) -> Point {
    let transform = viewport_transform(screen_w, screen_h);
    Point {
        x: (x - transform.offset_x) / transform.scale,
        y: (y - transform.offset_y) / transform.scale,
    }
}

fn load_profile_plus_surface() -> Option<usize> {
    let filename = "tengah-desktop/layers/bola-profile-01.png";
    match crate::desktop_scene::load_flowork_skin_surface(filename) {
        Ok(surface) => Some(surface),
        Err(error) => {
            eprintln!("Could not load Chrome profile add button {filename}: {error}");
            None
        }
    }
}

fn profile_color(directory: &str) -> (f64, f64, f64) {
    let seed = directory.bytes().fold(0x811c_9dc5u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    let channel = |shift: u32| 0.34 + f64::from((seed >> shift) & 0xff) / 510.0;
    (channel(0), channel(8), channel(16))
}

fn truncate_label(label: &str, max_chars: usize) -> String {
    let mut chars = label.chars();
    let prefix = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}

unsafe fn draw_plus_ball(cr: *mut c_void, surface: Option<usize>, placement: BallPlacement) {
    if let Some(surface) = surface {
        let surface = surface as *mut c_void;
        let width = cairo_image_surface_get_width(surface).max(1) as f64;
        let height = cairo_image_surface_get_height(surface).max(1) as f64;
        cairo_save(cr);
        cairo_translate(cr, placement.x, placement.y);
        cairo_scale(cr, placement.width / width, placement.height / height);
        cairo_set_source_surface(cr, surface, 0.0, 0.0);
        cairo_paint(cr);
        cairo_restore(cr);
    } else {
        cairo_arc(
            cr,
            placement.x + placement.width * 0.5,
            placement.y + placement.height * 0.5,
            placement.width.min(placement.height) * 0.5,
            0.0,
            std::f64::consts::TAU,
        );
        cairo_set_source_rgba(cr, 0.72, 0.82, 0.9, 0.72);
        cairo_fill(cr);
        draw_centered_ball_text(
            cr,
            "+",
            placement.x + placement.width * 0.5,
            placement.y + placement.height * 0.5,
            22.0,
            (0.96, 0.99, 1.0, 1.0),
            true,
        );
    }
}

unsafe fn draw_ball_glow(cr: *mut c_void, placement: BallPlacement) {
    let center_x = placement.x + placement.width * 0.5;
    let center_y = placement.y + placement.height * 0.5;
    let radius = placement.width.min(placement.height) * 0.5;
    cairo_save(cr);
    cairo_set_operator(cr, CAIRO_OPERATOR_SCREEN);
    for (line_width, alpha) in [(16.0, 0.08), (9.0, 0.16), (3.0, 0.48)] {
        cairo_arc(cr, center_x, center_y, radius, 0.0, std::f64::consts::TAU);
        cairo_set_source_rgba(cr, 0.26, 0.86, 1.0, alpha);
        cairo_set_line_width(cr, line_width);
        cairo_stroke(cr);
    }
    cairo_restore(cr);
}

unsafe fn draw_profile_avatar(cr: *mut c_void, profile: &ChromeProfile, placement: BallPlacement) {
    let center_x = placement.x + placement.width * 0.5;
    let center_y = placement.y + placement.height * 0.5;
    let radius = placement.width.min(placement.height) * 0.42;
    cairo_save(cr);
    cairo_arc(cr, center_x, center_y, radius, 0.0, std::f64::consts::TAU);
    cairo_clip(cr);
    if let Some(surface) = profile.avatar_surface {
        let surface = surface as *mut c_void;
        let width = cairo_image_surface_get_width(surface).max(1) as f64;
        let height = cairo_image_surface_get_height(surface).max(1) as f64;
        let size = radius * 2.0;
        let scale = (size / width).max(size / height);
        cairo_translate(
            cr,
            center_x - width * scale * 0.5,
            center_y - height * scale * 0.5,
        );
        cairo_scale(cr, scale, scale);
        cairo_set_source_surface(cr, surface, 0.0, 0.0);
        cairo_paint(cr);
    } else {
        let (red, green, blue) = profile_color(&profile.directory);
        cairo_set_source_rgba(cr, red, green, blue, 0.96);
        cairo_paint(cr);
        let initial = profile
            .name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        draw_centered_ball_text(
            cr,
            &initial,
            center_x,
            center_y,
            17.0,
            (0.96, 0.99, 1.0, 1.0),
            true,
        );
    }
    cairo_restore(cr);
}

unsafe fn draw_profile_glass(cr: *mut c_void, placement: BallPlacement) {
    let center_x = placement.x + placement.width * 0.5;
    let center_y = placement.y + placement.height * 0.5;
    let radius = placement.width.min(placement.height) * 0.49;
    let glass = cairo_pattern_create_radial(
        center_x - radius * 0.32,
        center_y - radius * 0.42,
        radius * 0.08,
        center_x,
        center_y,
        radius,
    );
    cairo_pattern_add_color_stop_rgba(glass, 0.0, 1.0, 1.0, 1.0, 0.16);
    cairo_pattern_add_color_stop_rgba(glass, 0.58, 0.8, 0.91, 1.0, 0.18);
    cairo_pattern_add_color_stop_rgba(glass, 1.0, 0.62, 0.82, 0.98, 0.42);

    cairo_save(cr);
    cairo_arc(cr, center_x, center_y, radius, 0.0, std::f64::consts::TAU);
    cairo_set_source(cr, glass);
    cairo_fill_preserve(cr);
    cairo_set_source_rgba(cr, 0.92, 0.98, 1.0, 0.88);
    cairo_set_line_width(cr, 1.4);
    cairo_stroke(cr);
    cairo_restore(cr);
    cairo_pattern_destroy(glass);

    cairo_save(cr);
    cairo_translate(cr, center_x, center_y - radius * 0.42);
    cairo_scale(cr, 0.68, 0.24);
    cairo_arc(
        cr,
        0.0,
        0.0,
        radius * 0.7,
        std::f64::consts::PI,
        std::f64::consts::TAU,
    );
    cairo_set_source_rgba(cr, 1.0, 1.0, 1.0, 0.36);
    cairo_fill(cr);
    cairo_restore(cr);
}

unsafe fn draw_centered_ball_text(
    cr: *mut c_void,
    value: &str,
    center_x: f64,
    center_y: f64,
    size: f64,
    color: (f64, f64, f64, f64),
    bold: bool,
) {
    let font = std::ffi::CString::new("Sans").expect("font name is valid");
    let text = std::ffi::CString::new(value.replace('\0', " ")).expect("text contains no nul");
    cairo_select_font_face(
        cr,
        font.as_ptr(),
        CAIRO_FONT_SLANT_NORMAL,
        if bold {
            CAIRO_FONT_WEIGHT_BOLD
        } else {
            CAIRO_FONT_WEIGHT_NORMAL
        },
    );
    cairo_set_font_size(cr, size.max(1.0));
    let mut extents = cairo_text_extents_t {
        x_bearing: 0.0,
        y_bearing: 0.0,
        width: 0.0,
        height: 0.0,
        x_advance: 0.0,
        y_advance: 0.0,
    };
    cairo_text_extents(cr, text.as_ptr(), &mut extents);
    let baseline_y = center_y - (extents.y_bearing + extents.height * 0.5);
    draw_centered_text(cr, value, center_x, baseline_y, size, color, bold);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn profile_catalog_is_safe_and_naturally_sorted() {
        let directory = test_directory();
        for profile in ["Default", "Profile 2", "Profile 10", "System Profile"] {
            fs::create_dir_all(directory.join(profile)).unwrap();
        }
        let local_state = serde_json::json!({
            "profile": {
                "info_cache": {
                    "Profile 10": {"name": "Ten"},
                    "Profile 2": {"name": "Two"},
                    "Default": {"name": "Main"},
                    "System Profile": {"name": "System"},
                    "Profile 3": {"name": "Missing"},
                    "../outside": {"name": "Unsafe"}
                }
            }
        });
        fs::write(
            directory.join("Local State"),
            serde_json::to_vec(&local_state).unwrap(),
        )
        .unwrap();

        let profiles = read_profiles(&directory).unwrap();
        assert_eq!(
            profiles
                .iter()
                .map(|profile| profile.directory.as_str())
                .collect::<Vec<_>>(),
            ["Default", "Profile 2", "Profile 10"]
        );
        assert_eq!(profiles[0].name, "Main");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn missing_chrome_state_and_settings_are_safe_on_first_install() {
        let directory = test_directory();
        let profiles = read_profiles(&directory).unwrap();
        let settings_path = directory.join("flowork/chrome-profile-widget.json");
        let settings = read_settings(&settings_path).unwrap();

        assert!(profiles.is_empty());
        assert!(settings.pinned_profiles.is_empty());
        assert_eq!(
            valid_profile_slots(&settings.profile_slots, &profiles),
            vec![None; PROFILE_SLOT_COUNT]
        );
        assert!(!settings_path.exists());

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn pinned_profiles_and_layout_settings_round_trip_safely() {
        let directory = test_directory();
        let path = directory.join("chrome-profile-widget.json");
        let settings = WidgetSettings {
            profile_directory: None,
            pinned_profiles: vec!["Default".to_owned(), "Profile 2".to_owned()],
            profile_slots: Vec::new(),
            layout: Some(DEFAULT_LAYOUT),
            profile_positions: vec![ProfilePosition {
                directory: "Default".to_owned(),
                x: 234.0,
                y: 82.0,
            }],
        };
        write_settings(&path, &settings).unwrap();
        let loaded = read_settings(&path).unwrap();
        assert_eq!(loaded.pinned_profiles, settings.pinned_profiles);
        assert_eq!(
            loaded.profile_slots,
            [
                Some("Default".to_owned()),
                Some("Profile 2".to_owned()),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ]
        );
        assert_eq!(loaded.layout, settings.layout);
        assert_eq!(loaded.profile_positions, settings.profile_positions);

        fs::write(&path, r#"{"pinned_profiles":["../outside"]}"#).unwrap();
        assert!(read_settings(&path).is_err());
        fs::write(
            &path,
            r#"{"pinned_profiles":["Default","Profile 2","Default"]}"#,
        )
        .unwrap();
        assert_eq!(
            read_settings(&path).unwrap().pinned_profiles,
            ["Default", "Profile 2"]
        );
        fs::write(
            &path,
            r#"{"pinned_profiles":["Default"],"position_locked":true}"#,
        )
        .unwrap();
        let legacy = read_settings(&path).unwrap();
        write_settings(&path, &legacy).unwrap();
        assert!(!fs::read_to_string(&path)
            .unwrap()
            .contains("position_locked"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn profile_slot_assignments_keep_their_positions_in_json() {
        let directory = test_directory();
        let path = directory.join("chrome-profile-widget.json");
        let mut profile_slots = vec![None; PROFILE_SLOT_COUNT];
        profile_slots[0] = Some("Default".to_owned());
        profile_slots[4] = Some("Profile 2".to_owned());
        let settings = WidgetSettings {
            profile_directory: None,
            pinned_profiles: vec!["Default".to_owned(), "Profile 2".to_owned()],
            profile_slots: profile_slots.clone(),
            layout: None,
            profile_positions: Vec::new(),
        };
        write_settings(&path, &settings).unwrap();
        let loaded = read_settings(&path).unwrap();
        assert_eq!(loaded.profile_slots, profile_slots);
        assert_eq!(
            loaded.pinned_profiles,
            ["Default".to_owned(), "Profile 2".to_owned()]
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn settings_keep_only_the_nine_visible_profile_slots() {
        let directory = test_directory();
        let path = directory.join("chrome-profile-widget.json");
        let assignments = (0..PROFILE_SLOT_COUNT + 1)
            .map(|index| format!("Profile {index}"))
            .collect::<Vec<_>>();
        let settings = WidgetSettings {
            profile_directory: None,
            pinned_profiles: assignments.clone(),
            profile_slots: assignments.iter().cloned().map(Some).collect(),
            layout: None,
            profile_positions: Vec::new(),
        };
        write_settings(&path, &settings).unwrap();

        let loaded = read_settings(&path).unwrap();
        assert_eq!(loaded.profile_slots.len(), PROFILE_SLOT_COUNT);
        assert_eq!(
            loaded.profile_slots.iter().flatten().count(),
            MAX_PINNED_PROFILES
        );
        assert_eq!(
            loaded.profile_slots[PROFILE_SLOT_COUNT - 1],
            Some(assignments[PROFILE_SLOT_COUNT - 1].clone())
        );
        assert_eq!(loaded.pinned_profiles, assignments[..PROFILE_SLOT_COUNT]);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn profiles_open_from_circles() {
        let (mut widget, directory) = test_widget();
        let (center_x, center_y) = profile_ball_center(0);
        let press = widget.pointer_press(
            1,
            DEFAULT_LAYOUT.corners[0].x + center_x,
            DEFAULT_LAYOUT.corners[0].y + center_y,
            2560,
            1080,
        );
        assert!(press);
        assert_eq!(widget.pressed, Some(Action::Open(0)));
        widget.pointer_leave();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn profile_balls_use_fixed_slots_and_enforce_the_pin_limit() {
        let profiles = (0..MAX_PINNED_PROFILES)
            .map(|index| ChromeProfile {
                directory: format!("Profile {index}"),
                name: format!("Profile {index}"),
                avatar_path: None,
                avatar_surface: None,
            })
            .collect::<Vec<_>>();
        let mut slots = vec![None; PROFILE_SLOT_COUNT];
        for (slot, profile) in profiles.iter().take(MAX_PINNED_PROFILES - 1).enumerate() {
            slots[slot] = Some(profile.directory.clone());
        }
        let (last_x, last_y) = profile_ball_center(MAX_PINNED_PROFILES - 1);
        let (first_x, first_y) = profile_ball_center(0);
        assert_eq!(
            action_at(first_x, first_y, 1, &profiles, &slots),
            Some(Action::Open(0))
        );
        assert_eq!(
            action_at(last_x, last_y, 1, &profiles, &slots),
            Some(Action::Select(MAX_PINNED_PROFILES - 1))
        );
        assert_eq!(
            action_at(first_x, first_y, 3, &profiles, &slots),
            Some(Action::Select(0))
        );
        slots[MAX_PINNED_PROFILES - 1] = Some(profiles[MAX_PINNED_PROFILES - 1].directory.clone());
        assert_eq!(
            action_at(last_x, last_y, 1, &profiles, &slots),
            Some(Action::Open(MAX_PINNED_PROFILES - 1))
        );
        assert_eq!(
            action_at(last_x, last_y, 3, &profiles, &slots),
            Some(Action::Select(MAX_PINNED_PROFILES - 1))
        );
    }

    #[test]
    fn profile_slots_can_be_selected_and_replaced_independently() {
        let profiles = ["Default", "Profile 2", "Profile 3"]
            .into_iter()
            .map(|directory| ChromeProfile {
                directory: directory.to_owned(),
                name: directory.to_owned(),
                avatar_path: None,
                avatar_surface: None,
            })
            .collect::<Vec<_>>();
        let mut slots = vec![None; PROFILE_SLOT_COUNT];
        slots[0] = Some("Default".to_owned());
        slots[3] = Some("Profile 2".to_owned());

        let (empty_x, empty_y) = profile_ball_center(5);
        assert_eq!(
            action_at(empty_x, empty_y, 1, &profiles, &slots),
            Some(Action::Select(5))
        );
        let (filled_x, filled_y) = profile_ball_center(3);
        assert_eq!(
            action_at(filled_x, filled_y, 1, &profiles, &slots),
            Some(Action::Open(3))
        );
        assert_eq!(
            action_at(filled_x, filled_y, 3, &profiles, &slots),
            Some(Action::Select(3))
        );
        let (last_x, last_y) = profile_ball_center(PROFILE_SLOT_COUNT - 1);
        assert_eq!(
            action_at(last_x, last_y, 1, &profiles, &slots),
            Some(Action::Select(PROFILE_SLOT_COUNT - 1))
        );
        assert_eq!(
            action_at(last_x, last_y, 3, &profiles, &slots),
            Some(Action::Select(PROFILE_SLOT_COUNT - 1))
        );
    }

    #[test]
    fn ninth_profile_ball_is_assignable_when_eight_profiles_are_pinned() {
        let profiles = (0..MAX_PINNED_PROFILES)
            .map(|index| ChromeProfile {
                directory: format!("Profile {index}"),
                name: format!("Profile {index}"),
                avatar_path: None,
                avatar_surface: None,
            })
            .collect::<Vec<_>>();
        let mut slots = vec![None; PROFILE_SLOT_COUNT];
        for (slot, profile) in profiles.iter().take(MAX_PINNED_PROFILES - 1).enumerate() {
            slots[slot] = Some(profile.directory.clone());
        }

        let last_slot = PROFILE_SLOT_COUNT - 1;
        let (last_x, last_y) = profile_ball_center(last_slot);
        assert_eq!(
            action_at(last_x, last_y, 1, &profiles, &slots),
            Some(Action::Select(last_slot))
        );
        assert_eq!(
            action_at(last_x, last_y, 3, &profiles, &slots),
            Some(Action::Select(last_slot))
        );

        slots[last_slot] = Some(profiles[MAX_PINNED_PROFILES - 1].directory.clone());
        let (first_x, first_y) = profile_ball_center(0);
        assert_eq!(
            action_at(first_x, first_y, 1, &profiles, &slots),
            Some(Action::Open(0))
        );
        assert_eq!(
            action_at(last_x, last_y, 3, &profiles, &slots),
            Some(Action::Select(last_slot))
        );
    }

    #[test]
    fn profile_balls_cannot_be_dragged() {
        let (mut widget, directory) = test_widget();
        let (start_x, start_y) = profile_ball_center(0);
        let start_x = DEFAULT_LAYOUT.corners[0].x + start_x;
        let start_y = DEFAULT_LAYOUT.corners[0].y + start_y;
        assert!(widget.pointer_press(1, start_x, start_y, 2560, 1080));
        assert!(widget.pointer_motion(start_x + 160.0, start_y + 20.0, 2560, 1080));
        assert_eq!(profile_ball_center(0), (33.5, 45.5));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn empty_profile_balls_are_selectable_without_profiles() {
        let slots = vec![None; PROFILE_SLOT_COUNT];
        for slot in 0..PROFILE_SLOT_COUNT {
            let (x, y) = profile_ball_center(slot);
            assert_eq!(action_at(x, y, 1, &[], &slots), Some(Action::Select(slot)));
            assert_eq!(action_at(x, y, 3, &[], &slots), Some(Action::Select(slot)));
        }
    }

    #[test]
    fn profile_panel_position_is_fixed_after_setup() {
        let (mut widget, directory) = test_widget();
        let original = widget.layout;
        let start_x = DEFAULT_LAYOUT.corners[0].x + 500.0;
        let start_y = DEFAULT_LAYOUT.corners[0].y + 90.0;
        assert!(!widget.pointer_press(1, start_x, start_y, 2560, 1080));
        widget.pointer_motion(start_x + 30.0, start_y + 12.0, 2560, 1080);
        assert_eq!(widget.layout, original);
        fs::remove_dir_all(directory).unwrap();
    }

    fn test_widget() -> (ChromeProfileWidget, PathBuf) {
        let directory = test_directory();
        fs::create_dir_all(directory.join("Default")).unwrap();
        let settings_path = directory.join("chrome-profile-widget.json");
        (
            ChromeProfileWidget {
                settings_path,
                layout: DEFAULT_LAYOUT,
                profiles: vec![ChromeProfile {
                    directory: "Default".to_owned(),
                    name: "Main".to_owned(),
                    avatar_path: None,
                    avatar_surface: None,
                }],
                profile_slots: [
                    Some("Default".to_owned()),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ]
                .to_vec(),
                plus_surface: None,
                pressed: None,
                hovered: None,
            },
            directory,
        )
    }

    fn ball_center(index: usize) -> (f64, f64) {
        let ball = BALLS[index];
        (ball.x + ball.width * 0.5, ball.y + ball.height * 0.5)
    }

    fn profile_ball_center(slot: usize) -> (f64, f64) {
        ball_center(slot)
    }

    fn test_directory() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "flowork-chrome-profile-widget-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }
}
