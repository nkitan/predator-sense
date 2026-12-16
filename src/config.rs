use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub type Rgb = [u8; 3];

pub const SWATCH_PRESETS: &[(&str, Rgb)] = &[
    ("Predator Cyan", [0x00, 0xD4, 0xFF]),
    ("Predator Teal", [0x00, 0xAE, 0xC7]),
    ("Turbo Crimson", [0xFF, 0x17, 0x44]),
    ("Cyber Blue", [0x29, 0x79, 0xFF]),
    ("Matrix Green", [0x00, 0xE6, 0x76]),
    ("Amber Gold", [0xFF, 0xB3, 0x00]),
    ("Hyper Violet", [0xAA, 0x00, 0xFF]),
    ("Synth Pink", [0xFF, 0x2A, 0x85]),
    ("Ice White", [0xFF, 0xFF, 0xFF]),
    ("Off", [0x00, 0x00, 0x00]),
];

pub fn parse_color(input: &str) -> Result<Rgb, String> {
    let s = input.trim().trim_start_matches('#');
    if s.contains(',') {
        let parts: Vec<&str> = s.split(',').map(|p| p.trim()).collect();
        if parts.len() != 3 {
            return Err(format!("Invalid RGB '{}': expected R,G,B", input));
        }
        let r = parts[0]
            .parse::<u8>()
            .map_err(|_| format!("Invalid red channel in '{}'", input))?;
        let g = parts[1]
            .parse::<u8>()
            .map_err(|_| format!("Invalid green channel in '{}'", input))?;
        let b = parts[2]
            .parse::<u8>()
            .map_err(|_| format!("Invalid blue channel in '{}'", input))?;
        return Ok([r, g, b]);
    }
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16)
            .map_err(|_| format!("Invalid hex color '{}'", input))?;
        let g = u8::from_str_radix(&s[2..4], 16)
            .map_err(|_| format!("Invalid hex color '{}'", input))?;
        let b = u8::from_str_radix(&s[4..6], 16)
            .map_err(|_| format!("Invalid hex color '{}'", input))?;
        return Ok([r, g, b]);
    }
    if s.len() == 3 {
        let chars: Vec<char> = s.chars().collect();
        let expand = |c: char| -> Result<u8, String> {
            let hex = format!("{}{}", c, c);
            u8::from_str_radix(&hex, 16).map_err(|_| format!("Invalid hex color '{}'", input))
        };
        return Ok([expand(chars[0])?, expand(chars[1])?, expand(chars[2])?]);
    }
    Err(format!(
        "Invalid color '{}': use #RRGGBB, RRGGBB, or R,G,B",
        input
    ))
}

pub fn rgb_to_hex(rgb: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub brightness: u8,
    pub keyboard_brightness: Option<u8>,
    pub lightbar_brightness: Option<u8>,
    pub cover_logo_brightness: Option<u8>,
    pub base_logo_brightness: Option<u8>,
    pub kb_rgb: Rgb,
    pub kb_zones: Option<[Rgb; 4]>,
    pub mag_rgb: Rgb,
    pub mag_wasd: Option<[Rgb; 4]>,
    pub cover_logo_zones: [Rgb; 3],
    pub lightbar_zones: [Rgb; 7],
    pub base_logo_rgb: Rgb,
    pub anim_speed: u8,
    pub kb_mode: String,
    pub lightbar_mode: String,
    pub cover_logo_mode: String,
    pub thermal_profile: Option<String>,
    pub fan_speed: Option<(u8, u8)>,
    pub toggles: BTreeMap<String, bool>,
}

impl Default for AppState {
    fn default() -> Self {
        let teal = [0x00, 0xAE, 0xC7];
        Self {
            brightness: 10,
            keyboard_brightness: None,
            lightbar_brightness: None,
            cover_logo_brightness: None,
            base_logo_brightness: None,
            kb_rgb: teal,
            kb_zones: None,
            mag_rgb: teal,
            mag_wasd: None,
            cover_logo_zones: [teal; 3],
            lightbar_zones: [teal; 7],
            base_logo_rgb: teal,
            anim_speed: 5,
            kb_mode: "static".to_string(),
            lightbar_mode: "static".to_string(),
            cover_logo_mode: "static".to_string(),
            thermal_profile: None,
            fan_speed: None,
            toggles: BTreeMap::new(),
        }
    }
}

fn is_effective_root() -> bool {
    fs::metadata("/proc/self")
        .map(|m| m.uid() == 0)
        .unwrap_or(false)
}

fn lookup_user_home(username: &str) -> Option<PathBuf> {
    if let Ok(passwd) = fs::read_to_string("/etc/passwd") {
        for line in passwd.lines() {
            let mut parts = line.split(':');
            if let (Some(name), _, _, _, _, Some(home)) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            ) && name == username
                && !home.is_empty()
            {
                return Some(PathBuf::from(home));
            }
        }
    }
    let fallback = PathBuf::from("/home").join(username);
    if fallback.is_dir() {
        Some(fallback)
    } else {
        None
    }
}

