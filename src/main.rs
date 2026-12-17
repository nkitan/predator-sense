mod config;
mod keymap;
mod lighting;
mod remap_daemon;
mod remap_gui;
mod sense;
mod shortcuts;
mod tui;
mod upgrade;
mod wallpaper;
mod worker;

use clap::Parser;
use config::{AppState, parse_color};
use keymap::{ConflictSeverity, KeymapConfig, detect_conflicts};
use lighting::LightingController;
use sense::{CheckStatus, SenseController, is_persistent_toggle, normalize_thermal_profile};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "predator-sense",
    version,
    about = "Native Rust PredatorSense & Pulsar RGB Control Center for Acer Predator Helios 16 (PH16-72)"
)]
struct Cli {
    /// Launch the native CPU-rendered CPUI GUI (PredatorSense + Key Remapper)
    #[arg(long, alias = "remap-gui")]
    gui: bool,

    /// Run the evdev + uinput key remapping daemon service
    #[arg(long)]
    daemon: bool,

    /// Listen to keyboard events and print evdev keycodes & chords
    #[arg(long)]
    detect_key: bool,

    /// List all detected system keyboard shortcuts
    #[arg(long)]
    list_shortcuts: bool,

    /// Scan key remaps and system shortcuts for conflicts
    #[arg(long)]
    conflicts: bool,

    /// Sync managed custom shortcuts into GNOME system keyboard shortcuts
    #[arg(long)]
    sync_shortcuts: bool,

    /// Path to keymaps.json (defaults to ~/.config/predator-lights/keymaps.json)
    #[arg(long)]
    keymaps: Option<PathBuf>,

    /// Check if a newer version of predator-sense is available on GitHub
    #[arg(long)]
    check_update: bool,

    /// Self-upgrade predator-sense from git, rebuild, and reinstall
    #[arg(long)]
    upgrade: bool,

    /// Launch full-screen Arch-Sense style Ratatui TUI (default when no flags given)
    #[arg(long)]
    tui: bool,

    /// Launch TUI in simulated demo mode (safe preview without hardware writes)
    #[arg(long)]
    demo: bool,

    /// Run hardware, kernel module, DKMS, udev & HID diagnostics
    #[arg(long)]
    doctor: bool,

    /// Show live thermal profile, temps, fan RPMs, GPU & driver status
    #[arg(long)]
    status: bool,

    /// Path to settings.json (defaults to XDG config dir, or user config when run as root)
    #[arg(long)]
    config: Option<PathBuf>,

    /// Restore all saved settings (thermals, fans, toggles & lighting) from settings.json (for systemd boot)
    #[arg(long)]
    restore: bool,

    /// Snapshot current live thermal profile, fan speeds & hardware toggles into settings.json
    #[arg(long)]
    save: bool,

    /// Set thermal/performance profile: eco, quiet, balanced, performance, turbo
    #[arg(long)]
    profile: Option<String>,

    /// Set fan speed: auto, max, or CPU,GPU percentages (e.g. 60,70)
    #[arg(long)]
    fans: Option<String>,

    /// Enable/disable 80% battery charge limiter (on/off)
    #[arg(long)]
    battery_limit: Option<String>,

    /// Enable/disable LCD overdrive (on/off)
    #[arg(long)]
    lcd_overdrive: Option<String>,

    /// Enable/disable power-off USB charging (on/off)
    #[arg(long)]
    usb_charging: Option<String>,

    /// Enable/disable 30s keyboard backlight timeout (on/off)
    #[arg(long)]
    backlight_timeout: Option<String>,

    /// Enable/disable boot animation & sound (on/off)
    #[arg(long)]
    boot_sound: Option<String>,

    /// Sync all lighting zones to one color (#RRGGBB or R,G,B)
    #[arg(long)]
    all: Option<String>,

    /// Sync all lighting zones with active desktop wallpaper (or specified image path)
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    wallpaper: Option<String>,

    /// Set uniform color for Rear Lightbar (7 zones)
    #[arg(long)]
    lightbar: Option<String>,

