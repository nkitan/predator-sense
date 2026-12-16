use crate::keymap::{KeyCombo, KeymapConfig, Modifiers, RemapRule, RemapTarget};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventType, InputEvent, KeyCode};
use std::collections::HashMap;
use std::fs;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

pub const VIRTUAL_DEVICE_NAME: &str = "predator-remap virtual keyboard";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutKeyEvent {
    pub code: KeyCode,
    pub value: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineOutput {
    pub events: Vec<OutKeyEvent>,
    pub launch_commands: Vec<String>,
}

#[derive(Debug, Clone)]
struct ActiveRemap {
    target_key: Option<KeyCode>,
    pressed_mods: Vec<KeyCode>,
    restored_mods: Vec<KeyCode>,
}

/// Pure-Rust stateful key & chord remapping engine.
/// Handles single keys, modifier+key chords (e.g. Copilot `Super+Shift+F23`),
/// and command launch actions (e.g. PredatorSense `KEY_PROG1`).
#[derive(Debug)]
pub struct RemapEngine {
    config: KeymapConfig,
    held_mods: HashMap<KeyCode, bool>,
    active_remaps: HashMap<KeyCode, ActiveRemap>,
}

impl RemapEngine {
    pub fn new(config: KeymapConfig) -> Self {
        Self {
            config,
            held_mods: HashMap::new(),
            active_remaps: HashMap::new(),
        }
    }

    pub fn update_config(&mut self, config: KeymapConfig) {
        self.config = config;
    }

    pub fn current_modifiers(&self) -> Modifiers {
        let is_held = |k: KeyCode| self.held_mods.get(&k).copied().unwrap_or(false);
        Modifiers {
            ctrl: is_held(KeyCode::KEY_LEFTCTRL) || is_held(KeyCode::KEY_RIGHTCTRL),
            alt: is_held(KeyCode::KEY_LEFTALT) || is_held(KeyCode::KEY_RIGHTALT),
            shift: is_held(KeyCode::KEY_LEFTSHIFT) || is_held(KeyCode::KEY_RIGHTSHIFT),
            super_key: is_held(KeyCode::KEY_LEFTMETA) || is_held(KeyCode::KEY_RIGHTMETA),
        }
    }

    fn is_modifier_key(code: KeyCode) -> bool {
        matches!(
            code,
            KeyCode::KEY_LEFTCTRL
                | KeyCode::KEY_RIGHTCTRL
                | KeyCode::KEY_LEFTALT
                | KeyCode::KEY_RIGHTALT
                | KeyCode::KEY_LEFTSHIFT
                | KeyCode::KEY_RIGHTSHIFT
                | KeyCode::KEY_LEFTMETA
                | KeyCode::KEY_RIGHTMETA
        )
    }

    fn find_matching_rule(&self, code: KeyCode, mods: &Modifiers) -> Option<&RemapRule> {
        // Prefer rules with explicit modifiers (chord match like Super+Shift+F23)
        // over bare single-key rules.
        let mut fallback: Option<&RemapRule> = None;
        for rule in self.config.remaps.iter().filter(|r| r.enabled) {
            let Some(src_code) = rule.source.evdev_code() else {
                continue;
            };
            if src_code != code {
                continue;
            }
            if !rule.source.mods.is_empty() {
                if rule.source.mods == *mods {
                    return Some(rule);
                }
            } else if mods.is_empty() {
                return Some(rule);
            } else if fallback.is_none() {
                fallback = Some(rule);
            }
        }
        fallback
    }

    fn held_codes_for_mods(&self, mods: &Modifiers) -> Vec<KeyCode> {
        let mut out = Vec::new();
        let candidates = [
            (mods.ctrl, KeyCode::KEY_LEFTCTRL),
            (mods.ctrl, KeyCode::KEY_RIGHTCTRL),
            (mods.alt, KeyCode::KEY_LEFTALT),
            (mods.alt, KeyCode::KEY_RIGHTALT),
            (mods.shift, KeyCode::KEY_LEFTSHIFT),
            (mods.shift, KeyCode::KEY_RIGHTSHIFT),
            (mods.super_key, KeyCode::KEY_LEFTMETA),
            (mods.super_key, KeyCode::KEY_RIGHTMETA),
        ];
        for (wanted, kc) in candidates {
            if wanted && self.held_mods.get(&kc).copied().unwrap_or(false) {
                out.push(kc);
            }
        }
        out
    }

    fn desired_mod_codes(mods: &Modifiers) -> Vec<KeyCode> {
        let mut out = Vec::new();
        if mods.super_key {
            out.push(KeyCode::KEY_LEFTMETA);
        }
        if mods.ctrl {
            out.push(KeyCode::KEY_LEFTCTRL);
        }
        if mods.alt {
            out.push(KeyCode::KEY_LEFTALT);
        }
        if mods.shift {
            out.push(KeyCode::KEY_LEFTSHIFT);
        }
        out
    }

    pub fn process_key(&mut self, code: KeyCode, value: i32) -> EngineOutput {
        let mut out = EngineOutput::default();

        if Self::is_modifier_key(code) {
            self.held_mods.insert(code, value != 0);
        }

        // Release
        if value == 0 {
            if let Some(active) = self.active_remaps.remove(&code) {
                if let Some(tk) = active.target_key {
                    out.events.push(OutKeyEvent { code: tk, value: 0 });
                }
                for m in active.pressed_mods.iter().rev() {
                    out.events.push(OutKeyEvent { code: *m, value: 0 });
                }
                for m in &active.restored_mods {
                    if self.held_mods.get(m).copied().unwrap_or(false) {
                        out.events.push(OutKeyEvent { code: *m, value: 1 });
                    }
                }
                return out;
            }
            out.events.push(OutKeyEvent { code, value: 0 });
            return out;
        }

        // Repeat
        if value == 2 {
            if let Some(active) = self.active_remaps.get(&code) {
                if let Some(tk) = active.target_key {
                    out.events.push(OutKeyEvent { code: tk, value: 2 });
                }
                return out;
            }
            out.events.push(OutKeyEvent { code, value: 2 });
            return out;
        }

        // Press (value == 1)
        let mods = self.current_modifiers();
        let Some(rule) = self.find_matching_rule(code, &mods).cloned() else {
            out.events.push(OutKeyEvent { code, value: 1 });
            return out;
        };

        // If this rule matched a chord (e.g. Copilot Super+Shift+F23), temporarily release
        // the source modifiers so they don't leak into the remapped target.
        let mut restored_mods = Vec::new();
        if !rule.source.mods.is_empty() {
            for kc in self.held_codes_for_mods(&rule.source.mods) {
                out.events.push(OutKeyEvent { code: kc, value: 0 });
                restored_mods.push(kc);
            }
        }

        match &rule.target {
            RemapTarget::Disabled => {
                self.active_remaps.insert(
                    code,
                    ActiveRemap {
                        target_key: None,
                        pressed_mods: Vec::new(),
                        restored_mods,
                    },
                );
            }
            RemapTarget::OpenPredatorSense => {
                out.launch_commands
                    .push(self.config.predator_sense_command.clone());
                self.active_remaps.insert(
                    code,
                    ActiveRemap {
                        target_key: None,
                        pressed_mods: Vec::new(),
                        restored_mods,
                    },
                );
            }
            RemapTarget::RunCommand { command } => {
                out.launch_commands.push(command.clone());
                self.active_remaps.insert(
                    code,
                    ActiveRemap {
                        target_key: None,
                        pressed_mods: Vec::new(),
                        restored_mods,
                    },
                );
            }
            RemapTarget::KeyCombo { combo } => {
                let mut pressed_mods = Vec::new();
                for m in Self::desired_mod_codes(&combo.mods) {
                    let already = !restored_mods.contains(&m)
                        && self.held_mods.get(&m).copied().unwrap_or(false);
                    if !already {
                        out.events.push(OutKeyEvent { code: m, value: 1 });
                        pressed_mods.push(m);
                    }
                }
                let target_key = combo.evdev_code();
                if let Some(tk) = target_key {
                    out.events.push(OutKeyEvent { code: tk, value: 1 });
                }
                self.active_remaps.insert(
                    code,
                    ActiveRemap {
                        target_key,
                        pressed_mods,
                        restored_mods,
                    },
                );
            }
        }

        out
    }
}

fn is_keyboard_device(dev: &Device) -> bool {
    let name = dev.name().unwrap_or("");
    if name == VIRTUAL_DEVICE_NAME || name.starts_with("keyd virtual") {
        return false;
    }
    let Some(keys) = dev.supported_keys() else {
        return false;
    };
    // Accept standard keyboards and WMI/hotkey devices that emit PROG1/F23/ASSISTANT
    keys.contains(KeyCode::KEY_A)
        || keys.contains(KeyCode::KEY_ENTER)
        || keys.contains(KeyCode::KEY_PROG1)
        || keys.contains(KeyCode::KEY_F23)
        || keys.contains(KeyCode::KEY_ASSISTANT)
}

pub fn discover_keyboards() -> Vec<(PathBuf, Device)> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return found;
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("event"))
        })
        .collect();
    paths.sort();

    for path in paths {
        if let Ok(dev) = Device::open(&path)
            && is_keyboard_device(&dev)
        {
            found.push((path, dev));
        }
    }
    found
}

