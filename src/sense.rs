use crate::config::AppState;
use crate::lighting::{LightingController, SyncReport, SYSFS_PLATFORM};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const ACER_WMI_BASE: &str = "/sys/devices/platform/acer-wmi";

pub const THERMAL_PROFILES: &[(&str, &str, &str)] = &[
    (
        "eco",
        "low-power",
        "Eco — Max battery life & minimal fan noise",
    ),
    ("quiet", "quiet", "Quiet — Whisper-quiet acoustic profile"),
    (
        "balanced",
        "balanced",
        "Balanced — Everyday performance & thermals",
    ),
    (
        "performance",
        "balanced-performance",
        "Performance — High sustained clocks for gaming",
    ),
    (
        "turbo",
        "performance",
        "Turbo — Maximum CPU/GPU boost & cooling",
    ),
];

pub const SYSTEM_TOGGLES: &[(&str, &str, &str)] = &[
    (
        "battery_limiter",
        "Battery 80% Limit",
        "Caps charge at 80% to extend battery lifespan",
    ),
    (
        "lcd_override",
        "LCD Overdrive",
        "Faster panel pixel response for gaming",
    ),
    (
        "usb_charging",
        "Power-Off USB Charging",
        "Keep USB ports powered while shut down",
    ),
    (
        "backlight_timeout",
        "Keyboard 30s Timeout",
        "Auto-dim keyboard RGB after 30s idle",
    ),
    (
        "boot_animation_sound",
        "Boot Animation & Sound",
        "Play Predator logo animation & chime on boot",
    ),
    (
        "battery_calibration",
        "Battery Calibration",
        "Full discharge/recharge battery gauge calibration",
    ),
];

pub fn normalize_thermal_profile(name: &str) -> Option<&'static str> {
    let lower = name.trim().to_lowercase();
    THERMAL_PROFILES
        .iter()
        .find(|(f, _, _)| *f == lower)
        .or_else(|| THERMAL_PROFILES.iter().find(|(_, s, _)| *s == lower))
        .map(|(f, _, _)| *f)
}

pub fn is_persistent_toggle(key: &str) -> bool {
    key != "battery_calibration" && SYSTEM_TOGGLES.iter().any(|(k, _, _)| *k == key)
}

#[derive(Debug, Clone, Default)]
pub struct Telemetry {
    pub profile: Option<String>,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub sys_temp_c: Option<f32>,
    pub cpu_fan_rpm: Option<u32>,
    pub gpu_fan_rpm: Option<u32>,
    pub fan_speed_pct: Option<(u8, u8)>,
    pub cpu_usage_pct: Option<f32>,
    pub ram_used_gb: Option<f32>,
    pub ram_total_gb: Option<f32>,
    pub ram_pct: Option<f32>,
    pub battery_pct: Option<u8>,
    pub battery_status: Option<String>,
    pub ac_online: Option<bool>,
    pub gpu_name: Option<String>,
    pub gpu_util_pct: Option<f32>,
    pub gpu_vram_used_mb: Option<f32>,
    pub gpu_vram_total_mb: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub toggles: Vec<(String, Option<bool>)>,
}

#[derive(Debug, Clone, Default)]
struct NvidiaGpu {
    name: Option<String>,
    temp_c: Option<f32>,
    util_pct: Option<f32>,
    vram_used_mb: Option<f32>,
    vram_total_mb: Option<f32>,
    power_w: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone)]
pub struct DoctorCheck {
    pub name: String,
    pub status: CheckStatus,
    pub detail: String,
    pub fix: Option<String>,
}

pub struct SenseController {
    pub acer_wmi_base: PathBuf,
    pub lighting_base: PathBuf,
    pub demo: bool,
    prev_cpu_stat: Option<(u64, u64)>,
    // Simulated state for --demo
    demo_profile: String,
    demo_fans: (u8, u8),
    demo_toggles: Vec<(String, bool)>,
}

impl SenseController {
    pub fn new(demo: bool) -> Self {
        Self::with_paths(
            PathBuf::from(ACER_WMI_BASE),
            PathBuf::from(SYSFS_PLATFORM),
            demo,
        )
    }

