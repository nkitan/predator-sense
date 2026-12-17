use crate::config::{AppState, parse_color, Rgb};
use hidapi::{HidApi, HidDevice};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

// Hardware USB Identifiers (PH16-72)
pub const KEYBOARD_VID: u16 = 0x05AF;
pub const KEYBOARD_PID: u16 = 0x666A;
pub const KEYBOARD_USAGE_PAGE: u16 = 0xFF02;
pub const KEYBOARD_INTERFACE: i32 = 3;

pub const DARFON_VID: u16 = 0x0D62;
pub const DARFON_PID: u16 = 0xBA51;
pub const DARFON_USAGE_PAGE: u16 = 0xFF01;
pub const DARFON_INTERFACE: i32 = 0;

pub const SYSFS_PLATFORM: &str = "/sys/devices/platform/predator-lighting";

pub const KEYBOARD_MODES: &[(&str, u8)] = &[
    ("off", 0x00),
    ("static", 0x01),
    ("breathing", 0x03),
    ("wave", 0x05),
    ("zoom", 0x06),
    ("shifter", 0x08),
    ("neon", 0x12),
    ("meteor", 0x22),
    ("twinkle", 0x25),
    ("ripple", 0x26),
    ("snake", 0x27),
    ("rainbow", 0x28),
    ("fireball", 0x29),
    ("snow", 0x2A),
    ("heartbeat", 0x2B),
    ("slash", 0x2C),
    ("blasting", 0x2D),
    ("stack", 0x2E),
    ("motion_point", 0x2F),
    ("dazzling", 0x30),
    ("matrix", 0x31),
    ("snake_rainbow", 0x32),
    ("mag_static", 0x41),
    ("mag_wave", 0x43),
    ("mag_neon", 0x45),
];

pub const DARFON_MODES: &[(&str, u8)] = &[
    ("static", 0x00),
    ("breathing", 0x01),
    ("wave", 0x02),
    ("zoom", 0x03),
    ("neon", 0x04),
];

pub const EC_LIGHTBAR_MODES: &[(&str, u8)] = &[
    ("static", 0),
    ("breathing", 1),
    ("wave", 2),
    ("zoom", 3),
    ("neon", 4),
];

// Hardware Matrix Index Table for Sunrex Keyboard (PID 0x666A, 128 slots)
pub const MATRIX_INDICES_666A: [i16; 128] = [
    5, 4, 3, 2, 1, 0, 11, -1, -1, -1, 7, 6, 17, 92, -1, 8, 13, 12, 23, 16, 9, 14, 19, 18, 41, 22,
    15, 20, 25, 24, -1, 28, 21, 26, 31, 30, -1, 34, 27, 32, 37, 36, -1, 40, 33, 38, 43, 42, -1, 46,
    39, 44, 49, 48, -1, 52, 45, 50, 55, 54, 59, 58, 51, 56, 61, 60, -1, 64, 57, 62, 67, 66, 65, 70,
    63, 68, 73, 72, 83, -1, 69, 74, 91, 78, 89, 88, 93, -1, -1, 84, 94, -1, -1, -1, -1, 90, 95, -1,
    -1, 98, 100, 99, 101, 108, 96, 102, 97, 114, 107, 106, 105, 104, 103, -1, 113, 112, 111, 110,
    109, -1, 119, -1, 117, 116, 115, -1, -1, -1,
];

fn key_zone_index(key_id: i16) -> usize {
    match key_id {
        // Zone 0: Far Left
        5 | 4 | 3 | 2 | 1 | 0 | 7 | 12 | 11 | 17 | 16 | 22 | 15 | 21 | 9 | 14 => 0,
        // Zone 1: Mid-Left
        8 | 13 | 19 | 25 | 18 | 24 | 29 | 23 | 28 | 33 | 27 | 32 | 37 | 26 | 31 | 36 | 20 | 6 => 1,
        // Zone 2: Mid-Right
        30 | 35 | 40 | 45 | 34 | 39 | 44 | 49 | 55 | 61 | 67 | 72 | 38 | 43 | 48 | 54 | 60 | 66
        | 71 | 110 | 42 | 47 | 53 | 59 | 65 | 70 | 76 | 41 | 46 | 52 | 58 | 64 | 75 | 51 | 69 => 2,
        // Zone 3: Numpad / Navigation
        50 | 56 | 62 | 68 | 73 | 82 | 80 | 78 | 83 | 98 | 104 | 91 | 92 | 88 | 89 | 90 | 74
        | 79 | 81 | 87 | 97 | 103 | 108 | 107 | 84 | 96 | 102 | 106 | 86 | 95 | 101 | 85 | 94
        | 100 | 105 | 93 | 99 | 109 => 3,
        _ => 0,
    }
}

/// One's complement bitwise NOT checksum (~sum(payload)) & 0xFF
pub fn calc_checksum(payload: &[u8; 7]) -> u8 {
    let sum: u32 = payload.iter().map(|&b| b as u32).sum();
    !(sum as u8)
}

