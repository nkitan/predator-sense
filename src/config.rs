use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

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

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub cover_logo_zones: [Rgb; 3],
    pub lightbar_zones: [Rgb; 7],
    pub base_logo_rgb: Rgb,
    pub anim_speed: u8,
    pub kb_mode: String,
    pub lightbar_mode: String,
    pub cover_logo_mode: String,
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
            cover_logo_zones: [teal; 3],
            lightbar_zones: [teal; 7],
            base_logo_rgb: teal,
            anim_speed: 5,
            kb_mode: "static".to_string(),
            lightbar_mode: "static".to_string(),
            cover_logo_mode: "static".to_string(),
        }
    }
}

impl AppState {
    pub fn default_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".config"));
        base.join("predator-lights").join("settings.json")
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
}