    pub fn with_paths(acer_wmi_base: PathBuf, lighting_base: PathBuf, demo: bool) -> Self {
        let demo_toggles = SYSTEM_TOGGLES
            .iter()
            .map(|(k, _, _)| {
                (
                    k.to_string(),
                    *k == "battery_limiter" || *k == "lcd_override",
                )
            })
            .collect();
        Self {
            acer_wmi_base,
            lighting_base,
            demo,
            prev_cpu_stat: None,
            demo_profile: "balanced".to_string(),
            demo_fans: (0, 0),
            demo_toggles,
        }
    }

    fn predator_sense_dir(&self) -> PathBuf {
        self.acer_wmi_base.join("predator_sense")
    }

    fn find_profile_file(&self) -> Option<PathBuf> {
        let pp_root = self.acer_wmi_base.join("platform-profile");
        if let Ok(entries) = fs::read_dir(&pp_root) {
            for entry in entries.flatten() {
                let p = entry.path().join("profile");
                if p.exists() {
                    return Some(p);
                }
            }
        }
        let fallback = PathBuf::from("/sys/firmware/acpi/platform_profile");
        if fallback.exists() {
            return Some(fallback);
        }
        None
    }

    fn find_hwmon_dir(&self) -> Option<PathBuf> {
        let hwmon_root = self.acer_wmi_base.join("hwmon");
        if let Ok(entries) = fs::read_dir(&hwmon_root) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name.to_string_lossy().starts_with("hwmon") && entry.path().is_dir() {
                    return Some(entry.path());
                }
            }
        }
        None
    }

    fn read_trimmed(path: &Path) -> Option<String> {
        fs::read_to_string(path).ok().map(|s| s.trim().to_string())
    }

    fn is_writable(path: &Path) -> bool {
        if !path.exists() {
            return false;
        }
        fs::OpenOptions::new().write(true).open(path).is_ok()
    }

    fn write_sysfs(path: &Path, val: &str) -> Result<(), String> {
        if !path.exists() {
            return Err(format!("Interface unavailable: {}", path.display()));
        }
        fs::write(path, format!("{}\n", val)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                format!(
                    "Permission denied writing {} (run: sudo bash scripts/install-module.sh)",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )
            } else {
                format!("Failed writing {}: {}", path.display(), e)
            }
        })
    }

    // ------------------------------------------------------------------
    // Thermal Profile
    // ------------------------------------------------------------------

    pub fn get_thermal_profile(&self) -> Option<String> {
        if self.demo {
            return Some(self.demo_profile.clone());
        }
        let raw = Self::read_trimmed(&self.find_profile_file()?)?;
        if let Some(&(friendly, _, _)) = THERMAL_PROFILES.iter().find(|&&(_, sysfs, _)| raw == sysfs)
        {
            return Some(friendly.to_string());
        }
        if let Some(&(friendly, _, _)) = THERMAL_PROFILES
            .iter()
            .find(|&&(friendly, _, _)| raw == friendly)
        {
            return Some(friendly.to_string());
        }
        Some(raw)
    }

    pub fn set_thermal_profile(&mut self, name: &str) -> Result<String, String> {
        let lower = name.trim().to_lowercase();
        let (friendly, sysfs) = THERMAL_PROFILES
            .iter()
            .find(|(f, s, _)| *f == lower || *s == lower)
            .map(|(f, s, _)| (*f, *s))
            .ok_or_else(|| format!("Unknown thermal profile '{}'", name))?;

        if self.demo {
            self.demo_profile = friendly.to_string();
            return Ok(format!("Profile set to {} (demo)", friendly.to_uppercase()));
        }
        let path = self.find_profile_file().ok_or_else(|| {
            "platform-profile sysfs not found (is linuwu_sense loaded?)".to_string()
        })?;
        Self::write_sysfs(&path, sysfs)?;
        Ok(format!("Thermal profile → {}", friendly.to_uppercase()))
    }

    // ------------------------------------------------------------------
    // Fans
    // ------------------------------------------------------------------

    pub fn get_fan_speed(&self) -> Option<(u8, u8)> {
        if self.demo {
            return Some(self.demo_fans);
        }
        let raw = Self::read_trimmed(&self.predator_sense_dir().join("fan_speed"))?;
        let mut parts = raw.split(',');
        let c = parts.next()?.trim().parse::<u8>().ok()?;
        let g = parts.next()?.trim().parse::<u8>().ok()?;
        Some((c, g))
    }

    pub fn set_fan_speed(&mut self, cpu_pct: u8, gpu_pct: u8) -> Result<String, String> {
        let c = cpu_pct.min(100);
        let g = gpu_pct.min(100);
        if self.demo {
            self.demo_fans = (c, g);
            return Ok(if c == 0 && g == 0 {
                "Fans → Auto (demo)".to_string()
            } else if c == 100 && g == 100 {
                "Fans → Max 100% (demo)".to_string()
            } else {
                format!("Fans → CPU {}% / GPU {}% (demo)", c, g)
            });
        }
        let path = self.predator_sense_dir().join("fan_speed");
        Self::write_sysfs(&path, &format!("{},{}", c, g))?;
        Ok(if c == 0 && g == 0 {
            "Fans → Auto".to_string()
        } else if c == 100 && g == 100 {
            "Fans → Max (100%)".to_string()
        } else {
            format!("Fans → Custom (CPU {}%, GPU {}%)", c, g)
        })
    }

    // ------------------------------------------------------------------
    // Hardware Toggles
    // ------------------------------------------------------------------

    pub fn get_toggle(&self, key: &str) -> Option<bool> {
        if self.demo {
            return self
                .demo_toggles
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| *v);
        }
        let raw = Self::read_trimmed(&self.predator_sense_dir().join(key))?;
        if raw.is_empty() {
            return None;
        }
        match raw.as_str() {
            "1" | "true" | "on" | "enabled" => Some(true),
            "0" | "false" | "off" | "disabled" => Some(false),
            _ => raw.parse::<i32>().ok().map(|v| v != 0),
        }
    }

    pub fn set_toggle(&mut self, key: &str, enabled: bool) -> Result<String, String> {
        let label = SYSTEM_TOGGLES
            .iter()
            .find(|(k, _, _)| *k == key)
            .map(|(_, l, _)| *l)
            .ok_or_else(|| format!("Unknown setting '{}'", key))?;

        if self.demo {
            if let Some(item) = self.demo_toggles.iter_mut().find(|(k, _)| k == key) {
                item.1 = enabled;
            }
            return Ok(format!(
                "{} → {} (demo)",
                label,
                if enabled { "ON" } else { "OFF" }
            ));
        }
        let path = self.predator_sense_dir().join(key);
        Self::write_sysfs(&path, if enabled { "1" } else { "0" })?;
        Ok(format!(
            "{} → {}",
            label,
            if enabled { "ON" } else { "OFF" }
        ))
    }

    /// Restore saved thermal profile, fan speeds, and persistent hardware toggles.
    /// Thermal profile is applied before fan speed because profile transitions on
    /// `acer-wmi` can reset manual fan control back to auto.
    pub fn restore_saved(&mut self, state: &AppState) -> SyncReport {
        let mut results = HashMap::new();
        if let Some(ref prof) = state.thermal_profile {
            results.insert(
                "thermal_profile".into(),
                self.set_thermal_profile(prof).map(|_| ()),
            );
        }
        if let Some((cpu, gpu)) = state.fan_speed {
            results.insert(
                "fan_speed".into(),
                self.set_fan_speed(cpu, gpu).map(|_| ()),
            );
        }
        for (key, enabled) in &state.toggles {
            if !is_persistent_toggle(key) {
                continue;
            }
            results.insert(key.clone(), self.set_toggle(key, *enabled).map(|_| ()));
        }
        SyncReport { results }
    }

    /// Snapshot live thermal profile, fan speeds, and persistent hardware toggles into `state`.
    pub fn capture_into_state(&self, state: &mut AppState) {
        if let Some(prof) = self.get_thermal_profile() {
            state.thermal_profile = Some(
                normalize_thermal_profile(&prof)
                    .map(str::to_string)
                    .unwrap_or(prof),
            );
        }
        if let Some(fans) = self.get_fan_speed() {
            state.fan_speed = Some(fans);
        }
        for &(key, _, _) in SYSTEM_TOGGLES {
            if !is_persistent_toggle(key) {
                continue;
            }
            if let Some(val) = self.get_toggle(key) {
                state.toggles.insert(key.to_string(), val);
            }
        }
    }

    // ------------------------------------------------------------------
    // Live Telemetry
    // ------------------------------------------------------------------

    fn read_cpu_usage(&mut self) -> Option<f32> {
        let content = fs::read_to_string("/proc/stat").ok()?;
        let line = content.lines().next()?;
        let nums: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|s| s.parse::<u64>().ok())
            .collect();
        if nums.len() < 4 {
            return None;
        }
        let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
        let total: u64 = nums.iter().sum();
        let usage = if let Some((prev_idle, prev_total)) = self.prev_cpu_stat {
            let dt = total.saturating_sub(prev_total);
            let di = idle.saturating_sub(prev_idle);
            if dt > 0 {
                Some(((1.0 - (di as f64 / dt as f64)) * 100.0) as f32)
            } else {
                None
            }
        } else {
            None
        };
        self.prev_cpu_stat = Some((idle, total));
        usage
    }

    fn read_ram() -> (Option<f32>, Option<f32>, Option<f32>) {
        let Ok(txt) = fs::read_to_string("/proc/meminfo") else {
            return (None, None, None);
        };
        let mut total_kb: u64 = 0;
        let mut avail_kb: u64 = 0;
        for line in txt.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                total_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                avail_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
            }
        }
        if total_kb == 0 {
            return (None, None, None);
        }
        let used_kb = total_kb.saturating_sub(avail_kb);
        let total_gb = (total_kb as f32) / (1024.0 * 1024.0);
        let used_gb = (used_kb as f32) / (1024.0 * 1024.0);
        let pct = (used_kb as f32 / total_kb as f32) * 100.0;
        (Some(used_gb), Some(total_gb), Some(pct))
    }

    fn read_battery() -> (Option<u8>, Option<String>, Option<bool>) {
        let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
            return (None, None, None);
        };
        let mut bat_pct = None;
        let mut bat_status = None;
        let mut ac_online = None;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_uppercase();
            if name.starts_with("BAT") && bat_pct.is_none() {
                bat_pct = Self::read_trimmed(&entry.path().join("capacity"))
                    .and_then(|s| s.parse::<u8>().ok());
                bat_status = Self::read_trimmed(&entry.path().join("status"));
            } else if (name.starts_with("AC") || name.starts_with("ADP")) && ac_online.is_none() {
                ac_online = Self::read_trimmed(&entry.path().join("online")).map(|s| s == "1");
            }
        }
        (bat_pct, bat_status, ac_online)
    }

    fn read_nvidia() -> NvidiaGpu {
        let Ok(out) = Command::new("nvidia-smi")
            .args([
                "--query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total,power.draw",
                "--format=csv,noheader,nounits",
            ])
            .output()
        else {
            return NvidiaGpu::default();
        };
        if !out.status.success() {
            return NvidiaGpu::default();
        }
        let s = String::from_utf8_lossy(&out.stdout);
        let Some(line) = s.lines().next() else {
            return NvidiaGpu::default();
        };
        let parts: Vec<&str> = line.split(',').map(|p| p.trim()).collect();
        if parts.len() < 6 {
            return NvidiaGpu::default();
        }
        NvidiaGpu {
            name: Some(parts[0].to_string()),
            temp_c: parts[1].parse::<f32>().ok(),
            util_pct: parts[2].parse::<f32>().ok(),
            vram_used_mb: parts[3].parse::<f32>().ok(),
            vram_total_mb: parts[4].parse::<f32>().ok(),
            power_w: parts[5].parse::<f32>().ok(),
        }
    }

    pub fn get_telemetry(&mut self, include_gpu: bool) -> Telemetry {
        if self.demo {
            let (cf, gf) = self.demo_fans;
            let cpu_rpm = if cf == 0 {
                2450
            } else {
                1800 + (cf as u32) * 40
            };
            let gpu_rpm = if gf == 0 {
                2410
            } else {
                1800 + (gf as u32) * 40
            };
            return Telemetry {
                profile: Some(self.demo_profile.clone()),
                cpu_temp_c: Some(58.0),
                gpu_temp_c: Some(49.0),
                sys_temp_c: Some(52.0),
                cpu_fan_rpm: Some(cpu_rpm),
                gpu_fan_rpm: Some(gpu_rpm),
                fan_speed_pct: Some(self.demo_fans),
                cpu_usage_pct: Some(24.5),
                ram_used_gb: Some(11.4),
                ram_total_gb: Some(32.0),
                ram_pct: Some(35.6),
                battery_pct: Some(80),
                battery_status: Some("Not charging".to_string()),
                ac_online: Some(true),
                gpu_name: Some("NVIDIA GeForce RTX 4070 Laptop GPU".to_string()),
                gpu_util_pct: Some(18.0),
                gpu_vram_used_mb: Some(2410.0),
                gpu_vram_total_mb: Some(8188.0),
                gpu_power_w: Some(14.2),
                toggles: self
                    .demo_toggles
                    .iter()
                    .map(|(k, v)| (k.clone(), Some(*v)))
                    .collect(),
            };
        }

        let hwmon = self.find_hwmon_dir();
        let read_temp = |f: &str| -> Option<f32> {
            let dir = hwmon.as_ref()?;
            let raw = Self::read_trimmed(&dir.join(f))?;
            raw.parse::<i32>().ok().map(|v| v as f32 / 1000.0)
        };
        let read_rpm = |f: &str| -> Option<u32> {
            let dir = hwmon.as_ref()?;
            Self::read_trimmed(&dir.join(f))?.parse::<u32>().ok()
        };

        let (ram_used, ram_total, ram_pct) = Self::read_ram();
        let (bat_pct, bat_status, ac_online) = Self::read_battery();
        let mut tel = Telemetry {
            profile: self.get_thermal_profile(),
            cpu_temp_c: read_temp("temp1_input"),
            gpu_temp_c: read_temp("temp2_input"),
            sys_temp_c: read_temp("temp3_input"),
            cpu_fan_rpm: read_rpm("fan1_input"),
            gpu_fan_rpm: read_rpm("fan2_input"),
            fan_speed_pct: self.get_fan_speed(),
            cpu_usage_pct: self.read_cpu_usage(),
            ram_used_gb: ram_used,
            ram_total_gb: ram_total,
            ram_pct,
            battery_pct: bat_pct,
            battery_status: bat_status,
            ac_online,
            toggles: SYSTEM_TOGGLES
                .iter()
                .map(|(k, _, _)| (k.to_string(), self.get_toggle(k)))
                .collect(),
            ..Default::default()
        };

        if include_gpu {
            let gpu = Self::read_nvidia();
            tel.gpu_name = gpu.name;
            if tel.gpu_temp_c.is_none() {
                tel.gpu_temp_c = gpu.temp_c;
            }
            tel.gpu_util_pct = gpu.util_pct;
            tel.gpu_vram_used_mb = gpu.vram_used_mb;
            tel.gpu_vram_total_mb = gpu.vram_total_mb;
            tel.gpu_power_w = gpu.power_w;
        }
        tel
    }

    // ------------------------------------------------------------------
    // Built-in Doctor Diagnostics (Arch-Sense style)
    // ------------------------------------------------------------------

    pub fn run_doctor(&self) -> Vec<DoctorCheck> {
        let mut checks = Vec::new();

        // 1. Kernel version
        let kver = Command::new("uname")
            .arg("-r")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|| "unknown".to_string());
        checks.push(DoctorCheck {
            name: "Linux Kernel".into(),
            status: CheckStatus::Pass,
            detail: format!("Running kernel {}", kver),
            fix: None,
        });

        // 2. DMI Model
        let model = Self::read_trimmed(Path::new("/sys/class/dmi/id/product_name"))
            .unwrap_or_else(|| "Unknown".into());
        checks.push(DoctorCheck {
            name: "Hardware Model".into(),
            status: if model.contains("PH16-72") {
                CheckStatus::Pass
            } else {
                CheckStatus::Warn
            },
            detail: format!("Detected: {}", model),
            fix: None,
        });

        // 3. EC Lighting Kernel Module (predator_lighting)
        let lb = self.lighting_base.join("lightbar");
        let bl = self.lighting_base.join("base_logo");
        if self.lighting_base.exists() {
            if Self::is_writable(&lb) && Self::is_writable(&bl) {
                checks.push(DoctorCheck {
                    name: "EC Lighting Driver (predator_lighting)".into(),
                    status: CheckStatus::Pass,
                    detail: "Loaded & writable (Rear Lightbar 7Z + Base Logo active)".into(),
                    fix: None,
                });
            } else {
                let mode = fs::metadata(&lb)
                    .map(|m| format!("{:o}", m.permissions().mode() & 0o777))
                    .unwrap_or_else(|_| "???".into());
                checks.push(DoctorCheck {
                    name: "EC Lighting Driver (predator_lighting)".into(),
                    status: CheckStatus::Warn,
                    detail: format!("Loaded, but sysfs is read-only (mode {})", mode),
                    fix: Some("sudo bash scripts/install-module.sh".into()),
                });
            }
        } else {
            checks.push(DoctorCheck {
                name: "EC Lighting Driver (predator_lighting)".into(),
                status: CheckStatus::Fail,
                detail: format!(
                    "Not loaded for kernel {} — Rear Lightbar & Base Logo disabled",
                    kver
                ),
                fix: Some("sudo bash scripts/install-module.sh".into()),
            });
        }

        // 4. Linuwu-Sense / acer-wmi
        let ps_dir = self.predator_sense_dir();
        let fan_file = ps_dir.join("fan_speed");
        if ps_dir.exists() {
            if Self::is_writable(&fan_file) {
                checks.push(DoctorCheck {
                    name: "Linuwu-Sense (acer-wmi)".into(),
                    status: CheckStatus::Pass,
                    detail: "Loaded & writable (Profiles, Fans, Battery Limiter, LCD Overdrive)"
                        .into(),
                    fix: None,
                });
            } else {
                checks.push(DoctorCheck {
                    name: "Linuwu-Sense (acer-wmi)".into(),
                    status: CheckStatus::Warn,
                    detail: "Loaded, but predator_sense sysfs is read-only for current user".into(),
                    fix: Some("sudo bash scripts/install-module.sh".into()),
                });
            }
        } else {
            checks.push(DoctorCheck {
                name: "Linuwu-Sense (acer-wmi)".into(),
                status: CheckStatus::Fail,
                detail: "Not loaded — thermal profiles, fans & hardware toggles unavailable".into(),
                fix: Some("Install linuwu-sense DKMS module".into()),
            });
        }

        // 5. USB HID Devices (Sunrex Keyboard & Darfon Cover Logo)
        let (kb_ok, cover_ok) = LightingController::check_hid_devices();
        checks.push(DoctorCheck {
            name: "Sunrex Keyboard HID (05af:666a)".into(),
            status: if kb_ok {
                CheckStatus::Pass
            } else {
                CheckStatus::Fail
            },
            detail: if kb_ok {
                "Detected via hidraw (Per-Key, 4-Zone, MagKey WASD)".into()
            } else {
                "Not detected or missing hidraw permission".into()
            },
            fix: if kb_ok {
                None
            } else {
                Some("sudo bash scripts/install-module.sh".into())
            },
        });

        checks.push(DoctorCheck {
            name: "Darfon Cover Logo HID (0d62:ba51)".into(),
            status: if cover_ok {
                CheckStatus::Pass
            } else {
                CheckStatus::Fail
            },
            detail: if cover_ok {
                "Detected via hidraw (3-Zone Rear Lid Predator Logo)".into()
            } else {
                "Not detected or missing hidraw permission".into()
            },
            fix: if cover_ok {
                None
            } else {
                Some("sudo bash scripts/install-module.sh".into())
            },
        });

        // 6. DKMS Registration
        let dkms_out = Command::new("dkms")
            .args(["status", "-m", "predator-lighting"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        checks.push(DoctorCheck {
            name: "DKMS Auto-Rebuild".into(),
            status: if dkms_out.contains("installed") {
                CheckStatus::Pass
            } else {
                CheckStatus::Warn
            },
            detail: if dkms_out.contains("installed") {
                format!("Registered: {}", dkms_out.lines().next().unwrap_or(""))
            } else {
                "predator-lighting is not registered in DKMS (breaks on kernel updates)".into()
            },
            fix: if dkms_out.contains("installed") {
                None
            } else {
                Some("sudo bash scripts/install-module.sh".into())
            },
        });

        checks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sense_sysfs_profiles_fans_toggles() {
        let dir = std::env::temp_dir().join("predator_rust_test_sense");
        let _ = fs::remove_dir_all(&dir);
        let pp = dir.join("platform-profile").join("platform-profile-0");
        let hw = dir.join("hwmon").join("hwmon12");
        let ps = dir.join("predator_sense");
        fs::create_dir_all(&pp).unwrap();
        fs::create_dir_all(&hw).unwrap();
        fs::create_dir_all(&ps).unwrap();

        fs::write(pp.join("profile"), "balanced\n").unwrap();
        fs::write(hw.join("fan1_input"), "2400\n").unwrap();
        fs::write(hw.join("fan2_input"), "2500\n").unwrap();
        fs::write(hw.join("temp1_input"), "62000\n").unwrap();
        fs::write(ps.join("fan_speed"), "0,0\n").unwrap();
        for (k, _, _) in SYSTEM_TOGGLES {
            fs::write(ps.join(k), "0\n").unwrap();
        }

        let mut ctl = SenseController::with_paths(dir.clone(), dir.join("no-ec"), false);
        assert_eq!(ctl.get_thermal_profile().as_deref(), Some("balanced"));
        ctl.set_thermal_profile("turbo").unwrap();
        assert_eq!(
            fs::read_to_string(pp.join("profile")).unwrap().trim(),
            "performance"
        );
        ctl.set_fan_speed(65, 75).unwrap();
        assert_eq!(
            fs::read_to_string(ps.join("fan_speed")).unwrap().trim(),
            "65,75"
        );
        ctl.set_toggle("battery_limiter", true).unwrap();
        assert_eq!(ctl.get_toggle("battery_limiter"), Some(true));

        let tel = ctl.get_telemetry(false);
        assert_eq!(tel.cpu_fan_rpm, Some(2400));
        assert_eq!(tel.gpu_fan_rpm, Some(2500));
        assert_eq!(tel.cpu_temp_c, Some(62.0));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_sense_restore_and_capture() {
        let dir = std::env::temp_dir().join("predator_rust_test_sense_restore");
        let _ = fs::remove_dir_all(&dir);
        let pp = dir.join("platform-profile").join("platform-profile-0");
        let ps = dir.join("predator_sense");
        fs::create_dir_all(&pp).unwrap();
        fs::create_dir_all(&ps).unwrap();

        fs::write(pp.join("profile"), "balanced\n").unwrap();
        fs::write(ps.join("fan_speed"), "0,0\n").unwrap();
        for (k, _, _) in SYSTEM_TOGGLES {
            fs::write(ps.join(k), "0\n").unwrap();
        }

        let mut ctl = SenseController::with_paths(dir.clone(), dir.join("no-ec"), false);
        let mut state = AppState {
            thermal_profile: Some("turbo".to_string()),
            fan_speed: Some((80, 90)),
            ..Default::default()
        };
        state.toggles.insert("battery_limiter".to_string(), true);
        state.toggles.insert("lcd_override".to_string(), true);
        // Safety: battery_calibration must never be restored on boot
        state.toggles.insert("battery_calibration".to_string(), true);

        let rep = ctl.restore_saved(&state);
        assert!(rep.all_ok(), "failed: {:?}", rep.failed_names());
        assert_eq!(
            fs::read_to_string(pp.join("profile")).unwrap().trim(),
            "performance"
        );
        assert_eq!(
            fs::read_to_string(ps.join("fan_speed")).unwrap().trim(),
            "80,90"
        );
        assert_eq!(ctl.get_toggle("battery_limiter"), Some(true));
        assert_eq!(ctl.get_toggle("lcd_override"), Some(true));
        assert_eq!(ctl.get_toggle("battery_calibration"), Some(false));

        let mut captured = AppState::default();
        ctl.capture_into_state(&mut captured);
        assert_eq!(captured.thermal_profile.as_deref(), Some("turbo"));
        assert_eq!(captured.fan_speed, Some((80, 90)));
        assert_eq!(captured.toggles.get("battery_limiter"), Some(&true));
        assert!(!captured.toggles.contains_key("battery_calibration"));

        let _ = fs::remove_dir_all(&dir);
    }
}
