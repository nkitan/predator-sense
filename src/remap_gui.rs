use crate::config::{AppState, Rgb, SWATCH_PRESETS, parse_color, rgb_to_hex};
use crate::keymap::{
    Conflict, ConflictSeverity, CustomShortcut, KeyCombo, KeymapConfig, RemapRule, RemapTarget,
    SystemShortcut, detect_conflicts, format_binding_tokens,
};
use crate::lighting::{DARFON_MODES, EC_LIGHTBAR_MODES, KEYBOARD_MODES};
use crate::remap_daemon::{is_daemon_running, spawn_capture_thread};
use crate::sense::{SYSTEM_TOGGLES, THERMAL_PROFILES, Telemetry};
use crate::shortcuts::{
    is_gnome_available, list_system_shortcuts, sync_custom_shortcuts_to_gnome,
};
use crate::worker::{WorkerCommand, WorkerEvent, WorkerHandle, spawn_worker};
use cpui::{App, BaseColor, Color, IconName, Options, Rect, Style, Theme, Ui, Waker};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuiTab {
    Dashboard,
    Lighting,
    Hardware,
    Remaps,
    Shortcuts,
    Conflicts,
    Service,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetKind {
    KeyCombo,
    OpenPredatorSense,
    RunCommand,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FanMode {
    Auto,
    Max,
    Custom,
}

const LIGHTING_TARGETS: &[(&str, &str)] = &[
    ("all", "All Zones"),
    ("keyboard", "Keyboard"),
    ("magkey", "MagKey WASD"),
    ("lightbar", "Rear Lightbar"),
    ("cover_logo", "Cover Logo"),
    ("base_logo", "Base Logo"),
];

pub struct PredatorGuiApp {
    demo: bool,
    worker: WorkerHandle,
    telemetry: Telemetry,
    lighting: AppState,
    selected_target: String,
    custom_hex: String,
    brightness: u8,
    anim_speed: u8,
    fan_mode: FanMode,
    cpu_fan_pct: u8,
    gpu_fan_pct: u8,
    brightness_hold_until: Option<Instant>,
    speed_hold_until: Option<Instant>,
    fans_hold_until: Option<Instant>,
    keymaps_path: PathBuf,
    config: KeymapConfig,
    system_shortcuts: Vec<SystemShortcut>,
    conflicts: Vec<Conflict>,
    tab: GuiTab,
    status_msg: String,
    status_is_err: bool,
    new_name: String,
    new_source: String,
    new_target_kind: TargetKind,
    new_target_val: String,
    capture_rx: Option<Receiver<Result<KeyCombo, String>>>,
    sc_name: String,
    sc_binding: String,
    sc_command: String,
    sc_filter: String,
    daemon_running: bool,
    gnome_available: bool,
}

impl Drop for PredatorGuiApp {
    fn drop(&mut self) {
        let _ = self.worker.tx.send(WorkerCommand::Shutdown);
    }
}

impl PredatorGuiApp {
    pub fn new(demo: bool, config_path: Option<PathBuf>, keymaps_path: PathBuf) -> Self {
        let worker = spawn_worker(demo, config_path);
        let config = KeymapConfig::load(&keymaps_path);
        let gnome_available = is_gnome_available();
        let system_shortcuts = list_system_shortcuts();
        let conflicts = detect_conflicts(&config, &system_shortcuts);
        let daemon_running = is_daemon_running();
        Self {
            demo,
            worker,
            telemetry: Telemetry::default(),
            lighting: AppState::default(),
            selected_target: "all".to_string(),
            custom_hex: "#00AEC7".to_string(),
            brightness: 10,
            anim_speed: 5,
            fan_mode: FanMode::Auto,
            cpu_fan_pct: 50,
            gpu_fan_pct: 50,
            brightness_hold_until: None,
            speed_hold_until: None,
            fans_hold_until: None,
            keymaps_path,
            config,
            system_shortcuts,
            conflicts,
            tab: GuiTab::Dashboard,
            status_msg: if demo {
                "Demo mode · simulated PH16-72".to_string()
            } else {
                "All systems nominal".to_string()
            },
            status_is_err: false,
            new_name: String::new(),
            new_source: "KEY_PROG1".to_string(),
            new_target_kind: TargetKind::OpenPredatorSense,
            new_target_val: "Escape".to_string(),
            capture_rx: None,
            sc_name: String::new(),
            sc_binding: "<Super><Shift>p".to_string(),
            sc_command: "predator-sense --gui".to_string(),
            sc_filter: String::new(),
            daemon_running,
            gnome_available,
        }
    }

    fn drain_worker_events(&mut self) {
        let now = Instant::now();
        while let Ok(evt) = self.worker.rx.try_recv() {
            match evt {
                WorkerEvent::Telemetry(t) => {
                    let fans_held = self.fans_hold_until.is_some_and(|until| now < until);
                    if !fans_held
                        && let Some((c, g)) = t.fan_speed_pct
                    {
                        if c == 0 && g == 0 {
                            self.fan_mode = FanMode::Auto;
                        } else if c == 100 && g == 100 {
                            self.fan_mode = FanMode::Max;
                            self.cpu_fan_pct = 100;
                            self.gpu_fan_pct = 100;
                        } else {
                            self.fan_mode = FanMode::Custom;
                            self.cpu_fan_pct = c;
                            self.gpu_fan_pct = g;
                        }
                    }
                    self.telemetry = t;
                }
                WorkerEvent::LightingState(s) => {
                    let b_held = self
                        .brightness_hold_until
                        .is_some_and(|until| now < until);
                    let s_held = self.speed_hold_until.is_some_and(|until| now < until);
                    if !b_held {
                        self.brightness = s.brightness;
                    }
                    if !s_held {
                        self.anim_speed = s.anim_speed;
                    }
                    self.lighting = s;
                }
                WorkerEvent::Doctor(_) => {}
                WorkerEvent::Toast { message, is_error } => {
                    self.status_msg = message;
                    self.status_is_err = is_error;
                }
            }
        }
    }

    fn save_keymaps(&mut self) {
        match self.config.save(&self.keymaps_path) {
            Ok(()) => {
                self.conflicts = detect_conflicts(&self.config, &self.system_shortcuts);
            }
            Err(e) => {
                self.status_msg = e;
                self.status_is_err = true;
            }
        }
    }

    fn refresh_system_shortcuts(&mut self) {
        self.system_shortcuts = list_system_shortcuts();
        self.conflicts = detect_conflicts(&self.config, &self.system_shortcuts);
        self.daemon_running = is_daemon_running();
    }

    fn start_key_capture(&mut self, waker: Waker) {
        let rx = spawn_capture_thread(Duration::from_secs(10));
        let (fwd_tx, fwd_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            if let Ok(res) = rx.recv() {
                let _ = fwd_tx.send(res);
                waker.wake();
            }
        });
        self.capture_rx = Some(fwd_rx);
        self.status_msg = "Listening for key or chord (10s timeout)...".to_string();
        self.status_is_err = false;
    }

    fn poll_capture(&mut self) {
        let Some(ref rx) = self.capture_rx else {
            return;
        };
        if let Ok(res) = rx.try_recv() {
            self.capture_rx = None;
            match res {
                Ok(combo) => {
                    self.new_source = combo.display_string();
                    self.status_msg = format!("Captured: {}", self.new_source);
                    self.status_is_err = false;
                }
                Err(e) => {
                    self.status_msg = e;
                    self.status_is_err = true;
                }
            }
        }
    }

    fn add_preset_predator_sense(&mut self) {
        if self.config.remaps.iter().any(|r| r.id == "predator-sense-key") {
            self.status_msg = "PredatorSense key remap already exists.".to_string();
            self.status_is_err = false;
            return;
        }
        self.config.remaps.push(RemapRule {
            id: "predator-sense-key".to_string(),
            name: "PredatorSense Key → Open PredatorSense".to_string(),
            enabled: true,
            source: KeyCombo::single("KEY_PROG1"),
            target: RemapTarget::OpenPredatorSense,
        });
        self.save_keymaps();
        self.status_msg = "Added PredatorSense Key → Open PredatorSense (CPUI).".to_string();
        self.status_is_err = false;
    }

    fn add_preset_copilot(&mut self) {
        let id = format!("copilot-{}", self.config.remaps.len() + 1);
        self.config.remaps.push(RemapRule {
            id,
            name: "Copilot Key → Ctrl+Space".to_string(),
            enabled: true,
            source: KeyCombo::copilot_chord(),
            target: RemapTarget::KeyCombo {
                combo: KeyCombo::parse("Ctrl+Space").unwrap(),
            },
        });
        self.save_keymaps();
        self.status_msg = "Added Copilot (Super+Shift+F23) → Ctrl+Space.".to_string();
        self.status_is_err = false;
    }

    fn add_preset_capslock_esc(&mut self) {
        let id = format!("capslock-{}", self.config.remaps.len() + 1);
        self.config.remaps.push(RemapRule {
            id,
            name: "Caps Lock → Escape".to_string(),
            enabled: true,
            source: KeyCombo::single("KEY_CAPSLOCK"),
            target: RemapTarget::KeyCombo {
                combo: KeyCombo::single("KEY_ESC"),
            },
        });
        self.save_keymaps();
        self.status_msg = "Added Caps Lock → Escape.".to_string();
        self.status_is_err = false;
    }

    fn add_custom_remap(&mut self) {
        let src = match KeyCombo::parse(&self.new_source) {
            Ok(c) => c,
            Err(e) => {
                self.status_msg = format!("Invalid source key: {e}");
                self.status_is_err = true;
                return;
            }
        };

        let target = match self.new_target_kind {
            TargetKind::KeyCombo => match KeyCombo::parse(&self.new_target_val) {
                Ok(c) => RemapTarget::KeyCombo { combo: c },
                Err(e) => {
                    self.status_msg = format!("Invalid target key: {e}");
                    self.status_is_err = true;
                    return;
                }
            },
            TargetKind::OpenPredatorSense => RemapTarget::OpenPredatorSense,
            TargetKind::RunCommand => {
                let cmd = self.new_target_val.trim();
                if cmd.is_empty() {
                    self.status_msg = "Command cannot be empty.".to_string();
                    self.status_is_err = true;
                    return;
                }
                RemapTarget::RunCommand {
                    command: cmd.to_string(),
                }
            }
            TargetKind::Disabled => RemapTarget::Disabled,
        };

        let name = if self.new_name.trim().is_empty() {
            format!("{} → {}", src.display_string(), target.display_string())
        } else {
            self.new_name.trim().to_string()
        };
        let id = format!("remap-{}", self.config.remaps.len() + 1);
        self.config.remaps.push(RemapRule {
            id,
            name: name.clone(),
            enabled: true,
            source: src,
            target,
        });
        self.new_name.clear();
        self.save_keymaps();
        self.status_msg = format!("Added remap: {name}");
        self.status_is_err = false;
    }

    fn add_and_hook_shortcut(&mut self) {
        let combo = match KeyCombo::parse(&self.sc_binding) {
            Ok(c) => c,
            Err(e) => {
                self.status_msg = format!("Invalid shortcut binding: {e}");
                self.status_is_err = true;
                return;
            }
        };
        let cmd = self.sc_command.trim().to_string();
        if cmd.is_empty() {
            self.status_msg = "Shortcut command cannot be empty.".to_string();
            self.status_is_err = true;
            return;
        }
        let name = if self.sc_name.trim().is_empty() {
            format!("Shortcut {}", combo.display_string())
        } else {
            self.sc_name.trim().to_string()
        };
        let gnome_accel = combo.to_gnome_accel();
        let id = format!("sc-{}", self.config.custom_shortcuts.len() + 1);

        let mut candidate = self.config.clone();
        candidate.custom_shortcuts.push(CustomShortcut {
            id: id.clone(),
            name: name.clone(),
            binding: gnome_accel.clone(),
            command: cmd,
            enabled: true,
        });
        let new_conflicts = detect_conflicts(&candidate, &self.system_shortcuts);

        self.config = candidate;
        self.save_keymaps();

        if self.gnome_available {
            match sync_custom_shortcuts_to_gnome(&self.config.custom_shortcuts) {
                Ok(n) => {
                    self.refresh_system_shortcuts();
                    if new_conflicts.is_empty() {
                        self.status_msg =
                            format!("Hooked '{name}' ({gnome_accel}) into GNOME ({n} active).");
                        self.status_is_err = false;
                    } else {
                        self.status_msg = format!(
                            "Hooked '{name}' ({gnome_accel}), but {} conflict(s) detected!",
                            new_conflicts.len()
                        );
                        self.status_is_err = true;
                    }
                }
                Err(e) => {
                    self.status_msg = e;
                    self.status_is_err = true;
                }
            }
        } else {
            self.status_msg = format!("Saved shortcut '{name}' ({gnome_accel}) to keymaps.json.");
            self.status_is_err = false;
        }
        self.sc_name.clear();
    }

    fn rgb_color(rgb: Rgb) -> Color {
        Color::hex(((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32))
    }

    fn card_style(ui: &Ui<'_>) -> Style {
        let t = ui.theme();
        Style::column()
            .w_fill()
            .p(16)
            .gap(12)
            .rounded(10)
            .bg(t.surface)
            .border(1.0, t.border)
    }

    fn render_keycaps(ui: &mut Ui<'_>, tokens: &[String]) {
        ui.row().gap(4).children(|ui| {
            for (idx, tok) in tokens.iter().enumerate() {
                if idx > 0 {
                    ui.text("+").muted();
                }
                ui.kbd(tok);
            }
        });
    }

    fn temp_color(temp: f32) -> Color {
        if temp >= 82.0 {
            Color::hex(0xEF4444)
        } else if temp >= 68.0 {
            Color::hex(0xF59E0B)
        } else {
            Color::hex(0x00AEC7)
        }
    }

    fn render_kpi_card(
        &self,
        ui: &mut Ui<'_>,
        label: &str,
        value: String,
        sub: String,
        fraction: f32,
        bar_color: Color,
    ) {
        let card = Self::card_style(ui).w_fill();
        ui.container(card).children(|ui| {
            ui.text(label).muted();
            ui.heading(value);
            ui.canvas(140, 6).paint(move |p| {
                let (w, h) = p.size();
                let bg = p.theme().muted;
                p.rounded(Rect::new(0.0, 0.0, w, h), 3.0, bg);
                let fill_w = (w * fraction.clamp(0.0, 1.0)).max(0.0);
                if fill_w > 0.0 {
                    p.rounded(Rect::new(0.0, 0.0, fill_w, h), 3.0, bar_color);
                }
            });
            ui.text(sub).muted();
        });
    }

    fn render_dashboard_tab(&mut self, ui: &mut Ui<'_>) {
        let card = Self::card_style(ui);

        ui.scroll().h_fill().w_fill().children(|ui| {
            ui.column().w_fill().gap(16).children(|ui| {
                // 4-Card Telemetry KPI Grid
                ui.row().w_fill().gap(12).children(|ui| {
                    let cpu_t = self.telemetry.cpu_temp_c.unwrap_or(0.0);
                    let cpu_u = self.telemetry.cpu_usage_pct.unwrap_or(0.0);
                    self.render_kpi_card(
                        ui,
                        "CPU THERMALS",
                        self.telemetry
                            .cpu_temp_c
                            .map(|t| format!("{t:.0}°C"))
                            .unwrap_or_else(|| "—".into()),
                        format!("Load {cpu_u:.0}%"),
                        cpu_t / 100.0,
                        Self::temp_color(cpu_t),
                    );

                    let gpu_t = self.telemetry.gpu_temp_c.unwrap_or(0.0);
                    let gpu_u = self.telemetry.gpu_util_pct.unwrap_or(0.0);
                    self.render_kpi_card(
                        ui,
                        "GPU THERMALS",
                        self.telemetry
                            .gpu_temp_c
                            .map(|t| format!("{t:.0}°C"))
                            .unwrap_or_else(|| "—".into()),
                        format!("Util {gpu_u:.0}%"),
                        gpu_t / 100.0,
                        Self::temp_color(gpu_t),
                    );

                    let c_rpm = self.telemetry.cpu_fan_rpm.unwrap_or(0);
                    let g_rpm = self.telemetry.gpu_fan_rpm.unwrap_or(0);
                    self.render_kpi_card(
                        ui,
                        "COOLING FANS",
                        format!("{c_rpm} RPM"),
                        format!("GPU {g_rpm} RPM"),
                        (c_rpm.max(g_rpm) as f32) / 6000.0,
                        Color::hex(0x00AEC7),
                    );

                    let bat = self.telemetry.battery_pct.unwrap_or(0);
                    let bat_st = self
                        .telemetry
                        .battery_status
                        .as_deref()
                        .unwrap_or("AC")
                        .to_string();
                    self.render_kpi_card(
                        ui,
                        "POWER",
                        self.telemetry
                            .battery_pct
                            .map(|b| format!("{b}%"))
                            .unwrap_or_else(|| "—".into()),
                        bat_st,
                        (bat as f32) / 100.0,
                        Color::hex(0x22C55E),
                    );
                });

                // Thermal Profile Segmented Control
                ui.container(card).children(|ui| {
                    ui.row().w_fill().gap(8).children(|ui| {
                        ui.text("Performance Profile");
                        ui.spacer();
                        let cur = self
                            .telemetry
                            .profile
                            .as_deref()
                            .unwrap_or("balanced")
                            .to_uppercase();
                        ui.badge(cur);
                    });
                    ui.text("Controls ACPI power limits, CPU/GPU boost headroom, and acoustic targets.")
                        .muted();
                    let mut selected_prof = self
                        .telemetry
                        .profile
                        .clone()
                        .unwrap_or_else(|| "balanced".to_string());
                    let changed = ui.segmented(&mut selected_prof).w_fill().children(|s| {
                        for &(id, _, _) in THERMAL_PROFILES {
                            let label = match id {
                                "eco" => "Eco",
                                "quiet" => "Quiet",
                                "balanced" => "Balanced",
                                "performance" => "Performance",
                                "turbo" => "Turbo",
                                _ => id,
                            };
                            s.item(id.to_string(), label);
                        }
                    });
                    if changed {
                        let _ = self
                            .worker
                            .tx
                            .send(WorkerCommand::SetProfile(selected_prof));
                    }
                });

                // Fan Control Card
                ui.container(card).children(|ui| {
                    ui.row().w_fill().gap(8).children(|ui| {
                        ui.text("Fan Curve & Speed");
                        ui.spacer();
                        let mode_label = match self.fan_mode {
                            FanMode::Auto => "Auto",
                            FanMode::Max => "Max 100%",
                            FanMode::Custom => "Custom",
                        };
                        ui.badge(mode_label);
                    });

                    let mut fm = self.fan_mode;
                    let f_changed = ui.segmented(&mut fm).children(|s| {
                        s.item(FanMode::Auto, "Auto");
                        s.item(FanMode::Max, "Max (100%)");
                        s.item(FanMode::Custom, "Custom");
                    });
                    if f_changed {
                        self.fan_mode = fm;
                        match fm {
                            FanMode::Auto => {
                                let _ = self.worker.tx.send(WorkerCommand::SetFans(0, 0));
                            }
                            FanMode::Max => {
                                self.cpu_fan_pct = 100;
                                self.gpu_fan_pct = 100;
                                let _ = self.worker.tx.send(WorkerCommand::SetFans(100, 100));
                            }
                            FanMode::Custom => {
                                let _ = self
                                    .worker
                                    .tx
                                    .send(WorkerCommand::SetFans(self.cpu_fan_pct, self.gpu_fan_pct));
                            }
                        }
                    }

                    ui.row().w_fill().gap(16).children(|ui| {
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text(format_args!("CPU Fan: {}%", self.cpu_fan_pct))
                                .muted();
                            if ui.slider(&mut self.cpu_fan_pct, 20..=100).changed() {
                                self.fan_mode = FanMode::Custom;
                                self.fans_hold_until =
                                    Some(Instant::now() + Duration::from_millis(1200));
                                let _ = self
                                    .worker
                                    .tx
                                    .send(WorkerCommand::SetFans(self.cpu_fan_pct, self.gpu_fan_pct));
                            }
                        });
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text(format_args!("GPU Fan: {}%", self.gpu_fan_pct))
                                .muted();
                            if ui.slider(&mut self.gpu_fan_pct, 20..=100).changed() {
                                self.fan_mode = FanMode::Custom;
                                self.fans_hold_until =
                                    Some(Instant::now() + Duration::from_millis(1200));
                                let _ = self
                                    .worker
                                    .tx
                                    .send(WorkerCommand::SetFans(self.cpu_fan_pct, self.gpu_fan_pct));
                            }
                        });
                    });
                });
            });
        });
    }

    fn render_chassis_preview(&self, ui: &mut Ui<'_>) {
        let lb = self.lighting.lightbar_zones;
        let cover = self.lighting.cover_logo_zones;
        let base = self.lighting.base_logo_rgb;
        let kb = self.lighting.kb_zones.unwrap_or([self.lighting.kb_rgb; 4]);
        let mag = self.lighting.mag_rgb;

        ui.row().w_fill().gap(16).children(|ui| {
            // Left: Top Deck View (Keyboard + Numpad + WASD + Touchpad + Bottom-Right Base Logo)
            ui.column().w_fill().gap(6).children(|ui| {
                ui.text("Top Deck · Keyboard (4Z) · MagKey WASD · Base Logo")
                    .muted();
                ui.canvas(420, 152).paint(move |p| {
                    let (w, h) = p.size();
                    let muted = p.theme().muted;
                    let deck_bg = Color::hex(0x14171E);
                    let key_gap = Color::hex(0x0D0F14);

                    // Laptop deck silhouette
                    p.rounded(Rect::new(0.0, 0.0, w, h), 8.0, deck_bg);
                    p.rounded(Rect::new(1.0, 1.0, w - 2.0, h - 2.0), 7.0, muted);
                    p.rounded(Rect::new(2.0, 2.0, w - 4.0, h - 4.0), 6.0, deck_bg);

                    // Keyboard recess (top half, leaving palmrest below)
                    let kb_x = 14.0;
                    let kb_y = 12.0;
                    let kb_w = w - 28.0;
                    let kb_h = 84.0;
                    p.rounded(
                        Rect::new(kb_x - 2.0, kb_y - 2.0, kb_w + 4.0, kb_h + 4.0),
                        5.0,
                        key_gap,
                    );

                    // 4 Keyboard Zones (Zones 0..3: Left, Mid-Left, Mid-Right, Numpad)
                    let main_w = kb_w * 0.78;
                    let numpad_x = kb_x + main_w + 6.0;
                    let numpad_w = kb_w - main_w - 6.0;
                    let main_zone_w = main_w / 3.0;

                    for (i, rgb) in kb.iter().take(3).enumerate() {
                        let x = kb_x + (i as f32) * main_zone_w;
                        p.rounded(
                            Rect::new(x + 1.0, kb_y, main_zone_w - 2.0, kb_h),
                            3.0,
                            Self::rgb_color(*rgb),
                        );
                    }
                    // Zone 3: Numpad on the right
                    p.rounded(
                        Rect::new(numpad_x, kb_y, numpad_w, kb_h),
                        3.0,
                        Self::rgb_color(kb[3]),
                    );

                    // Keycap grid lines (6 rows x 15 main cols + 4 numpad cols) for realistic keyboard look
                    let rows = 6;
                    let row_h = kb_h / (rows as f32);
                    for r in 1..rows {
                        let y = kb_y + (r as f32) * row_h;
                        p.rect(Rect::new(kb_x, y - 1.0, kb_w, 2.0), key_gap);
                    }
                    let main_cols = 14;
                    let col_w = main_w / (main_cols as f32);
                    for c in 1..main_cols {
                        let x = kb_x + (c as f32) * col_w;
                        p.rect(Rect::new(x - 1.0, kb_y, 2.0, kb_h - row_h), key_gap);
                    }
                    let num_cols = 4;
                    let ncol_w = numpad_w / (num_cols as f32);
                    for c in 1..num_cols {
                        let x = numpad_x + (c as f32) * ncol_w;
                        p.rect(Rect::new(x - 1.0, kb_y, 2.0, kb_h), key_gap);
                    }

                    // MagKey WASD cluster (W on row 2 col 2, A/S/D on row 3 cols 1.5..4.5)
                    let mag_c = Self::rgb_color(mag);
                    p.rounded(
                        Rect::new(kb_x + col_w * 2.0 + 1.0, kb_y + row_h * 2.0 + 1.0, col_w - 2.0, row_h - 3.0),
                        2.0,
                        mag_c,
                    );
                    for k in 0..3 {
                        let x = kb_x + col_w * (1.2 + k as f32) + 1.0;
                        p.rounded(
                            Rect::new(x, kb_y + row_h * 3.0 + 1.0, col_w - 2.0, row_h - 3.0),
                            2.0,
                            mag_c,
                        );
                    }

                    // PredatorSense key indicator (top-left of numpad)
                    p.rounded(
                        Rect::new(numpad_x + 2.0, kb_y + 2.0, ncol_w - 4.0, row_h - 4.0),
                        2.0,
                        Color::hex(0x00AEC7),
                    );

                    // Centered Touchpad
                    let tp_w = w * 0.34;
                    let tp_h = 38.0;
                    let tp_x = w * 0.42 - tp_w * 0.5;
                    let tp_y = kb_y + kb_h + 10.0;
                    p.rounded(Rect::new(tp_x, tp_y, tp_w, tp_h), 5.0, Color::hex(0x1E222D));

                    // Base Logo (bottom-right palmrest, below Numpad!)
                    let bl_x = numpad_x + numpad_w * 0.48;
                    let bl_y = tp_y + 12.0;
                    let bl_c = Self::rgb_color(base);
                    p.rounded(Rect::new(bl_x - 7.0, bl_y, 4.0, 13.0), 1.5, bl_c);
                    p.rounded(Rect::new(bl_x - 1.5, bl_y - 2.0, 4.0, 16.0), 1.5, bl_c);
                    p.rounded(Rect::new(bl_x + 4.0, bl_y, 4.0, 13.0), 1.5, bl_c);
                });
            });

            // Right: Rear & Display Lid View (Centered 3-Zone Cover Logo + 7-Zone Rear Lightbar)
            ui.column().w_fill().gap(6).children(|ui| {
                ui.text("Lid & Rear · Cover Logo (3Z) · Rear Lightbar (7Z)")
                    .muted();
                ui.canvas(320, 152).paint(move |p| {
                    let (w, h) = p.size();
                    let muted = p.theme().muted;
                    let lid_bg = Color::hex(0x14171E);

                    // Display lid outer shell
                    p.rounded(Rect::new(0.0, 0.0, w, h - 24.0), 8.0, muted);
                    p.rounded(Rect::new(2.0, 2.0, w - 4.0, h - 28.0), 6.0, lid_bg);

                    // Centered 3-Zone Predator Cover Logo (Left Wing, Crown, Right Wing)
                    let cx = w * 0.5;
                    let cy = (h - 24.0) * 0.44;
                    // Left Wing
                    p.rounded(
                        Rect::new(cx - 22.0, cy - 18.0, 10.0, 32.0),
                        3.0,
                        Self::rgb_color(cover[0]),
                    );
                    // Crown (center)
                    p.rounded(
                        Rect::new(cx - 6.0, cy - 24.0, 12.0, 42.0),
                        3.0,
                        Self::rgb_color(cover[1]),
                    );
                    // Right Wing
                    p.rounded(
                        Rect::new(cx + 12.0, cy - 18.0, 10.0, 32.0),
                        3.0,
                        Self::rgb_color(cover[2]),
                    );

                    // Rear Exhaust Shelf + 7-Zone Lightbar
                    p.rounded(Rect::new(0.0, h - 20.0, w, 20.0), 5.0, Color::hex(0x1B1F29));
                    let lb_pad = 12.0;
                    let lb_w = (w - lb_pad * 2.0) / 7.0;
                    for (i, rgb) in lb.iter().enumerate() {
                        let x = lb_pad + (i as f32) * lb_w;
                        p.rounded(
                            Rect::new(x + 1.5, h - 14.0, lb_w - 3.0, 8.0),
                            3.0,
                            Self::rgb_color(*rgb),
                        );
                    }
                });
            });
        });
    }

    fn render_lighting_tab(&mut self, ui: &mut Ui<'_>) {
        let card = Self::card_style(ui);

        ui.scroll().h_fill().w_fill().children(|ui| {
            ui.column().w_fill().gap(16).children(|ui| {
                // Hardware Lighting Schematic Card
                ui.container(card).children(|ui| {
                    ui.row().w_fill().gap(8).children(|ui| {
                        ui.text("PH16-72 Chassis & Keyboard Map");
                        ui.spacer();
                        if ui
                            .button("Sync Wallpaper")
                            .icon(IconName::Palette)
                            .clicked()
                        {
                            let _ = self.worker.tx.send(WorkerCommand::SyncWallpaper(None));
                        }
                    });
                    self.render_chassis_preview(ui);
                });

                // Brightness & Speed Card
                ui.container(card).children(|ui| {
                    ui.text("Global Intensity & Effect Speed");
                    ui.row().w_fill().gap(16).children(|ui| {
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text(format_args!("Brightness: {}/10", self.brightness))
                                .muted();
                            if ui.slider(&mut self.brightness, 0..=10).w_fill().changed() {
                                self.brightness_hold_until =
                                    Some(Instant::now() + Duration::from_millis(1200));
                                let _ = self
                                    .worker
                                    .tx
                                    .send(WorkerCommand::SetBrightness(self.brightness));
                            }
                        });
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text(format_args!("Animation Speed: {}/9", self.anim_speed))
                                .muted();
                            if ui.slider(&mut self.anim_speed, 1..=9).w_fill().changed() {
                                self.speed_hold_until =
                                    Some(Instant::now() + Duration::from_millis(1200));
                                let _ = self
                                    .worker
                                    .tx
                                    .send(WorkerCommand::SetAnimSpeed(self.anim_speed));
                            }
                        });
                    });
                });

                // Color & Zone Studio
                ui.container(card).children(|ui| {
                    ui.text("Zone Color Studio");
                    ui.row().w_fill().gap(10).children(|ui| {
                        let targets: Vec<(String, &str)> = LIGHTING_TARGETS
                            .iter()
                            .map(|&(k, l)| (k.to_string(), l))
                            .collect();
                        ui.select(&mut self.selected_target, &targets);

                        let preview_rgb = parse_color(&self.custom_hex).unwrap_or([0, 174, 199]);
                        ui.canvas(30, 30).paint(move |p| {
                            let (w, h) = p.size();
                            p.rounded(
                                Rect::new(0.0, 0.0, w, h),
                                6.0,
                                Self::rgb_color(preview_rgb),
                            );
                        });

                        ui.text_input(&mut self.custom_hex)
                            .placeholder("#RRGGBB");
                        if ui
                            .button("Apply Color")
                            .primary()
                            .icon(IconName::Check)
                            .clicked()
                        {
                            match parse_color(&self.custom_hex) {
                                Ok(rgb) => {
                                    let _ = self.worker.tx.send(WorkerCommand::SetZoneColor {
                                        target: self.selected_target.clone(),
                                        rgb,
                                    });
                                }
                                Err(e) => {
                                    self.status_msg = e;
                                    self.status_is_err = true;
                                }
                            }
                        }
                    });

                    ui.flow().gap(8).children(|ui| {
                        for &(name, rgb) in SWATCH_PRESETS {
                            ui.key(name, |ui| {
                                ui.row().gap(6).children(|ui| {
                                    ui.canvas(14, 14).paint(move |p| {
                                        let (w, h) = p.size();
                                        p.rounded(
                                            Rect::new(0.0, 0.0, w, h),
                                            7.0,
                                            Self::rgb_color(rgb),
                                        );
                                    });
                                    if ui.button(name).clicked() {
                                        self.custom_hex = rgb_to_hex(rgb);
                                        let _ = self.worker.tx.send(WorkerCommand::SetZoneColor {
                                            target: self.selected_target.clone(),
                                            rgb,
                                        });
                                    }
                                });
                            });
                        }
                    });
                });

                // Hardware Animation Modes
                ui.container(card).children(|ui| {
                    ui.text("Device Lighting Modes");
                    ui.row().w_fill().gap(12).children(|ui| {
                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text("Keyboard").muted();
                            let kb_opts: Vec<(String, &str)> = KEYBOARD_MODES
                                .iter()
                                .map(|&(m, _)| (m.to_string(), m))
                                .collect();
                            let mut kb_m = self.lighting.kb_mode.clone();
                            if ui.select(&mut kb_m, &kb_opts).w_fill().changed() {
                                let _ = self.worker.tx.send(WorkerCommand::SetKeyboardMode {
                                    mode: kb_m,
                                    speed: self.anim_speed,
                                });
                            }
                        });

                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text("Rear Lightbar").muted();
                            let lb_opts: Vec<(String, &str)> = EC_LIGHTBAR_MODES
                                .iter()
                                .map(|&(m, _)| (m.to_string(), m))
                                .collect();
                            let mut lb_m = self.lighting.lightbar_mode.clone();
                            if ui.select(&mut lb_m, &lb_opts).w_fill().changed() {
                                let _ = self.worker.tx.send(WorkerCommand::SetLightbarMode {
                                    mode: lb_m,
                                    speed: self.anim_speed,
                                });
                            }
                        });

                        ui.column().w_fill().gap(4).children(|ui| {
                            ui.text("Cover Logo").muted();
                            let cl_opts: Vec<(String, &str)> = DARFON_MODES
                                .iter()
                                .map(|&(m, _)| (m.to_string(), m))
                                .collect();
                            let mut cl_m = self.lighting.cover_logo_mode.clone();
                            if ui.select(&mut cl_m, &cl_opts).w_fill().changed() {
                                let _ = self.worker.tx.send(WorkerCommand::SetCoverLogoMode {
                                    mode: cl_m,
                                    speed: self.anim_speed,
                                });
                            }
                        });
                    });
                });
            });
        });
    }

    fn render_hardware_tab(&mut self, ui: &mut Ui<'_>) {
        let card = Self::card_style(ui);
        ui.scroll().h_fill().w_fill().children(|ui| {
            ui.column().w_fill().gap(10).children(|ui| {
                for &(key, label, desc) in SYSTEM_TOGGLES {
                    ui.key(key, |ui| {
                        ui.container(card).children(|ui| {
                            ui.row().w_fill().gap(12).children(|ui| {
                                ui.column().w_fill().gap(2).children(|ui| {
                                    ui.text(label);
                                    ui.text(desc).muted();
                                });
                                ui.spacer();
                                let mut cur = self
                                    .telemetry
                                    .toggles
                                    .iter()
                                    .find(|(k, _)| k == key)
                                    .and_then(|(_, v)| *v)
                                    .unwrap_or(false);
                                if ui.switch(&mut cur, "").changed() {
                                    let _ = self
                                        .worker
                                        .tx
                                        .send(WorkerCommand::SetToggle(key.to_string(), cur));
                                }
                            });
                        });
                    });
                }
            });
        });
    }

    fn render_remaps_tab(&mut self, ui: &mut Ui<'_>) {
        let waker = ui.waker();
        let card = Self::card_style(ui);

        ui.flow().gap(8).children(|ui| {
            ui.text("Quick Presets:").muted();
            if ui
                .button("PredatorSense → Open CPUI")
                .icon(IconName::Zap)
                .clicked()
            {
                self.add_preset_predator_sense();
            }
            if ui
                .button("Copilot → Ctrl+Space")
                .icon(IconName::Keyboard)
                .clicked()
            {
                self.add_preset_copilot();
            }
            if ui.button("CapsLock → Escape").clicked() {
                self.add_preset_capslock_esc();
            }
        });

        ui.container(card).children(|ui| {
            ui.text("Create Key / Chord Remap");
            ui.row().w_fill().gap(8).children(|ui| {
                ui.text_input(&mut self.new_name)
                    .placeholder("Rule name (optional)");
                ui.text_input(&mut self.new_source)
                    .placeholder("Source (e.g. KEY_PROG1, Super+Shift+F23)");
                let cap_label = if self.capture_rx.is_some() {
                    "Listening..."
                } else {
                    "Capture Key"
                };
                if ui.button(cap_label).icon(IconName::Keyboard).clicked()
                    && self.capture_rx.is_none()
                {
                    self.start_key_capture(waker);
                }
            });
            ui.row().w_fill().gap(8).children(|ui| {
                let kinds = [
                    (TargetKind::OpenPredatorSense, "Open PredatorSense (CPUI)"),
                    (TargetKind::KeyCombo, "Remap to Key / Chord"),
                    (TargetKind::RunCommand, "Run Command"),
                    (TargetKind::Disabled, "Disable Key"),
                ];
                ui.select(&mut self.new_target_kind, &kinds);
                if matches!(
                    self.new_target_kind,
                    TargetKind::KeyCombo | TargetKind::RunCommand
                ) {
                    let ph = if self.new_target_kind == TargetKind::KeyCombo {
                        "Target (e.g. Escape, Ctrl+Space)"
                    } else {
                        "Shell command (e.g. ghostty)"
                    };
                    ui.text_input(&mut self.new_target_val).placeholder(ph);
                }
                if ui
                    .button("Add Remap")
                    .primary()
                    .icon(IconName::Plus)
                    .clicked()
                {
                    self.add_custom_remap();
                }
            });
        });

        if self.config.remaps.is_empty() {
            ui.container(card).children(|ui| {
                ui.text("No key remaps configured yet.");
                ui.text("Use a preset above or capture any key on your keyboard.")
                    .muted();
            });
            return;
        }

        let mut toggle_idx: Option<usize> = None;
        let mut delete_idx: Option<usize> = None;

        ui.scroll().h_fill().w_fill().children(|ui| {
            ui.column().w_fill().gap(8).children(|ui| {
                for (idx, rule) in self.config.remaps.iter().enumerate() {
                    ui.key(rule.id.as_str(), |ui| {
                        ui.container(card).children(|ui| {
                            ui.row().w_fill().gap(10).children(|ui| {
                                let mut en = rule.enabled;
                                if ui.switch(&mut en, "").changed() {
                                    toggle_idx = Some(idx);
                                }
                                Self::render_keycaps(ui, &rule.source.keycap_tokens());
                                ui.text("→").muted();
                                match &rule.target {
                                    RemapTarget::KeyCombo { combo } => {
                                        Self::render_keycaps(ui, &combo.keycap_tokens());
                                    }
                                    other => {
                                        ui.badge(other.display_string());
                                    }
                                }
                                ui.text(&rule.name).muted();
                                ui.spacer();
                                if ui
                                    .button("Delete")
                                    .danger()
                                    .icon(IconName::Trash)
                                    .clicked()
                                {
                                    delete_idx = Some(idx);
                                }
                            });
                        });
                    });
                }
            });
        });

        if let Some(i) = toggle_idx {
            self.config.remaps[i].enabled = !self.config.remaps[i].enabled;
            self.save_keymaps();
        }
        if let Some(i) = delete_idx {
            let removed = self.config.remaps.remove(i);
            self.save_keymaps();
            self.status_msg = format!("Removed remap '{}'", removed.name);
            self.status_is_err = false;
        }
    }

    fn render_shortcuts_tab(&mut self, ui: &mut Ui<'_>) {
        let card = Self::card_style(ui);
        ui.container(card).children(|ui| {
            ui.row().gap(8).children(|ui| {
                ui.text("Hook System Keyboard Shortcut");
                if self.gnome_available {
                    ui.badge("GNOME Settings")
                        .icon(IconName::ShieldCheck)
                        .success();
                } else {
                    ui.badge("Local keymaps.json").warning();
                }
            });
            ui.row().w_fill().gap(8).children(|ui| {
                ui.text_input(&mut self.sc_name)
                    .placeholder("Name (e.g. Open PredatorSense)");
                ui.text_input(&mut self.sc_binding)
                    .placeholder("Binding (e.g. <Super><Shift>p)");
                ui.text_input(&mut self.sc_command)
                    .placeholder("Command (e.g. predator-sense --gui)");
                if ui
                    .button("Add & Hook")
                    .primary()
                    .icon(IconName::Plus)
                    .clicked()
                {
                    self.add_and_hook_shortcut();
                }
            });
        });

        let mut delete_sc: Option<usize> = None;
        if !self.config.custom_shortcuts.is_empty() {
            ui.text("Managed Custom Shortcuts").muted();
            for (idx, cs) in self.config.custom_shortcuts.iter().enumerate() {
                ui.key(cs.id.as_str(), |ui| {
                    ui.container(card).children(|ui| {
                        ui.row().w_fill().gap(10).children(|ui| {
                            Self::render_keycaps(ui, &format_binding_tokens(&cs.binding));
                            ui.text(&cs.name);
                            ui.text(&cs.command).muted();
                            ui.spacer();
                            if ui
                                .button("Remove")
                                .danger()
                                .icon(IconName::Trash)
                                .clicked()
                            {
                                delete_sc = Some(idx);
                            }
                        });
                    });
                });
            }
        }
        if let Some(i) = delete_sc {
            let removed = self.config.custom_shortcuts.remove(i);
            self.save_keymaps();
            if self.gnome_available {
                let _ = sync_custom_shortcuts_to_gnome(&self.config.custom_shortcuts);
                self.refresh_system_shortcuts();
            }
            self.status_msg = format!("Removed shortcut '{}'", removed.name);
            self.status_is_err = false;
        }

        ui.row().w_fill().gap(8).children(|ui| {
            ui.text(format_args!(
                "System Shortcuts ({})",
                self.system_shortcuts.len()
            ))
            .muted();
            ui.text_input(&mut self.sc_filter)
                .icon(IconName::Search)
                .placeholder("Filter shortcuts...");
            if ui.button("Refresh").icon(IconName::Refresh).clicked() {
                self.refresh_system_shortcuts();
            }
        });

        let filter_lower = self.sc_filter.trim().to_lowercase();
        ui.scroll().h_fill().w_fill().children(|ui| {
            ui.column().w_fill().gap(4).children(|ui| {
                for (idx, sc) in self.system_shortcuts.iter().enumerate() {
                    if !filter_lower.is_empty()
                        && !sc.name.to_lowercase().contains(&filter_lower)
                        && !sc.binding.to_lowercase().contains(&filter_lower)
                        && !sc.source.to_lowercase().contains(&filter_lower)
                    {
                        continue;
                    }
                    ui.key(idx, |ui| {
                        ui.row().w_fill().p(6).gap(10).children(|ui| {
                            Self::render_keycaps(ui, &format_binding_tokens(&sc.binding));
                            ui.text(&sc.name);
                            ui.spacer();
                            ui.text(&sc.source).muted();
                        });
                    });
                }
            });
        });
    }

    fn render_conflicts_tab(&mut self, ui: &mut Ui<'_>) {
        ui.row().w_fill().gap(8).children(|ui| {
            ui.text("Shortcut & Remap Conflict Scanner");
            ui.spacer();
            if ui
                .button("Re-scan Conflicts")
                .icon(IconName::Refresh)
                .clicked()
            {
                self.refresh_system_shortcuts();
                self.status_msg =
                    format!("Scan complete: {} conflict(s) found.", self.conflicts.len());
                self.status_is_err = !self.conflicts.is_empty();
            }
        });

        if self.conflicts.is_empty() {
            ui.alert("No conflicts detected across your remaps and system keyboard shortcuts.")
                .icon(IconName::ShieldCheck)
                .success();
            return;
        }

        ui.scroll().h_fill().w_fill().children(|ui| {
            ui.column().w_fill().gap(8).children(|ui| {
                for (idx, c) in self.conflicts.iter().enumerate() {
                    ui.key(idx, |ui| {
                        let msg = format!("{} — Fix: {}", c.summary, c.suggestion);
                        match c.severity {
                            ConflictSeverity::Error => {
                                ui.alert(msg).icon(IconName::Alert).danger();
                            }
                            ConflictSeverity::Warning => {
                                ui.alert(msg).icon(IconName::Alert).warning();
                            }
                        }
                    });
                }
            });
        });
    }

    fn render_service_tab(&mut self, ui: &mut Ui<'_>) {
        let card = Self::card_style(ui);
        ui.container(card).children(|ui| {
            ui.text("Background Remapper Service (evdev + uinput)");
            ui.text("Closing this CPUI window frees all UI memory while keeping the background service running.")
                .muted();
            ui.row().gap(8).children(|ui| {
                if self.daemon_running {
                    ui.badge("Service Running")
                        .icon(IconName::Check)
                        .success();
                } else {
                    ui.badge("Service Stopped").warning();
                }
                ui.text(format_args!("Keymaps: {}", self.keymaps_path.display()))
                    .muted();
            });

            ui.row().w_fill().gap(8).children(|ui| {
                ui.text("PredatorSense Key Action:");
                ui.text_input(&mut self.config.predator_sense_command)
                    .placeholder("predator-sense --gui");
                if ui.button("Save Command").icon(IconName::Check).clicked() {
                    self.save_keymaps();
                    self.status_msg = "Saved PredatorSense launch command.".to_string();
                    self.status_is_err = false;
                }
            });

            ui.row().gap(8).children(|ui| {
                if ui
                    .button("Start Detached Service")
                    .primary()
                    .icon(IconName::Play)
                    .clicked()
                {
                    let exe = std::env::current_exe()
                        .unwrap_or_else(|_| PathBuf::from("predator-sense"));
                    match Command::new(exe)
                        .arg("--daemon")
                        .arg("--keymaps")
                        .arg(&self.keymaps_path)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                    {
                        Ok(_) => {
                            self.daemon_running = true;
                            self.status_msg =
                                "Started detached predator-sense --daemon service.".to_string();
                            self.status_is_err = false;
                        }
                        Err(e) => {
                            self.status_msg = format!("Failed starting service: {e}");
                            self.status_is_err = true;
                        }
                    }
                }
                if ui
                    .button("Stop Service")
                    .danger()
                    .icon(IconName::Trash)
                    .clicked()
                {
                    let _ = Command::new("pkill")
                        .args(["-f", "predator-sense.*--daemon"])
                        .status();
                    self.daemon_running = is_daemon_running();
                    self.status_msg = "Stopped predator-sense --daemon service.".to_string();
                    self.status_is_err = false;
                }
                if ui.button("Refresh").icon(IconName::Refresh).clicked() {
                    self.daemon_running = is_daemon_running();
                }
            });
        });
    }
}