pub fn make_9byte_report(payload: [u8; 7]) -> [u8; 9] {
    let cs = calc_checksum(&payload);
    [
        0x00, payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
        cs,
    ]
}

pub fn kb_b_inv(ui_level: u8) -> u8 {
    10u8.saturating_sub(ui_level.min(10))
}

fn scale_channel(c: u8, brightness: u8) -> u8 {
    ((c as f32) * (brightness.min(10) as f32) / 10.0).round() as u8
}

#[derive(Debug, Clone)]
pub struct SyncReport {
    pub results: HashMap<String, Result<(), String>>,
}

impl SyncReport {
    pub fn all_ok(&self) -> bool {
        self.results.values().all(|r| r.is_ok())
    }

    pub fn failed_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .results
            .iter()
            .filter_map(|(k, v)| if v.is_err() { Some(k.clone()) } else { None })
            .collect();
        names.sort();
        names
    }

    pub fn merge(&mut self, other: SyncReport) {
        self.results.extend(other.results);
    }
}

pub struct LightingController {
    pub state: AppState,
    pub state_path: PathBuf,
    pub sysfs_base: PathBuf,
    pub demo: bool,
}

impl LightingController {
    pub fn with_config_path(state_path: PathBuf, demo: bool) -> Self {
        let state = AppState::load(&state_path);
        Self {
            state,
            state_path,
            sysfs_base: PathBuf::from(SYSFS_PLATFORM),
            demo,
        }
    }

    #[cfg(test)]
    pub fn with_paths(state_path: PathBuf, sysfs_base: PathBuf, demo: bool) -> Self {
        let state = AppState::load(&state_path);
        Self {
            state,
            state_path,
            sysfs_base,
            demo,
        }
    }

    pub fn save_state(&self) {
        if !self.demo {
            let _ = self.state.save(&self.state_path);
        }
    }

    fn open_hid(vid: u16, pid: u16, iface: i32, usage_page: u16) -> Result<HidDevice, String> {
        let api = HidApi::new().map_err(|e| format!("HID init failed: {}", e))?;
        let mut matched = Vec::new();
        for dev in api.device_list() {
            if dev.vendor_id() == vid
                && dev.product_id() == pid
                && (dev.interface_number() == iface || dev.usage_page() == usage_page)
            {
                matched.push(dev.path().to_owned());
            }
        }
        for path in matched {
            if let Ok(handle) = api.open_path(&path) {
                return Ok(handle);
            }
        }
        Err(format!(
            "Failed to open USB HID {:04x}:{:04x} (iface {}, check udev rules)",
            vid, pid, iface
        ))
    }

    fn send_feature(dev: &HidDevice, report: [u8; 9]) -> Result<(), String> {
        dev.send_feature_report(&report)
            .map_err(|e| format!("HID feature report failed: {}", e))
    }