fn create_virtual_keyboard() -> Result<VirtualDevice, String> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for code in 1u16..=767u16 {
        keys.insert(KeyCode::new(code));
    }
    VirtualDevice::builder()
        .map_err(|e| format!("Failed opening /dev/uinput (check udev rules): {e}"))?
        .name(VIRTUAL_DEVICE_NAME)
        .with_keys(&keys)
        .map_err(|e| format!("Failed configuring uinput keys: {e}"))?
        .build()
        .map_err(|e| format!("Failed creating virtual keyboard: {e}"))
}

fn set_nonblocking(dev: &Device) {
    let fd = dev.as_raw_fd();
    unsafe {
        let flags = libc_fcntl_getfl(fd);
        if flags >= 0 {
            libc_fcntl_setfl(fd, flags | 0o4000); // O_NONBLOCK on Linux
        }
    }
}

unsafe extern "C" {
    #[link_name = "fcntl"]
    fn libc_fcntl(fd: i32, cmd: i32, ...) -> i32;
}

unsafe fn libc_fcntl_getfl(fd: i32) -> i32 {
    unsafe { libc_fcntl(fd, 3) } // F_GETFL
}

unsafe fn libc_fcntl_setfl(fd: i32, flags: i32) -> i32 {
    unsafe { libc_fcntl(fd, 4, flags) } // F_SETFL
}