impl App for PredatorGuiApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.drain_worker_events();
        self.poll_capture();

        let theme = ui.theme();

        ui.row().w_fill().h_fill().children(|ui| {
            // Left Sidebar
            ui.container(
                Style::column()
                    .w(248)
                    .h_fill()
                    .p(16)
                    .gap(6)
                    .bg(theme.surface)
                    .border(1.0, theme.border),
            )
            .children(|ui| {
                ui.row().gap(8).p(6).children(|ui| {
                    ui.icon(IconName::Zap);
                    ui.heading("PredatorSense");
                    if self.demo {
                        ui.badge("DEMO").warning();
                    }
                });
                ui.text("PH16-72 · Control Center").muted();

                ui.sidebar_label("SYSTEM");
                ui.sidebar_item(&mut self.tab, GuiTab::Dashboard, "Thermals & Fans")
                    .icon(IconName::Cpu);
                ui.sidebar_item(&mut self.tab, GuiTab::Lighting, "Pulsar RGB")
                    .icon(IconName::Palette);
                ui.sidebar_item(&mut self.tab, GuiTab::Hardware, "Hardware Toggles")
                    .icon(IconName::Settings);

                ui.sidebar_label("KEYMAPPER");
                ui.sidebar_item(&mut self.tab, GuiTab::Remaps, "Key Remaps")
                    .icon(IconName::Keyboard)
                    .badge(format!("{}", self.config.remaps.len()));
                ui.sidebar_item(&mut self.tab, GuiTab::Shortcuts, "System Shortcuts")
                    .icon(IconName::Zap);
                if self.conflicts.is_empty() {
                    ui.sidebar_item(&mut self.tab, GuiTab::Conflicts, "Conflicts")
                        .icon(IconName::ShieldCheck);
                } else {
                    ui.sidebar_item(&mut self.tab, GuiTab::Conflicts, "Conflicts")
                        .icon(IconName::Alert)
                        .badge(format!("{}", self.conflicts.len()));
                }
                ui.sidebar_item(&mut self.tab, GuiTab::Service, "Background Service")
                    .icon(IconName::Server);

                ui.spacer();
                if self.daemon_running {
                    ui.badge("Service: ON")
                        .icon(IconName::Check)
                        .success();
                } else {
                    ui.badge("Service: OFF").warning();
                }
            });

            // Main Workspace
            ui.column().w_fill().h_fill().p(24).gap(16).children(|ui| {
                let (title, subtitle) = match self.tab {
                    GuiTab::Dashboard => (
                        "Thermals & Cooling",
                        "Live sensor telemetry, ACPI power profiles, and fan curves",
                    ),
                    GuiTab::Lighting => (
                        "Pulsar RGB Studio",
                        "Per-zone colors, chassis schematic, and hardware animations",
                    ),
                    GuiTab::Hardware => (
                        "Hardware Toggles",
                        "Battery charge limit, panel overdrive, and firmware switches",
                    ),
                    GuiTab::Remaps => (
                        "Key & Chord Remapper",
                        "PredatorSense key, Copilot chord, and custom keybindings",
                    ),
                    GuiTab::Shortcuts => (
                        "System Keyboard Shortcuts",
                        "Hooks directly into GNOME keyboard shortcuts without conflicts",
                    ),
                    GuiTab::Conflicts => (
                        "Conflict Scanner",
                        "Detects duplicate remaps, chained rules, and system shortcut collisions",
                    ),
                    GuiTab::Service => (
                        "Background Service",
                        "Detached evdev + uinput daemon independent of this window",
                    ),
                };

                ui.row().w_fill().gap(10).children(|ui| {
                    ui.column().gap(2).children(|ui| {
                        ui.heading(title);
                        ui.text(subtitle).muted();
                    });
                    ui.spacer();
                    if self.conflicts.is_empty() {
                        ui.badge("0 Conflicts")
                            .icon(IconName::ShieldCheck)
                            .success();
                    } else {
                        ui.badge(format!("{} Conflict(s)", self.conflicts.len()))
                            .icon(IconName::Alert)
                            .danger();
                    }
                });

                match self.tab {
                    GuiTab::Dashboard => self.render_dashboard_tab(ui),
                    GuiTab::Lighting => self.render_lighting_tab(ui),
                    GuiTab::Hardware => self.render_hardware_tab(ui),
                    GuiTab::Remaps => self.render_remaps_tab(ui),
                    GuiTab::Shortcuts => self.render_shortcuts_tab(ui),
                    GuiTab::Conflicts => self.render_conflicts_tab(ui),
                    GuiTab::Service => self.render_service_tab(ui),
                }

                if self.status_is_err {
                    ui.alert(&self.status_msg).icon(IconName::Alert).danger();
                } else {
                    ui.text(&self.status_msg).muted();
                }
            });
        });
    }
}

pub fn run_gui(
    demo: bool,
    config_path: Option<PathBuf>,
    keymaps_path: PathBuf,
) -> Result<(), String> {
    let mut predator_theme = Theme::dark()
        .with_base_color(BaseColor::Zinc)
        .with_accent(Color::hex(0x00AEC7))
        .with_radius(8.0);
    predator_theme.motion = 0.14;

    let options = Options::new("PredatorSense")
        .theme(predator_theme)
        .size(1060, 720)
        .min_size(840, 580)
        .centered();
    cpui::run(options, PredatorGuiApp::new(demo, config_path, keymaps_path))
        .map_err(|e| format!("Failed launching CPUI GUI: {e:?}"))
}