    fn write_hid(dev: &HidDevice, data: &[u8]) -> Result<(), String> {
        let n = dev
            .write(data)
            .map_err(|e| format!("HID write failed: {}", e))?;
        if n != data.len() {
            return Err(format!("Short HID write: {}/{}", n, data.len()));
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // EC Rear Lightbar (7 Zones) & Base Logo (1 Zone)
    // ------------------------------------------------------------------

    fn lightbar_path(&self) -> PathBuf {
        self.sysfs_base.join("lightbar")
    }

    fn lightbar_mode_path(&self) -> PathBuf {
        self.sysfs_base.join("lightbar_mode")
    }

    fn base_logo_path(&self) -> PathBuf {
        self.sysfs_base.join("base_logo")
    }

    fn write_ec_sysfs(path: &Path, payload: &str, name: &str) -> Result<(), String> {
        if !path.exists() {
            return Err(format!(
                "{} unavailable: predator_lighting kernel module not loaded (run: sudo bash scripts/install-module.sh)",
                name
            ));
        }
        fs::write(path, format!("{}\n", payload)).map_err(|e| {
            format!(
                "Failed writing {} ({}): {} (run: sudo bash scripts/install-module.sh)",
                name,
                path.display(),
                e
            )
        })
    }

    // ------------------------------------------------------------------
    // EC sysfs read-back (used to capture live colours for `--save`)
    // The kernel module exposes readable `lightbar`, `lightbar_mode` and
    // `base_logo` attributes, so we can snapshot the actual EC colours
    // instead of relying only on the last-persisted values.
    // ------------------------------------------------------------------

    /// Read live Rear Lightbar colours from sysfs.
    /// Sysfs show format: `<brightness> <rrggbb> x7`
    fn read_lightbar_sysfs(&self) -> Option<([Rgb; 7], u8)> {
        let txt = fs::read_to_string(self.lightbar_path()).ok()?;
        let parts: Vec<&str> = txt.split_whitespace().collect();
        let start = if parts.len() >= 8 { 1 } else if parts.len() == 7 { 0 } else { return None };
        if parts.len() < start + 7 {
            return None;
        }
        let mut zones = [[0u8; 3]; 7];
        for i in 0..7 {
            zones[i] = parse_color(parts[start + i]).ok()?;
        }
        let brightness = if start == 1 {
            parts[0].parse::<u8>().ok().unwrap_or(10).min(10)
        } else {
            self.state.device_brightness("lightbar")
        };
        Some((zones, brightness))
    }

    /// Read live Rear Lightbar mode/speed/brightness from sysfs.
    /// Sysfs show format: `<mode_id> <speed> <brightness>`
    fn read_lightbar_mode_sysfs(&self) -> Option<(u8, u8, u8)> {
        let txt = fs::read_to_string(self.lightbar_mode_path()).ok()?;
        let parts: Vec<&str> = txt.split_whitespace().collect();
        if parts.len() < 3 {
            return None;
        }
        let mode = parts[0].parse::<u8>().ok()?;
        let speed = parts[1].parse::<u8>().ok()?;
        let brightness = parts[2].parse::<u8>().ok()?.min(10);
        Some((mode, speed, brightness))
    }

    /// Read live Base Logo colour from sysfs.
    /// Sysfs show format: `<brightness> <rrggbb>`
    fn read_base_logo_sysfs(&self) -> Option<(Rgb, u8)> {
        let txt = fs::read_to_string(self.base_logo_path()).ok()?;
        let parts: Vec<&str> = txt.split_whitespace().collect();
        if parts.len() < 2 {
            return None;
        }
        let start = if parts.len() >= 2 { 1 } else { 0 };
        if parts.len() < start + 1 {
            return None;
        }
        let rgb = parse_color(parts[start]).ok()?;
        let brightness = if start == 1 {
            parts[0].parse::<u8>().ok().unwrap_or(10).min(10)
        } else {
            self.state.device_brightness("base_logo")
        };
        Some((rgb, brightness))
    }

    /// Map a EC lightbar mode id back to its name.
    fn ec_lightbar_mode_name(mode_id: u8) -> &'static str {
        EC_LIGHTBAR_MODES
            .iter()
            .find(|(_, v)| *v == mode_id)
            .map(|(k, _)| *k)
            .unwrap_or("static")
    }

    /// Snapshot the current lighting/colour state into an `AppState` so that
    /// `predator-sense --save` persists every colour needed to restore the
    /// chassis lighting on boot.
    ///
    /// EC lightbar & base logo are read back live from sysfs (readable
    /// attributes). HID devices (keyboard, cover logo, MagKey) are write-only,
    /// so their last-persisted colours are used. Modes, speeds and brightness
    /// come from the persisted state.
    pub fn capture_lighting_state(&self) -> AppState {
        // HID devices are write-only: use the last-persisted colours.
        // EC lightbar & base logo: prefer live read-back from sysfs, falling
        // back to the persisted values when the module is not loaded.
        let mut lightbar_zones = self.state.lightbar_zones;
        let mut lightbar_brightness = self.state.lightbar_brightness;
        let mut lightbar_mode = self.state.lightbar_mode.clone();

        if let Some((zones, brightness)) = self.read_lightbar_sysfs() {
            lightbar_zones = zones;
            lightbar_brightness = Some(brightness);
        }
        if let Some((mode_id, _speed, brightness)) = self.read_lightbar_mode_sysfs() {
            lightbar_mode = Self::ec_lightbar_mode_name(mode_id).to_string();
            lightbar_brightness = Some(brightness);
        }

        let (base_logo_rgb, base_logo_brightness) =
            if let Some((rgb, brightness)) = self.read_base_logo_sysfs() {
                (rgb, Some(brightness))
            } else {
                (self.state.base_logo_rgb, self.state.base_logo_brightness)
            };

        AppState {
            brightness: self.state.brightness,
            keyboard_brightness: self.state.keyboard_brightness,
            lightbar_brightness,
            cover_logo_brightness: self.state.cover_logo_brightness,
            base_logo_brightness,
            kb_rgb: self.state.kb_rgb,
            kb_zones: self.state.kb_zones,
            mag_rgb: self.state.mag_rgb,
            mag_wasd: self.state.mag_wasd,
            cover_logo_zones: self.state.cover_logo_zones,
            lightbar_zones,
            base_logo_rgb,
            anim_speed: self.state.anim_speed,
            kb_mode: self.state.kb_mode.clone(),
            lightbar_mode,
            cover_logo_mode: self.state.cover_logo_mode.clone(),
            thermal_profile: None,
            fan_speed: None,
            toggles: BTreeMap::new(),
        }
    }

    fn write_lightbar_7zones_hw(&self, zones: [Rgb; 7], active_b: u8) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let hexes: Vec<String> = zones
            .iter()
            .map(|c| format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
            .collect();
        let payload = format!("{} {}", active_b.min(10), hexes.join(" "));
        Self::write_ec_sysfs(&self.lightbar_path(), &payload, "Rear Lightbar")
    }

    pub fn set_lightbar_7zones(
        &mut self,
        zones: [Rgb; 7],
        brightness: Option<u8>,
    ) -> Result<(), String> {
        self.state.lightbar_zones = zones;
        self.state.lightbar_mode = "static".to_string();
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.lightbar_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("lightbar")
        };
        self.save_state();
        self.write_lightbar_7zones_hw(zones, active_b)
    }