    /// Set 7 individual Rear Lightbar zones: Z1 Z2 Z3 Z4 Z5 Z6 Z7
    #[arg(long, num_args = 7)]
    lightbar_7zones: Option<Vec<String>>,

    /// Set Rear Lightbar EC animation mode (static, breathing, wave, zoom, neon)
    #[arg(long)]
    lightbar_mode: Option<String>,

    /// Set uniform color for Rear Cover Logo (3 zones)
    #[arg(long)]
    cover_logo: Option<String>,

    /// Set 3 individual Cover Logo zones: Left Crown Right
    #[arg(long, num_args = 3)]
    cover_logo_3zones: Option<Vec<String>>,

    /// Set Cover Logo animation mode (static, breathing, wave, zoom, neon)
    #[arg(long)]
    cover_logo_mode: Option<String>,

    /// Set Base Logo (near keyboard) color
    #[arg(long)]
    base_logo: Option<String>,

    /// Set uniform color for MagKey 3.0 WASD cluster
    #[arg(long)]
    magkey: Option<String>,

    /// Set individual MagKey 3.0 colors: W A S D
    #[arg(long, num_args = 4)]
    magkey_wasd: Option<Vec<String>>,

    /// Set uniform static color for Keyboard
    #[arg(long)]
    keyboard: Option<String>,

    /// Set 4 Keyboard zones: Left MidLeft MidRight Numpad
    #[arg(long, num_args = 4)]
    kb_zones: Option<Vec<String>>,

    /// Set Keyboard hardware animation mode (wave, ripple, neon, matrix, rainbow, ...)
    #[arg(long)]
    kb_mode: Option<String>,

    /// Brightness level 0-10
    #[arg(short, long)]
    brightness: Option<u8>,

    /// Animation speed 1-9 (default: 5)
    #[arg(long, default_value_t = 5)]
    speed: u8,
}

/// Parse a `--fans` value: `auto` → (0, 0), `max` → (100, 100),
/// `CPU,GPU` percentages, or a single percentage applied to both fans.
fn parse_fan_spec(input: &str) -> Result<(u8, u8), String> {
    let lower = input.trim().to_lowercase();
    if lower == "auto" {
        Ok((0, 0))
    } else if lower == "max" {
        Ok((100, 100))
    } else if let Some((cs, gs)) = lower.split_once(',') {
        let c = cs
            .trim()
            .parse::<u8>()
            .map_err(|_| "Invalid CPU fan %".to_string())?;
        let g = gs
            .trim()
            .parse::<u8>()
            .map_err(|_| "Invalid GPU fan %".to_string())?;
        Ok((c, g))
    } else {
        let v = lower
            .parse::<u8>()
            .map_err(|_| "Invalid fan %".to_string())?;
        Ok((v, v))
    }
}

fn parse_on_off(val: &str, flag: &str) -> Result<bool, String> {
    match val.trim().to_lowercase().as_str() {
        "on" | "1" | "true" | "enable" => Ok(true),
        "off" | "0" | "false" | "disable" => Ok(false),
        _ => Err(format!(
            "Invalid value '{}' for {} (expected on/off)",
            val, flag
        )),
    }
}

fn print_doctor(sense: &SenseController) {
    println!("=== PredatorSense Doctor (PH16-72) ===");
    let mut issues = 0usize;
    for chk in sense.run_doctor() {
        let tag = match chk.status {
            CheckStatus::Pass => "PASS",
            CheckStatus::Warn => {
                issues += 1;
                "WARN"
            }
            CheckStatus::Fail => {
                issues += 1;
                "FAIL"
            }
        };
        println!("  [{tag}] {}: {}", chk.name, chk.detail);
        if let Some(fix) = chk.fix {
            println!("         Fix: {fix}");
        }
    }
    if issues == 0 {
        println!("\nAll systems healthy!");
    } else {
        println!("\nFound {issues} issue(s). Run the suggested fix commands above.");
    }
}