fn find_newest_user_settings() -> Option<PathBuf> {
    let entries = fs::read_dir("/home").ok()?;
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let candidate = entry
            .path()
            .join(".config")
            .join("predator-lights")
            .join("settings.json");
        if let Ok(meta) = fs::metadata(&candidate)
            && meta.is_file()
        {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(best_t, _)| mtime > *best_t) {
                best = Some((mtime, candidate));
            }
        }
    }
    best.map(|(_, p)| p)
}

impl AppState {
    pub fn resolve_path(explicit: Option<&Path>) -> PathBuf {
        if let Some(p) = explicit {
            return p.to_path_buf();
        }
        if let Ok(env_path) = std::env::var("PREDATOR_SENSE_CONFIG")
            && !env_path.trim().is_empty()
        {
            return PathBuf::from(env_path);
        }
        if let Ok(sudo_user) = std::env::var("SUDO_USER") {
            let trimmed = sudo_user.trim();
            if !trimmed.is_empty()
                && trimmed != "root"
                && let Some(home) = lookup_user_home(trimmed)
            {
                return home
                    .join(".config")
                    .join("predator-lights")
                    .join("settings.json");
            }
        }

        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".config"));
        let xdg_path = base.join("predator-lights").join("settings.json");

        if is_effective_root() && !xdg_path.exists() {
            let system_path = PathBuf::from("/etc/predator-sense/settings.json");
            if system_path.exists() {
                return system_path;
            }
            if let Some(user_path) = find_newest_user_settings() {
                return user_path;
            }
        }

        xdg_path
    }

    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(txt) => serde_json::from_str(&txt).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating config dir {:?}: {}", parent, e))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed serializing state: {}", e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("Failed writing temp state: {}", e))?;
        fs::rename(&tmp, path).map_err(|e| format!("Failed saving state: {}", e))?;
        Ok(())
    }

    /// Load existing state (or default), apply `f`, and atomically save back to `path`.
    pub fn update_file<F: FnOnce(&mut AppState)>(path: &Path, f: F) -> Result<Self, String> {
        let mut state = Self::load(path);
        f(&mut state);
        state.save(path)?;
        Ok(state)
    }

    pub fn device_brightness(&self, device: &str) -> u8 {
        match device {
            "keyboard" => self.keyboard_brightness.unwrap_or(self.brightness),
            "lightbar" => self.lightbar_brightness.unwrap_or(self.brightness),
            "cover_logo" => self.cover_logo_brightness.unwrap_or(self.brightness),
            "base_logo" => self.base_logo_brightness.unwrap_or(self.brightness),
            _ => self.brightness,
        }
        .min(10)
    }

    pub fn set_master_brightness(&mut self, val: u8) {
        let v = val.min(10);
        self.brightness = v;
        self.keyboard_brightness = Some(v);
        self.lightbar_brightness = Some(v);
        self.cover_logo_brightness = Some(v);
        self.base_logo_brightness = Some(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_color_formats() {
        assert_eq!(parse_color("#00AEC7").unwrap(), [0, 174, 199]);
        assert_eq!(parse_color("ff0080").unwrap(), [255, 0, 128]);
        assert_eq!(parse_color("#f0a").unwrap(), [255, 0, 170]);
        assert_eq!(parse_color("10, 20, 30").unwrap(), [10, 20, 30]);
        assert!(parse_color("not-a-color").is_err());
    }

    #[test]
    fn test_legacy_json_deserializes_with_new_defaults() {
        let legacy = r#"{
            "brightness": 8,
            "kb_rgb": [255, 0, 0],
            "kb_mode": "wave",
            "anim_speed": 7
        }"#;
        let parsed: AppState = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.brightness, 8);
        assert_eq!(parsed.kb_rgb, [255, 0, 0]);
        assert_eq!(parsed.kb_mode, "wave");
        assert_eq!(parsed.anim_speed, 7);
        assert_eq!(parsed.mag_wasd, None);
        assert_eq!(parsed.thermal_profile, None);
        assert_eq!(parsed.fan_speed, None);
        assert!(parsed.toggles.is_empty());
    }

    #[test]
    fn test_update_file_preserves_other_fields() {
        let dir = std::env::temp_dir().join("predator_config_update_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");

        let initial = AppState {
            brightness: 6,
            kb_mode: "ripple".to_string(),
            mag_wasd: Some([[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]]),
            ..Default::default()
        };
        initial.save(&path).unwrap();

        AppState::update_file(&path, |s| {
            s.thermal_profile = Some("turbo".to_string());
            s.fan_speed = Some((70, 80));
            s.toggles.insert("battery_limiter".to_string(), true);
        })
        .unwrap();

        let loaded = AppState::load(&path);
        assert_eq!(loaded.brightness, 6);
        assert_eq!(loaded.kb_mode, "ripple");
        assert_eq!(
            loaded.mag_wasd,
            Some([[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]])
        );
        assert_eq!(loaded.thermal_profile.as_deref(), Some("turbo"));
        assert_eq!(loaded.fan_speed, Some((70, 80)));
        assert_eq!(loaded.toggles.get("battery_limiter"), Some(&true));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_resolve_path_prefers_explicit() {
        let custom = PathBuf::from("/tmp/custom-predator-settings.json");
        assert_eq!(AppState::resolve_path(Some(&custom)), custom);
    }
}