fn launch_desktop_command(cmd: &str) {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut command = Command::new("sh");
    command.arg("-c").arg(trimmed);

    // If running as root (systemd), try to pass through active graphical session env
    if std::env::var("WAYLAND_DISPLAY").is_err()
        && std::env::var("DISPLAY").is_err()
        && let Ok(entries) = fs::read_dir("/run/user")
    {
        for entry in entries.flatten() {
            let uid_dir = entry.path();
            let wayland = uid_dir.join("wayland-0");
            let bus = uid_dir.join("bus");
            if wayland.exists() {
                command.env("XDG_RUNTIME_DIR", &uid_dir);
                command.env("WAYLAND_DISPLAY", "wayland-0");
                if bus.exists() {
                    command.env(
                        "DBUS_SESSION_BUS_ADDRESS",
                        format!("unix:path={}", bus.display()),
                    );
                }
                break;
            }
        }
    }

    let _ = command.spawn();
}

/// Run the foreground evdev + uinput key remapper daemon.
pub fn run_daemon(config_path: PathBuf) -> Result<(), String> {
    let mut config = KeymapConfig::load(&config_path);
    let mut last_mtime = fs::metadata(&config_path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);

    let mut uinput = create_virtual_keyboard()?;
    let mut devices = discover_keyboards();
    if devices.is_empty() {
        return Err(
            "No readable keyboard devices in /dev/input/event* (check udev / input group)"
                .to_string(),
        );
    }

    for (path, dev) in &mut devices {
        if let Err(e) = dev.grab() {
            eprintln!(
                "[!] Warning: could not grab {} ({}): {}",
                dev.name().unwrap_or("unknown"),
                path.display(),
                e
            );
        }
        set_nonblocking(dev);
    }

    println!(
        "[+] predator-remap daemon active on {} keyboard(s) (config: {})",
        devices.len(),
        config_path.display()
    );

    let mut engine = RemapEngine::new(config.clone());
    let mut last_reload_check = Instant::now();
    let mut last_launch: HashMap<String, Instant> = HashMap::new();

    loop {
        let mut had_event = false;
        for (_path, dev) in &mut devices {
            match dev.fetch_events() {
                Ok(events) => {
                    for ev in events {
                        had_event = true;
                        if ev.event_type() == EventType::KEY {
                            let code = KeyCode::new(ev.code());
                            let res = engine.process_key(code, ev.value());
                            if !res.events.is_empty() {
                                let out_events: Vec<InputEvent> = res
                                    .events
                                    .iter()
                                    .map(|oe| InputEvent::new(EventType::KEY.0, oe.code.0, oe.value))
                                    .collect();
                                let _ = uinput.emit(&out_events);
                            }
                            for cmd in res.launch_commands {
                                let now = Instant::now();
                                let allow = last_launch
                                    .get(&cmd)
                                    .is_none_or(|t| now.duration_since(*t) > Duration::from_millis(400));
                                if allow {
                                    last_launch.insert(cmd.clone(), now);
                                    launch_desktop_command(&cmd);
                                }
                            }
                        } else if ev.event_type() != EventType::SYNCHRONIZATION {
                            let _ = uinput.emit(&[ev]);
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => {}
            }
        }

        if last_reload_check.elapsed() >= Duration::from_secs(1) {
            last_reload_check = Instant::now();
            if let Ok(mtime) = fs::metadata(&config_path).and_then(|m| m.modified())
                && mtime != last_mtime
            {
                last_mtime = mtime;
                config = KeymapConfig::load(&config_path);
                engine.update_config(config.clone());
                println!("[*] Reloaded keymaps from {}", config_path.display());
            }
        }

        if !had_event {
            thread::sleep(Duration::from_millis(8));
        }
    }
}

/// Capture the next non-modifier key press (with held modifiers) across all keyboards.
pub fn capture_single_combo(timeout: Duration) -> Result<KeyCombo, String> {
    let mut devices = discover_keyboards();
    if devices.is_empty() {
        return Err(
            "No readable /dev/input/event* devices (check udev rules or input group)".to_string(),
        );
    }
    for (_, dev) in &devices {
        set_nonblocking(dev);
    }

    let start = Instant::now();
    let mut engine = RemapEngine::new(KeymapConfig::default());

    while start.elapsed() < timeout {
        for (_, dev) in &mut devices {
            if let Ok(events) = dev.fetch_events() {
                for ev in events {
                    if ev.event_type() == EventType::KEY {
                        let code = KeyCode::new(ev.code());
                        if RemapEngine::is_modifier_key(code) {
                            engine.held_mods.insert(code, ev.value() != 0);
                        } else if ev.value() == 1 {
                            let mods = engine.current_modifiers();
                            return Ok(KeyCombo {
                                mods,
                                key: format!("{code:?}"),
                            });
                        }
                    }
                }
            }
        }
        thread::sleep(Duration::from_millis(10));
    }

    Err("Timed out waiting for key press".to_string())
}

/// Spawn a background key capture that sends the captured `KeyCombo` (or error) over `mpsc`.
pub fn spawn_capture_thread(timeout: Duration) -> mpsc::Receiver<Result<KeyCombo, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(capture_single_combo(timeout));
    });
    rx
}