fn print_status(sense: &mut SenseController) {
    let tel = sense.get_telemetry(true);
    println!("=== Acer Predator Helios 16 (PH16-72) Status ===");
    println!(
        "  Thermal Profile: {}",
        tel.profile.as_deref().unwrap_or("N/A")
    );
    println!(
        "  CPU / GPU / Sys: {} / {} / {}",
        tel.cpu_temp_c
            .map(|t| format!("{t:.1}°C"))
            .unwrap_or_else(|| "N/A".into()),
        tel.gpu_temp_c
            .map(|t| format!("{t:.1}°C"))
            .unwrap_or_else(|| "N/A".into()),
        tel.sys_temp_c
            .map(|t| format!("{t:.1}°C"))
            .unwrap_or_else(|| "N/A".into()),
    );
    println!(
        "  CPU / GPU Fans:  {} / {}",
        tel.cpu_fan_rpm
            .map(|r| format!("{r} RPM"))
            .unwrap_or_else(|| "N/A".into()),
        tel.gpu_fan_rpm
            .map(|r| format!("{r} RPM"))
            .unwrap_or_else(|| "N/A".into()),
    );
    if let Some(ref gname) = tel.gpu_name {
        println!(
            "  GPU:             {} ({:.0}% util, {:.0}/{:.0} MiB, {:.1}W)",
            gname,
            tel.gpu_util_pct.unwrap_or(0.0),
            tel.gpu_vram_used_mb.unwrap_or(0.0),
            tel.gpu_vram_total_mb.unwrap_or(0.0),
            tel.gpu_power_w.unwrap_or(0.0),
        );
    }
    if let Some(bat) = tel.battery_pct {
        println!(
            "  Battery:         {}% ({})",
            bat,
            tel.battery_status.as_deref().unwrap_or("Unknown")
        );
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();

    let has_cli_action = cli.doctor
        || cli.check_update
        || cli.upgrade
        || cli.gui
        || cli.daemon
        || cli.detect_key
        || cli.list_shortcuts
        || cli.conflicts
        || cli.sync_shortcuts
        || cli.status
        || cli.restore
        || cli.save
        || cli.profile.is_some()
        || cli.fans.is_some()
        || cli.battery_limit.is_some()
        || cli.lcd_overdrive.is_some()
        || cli.usb_charging.is_some()
        || cli.backlight_timeout.is_some()
        || cli.boot_sound.is_some()
        || cli.all.is_some()
        || cli.wallpaper.is_some()
        || cli.lightbar.is_some()
        || cli.lightbar_7zones.is_some()
        || cli.lightbar_mode.is_some()
        || cli.cover_logo.is_some()
        || cli.cover_logo_3zones.is_some()
        || cli.cover_logo_mode.is_some()
        || cli.base_logo.is_some()
        || cli.magkey.is_some()
        || cli.magkey_wasd.is_some()
        || cli.keyboard.is_some()
        || cli.kb_zones.is_some()
        || cli.kb_mode.is_some()
        || cli.brightness.is_some();

    let keymaps_path = cli.keymaps.clone().unwrap_or_else(KeymapConfig::default_path);

    if cli.check_update {
        return upgrade::check_for_updates();
    }

    if cli.upgrade {
        return upgrade::self_upgrade();
    }

    if cli.gui {
        return remap_gui::run_gui(cli.demo, cli.config, keymaps_path);
    }

    if cli.detect_key {
        return remap_daemon::detect_keys_cli();
    }

    if cli.daemon {
        return remap_daemon::run_daemon(keymaps_path);
    }

    if cli.list_shortcuts {
        let sys = shortcuts::list_system_shortcuts();
        println!("=== System Keyboard Shortcuts ({}) ===", sys.len());
        for sc in sys {
            println!("  {:<24} {:<30} ({})", sc.binding, sc.name, sc.source);
        }
    }

    if cli.sync_shortcuts {
        let cfg = KeymapConfig::load(&keymaps_path);
        let n = shortcuts::sync_custom_shortcuts_to_gnome(&cfg.custom_shortcuts)?;
        println!("[+] Synced {n} custom shortcut(s) into GNOME keyboard settings.");
    }

    if cli.conflicts {
        let cfg = KeymapConfig::load(&keymaps_path);
        let sys = shortcuts::list_system_shortcuts();
        let conflicts = detect_conflicts(&cfg, &sys);
        if conflicts.is_empty() {
            println!("[+] No conflicts detected.");
        } else {
            let mut has_err = false;
            for c in &conflicts {
                let tag = match c.severity {
                    ConflictSeverity::Error => {
                        has_err = true;
                        "ERROR"
                    }
                    ConflictSeverity::Warning => "WARN",
                };
                println!("  [{tag}] {}: {}", c.binding, c.summary);
                println!("         Fix: {}", c.suggestion);
            }
            if has_err {
                return Err(format!("Found {} conflict(s)", conflicts.len()));
            }
        }
    }

    if cli.tui || (cli.demo && !cli.gui) || !has_cli_action {
        return tui::run_tui(cli.demo, cli.config);
    }

    let config_path = AppState::resolve_path(cli.config.as_deref());
    let mut sense = SenseController::new(false);
    if cli.doctor {
        print_doctor(&sense);
    }

    if cli.restore {
        if !config_path.exists() {
            println!(
                "[*] No saved settings found at {}; skipping restore (run `predator-sense --save` to create one).",
                config_path.display()
            );
            return Ok(());
        }
        let state = AppState::load(&config_path);
        let mut rep = sense.restore_saved(&state);
        let lighting = LightingController::with_config_path(config_path.clone(), false);
        rep.merge(lighting.restore_saved());
        if rep.all_ok() {
            println!(
                "[+] Restored all saved settings from {}.",
                config_path.display()
            );
        } else {
            eprintln!(
                "[!] Partial restore from {} — failed: {}",
                config_path.display(),
                rep.failed_names().join(", ")
            );
        }
        return Ok(());
    }

    if let Some(ref prof) = cli.profile {
        let msg = sense.set_thermal_profile(prof)?;
        if let Some(norm) = normalize_thermal_profile(prof) {
            AppState::update_file(&config_path, |s| {
                s.thermal_profile = Some(norm.to_string());
            })?;
        }
        println!("[+] {msg}");
    }
    if let Some(ref fans) = cli.fans {
        let (c, g) = parse_fan_spec(fans)?;
        let msg = sense.set_fan_speed(c, g)?;
        AppState::update_file(&config_path, |s| {
            s.fan_speed = Some((c.min(100), g.min(100)));
        })?;
        println!("[+] {msg}");
    }
    for (flag, key, name) in [
        (&cli.battery_limit, "battery_limiter", "--battery-limit"),
        (&cli.lcd_overdrive, "lcd_override", "--lcd-overdrive"),
        (&cli.usb_charging, "usb_charging", "--usb-charging"),
        (
            &cli.backlight_timeout,
            "backlight_timeout",
            "--backlight-timeout",
        ),
        (&cli.boot_sound, "boot_animation_sound", "--boot-sound"),
    ] {
        if let Some(val) = flag {
            let en = parse_on_off(val, name)?;
            let msg = sense.set_toggle(key, en)?;
            if is_persistent_toggle(key) {
                AppState::update_file(&config_path, |s| {
                    s.toggles.insert(key.to_string(), en);
                })?;
            }
            println!("[+] {msg}");
        }
    }
    if cli.save {
        AppState::update_file(&config_path, |s| {
            sense.capture_into_state(s);
            // Persist every colour needed to restore the chassis lighting on boot.
            // EC lightbar & base logo are read back live from sysfs; HID devices
            // (keyboard, cover logo, MagKey) use their last-persisted colours.
            let lighting = LightingController::with_config_path(config_path.clone(), false);
            let cap = lighting.capture_lighting_state();
            s.kb_rgb = cap.kb_rgb;
            s.kb_zones = cap.kb_zones;
            s.kb_mode = cap.kb_mode;
            s.anim_speed = cap.anim_speed;
            s.mag_rgb = cap.mag_rgb;
            s.mag_wasd = cap.mag_wasd;
            s.lightbar_zones = cap.lightbar_zones;
            s.lightbar_mode = cap.lightbar_mode;
            s.lightbar_brightness = cap.lightbar_brightness;
            s.cover_logo_zones = cap.cover_logo_zones;
            s.cover_logo_mode = cap.cover_logo_mode;
            s.cover_logo_brightness = cap.cover_logo_brightness;
            s.base_logo_rgb = cap.base_logo_rgb;
            s.base_logo_brightness = cap.base_logo_brightness;
            s.brightness = cap.brightness;
            s.keyboard_brightness = cap.keyboard_brightness;
        })?;
        println!(
            "[+] Saved current system & lighting settings to {}.",
            config_path.display()
        );
    }
    if cli.status {
        print_status(&mut sense);
    }

    let has_lighting_cmd = cli.all.is_some()
        || cli.wallpaper.is_some()
        || cli.lightbar.is_some()
        || cli.lightbar_7zones.is_some()
        || cli.lightbar_mode.is_some()
        || cli.cover_logo.is_some()
        || cli.cover_logo_3zones.is_some()
        || cli.cover_logo_mode.is_some()
        || cli.base_logo.is_some()
        || cli.magkey.is_some()
        || cli.magkey_wasd.is_some()
        || cli.keyboard.is_some()
        || cli.kb_zones.is_some()
        || cli.kb_mode.is_some();

    if !has_lighting_cmd && cli.brightness.is_none() {
        return Ok(());
    }

    let mut lighting = LightingController::with_config_path(config_path, false);

    if let Some(b) = cli.brightness
        && !has_lighting_cmd
    {
        let rep = lighting.apply_brightness(b);
        if rep.all_ok() {
            println!("[+] Brightness set to {b}/10 across all devices.");
        } else {
            eprintln!(
                "[!] Brightness {b}/10 partial — failed: {}",
                rep.failed_names().join(", ")
            );
        }
        return Ok(());
    }

    if let Some(ref wp) = cli.wallpaper {
        let path = if wp.is_empty() {
            None
        } else {
            Some(wp.as_str())
        };
        let theme = wallpaper::create_theme_from_wallpaper(path)?;
        let mut failed = Vec::new();
        if lighting
            .set_lightbar_7zones(theme.lightbar_zones, cli.brightness)
            .is_err()
        {
            failed.push("lightbar");
        }
        if lighting
            .set_base_logo(theme.base_logo, cli.brightness)
            .is_err()
        {
            failed.push("base_logo");
        }
        if lighting
            .set_magkey_cluster(theme.primary, cli.brightness)
            .is_err()
        {
            failed.push("magkey");
        }
        if lighting
            .set_keyboard_zones(theme.keyboard_zones, cli.brightness)
            .is_err()
        {
            failed.push("keyboard");
        }
        if lighting
            .set_cover_logo_3zones(theme.cover_logo_zones, cli.brightness)
            .is_err()
        {
            failed.push("cover_logo");
        }
        if failed.is_empty() {
            println!(
                "[+] Synced all lighting zones with wallpaper: {}",
                theme.wallpaper
            );
        } else {
            eprintln!("[!] Wallpaper synced with failures: {}", failed.join(", "));
        }
    }

    if let Some(ref c) = cli.all {
        let rgb = parse_color(c)?;
        let rep = lighting.set_all(rgb, cli.brightness);
        if rep.all_ok() {
            println!("[+] All lighting zones synced to {c}.");
        } else {
            eprintln!(
                "[!] Partial sync — failed: {}",
                rep.failed_names().join(", ")
            );
        }
    }
    if let Some(ref c) = cli.lightbar {
        lighting.set_lightbar_uniform(parse_color(c)?, cli.brightness)?;
        println!("[+] Rear Lightbar set to {c}.");
    }
    if let Some(ref zs) = cli.lightbar_7zones {
        let mut arr = [[0u8; 3]; 7];
        for (i, s) in zs.iter().enumerate() {
            arr[i] = parse_color(s)?;
        }
        lighting.set_lightbar_7zones(arr, cli.brightness)?;
        println!("[+] Rear Lightbar 7 zones applied.");
    }
    if let Some(ref m) = cli.lightbar_mode {
        lighting.set_lightbar_mode(m, cli.speed, cli.brightness)?;
        println!("[+] Rear Lightbar mode set to {m}.");
    }
    if let Some(ref c) = cli.cover_logo {
        lighting.set_cover_logo_uniform(parse_color(c)?, cli.brightness)?;
        println!("[+] Cover Logo set to {c}.");
    }
    if let Some(ref zs) = cli.cover_logo_3zones {
        let arr = [
            parse_color(&zs[0])?,
            parse_color(&zs[1])?,
            parse_color(&zs[2])?,
        ];
        lighting.set_cover_logo_3zones(arr, cli.brightness)?;
        println!("[+] Cover Logo 3 zones applied.");
    }
    if let Some(ref m) = cli.cover_logo_mode {
        lighting.set_cover_logo_mode(m, cli.speed, cli.brightness)?;
        println!("[+] Cover Logo mode set to {m}.");
    }
    if let Some(ref c) = cli.base_logo {
        lighting.set_base_logo(parse_color(c)?, cli.brightness)?;
        println!("[+] Base Logo set to {c}.");
    }
    if let Some(ref c) = cli.magkey {
        lighting.set_magkey_cluster(parse_color(c)?, cli.brightness)?;
        println!("[+] MagKey WASD set to {c}.");
    }
    if let Some(ref zs) = cli.magkey_wasd {
        let arr = [
            parse_color(&zs[0])?,
            parse_color(&zs[1])?,
            parse_color(&zs[2])?,
            parse_color(&zs[3])?,
        ];
        lighting.set_magkey_individual(arr, cli.brightness)?;
        println!("[+] MagKey WASD individual colors applied.");
    }
    if let Some(ref c) = cli.keyboard {
        lighting.set_keyboard_static(parse_color(c)?, cli.brightness)?;
        println!("[+] Keyboard set to {c}.");
    }
    if let Some(ref zs) = cli.kb_zones {
        let arr = [
            parse_color(&zs[0])?,
            parse_color(&zs[1])?,
            parse_color(&zs[2])?,
            parse_color(&zs[3])?,
        ];
        lighting.set_keyboard_zones(arr, cli.brightness)?;
        println!("[+] Keyboard 4 zones applied.");
    }
    if let Some(ref m) = cli.kb_mode {
        lighting.set_keyboard_mode(m, cli.speed, cli.brightness)?;
        println!("[+] Keyboard mode set to {m}.");
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("[!] Error: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_spec_auto_and_max() {
        assert_eq!(parse_fan_spec("auto").unwrap(), (0, 0));
        assert_eq!(parse_fan_spec(" AUTO ").unwrap(), (0, 0));
        assert_eq!(parse_fan_spec("max").unwrap(), (100, 100));
    }

    #[test]
    fn fan_spec_cpu_gpu_pair_and_single_value() {
        assert_eq!(parse_fan_spec("60,70").unwrap(), (60, 70));
        assert_eq!(parse_fan_spec("60, 70").unwrap(), (60, 70));
        assert_eq!(parse_fan_spec("55").unwrap(), (55, 55));
    }

    #[test]
    fn fan_spec_rejects_garbage() {
        assert!(parse_fan_spec("bogus").is_err());
        assert!(parse_fan_spec("60,bogus").is_err());
        assert!(parse_fan_spec("bogus,70").is_err());
        assert!(parse_fan_spec("").is_err());
        assert!(parse_fan_spec("60,70,80").is_err());
    }

    #[test]
    fn on_off_accepts_documented_spellings() {
        for v in ["on", "ON", " 1 ", "true", "enable"] {
            assert!(parse_on_off(v, "--battery-limit").unwrap(), "{v:?}");
        }
        for v in ["off", "OFF", "0", "false", "disable"] {
            assert!(!parse_on_off(v, "--battery-limit").unwrap(), "{v:?}");
        }
    }

    #[test]
    fn on_off_rejects_unknown_values_with_flag_name() {
        let err = parse_on_off("bogus", "--battery-limit").unwrap_err();
        assert!(
            err.contains("bogus") && err.contains("--battery-limit"),
            "{err}"
        );
    }
}