    pub fn set_lightbar_uniform(&mut self, rgb: Rgb, brightness: Option<u8>) -> Result<(), String> {
        self.set_lightbar_7zones([rgb; 7], brightness)
    }

    fn write_lightbar_mode_hw(&self, mode: &str, speed: u8, active_b: u8) -> Result<(), String> {
        let mode_lower = mode.to_lowercase();
        let mode_id = EC_LIGHTBAR_MODES
            .iter()
            .find(|(k, _)| *k == mode_lower)
            .map(|(_, v)| *v)
            .ok_or_else(|| format!("Unknown lightbar mode '{}'", mode))?;
        if self.demo {
            return Ok(());
        }
        let payload = format!("{} {} {}", mode_id, speed.clamp(1, 9), active_b.min(10));
        Self::write_ec_sysfs(&self.lightbar_mode_path(), &payload, "Rear Lightbar mode")
    }

    pub fn set_lightbar_mode(
        &mut self,
        mode: &str,
        speed: u8,
        brightness: Option<u8>,
    ) -> Result<(), String> {
        let mode_lower = mode.to_lowercase();
        if !EC_LIGHTBAR_MODES.iter().any(|(k, _)| *k == mode_lower) {
            return Err(format!("Unknown lightbar mode '{}'", mode));
        }
        self.state.lightbar_mode = mode_lower.clone();
        self.state.anim_speed = speed.clamp(1, 9);
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.lightbar_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("lightbar")
        };
        self.save_state();
        self.write_lightbar_mode_hw(&mode_lower, self.state.anim_speed, active_b)
    }

    fn write_base_logo_hw(&self, rgb: Rgb, active_b: u8) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let payload = format!(
            "{} {:02x}{:02x}{:02x}",
            active_b.min(10),
            rgb[0],
            rgb[1],
            rgb[2]
        );
        Self::write_ec_sysfs(&self.base_logo_path(), &payload, "Base Logo")
    }

    pub fn set_base_logo(&mut self, rgb: Rgb, brightness: Option<u8>) -> Result<(), String> {
        self.state.base_logo_rgb = rgb;
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.base_logo_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("base_logo")
        };
        self.save_state();
        self.write_base_logo_hw(rgb, active_b)
    }

    // ------------------------------------------------------------------
    // Darfon Cover Logo (3 Zones) (0x0D62:0xBA51)
    // ------------------------------------------------------------------

    fn write_cover_logo_3zones_hw(&self, zones: [Rgb; 3], active_b: u8) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let dev = Self::open_hid(DARFON_VID, DARFON_PID, DARFON_INTERFACE, DARFON_USAGE_PAGE)?;
        let mut init_pkt = [0u8; 65];
        init_pkt[1] = 0x41;
        init_pkt[2] = 0x01;
        Self::write_hid(&dev, &init_pkt)?;
        thread::sleep(Duration::from_millis(10));

        let b_byte = (active_b.min(10)) * 10;
        Self::send_feature(
            &dev,
            make_9byte_report([0x08, 0x01, 0x01, 0x05, b_byte, 0x01, 0x00]),
        )?;
        thread::sleep(Duration::from_millis(50));

        for (idx, rgb) in zones.iter().enumerate() {
            Self::send_feature(
                &dev,
                make_9byte_report([0x14, 0x01, (idx + 1) as u8, rgb[0], rgb[1], rgb[2], 0x03]),
            )?;
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    pub fn set_cover_logo_3zones(
        &mut self,
        zones: [Rgb; 3],
        brightness: Option<u8>,
    ) -> Result<(), String> {
        self.state.cover_logo_zones = zones;
        self.state.cover_logo_mode = "static".to_string();
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.cover_logo_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("cover_logo")
        };
        self.save_state();
        self.write_cover_logo_3zones_hw(zones, active_b)
    }

    pub fn set_cover_logo_uniform(
        &mut self,
        rgb: Rgb,
        brightness: Option<u8>,
    ) -> Result<(), String> {
        self.set_cover_logo_3zones([rgb; 3], brightness)
    }

    fn write_cover_logo_mode_hw(&self, mode: &str, speed: u8, active_b: u8) -> Result<(), String> {
        let mode_lower = mode.to_lowercase();
        let mode_id = DARFON_MODES
            .iter()
            .find(|(k, _)| *k == mode_lower)
            .map(|(_, v)| *v)
            .ok_or_else(|| format!("Unknown cover logo mode '{}'", mode))?;
        if self.demo {
            return Ok(());
        }
        let dev = Self::open_hid(DARFON_VID, DARFON_PID, DARFON_INTERFACE, DARFON_USAGE_PAGE)?;
        let mut init_pkt = [0u8; 65];
        init_pkt[1] = 0x41;
        init_pkt[2] = 0x01;
        Self::write_hid(&dev, &init_pkt)?;
        thread::sleep(Duration::from_millis(10));

        let b_byte = (active_b.min(10)) * 10;
        let sp = speed.clamp(1, 9);
        Self::send_feature(
            &dev,
            make_9byte_report([0x08, 0x00, 0x02, 0x05, sp, b_byte, 0x01]),
        )?;
        thread::sleep(Duration::from_millis(20));
        Self::send_feature(
            &dev,
            make_9byte_report([0x14, 0x00, 0x05, mode_id, sp, b_byte, 0x00]),
        )?;
        Ok(())
    }

    pub fn set_cover_logo_mode(
        &mut self,
        mode: &str,
        speed: u8,
        brightness: Option<u8>,
    ) -> Result<(), String> {
        let mode_lower = mode.to_lowercase();
        if !DARFON_MODES.iter().any(|(k, _)| *k == mode_lower) {
            return Err(format!("Unknown cover logo mode '{}'", mode));
        }
        self.state.cover_logo_mode = mode_lower.clone();
        self.state.anim_speed = speed.clamp(1, 9);
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.cover_logo_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("cover_logo")
        };
        self.save_state();
        self.write_cover_logo_mode_hw(&mode_lower, self.state.anim_speed, active_b)
    }

    // ------------------------------------------------------------------
    // Sunrex Keyboard & MagKey 3.0 (0x05AF:0x666A, Interface 3)
    // ------------------------------------------------------------------

    fn stream_matrix(
        dev: &HidDevice,
        buf: &[u8; 504],
        is_mag: bool,
        active_b: u8,
    ) -> Result<(), String> {
        let pre_opcode = if is_mag { 0x13 } else { 0x12 };
        Self::send_feature(
            dev,
            make_9byte_report([pre_opcode, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00]),
        )?;

        for chunk_idx in 0..8 {
            let mut pkt = [0u8; 65];
            let start = chunk_idx * 64;
            let end = (start + 64).min(504);
            pkt[1..1 + (end - start)].copy_from_slice(&buf[start..end]);
            Self::write_hid(dev, &pkt)?;
            thread::sleep(Duration::from_millis(2));
        }

        Self::send_feature(
            dev,
            make_9byte_report([0x08, 0x02, 0x33, 0x05, active_b.min(10), 0x08, 0x01]),
        )?;
        Ok(())
    }

    fn write_keyboard_static_hw(&self, rgb: Rgb, active_b: u8) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        if active_b == 0 {
            return self.write_keyboard_mode_hw("off", self.state.anim_speed, 0);
        }
        let dev = Self::open_hid(
            KEYBOARD_VID,
            KEYBOARD_PID,
            KEYBOARD_INTERFACE,
            KEYBOARD_USAGE_PAGE,
        )?;
        let b_inv = kb_b_inv(active_b);
        Self::send_feature(
            &dev,
            make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0x14, 0x00, 0x00, rgb[0], rgb[1], rgb[2], 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0x08, 0x02, 0x01, b_inv, 0x05, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Ok(())
    }

    pub fn set_keyboard_static(&mut self, rgb: Rgb, brightness: Option<u8>) -> Result<(), String> {
        self.state.kb_zones = None;
        self.state.kb_rgb = rgb;
        self.state.kb_mode = "static".to_string();
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.keyboard_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("keyboard")
        };
        self.save_state();
        self.write_keyboard_static_hw(rgb, active_b)
    }

    fn write_keyboard_zones_hw(&self, zones: [Rgb; 4], active_b: u8) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let dev = Self::open_hid(
            KEYBOARD_VID,
            KEYBOARD_PID,
            KEYBOARD_INTERFACE,
            KEYBOARD_USAGE_PAGE,
        )?;
        let mut buf = [0u8; 504];
        for (slot, &key_id) in MATRIX_INDICES_666A.iter().enumerate() {
            if key_id >= 0 && slot * 4 + 3 < 504 {
                let rgb = zones[key_zone_index(key_id)];
                buf[slot * 4] = 0x00;
                buf[slot * 4 + 1] = scale_channel(rgb[0], active_b);
                buf[slot * 4 + 2] = scale_channel(rgb[1], active_b);
                buf[slot * 4 + 3] = scale_channel(rgb[2], active_b);
            }
        }
        Self::stream_matrix(&dev, &buf, false, active_b)
    }

    pub fn set_keyboard_zones(
        &mut self,
        zones: [Rgb; 4],
        brightness: Option<u8>,
    ) -> Result<(), String> {
        self.state.kb_zones = Some(zones);
        self.state.kb_mode = "static".to_string();
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.keyboard_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("keyboard")
        };
        self.save_state();
        self.write_keyboard_zones_hw(zones, active_b)
    }

    fn write_keyboard_mode_hw(&self, mode: &str, speed: u8, active_b: u8) -> Result<(), String> {
        let mode_lower = mode.to_lowercase();
        let mode_id = if active_b == 0 {
            0x00
        } else {
            KEYBOARD_MODES
                .iter()
                .find(|(k, _)| *k == mode_lower)
                .map(|(_, v)| *v)
                .ok_or_else(|| format!("Unknown keyboard mode '{}'", mode))?
        };
        if self.demo {
            return Ok(());
        }
        let dev = Self::open_hid(
            KEYBOARD_VID,
            KEYBOARD_PID,
            KEYBOARD_INTERFACE,
            KEYBOARD_USAGE_PAGE,
        )?;
        let b_inv = kb_b_inv(active_b);
        Self::send_feature(
            &dev,
            make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([
                0x08,
                0x02,
                mode_id,
                b_inv,
                speed.clamp(1, 9),
                0x01,
                0x00,
            ]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Ok(())
    }

    pub fn set_keyboard_mode(
        &mut self,
        mode: &str,
        speed: u8,
        brightness: Option<u8>,
    ) -> Result<(), String> {
        let mode_lower = mode.to_lowercase();
        if !KEYBOARD_MODES.iter().any(|(k, _)| *k == mode_lower) {
            return Err(format!("Unknown keyboard mode '{}'", mode));
        }
        self.state.kb_mode = mode_lower.clone();
        self.state.anim_speed = speed.clamp(1, 9);
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.keyboard_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("keyboard")
        };
        self.save_state();
        self.write_keyboard_mode_hw(&mode_lower, self.state.anim_speed, active_b)
    }

    fn write_magkey_cluster_hw(&self, rgb: Rgb, active_b: u8) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let dev = Self::open_hid(
            KEYBOARD_VID,
            KEYBOARD_PID,
            KEYBOARD_INTERFACE,
            KEYBOARD_USAGE_PAGE,
        )?;
        let b_inv = kb_b_inv(active_b);
        let (mode_id, r, g, b) = if active_b == 0 {
            (0x00, 0, 0, 0)
        } else {
            (0x41, rgb[0], rgb[1], rgb[2])
        };
        Self::send_feature(
            &dev,
            make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0x14, 0x00, 0x00, r, g, b, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0x08, 0x02, mode_id, b_inv, 0x05, 0x00, 0x00]),
        )?;
        Self::send_feature(
            &dev,
            make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        )?;
        Ok(())
    }

    pub fn set_magkey_cluster(&mut self, rgb: Rgb, brightness: Option<u8>) -> Result<(), String> {
        self.state.mag_rgb = rgb;
        self.state.mag_wasd = None;
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.keyboard_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("keyboard")
        };
        self.save_state();
        self.write_magkey_cluster_hw(rgb, active_b)
    }

    fn write_magkey_individual_hw(&self, wasd: [Rgb; 4], active_b: u8) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let dev = Self::open_hid(
            KEYBOARD_VID,
            KEYBOARD_PID,
            KEYBOARD_INTERFACE,
            KEYBOARD_USAGE_PAGE,
        )?;
        // W=slot 12, A=slot 19, S=slot 25, D=slot 38
        let slots = [12usize, 19, 25, 38];
        let mut buf = [0u8; 504];
        for (idx, &slot) in slots.iter().enumerate() {
            let rgb = wasd[idx];
            buf[slot * 4] = 0x00;
            buf[slot * 4 + 1] = scale_channel(rgb[0], active_b);
            buf[slot * 4 + 2] = scale_channel(rgb[1], active_b);
            buf[slot * 4 + 3] = scale_channel(rgb[2], active_b);
        }
        Self::stream_matrix(&dev, &buf, true, active_b)
    }

    pub fn set_magkey_individual(
        &mut self,
        wasd: [Rgb; 4],
        brightness: Option<u8>,
    ) -> Result<(), String> {
        self.state.mag_rgb = wasd[0];
        self.state.mag_wasd = Some(wasd);
        let active_b = if let Some(b) = brightness {
            let b = b.min(10);
            self.state.keyboard_brightness = Some(b);
            b
        } else {
            self.state.device_brightness("keyboard")
        };
        self.save_state();
        self.write_magkey_individual_hw(wasd, active_b)
    }

    // ------------------------------------------------------------------
    // Unified Operations (All Zones, Brightness, Restore)
    // ------------------------------------------------------------------

    pub fn set_all(&mut self, rgb: Rgb, brightness: Option<u8>) -> SyncReport {
        if let Some(b) = brightness {
            self.state.set_master_brightness(b);
        }
        let mut results = HashMap::new();
        results.insert("magkey".into(), self.set_magkey_cluster(rgb, brightness));
        results.insert("keyboard".into(), self.set_keyboard_static(rgb, brightness));
        results.insert(
            "lightbar".into(),
            self.set_lightbar_uniform(rgb, brightness),
        );
        results.insert("base_logo".into(), self.set_base_logo(rgb, brightness));
        results.insert(
            "cover_logo".into(),
            self.set_cover_logo_uniform(rgb, brightness),
        );
        SyncReport { results }
    }

    pub fn apply_brightness(&mut self, val: u8) -> SyncReport {
        let v = val.min(10);
        self.state.set_master_brightness(v);
        self.save_state();
        self.restore_saved()
    }

    pub fn set_anim_speed(&mut self, speed: u8) -> SyncReport {
        let sp = speed.clamp(1, 9);
        self.state.anim_speed = sp;
        self.save_state();

        let mut results = HashMap::new();
        if self.state.lightbar_mode != "static" {
            let b = self.state.device_brightness("lightbar");
            results.insert(
                "lightbar".into(),
                self.write_lightbar_mode_hw(&self.state.lightbar_mode, sp, b),
            );
        }
        if self.state.cover_logo_mode != "static" {
            let b = self.state.device_brightness("cover_logo");
            results.insert(
                "cover_logo".into(),
                self.write_cover_logo_mode_hw(&self.state.cover_logo_mode, sp, b),
            );
        }
        if self.state.kb_mode != "static" && self.state.kb_mode != "off" {
            let b = self.state.device_brightness("keyboard");
            results.insert(
                "keyboard".into(),
                self.write_keyboard_mode_hw(&self.state.kb_mode, sp, b),
            );
        }
        SyncReport { results }
    }

    pub fn restore_saved(&self) -> SyncReport {
        let mut results = HashMap::new();
        let lb_b = self.state.device_brightness("lightbar");
        let base_b = self.state.device_brightness("base_logo");
        let cover_b = self.state.device_brightness("cover_logo");
        let kb_b = self.state.device_brightness("keyboard");
        let sp = self.state.anim_speed.clamp(1, 9);

        let lb_res = if self.state.lightbar_mode == "static" {
            self.write_lightbar_7zones_hw(self.state.lightbar_zones, lb_b)
        } else {
            self.write_lightbar_mode_hw(&self.state.lightbar_mode, sp, lb_b)
        };
        results.insert("lightbar".into(), lb_res);

        results.insert(
            "base_logo".into(),
            self.write_base_logo_hw(self.state.base_logo_rgb, base_b),
        );

        let cover_res = if self.state.cover_logo_mode == "static" {
            self.write_cover_logo_3zones_hw(self.state.cover_logo_zones, cover_b)
        } else {
            self.write_cover_logo_mode_hw(&self.state.cover_logo_mode, sp, cover_b)
        };
        results.insert("cover_logo".into(), cover_res);

        let kb_res = if self.state.kb_mode == "static" {
            if let Some(z) = self.state.kb_zones {
                self.write_keyboard_zones_hw(z, kb_b)
            } else {
                self.write_keyboard_static_hw(self.state.kb_rgb, kb_b)
            }
        } else {
            self.write_keyboard_mode_hw(&self.state.kb_mode, sp, kb_b)
        };
        results.insert("keyboard".into(), kb_res);

        if self.state.kb_mode != "off" {
            let mag_res = if let Some(wasd) = self.state.mag_wasd {
                self.write_magkey_individual_hw(wasd, kb_b)
            } else {
                self.write_magkey_cluster_hw(self.state.mag_rgb, kb_b)
            };
            results.insert("magkey".into(), mag_res);
        }

        SyncReport { results }
    }

    pub fn check_hid_devices() -> (bool, bool) {
        if let Ok(api) = HidApi::new() {
            let mut kb = false;
            let mut cover = false;
            for dev in api.device_list() {
                if dev.vendor_id() == KEYBOARD_VID && dev.product_id() == KEYBOARD_PID {
                    kb = true;
                }
                if dev.vendor_id() == DARFON_VID && dev.product_id() == DARFON_PID {
                    cover = true;
                }
            }
            (kb, cover)
        } else {
            (false, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ones_complement_checksum() {
        assert_eq!(calc_checksum(&[0xB1, 0, 0, 0, 0, 0, 0]), 0x4E);
        assert_eq!(calc_checksum(&[0x08, 0x02, 0, 0, 0, 0, 0]), 0xF5);
        assert_eq!(
            calc_checksum(&[0x08, 0x01, 0x01, 0x05, 100, 0x01, 0x00]),
            0x8B
        );
    }

    #[test]
    fn test_ec_sysfs_write_lightbar_and_base_logo() {
        let dir = std::env::temp_dir().join("predator_rust_test_ec");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lightbar"), "").unwrap();
        fs::write(dir.join("base_logo"), "").unwrap();
        let state_path = dir.join("settings.json");

        let mut ctl = LightingController::with_paths(state_path, dir.clone(), false);
        ctl.set_lightbar_uniform([0xFF, 0x00, 0x80], Some(7))
            .unwrap();
        ctl.set_base_logo([0x00, 0xAE, 0xC7], Some(5)).unwrap();

        let lb = fs::read_to_string(dir.join("lightbar")).unwrap();
        assert_eq!(
            lb.trim(),
            "7 ff0080 ff0080 ff0080 ff0080 ff0080 ff0080 ff0080"
        );
        let bl = fs::read_to_string(dir.join("base_logo")).unwrap();
        assert_eq!(bl.trim(), "5 00aec7");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_restore_saved_respects_mode_and_per_device_brightness_without_saving() {
        let dir = std::env::temp_dir().join("predator_rust_test_restore_ec");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lightbar"), "").unwrap();
        fs::write(dir.join("lightbar_mode"), "").unwrap();
        fs::write(dir.join("base_logo"), "").unwrap();

        let state_path = dir.join("settings.json");
        let state = AppState {
            brightness: 10,
            lightbar_brightness: Some(4),
            base_logo_brightness: Some(6),
            lightbar_mode: "breathing".to_string(),
            anim_speed: 8,
            base_logo_rgb: [0x11, 0x22, 0x33],
            ..Default::default()
        };
        state.save(&state_path).unwrap();
        let before_json = fs::read_to_string(&state_path).unwrap();

        let ctl = LightingController::with_paths(state_path.clone(), dir.clone(), false);
        let rep = ctl.restore_saved();

        assert!(rep.results.get("lightbar").unwrap().is_ok());
        assert!(rep.results.get("base_logo").unwrap().is_ok());
        assert_eq!(
            fs::read_to_string(dir.join("lightbar_mode"))
                .unwrap()
                .trim(),
            "1 8 4"
        );
        assert_eq!(
            fs::read_to_string(dir.join("base_logo")).unwrap().trim(),
            "6 112233"
        );
        assert_eq!(fs::read_to_string(&state_path).unwrap(), before_json);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_read_ec_sysfs_lightbar_and_base_logo() {
        let dir = std::env::temp_dir().join("predator_rust_test_ec_read");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("lightbar"),
            "7 ff0080 00aec7 ff0000 00ff00 0000ff ff00ff 00ffff\n",
        )
        .unwrap();
        fs::write(dir.join("lightbar_mode"), "1 5 7\n").unwrap();
        fs::write(dir.join("base_logo"), "5 00aec7\n").unwrap();
        let state_path = dir.join("settings.json");

        let ctl = LightingController::with_paths(state_path, dir.clone(), false);

        let (zones, brightness) = ctl.read_lightbar_sysfs().unwrap();
        assert_eq!(brightness, 7);
        assert_eq!(zones[0], [0xff, 0x00, 0x80]);
        assert_eq!(zones[1], [0x00, 0xae, 0xc7]);
        assert_eq!(zones[6], [0x00, 0xff, 0xff]);

        let (mode_id, speed, mode_brightness) = ctl.read_lightbar_mode_sysfs().unwrap();
        assert_eq!(mode_id, 1);
        assert_eq!(speed, 5);
        assert_eq!(mode_brightness, 7);
        assert_eq!(LightingController::ec_lightbar_mode_name(mode_id), "breathing");

        let (rgb, bl_brightness) = ctl.read_base_logo_sysfs().unwrap();
        assert_eq!(rgb, [0x00, 0xae, 0xc7]);
        assert_eq!(bl_brightness, 5);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_capture_lighting_state_reads_live_ec_colours() {
        let dir = std::env::temp_dir().join("predator_rust_test_capture");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lightbar"), "3 ff0000 00ff00 0000ff ffffff 000000 ff00ff 00ffff\n").unwrap();
        fs::write(dir.join("base_logo"), "6 00aec7\n").unwrap();
        let state_path = dir.join("settings.json");

        // Persisted state carries the HID colours (write-only in hardware).
        let state = AppState {
            kb_rgb: [0x11, 0x22, 0x33],
            kb_zones: Some([[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]]),
            mag_rgb: [0x44, 0x55, 0x66],
            mag_wasd: Some([[1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 1]]),
            cover_logo_zones: [[0xAA, 0, 0], [0, 0xAA, 0], [0, 0, 0xAA]],
            kb_mode: "wave".to_string(),
            lightbar_mode: "static".to_string(),
            cover_logo_mode: "static".to_string(),
            anim_speed: 7,
            brightness: 8,
            ..Default::default()
        };
        state.save(&state_path).unwrap();

        let ctl = LightingController::with_paths(state_path.clone(), dir.clone(), false);
        let cap = ctl.capture_lighting_state();

        // EC colours come from live sysfs read-back, not the persisted defaults.
        assert_eq!(cap.lightbar_zones[0], [0xff, 0x00, 0x00]);
        assert_eq!(cap.lightbar_zones[3], [0xff, 0xff, 0xff]);
        assert_eq!(cap.lightbar_zones[6], [0x00, 0xff, 0xff]);
        assert_eq!(cap.lightbar_brightness, Some(3));
        assert_eq!(cap.base_logo_rgb, [0x00, 0xae, 0xc7]);
        assert_eq!(cap.base_logo_brightness, Some(6));

        // HID colours come from the persisted state.
        assert_eq!(cap.kb_rgb, [0x11, 0x22, 0x33]);
        assert_eq!(cap.kb_zones, Some([[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]]));
        assert_eq!(cap.mag_rgb, [0x44, 0x55, 0x66]);
        assert_eq!(
            cap.mag_wasd,
            Some([[1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 1]])
        );
        assert_eq!(
            cap.cover_logo_zones,
            [[0xAA, 0, 0], [0, 0xAA, 0], [0, 0, 0xAA]]
        );

        // Modes / speed / master brightness carried over.
        assert_eq!(cap.kb_mode, "wave");
        assert_eq!(cap.anim_speed, 7);
        assert_eq!(cap.brightness, 8);

        let _ = fs::remove_dir_all(&dir);
    }
}