/// Print live key events to stdout for `--detect-key`.
pub fn detect_keys_cli() -> Result<(), String> {
    let mut devices = discover_keyboards();
    if devices.is_empty() {
        return Err(
            "No readable /dev/input/event* devices (run: sudo bash scripts/install-module.sh)"
                .to_string(),
        );
    }
    println!(
        "Listening on {} keyboard device(s). Press any key (Ctrl+C to exit)...",
        devices.len()
    );
    for (path, dev) in &devices {
        println!(
            "  - {} ({})",
            dev.name().unwrap_or("Unknown"),
            path.display()
        );
        set_nonblocking(dev);
    }

    let mut engine = RemapEngine::new(KeymapConfig::default());
    loop {
        for (_path, dev) in &mut devices {
            if let Ok(events) = dev.fetch_events() {
                for ev in events {
                    if ev.event_type() == EventType::KEY {
                        let code = KeyCode::new(ev.code());
                        if RemapEngine::is_modifier_key(code) {
                            engine.held_mods.insert(code, ev.value() != 0);
                        }
                        if ev.value() == 1 {
                            let combo = KeyCombo {
                                mods: engine.current_modifiers(),
                                key: format!("{code:?}"),
                            };
                            println!(
                                "  [KEY] code={:?} ({}) | combo={} | gnome={}",
                                code,
                                ev.code(),
                                combo.display_string(),
                                combo.to_gnome_accel()
                            );
                        }
                    }
                }
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn is_daemon_running() -> bool {
    let sys_active = Command::new("systemctl")
        .args(["is-active", "--quiet", "predator-remap.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if sys_active {
        return true;
    }
    Command::new("pgrep")
        .args(["-f", "predator-(sense|remap).*--daemon"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaps_predator_sense_key_to_launch_action() {
        let cfg = KeymapConfig::default();
        let mut engine = RemapEngine::new(cfg);

        let press = engine.process_key(KeyCode::KEY_PROG1, 1);
        assert!(press.events.is_empty());
        assert_eq!(press.launch_commands, vec!["predator-sense --gui"]);

        let release = engine.process_key(KeyCode::KEY_PROG1, 0);
        assert!(release.events.is_empty());
        assert!(release.launch_commands.is_empty());
    }

    #[test]
    fn remaps_copilot_chord_and_restores_cleanly() {
        let mut cfg = KeymapConfig::default();
        cfg.remaps.push(RemapRule {
            id: "copilot".into(),
            name: "Copilot -> Ctrl+Space".into(),
            enabled: true,
            source: KeyCombo::copilot_chord(),
            target: RemapTarget::KeyCombo {
                combo: KeyCombo::parse("Ctrl+Space").unwrap(),
            },
        });
        let mut engine = RemapEngine::new(cfg);

        // Hardware sends LeftMeta down, LeftShift down, F23 down
        assert_eq!(engine.process_key(KeyCode::KEY_LEFTMETA, 1).events.len(), 1);
        assert_eq!(engine.process_key(KeyCode::KEY_LEFTSHIFT, 1).events.len(), 1);

        let f23_press = engine.process_key(KeyCode::KEY_F23, 1);
        // Should release LeftShift & LeftMeta, press LeftCtrl, press Space
        assert_eq!(
            f23_press.events,
            vec![
                OutKeyEvent { code: KeyCode::KEY_LEFTSHIFT, value: 0 },
                OutKeyEvent { code: KeyCode::KEY_LEFTMETA, value: 0 },
                OutKeyEvent { code: KeyCode::KEY_LEFTCTRL, value: 1 },
                OutKeyEvent { code: KeyCode::KEY_SPACE, value: 1 },
            ]
        );

        let f23_rel = engine.process_key(KeyCode::KEY_F23, 0);
        assert_eq!(
            f23_rel.events,
            vec![
                OutKeyEvent { code: KeyCode::KEY_SPACE, value: 0 },
                OutKeyEvent { code: KeyCode::KEY_LEFTCTRL, value: 0 },
                OutKeyEvent { code: KeyCode::KEY_LEFTSHIFT, value: 1 },
                OutKeyEvent { code: KeyCode::KEY_LEFTMETA, value: 1 },
            ]
        );
    }
}
