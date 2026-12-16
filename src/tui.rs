use crate::config::{AppState, Rgb, SWATCH_PRESETS, parse_color, rgb_to_hex};
use crate::keymap::{
    Conflict, ConflictSeverity, KeyCombo, KeymapConfig, RemapRule, RemapTarget, detect_conflicts,
};
use crate::lighting::{DARFON_MODES, EC_LIGHTBAR_MODES};
use crate::remap_daemon::is_daemon_running;
use crate::sense::{CheckStatus, DoctorCheck, SYSTEM_TOGGLES, THERMAL_PROFILES, Telemetry};
use crate::shortcuts::list_system_shortcuts;
use crate::worker::{WorkerCommand, WorkerEvent, WorkerHandle, spawn_worker};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::{Frame, Terminal};
use std::io;
use std::path::PathBuf;
use std::time::Duration;

// 90–95% neutral charcoal palette + single restrained accent (taste-skill)
const BG: Color = Color::Rgb(14, 16, 20);
const SURFACE: Color = Color::Rgb(21, 24, 30);
const FOCUS_BG: Color = Color::Rgb(29, 34, 44);
const HAIRLINE: Color = Color::Rgb(38, 43, 53);
const INK: Color = Color::Rgb(230, 232, 236);
const INK_SOFT: Color = Color::Rgb(176, 182, 194);
const MUTED: Color = Color::Rgb(112, 119, 134);
const ACCENT: Color = Color::Rgb(56, 189, 248);

// Semantic status only when elevated
const OK: Color = Color::Rgb(74, 222, 128);
const WARN: Color = Color::Rgb(251, 191, 36);
const HOT: Color = Color::Rgb(248, 113, 113);

const LIGHTING_TARGETS: &[(&str, &str)] = &[
    ("all", "All zones"),
    ("keyboard", "Keyboard"),
    ("magkey", "MagKey WASD"),
    ("lightbar", "Rear lightbar"),
    ("cover_logo", "Cover logo"),
    ("base_logo", "Base logo"),
];

const KB_MODES_UI: &[&str] = &[
    "static",
    "breathing",
    "wave",
    "zoom",
    "shifter",
    "neon",
    "rainbow",
    "ripple",
    "matrix",
    "meteor",
    "twinkle",
    "snake",
    "fireball",
    "snow",
    "heartbeat",
    "mag_static",
    "mag_wave",
    "mag_neon",
];

const FAN_PRESETS: &[(&str, u8, u8)] = &[
    ("Auto", 0, 0),
    ("Quiet 35%", 35, 35),
    ("Balanced 55%", 55, 55),
    ("Gaming 75%", 75, 75),
    ("Max", 100, 100),
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum RowKind {
    Section(&'static str),
    ThermalProfile,
    FanPreset,
    CpuFanCustom,
    GpuFanCustom,
    MasterBrightness,
    LightingTarget,
    ColorSwatch,
    CustomHexColor,
    KeyboardMode,
    LightbarMode,
    CoverLogoMode,
    AnimSpeed,
    WallpaperSync,
    Toggle(&'static str, &'static str),
}

struct UiApp {
    demo: bool,
    worker: WorkerHandle,
    telemetry: Telemetry,
    lighting: AppState,
    doctor: Vec<DoctorCheck>,
    rows: Vec<RowKind>,
    list_state: ListState,
    selected_target_idx: usize,
    selected_swatch_idx: usize,
    fan_preset_idx: usize,
    cpu_fan_pct: u8,
    gpu_fan_pct: u8,
    show_doctor: bool,
    show_keymaps: bool,
    keymap_cfg: KeymapConfig,
    keymap_path: PathBuf,
    keymap_conflicts: Vec<Conflict>,
    keymap_idx: usize,
    daemon_running: bool,
    hex_modal: Option<String>,
    toast: String,
    toast_error: bool,
}

impl UiApp {
    fn new(demo: bool, config_path: Option<PathBuf>) -> Self {
        let worker = spawn_worker(demo, config_path);
        let mut rows = vec![
            RowKind::Section("Thermals"),
            RowKind::ThermalProfile,
            RowKind::FanPreset,
            RowKind::CpuFanCustom,
            RowKind::GpuFanCustom,
            RowKind::Section("Lighting"),
            RowKind::MasterBrightness,
            RowKind::LightingTarget,
            RowKind::ColorSwatch,
            RowKind::CustomHexColor,
            RowKind::KeyboardMode,
            RowKind::LightbarMode,
            RowKind::CoverLogoMode,
            RowKind::AnimSpeed,
            RowKind::WallpaperSync,
            RowKind::Section("Hardware"),
        ];
        for &(key, label, _) in SYSTEM_TOGGLES {
            rows.push(RowKind::Toggle(key, label));
        }

        let mut list_state = ListState::default();
        list_state.select(Some(1));

        Self {
            demo,
            worker,
            telemetry: Telemetry::default(),
            lighting: AppState::default(),
            doctor: Vec::new(),
            rows,
            list_state,
            selected_target_idx: 0,
            selected_swatch_idx: 1,
            fan_preset_idx: 0,
            cpu_fan_pct: 50,
            gpu_fan_pct: 50,
            show_doctor: false,
            show_keymaps: false,
            keymap_cfg: KeymapConfig::default(),
            keymap_path: KeymapConfig::default_path(),
            keymap_conflicts: Vec::new(),
            keymap_idx: 0,
            daemon_running: false,
            hex_modal: None,
            toast: if demo {
                "Demo mode · simulated PH16-72".into()
            } else {
                String::new()
            },
            toast_error: false,
        }
    }

    fn drain_events(&mut self) {
        while let Ok(evt) = self.worker.rx.try_recv() {
            match evt {
                WorkerEvent::Telemetry(t) => {
                    if let Some((c, g)) = t.fan_speed_pct
                        && (c > 0 || g > 0)
                    {
                        self.cpu_fan_pct = c;
                        self.gpu_fan_pct = g;
                    }
                    self.telemetry = t;
                }
                WorkerEvent::LightingState(s) => {
                    self.lighting = s;
                }
                WorkerEvent::Doctor(d) => {
                    self.doctor = d;
                }
                WorkerEvent::Toast { message, is_error } => {
                    self.toast = message;
                    self.toast_error = is_error;
                }
            }
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let len = self.rows.len();
        let mut idx = self.list_state.selected().unwrap_or(1) as isize;
        for _ in 0..len {
            idx = (idx + delta).rem_euclid(len as isize);
            if !matches!(self.rows[idx as usize], RowKind::Section(_)) {
                self.list_state.select(Some(idx as usize));
                return;
            }
        }
    }

    fn current_row(&self) -> Option<&RowKind> {
        self.list_state.selected().and_then(|i| self.rows.get(i))
    }

    fn adjust(&mut self, delta: isize) {
        let Some(row) = self.current_row().cloned() else {
            return;
        };
        match row {
            RowKind::ThermalProfile => {
                let cur = self.telemetry.profile.as_deref().unwrap_or("balanced");
                let pos = THERMAL_PROFILES
                    .iter()
                    .position(|(f, _, _)| *f == cur)
                    .unwrap_or(2) as isize;
                let next = (pos + delta).rem_euclid(THERMAL_PROFILES.len() as isize) as usize;
                let name = THERMAL_PROFILES[next].0.to_string();
                let _ = self.worker.tx.send(WorkerCommand::SetProfile(name));
            }
            RowKind::FanPreset => {
                self.fan_preset_idx = (self.fan_preset_idx as isize + delta)
                    .rem_euclid(FAN_PRESETS.len() as isize)
                    as usize;
                let (_, c, g) = FAN_PRESETS[self.fan_preset_idx];
                if c > 0 || g > 0 {
                    self.cpu_fan_pct = c;
                    self.gpu_fan_pct = g;
                }
                let _ = self.worker.tx.send(WorkerCommand::SetFans(c, g));
            }
            RowKind::CpuFanCustom => {
                let next = (self.cpu_fan_pct as isize + delta * 5).clamp(0, 100) as u8;
                self.cpu_fan_pct = next;
                let _ = self
                    .worker
                    .tx
                    .send(WorkerCommand::SetFans(self.cpu_fan_pct, self.gpu_fan_pct));
            }
            RowKind::GpuFanCustom => {
                let next = (self.gpu_fan_pct as isize + delta * 5).clamp(0, 100) as u8;
                self.gpu_fan_pct = next;
                let _ = self
                    .worker
                    .tx
                    .send(WorkerCommand::SetFans(self.cpu_fan_pct, self.gpu_fan_pct));
            }
            RowKind::MasterBrightness => {
                let next = (self.lighting.brightness as isize + delta).clamp(0, 10) as u8;
                let _ = self.worker.tx.send(WorkerCommand::SetBrightness(next));
            }
            RowKind::LightingTarget => {
                self.selected_target_idx = (self.selected_target_idx as isize + delta)
                    .rem_euclid(LIGHTING_TARGETS.len() as isize)
                    as usize;
            }
            RowKind::ColorSwatch => {
                self.selected_swatch_idx = (self.selected_swatch_idx as isize + delta)
                    .rem_euclid(SWATCH_PRESETS.len() as isize)
                    as usize;
                let rgb = SWATCH_PRESETS[self.selected_swatch_idx].1;
                let target = LIGHTING_TARGETS[self.selected_target_idx].0.to_string();
                let _ = self
                    .worker
                    .tx
                    .send(WorkerCommand::SetZoneColor { target, rgb });
            }
            RowKind::KeyboardMode => {
                let pos = KB_MODES_UI
                    .iter()
                    .position(|&m| m == self.lighting.kb_mode)
                    .unwrap_or(0) as isize;
                let next = (pos + delta).rem_euclid(KB_MODES_UI.len() as isize) as usize;
                let mode = KB_MODES_UI[next].to_string();
                let _ = self.worker.tx.send(WorkerCommand::SetKeyboardMode {
                    mode,
                    speed: self.lighting.anim_speed,
                });
            }
            RowKind::LightbarMode => {
                let pos = EC_LIGHTBAR_MODES
                    .iter()
                    .position(|(m, _)| *m == self.lighting.lightbar_mode)
                    .unwrap_or(0) as isize;
                let next = (pos + delta).rem_euclid(EC_LIGHTBAR_MODES.len() as isize) as usize;
                let mode = EC_LIGHTBAR_MODES[next].0.to_string();
                let _ = self.worker.tx.send(WorkerCommand::SetLightbarMode {
                    mode,
                    speed: self.lighting.anim_speed,
                });
            }
            RowKind::CoverLogoMode => {
                let pos = DARFON_MODES
                    .iter()
                    .position(|(m, _)| *m == self.lighting.cover_logo_mode)
                    .unwrap_or(0) as isize;
                let next = (pos + delta).rem_euclid(DARFON_MODES.len() as isize) as usize;
                let mode = DARFON_MODES[next].0.to_string();
                let _ = self.worker.tx.send(WorkerCommand::SetCoverLogoMode {
                    mode,
                    speed: self.lighting.anim_speed,
                });
            }
            RowKind::AnimSpeed => {
                let next = (self.lighting.anim_speed as isize + delta).clamp(1, 9) as u8;
                self.lighting.anim_speed = next;
                let _ = self.worker.tx.send(WorkerCommand::SetAnimSpeed(next));
            }
            RowKind::Toggle(key, _) => {
                let cur = self.get_toggle_val(key).unwrap_or(false);
                let _ = self
                    .worker
                    .tx
                    .send(WorkerCommand::SetToggle(key.to_string(), !cur));
            }
            RowKind::CustomHexColor => {
                self.hex_modal = Some(rgb_to_hex(SWATCH_PRESETS[self.selected_swatch_idx].1));
            }
            RowKind::WallpaperSync => {
                let _ = self.worker.tx.send(WorkerCommand::SyncWallpaper(None));
            }
            RowKind::Section(_) => {}
        }
    }

    fn activate(&mut self) {
        let Some(row) = self.current_row().cloned() else {
            return;
        };
        match row {
            RowKind::CustomHexColor => {
                self.hex_modal = Some(rgb_to_hex(SWATCH_PRESETS[self.selected_swatch_idx].1));
            }
            RowKind::ColorSwatch => {
                let rgb = SWATCH_PRESETS[self.selected_swatch_idx].1;
                let target = LIGHTING_TARGETS[self.selected_target_idx].0.to_string();
                let _ = self
                    .worker
                    .tx
                    .send(WorkerCommand::SetZoneColor { target, rgb });
            }
            RowKind::WallpaperSync => {
                let _ = self.worker.tx.send(WorkerCommand::SyncWallpaper(None));
            }
            RowKind::Toggle(key, _) => {
                let cur = self.get_toggle_val(key).unwrap_or(false);
                let _ = self
                    .worker
                    .tx
                    .send(WorkerCommand::SetToggle(key.to_string(), !cur));
            }
            _ => self.adjust(1),
        }
    }

    fn get_toggle_val(&self, key: &str) -> Option<bool> {
        self.telemetry
            .toggles
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| *v)
    }

    fn render(&mut self, f: &mut Frame) {
        let full = f.area();
        f.render_widget(Block::default().style(Style::default().bg(BG)), full);

        // Equal left & right outer margins for calm breathing room
        let area = full.inner(Margin {
            horizontal: if full.width >= 90 { 2 } else { 1 },
            vertical: 0,
        });

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2), // Quiet top bar
                Constraint::Length(5), // 3 flat hairline sensor tiles
                Constraint::Length(3), // Compact chassis RGB preview strip
                Constraint::Min(10),   // Unified keyboard-first control rows
                Constraint::Length(2), // Hairline footer: status + keybinds
            ])
            .split(area);

        self.render_header(f, chunks[0]);
        self.render_sensor_cards(f, chunks[1]);
        self.render_chassis_strip(f, chunks[2]);
        self.render_controls(f, chunks[3]);
        self.render_footer(f, chunks[4]);

        if self.show_doctor {
            self.render_doctor_modal(f, full);
        } else if self.show_keymaps {
            self.render_keymaps_modal(f, full);
        } else if let Some(ref buf) = self.hex_modal {
            self.render_hex_modal(f, full, buf);
        }
    }

    fn render_header(&self, f: &mut Frame, area: Rect) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(area);

        let mut left = vec![
            Span::styled(
                "Predator Sense",
                Style::default().fg(INK).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  ·  PH16-72", Style::default().fg(MUTED)),
        ];
        if self.demo {
            left.push(Span::styled("  ·  Demo", Style::default().fg(WARN)));
        }

        let prof = title_case(self.telemetry.profile.as_deref().unwrap_or("unknown"));
        let ec_dot = self
            .doctor
            .iter()
            .find(|c| c.name.contains("EC Lighting"))
            .map(|c| status_dot(c.status))
            .unwrap_or(("·", MUTED));
        let ls_dot = self
            .doctor
            .iter()
            .find(|c| c.name.contains("Linuwu-Sense"))
            .map(|c| status_dot(c.status))
            .unwrap_or(("·", MUTED));

        let right = Line::from(vec![
            Span::styled(
                prof,
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled("   ", Style::default()),
            Span::styled(ec_dot.0, Style::default().fg(ec_dot.1)),
            Span::styled(" EC  ", Style::default().fg(MUTED)),
            Span::styled(ls_dot.0, Style::default().fg(ls_dot.1)),
            Span::styled(" Sense", Style::default().fg(MUTED)),
        ]);

        let rule = Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(HAIRLINE))
            .style(Style::default().bg(BG));

        f.render_widget(
            Paragraph::new(Line::from(left)).block(rule.clone()),
            cols[0],
        );
        f.render_widget(
            Paragraph::new(right)
                .alignment(Alignment::Right)
                .block(rule),
            cols[1],
        );
    }

    fn render_sensor_cards(&self, f: &mut Frame, area: Rect) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Ratio(1, 3),
                Constraint::Ratio(1, 3),
                Constraint::Ratio(1, 3),
            ])
            .split(area);

        // Tile 1: CPU
        let cpu_t = self.telemetry.cpu_temp_c;
        let cpu_lines = vec![
            Line::from(vec![
                Span::styled("CPU", Style::default().fg(MUTED)),
                Span::styled("  ", Style::default()),
                Span::styled(
                    cpu_t
                        .map(|t| format!("{:.0}°C", t))
                        .unwrap_or_else(|| "—".into()),
                    Style::default()
                        .fg(temp_color(cpu_t))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("  ·  ", Style::default().fg(HAIRLINE)),
                Span::styled(
                    self.telemetry
                        .cpu_fan_rpm
                        .map(|r| format!("{} rpm", r))
                        .unwrap_or_else(|| "—".into()),
                    Style::default().fg(INK_SOFT),
                ),
            ]),
            Line::from(make_thin_bar(self.telemetry.cpu_usage_pct, 16, INK_SOFT)),
            Line::from(vec![
                Span::styled("Chassis ", Style::default().fg(MUTED)),
                Span::styled(
                    self.telemetry
                        .sys_temp_c
                        .map(|t| format!("{:.0}°C", t))
                        .unwrap_or_else(|| "—".into()),
                    Style::default().fg(INK_SOFT),
                ),
            ]),
        ];
        f.render_widget(Paragraph::new(cpu_lines).block(tile_block(true)), cols[0]);

        // Tile 2: GPU
        let gpu_t = self.telemetry.gpu_temp_c;
        let gpu_label = self
            .telemetry
            .gpu_name
            .as_deref()
            .map(|n| n.replace("NVIDIA GeForce ", "").replace(" Laptop GPU", ""))
            .unwrap_or_else(|| "GPU".into());
        let vram = match (
            self.telemetry.gpu_vram_used_mb,
            self.telemetry.gpu_vram_total_mb,
        ) {
            (Some(u), Some(tot)) => format!("{:.1}/{:.0} GB", u / 1024.0, tot / 1024.0),
            _ => "—".into(),
        };
        let pwr = self
            .telemetry
            .gpu_power_w
            .map(|w| format!("{:.0} W", w))
            .unwrap_or_else(|| "—".into());
        let gpu_lines = vec![
            Line::from(vec![
                Span::styled(gpu_label, Style::default().fg(MUTED)),
                Span::styled("  ", Style::default()),
                Span::styled(
                    gpu_t
                        .map(|t| format!("{:.0}°C", t))
                        .unwrap_or_else(|| "—".into()),
                    Style::default()
                        .fg(temp_color(gpu_t))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("  ·  ", Style::default().fg(HAIRLINE)),
                Span::styled(
                    self.telemetry
                        .gpu_fan_rpm
                        .map(|r| format!("{} rpm", r))
                        .unwrap_or_else(|| "—".into()),
                    Style::default().fg(INK_SOFT),
                ),
            ]),
            Line::from(make_thin_bar(self.telemetry.gpu_util_pct, 16, INK_SOFT)),
            Line::from(vec![
                Span::styled("VRAM ", Style::default().fg(MUTED)),
                Span::styled(vram, Style::default().fg(INK_SOFT)),
                Span::styled("  ·  ", Style::default().fg(HAIRLINE)),
                Span::styled(pwr, Style::default().fg(INK_SOFT)),
            ]),
        ];
        f.render_widget(Paragraph::new(gpu_lines).block(tile_block(true)), cols[1]);

        // Tile 3: Memory & Battery
        let ram_txt = match (self.telemetry.ram_used_gb, self.telemetry.ram_total_gb) {
            (Some(u), Some(tot)) => format!("{:.1} / {:.0} GB", u, tot),
            _ => "—".into(),
        };
        let bat_txt = self
            .telemetry
            .battery_pct
            .map(|b| {
                let st = self.telemetry.battery_status.as_deref().unwrap_or("");
                let ac = if self.telemetry.ac_online == Some(true) {
                    " · AC"
                } else {
                    ""
                };
                if st.is_empty() {
                    format!("{}%{}", b, ac)
                } else {
                    format!("{}% · {}{}", b, st, ac)
                }
            })
            .unwrap_or_else(|| "—".into());
        let sys_lines = vec![
            Line::from(vec![
                Span::styled("Memory", Style::default().fg(MUTED)),
                Span::styled("  ", Style::default()),
                Span::styled(
                    ram_txt,
                    Style::default().fg(INK).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(make_thin_bar(self.telemetry.ram_pct, 16, INK_SOFT)),
            Line::from(vec![
                Span::styled("Battery ", Style::default().fg(MUTED)),
                Span::styled(bat_txt, Style::default().fg(INK_SOFT)),
            ]),
        ];
        f.render_widget(Paragraph::new(sys_lines).block(tile_block(false)), cols[2]);
    }

    fn render_chassis_strip(&self, f: &mut Frame, area: Rect) {
        let kb_zones = self.lighting.kb_zones.unwrap_or([self.lighting.kb_rgb; 4]);

        let mut spans = vec![Span::styled("Bar ", Style::default().fg(MUTED))];
        for c in &self.lighting.lightbar_zones {
            spans.push(Span::styled("━━", Style::default().fg(to_color(*c))));
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled("  Lid ", Style::default().fg(MUTED)));
        for c in &self.lighting.cover_logo_zones {
            spans.push(Span::styled("▪", Style::default().fg(to_color(*c))));
        }
        spans.push(Span::styled("   Keys ", Style::default().fg(MUTED)));
        for c in &kb_zones {
            spans.push(Span::styled("━━━", Style::default().fg(to_color(*c))));
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled("  WASD ", Style::default().fg(MUTED)));
        spans.push(Span::styled(
            "▪▪▪▪",
            Style::default().fg(to_color(self.lighting.mag_rgb)),
        ));
        spans.push(Span::styled("   Base ", Style::default().fg(MUTED)));
        spans.push(Span::styled(
            "━━━",
            Style::default().fg(to_color(self.lighting.base_logo_rgb)),
        ));

        let strip = Paragraph::new(Line::from(spans)).block(
            Block::default()
                .borders(Borders::TOP | Borders::BOTTOM)
                .border_style(Style::default().fg(HAIRLINE))
                .style(Style::default().bg(BG)),
        );
        f.render_widget(strip, area);
    }

    fn render_controls(&mut self, f: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .rows
            .iter()
            .map(|row| match row {
                RowKind::Section(title) => ListItem::new(Line::from(vec![Span::styled(
                    format!("  {}", title),
                    Style::default().fg(MUTED).add_modifier(Modifier::BOLD),
                )])),
                RowKind::ThermalProfile => {
                    let cur = self.telemetry.profile.as_deref().unwrap_or("unknown");
                    let mut spans = vec![label_span("Thermal profile")];
                    for &(name, _, _) in THERMAL_PROFILES {
                        if name == cur {
                            spans.push(Span::styled(
                                format!("{}  ", title_case(name)),
                                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                            ));
                        } else {
                            spans.push(Span::styled(
                                format!("{}  ", title_case(name)),
                                Style::default().fg(MUTED),
                            ));
                        }
                    }
                    ListItem::new(Line::from(spans))
                }
                RowKind::FanPreset => {
                    let mut spans = vec![label_span("Fan mode")];
                    for (i, &(label, _, _)) in FAN_PRESETS.iter().enumerate() {
                        if i == self.fan_preset_idx {
                            spans.push(Span::styled(
                                format!("{}  ", label),
                                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                            ));
                        } else {
                            spans.push(Span::styled(
                                format!("{}  ", label),
                                Style::default().fg(MUTED),
                            ));
                        }
                    }
                    ListItem::new(Line::from(spans))
                }
                RowKind::CpuFanCustom => {
                    let mut spans = vec![label_span("CPU fan")];
                    spans.extend(make_thin_bar(Some(self.cpu_fan_pct as f32), 20, ACCENT));
                    ListItem::new(Line::from(spans))
                }
                RowKind::GpuFanCustom => {
                    let mut spans = vec![label_span("GPU fan")];
                    spans.extend(make_thin_bar(Some(self.gpu_fan_pct as f32), 20, ACCENT));
                    ListItem::new(Line::from(spans))
                }
                RowKind::MasterBrightness => {
                    let b = self.lighting.brightness.min(10) as usize;
                    ListItem::new(Line::from(vec![
                        label_span("Brightness"),
                        Span::styled("━".repeat(b * 2), Style::default().fg(ACCENT)),
                        Span::styled("─".repeat((10 - b) * 2), Style::default().fg(HAIRLINE)),
                        Span::styled(format!("  {}/10", b), Style::default().fg(INK)),
                    ]))
                }
                RowKind::LightingTarget => {
                    let (_, label) = LIGHTING_TARGETS[self.selected_target_idx];
                    ListItem::new(Line::from(vec![
                        label_span("Target zone"),
                        Span::styled("‹ ", Style::default().fg(MUTED)),
                        Span::styled(label, Style::default().fg(INK).add_modifier(Modifier::BOLD)),
                        Span::styled(" ›", Style::default().fg(MUTED)),
                    ]))
                }
                RowKind::ColorSwatch => {
                    let mut spans = vec![label_span("Color")];
                    for (i, &(_, rgb)) in SWATCH_PRESETS.iter().enumerate() {
                        let c = to_color(rgb);
                        if i == self.selected_swatch_idx {
                            spans.push(Span::styled("[", Style::default().fg(INK)));
                            spans.push(Span::styled("━━", Style::default().fg(c)));
                            spans.push(Span::styled("]", Style::default().fg(INK)));
                        } else {
                            spans.push(Span::styled(" ━━", Style::default().fg(c)));
                        }
                    }
                    let (name, rgb) = SWATCH_PRESETS[self.selected_swatch_idx];
                    spans.push(Span::styled(
                        format!("  {} · {}", name, rgb_to_hex(rgb)),
                        Style::default().fg(MUTED),
                    ));
                    ListItem::new(Line::from(spans))
                }
                RowKind::CustomHexColor => {
                    let cur = rgb_to_hex(SWATCH_PRESETS[self.selected_swatch_idx].1);
                    ListItem::new(Line::from(vec![
                        label_span("Custom hex"),
                        Span::styled(cur, Style::default().fg(INK_SOFT)),
                        Span::styled("  ·  Enter to edit", Style::default().fg(MUTED)),
                    ]))
                }
                RowKind::KeyboardMode => ListItem::new(Line::from(vec![
                    label_span("Keyboard effect"),
                    Span::styled("‹ ", Style::default().fg(MUTED)),
                    Span::styled(title_case(&self.lighting.kb_mode), Style::default().fg(INK)),
                    Span::styled(" ›", Style::default().fg(MUTED)),
                ])),
                RowKind::LightbarMode => ListItem::new(Line::from(vec![
                    label_span("Lightbar effect"),
                    Span::styled("‹ ", Style::default().fg(MUTED)),
                    Span::styled(
                        title_case(&self.lighting.lightbar_mode),
                        Style::default().fg(INK),
                    ),
                    Span::styled(" ›", Style::default().fg(MUTED)),
                ])),
                RowKind::CoverLogoMode => ListItem::new(Line::from(vec![
                    label_span("Cover logo effect"),
                    Span::styled("‹ ", Style::default().fg(MUTED)),
                    Span::styled(
                        title_case(&self.lighting.cover_logo_mode),
                        Style::default().fg(INK),
                    ),
                    Span::styled(" ›", Style::default().fg(MUTED)),
                ])),
                RowKind::AnimSpeed => {
                    let sp = self.lighting.anim_speed.clamp(1, 9) as usize;
                    ListItem::new(Line::from(vec![
                        label_span("Effect speed"),
                        Span::styled("━".repeat(sp * 2), Style::default().fg(INK_SOFT)),
                        Span::styled("─".repeat((9 - sp) * 2), Style::default().fg(HAIRLINE)),
                        Span::styled(format!("  {}/9", sp), Style::default().fg(INK)),
                    ]))
                }
                RowKind::WallpaperSync => ListItem::new(Line::from(vec![
                    label_span("Wallpaper sync"),
                    Span::styled(
                        "Extract palette from desktop wallpaper",
                        Style::default().fg(INK_SOFT),
                    ),
                ])),
                RowKind::Toggle(key, label) => {
                    let state = self.get_toggle_val(key);
                    let (txt, col) = match state {
                        Some(true) => ("On", OK),
                        Some(false) => ("Off", MUTED),
                        None => ("Unavailable", MUTED),
                    };
                    ListItem::new(Line::from(vec![
                        label_span(label),
                        Span::styled(txt, Style::default().fg(col).add_modifier(Modifier::BOLD)),
                    ]))
                }
            })
            .collect();

        let list = List::new(items)
            .style(Style::default().bg(BG))
            .highlight_style(Style::default().bg(FOCUS_BG))
            .highlight_symbol("› ");

        f.render_stateful_widget(list, area, &mut self.list_state);
    }

    fn render_footer(&self, f: &mut Frame, area: Rect) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(area);

        let keys = Line::from(vec![
            Span::styled("↑↓", Style::default().fg(INK_SOFT)),
            Span::styled(" move  ", Style::default().fg(MUTED)),
            Span::styled("←→", Style::default().fg(INK_SOFT)),
            Span::styled(" adjust  ", Style::default().fg(MUTED)),
            Span::styled("↵", Style::default().fg(INK_SOFT)),
            Span::styled(" apply  ", Style::default().fg(MUTED)),
            Span::styled("w", Style::default().fg(INK_SOFT)),
            Span::styled(" wallpaper  ", Style::default().fg(MUTED)),
            Span::styled("d", Style::default().fg(INK_SOFT)),
            Span::styled(" doctor  ", Style::default().fg(MUTED)),
            Span::styled("m", Style::default().fg(INK_SOFT)),
            Span::styled(" keymaps  ", Style::default().fg(MUTED)),
            Span::styled("q", Style::default().fg(INK_SOFT)),
            Span::styled(" quit", Style::default().fg(MUTED)),
        ]);

        let status = if self.toast.is_empty() {
            Line::from("")
        } else {
            let col = if self.toast_error { HOT } else { INK_SOFT };
            Line::from(Span::styled(&self.toast, Style::default().fg(col)))
        };

        let rule = Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(HAIRLINE))
            .style(Style::default().bg(BG));

        f.render_widget(Paragraph::new(keys).block(rule.clone()), cols[0]);
        f.render_widget(
            Paragraph::new(status)
                .alignment(Alignment::Right)
                .block(rule),
            cols[1],
        );
    }

    fn render_doctor_modal(&self, f: &mut Frame, area: Rect) {
        let popup = centered_rect(76, 68, area);
        f.render_widget(Clear, popup);

        let mut lines = vec![Line::from("")];
        for chk in &self.doctor {
            let (sym, col) = match chk.status {
                CheckStatus::Pass => ("✓", OK),
                CheckStatus::Warn => ("!", WARN),
                CheckStatus::Fail => ("×", HOT),
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {}  ", sym),
                    Style::default().fg(col).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    &chk.name,
                    Style::default().fg(INK).add_modifier(Modifier::BOLD),
                ),
            ]));
            lines.push(Line::from(vec![
                Span::raw("     "),
                Span::styled(&chk.detail, Style::default().fg(MUTED)),
            ]));
            if let Some(ref fix) = chk.fix {
                lines.push(Line::from(vec![
                    Span::styled("     Fix: ", Style::default().fg(MUTED)),
                    Span::styled(fix, Style::default().fg(ACCENT)),
                ]));
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "  Esc / d close   ·   r re-run",
            Style::default().fg(MUTED),
        )));

        let modal = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::default()
                .title(" Diagnostics ")
                .title_style(Style::default().fg(INK).add_modifier(Modifier::BOLD))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(HAIRLINE))
                .style(Style::default().bg(SURFACE)),
        );
        f.render_widget(modal, popup);
    }

    fn render_hex_modal(&self, f: &mut Frame, area: Rect, buf: &str) {
        let popup = centered_rect(46, 22, area);
        f.render_widget(Clear, popup);
        let (_, target_lbl) = LIGHTING_TARGETS[self.selected_target_idx];
        let preview = match parse_color(buf).ok().map(to_color) {
            Some(c) => Span::styled(" ━━━━ ", Style::default().fg(c)),
            None => Span::styled(" invalid ", Style::default().fg(HOT)),
        };

        let lines = vec![
            Line::from(""),
            Line::from(vec![
                Span::styled("  Target   ", Style::default().fg(MUTED)),
                Span::styled(target_lbl, Style::default().fg(INK)),
            ]),
            Line::from(vec![
                Span::styled("  Color    ", Style::default().fg(MUTED)),
                Span::styled(
                    format!("{}▏", buf),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::raw("  "),
                preview,
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "  Enter apply   ·   Esc cancel",
                Style::default().fg(MUTED),
            )),
        ];

        let modal = Paragraph::new(lines).block(
            Block::default()
                .title(" Custom hex color ")
                .title_style(Style::default().fg(INK).add_modifier(Modifier::BOLD))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(ACCENT))
                .style(Style::default().bg(SURFACE)),
        );
        f.render_widget(modal, popup);
    }

    fn refresh_keymaps_state(&mut self) {
        self.keymap_cfg = KeymapConfig::load(&self.keymap_path);
        let sys = list_system_shortcuts();
        self.keymap_conflicts = detect_conflicts(&self.keymap_cfg, &sys);
        self.daemon_running = is_daemon_running();
        if self.keymap_idx >= self.keymap_cfg.remaps.len() {
            self.keymap_idx = self.keymap_cfg.remaps.len().saturating_sub(1);
        }
    }

    fn render_keymaps_modal(&self, f: &mut Frame, area: Rect) {
        let popup = centered_rect(76, 68, area);
        f.render_widget(Clear, popup);

        let svc_tag = if self.daemon_running {
            Span::styled("● Service Running", Style::default().fg(OK))
        } else {
            Span::styled("○ Service Stopped", Style::default().fg(WARN))
        };

        let mut lines = vec![
            Line::from(""),
            Line::from(vec![
                Span::styled("  Remap Daemon   ", Style::default().fg(MUTED)),
                svc_tag,
                Span::styled(
                    format!("   ({} rules, {} conflicts)", self.keymap_cfg.remaps.len(), self.keymap_conflicts.len()),
                    Style::default().fg(MUTED),
                ),
            ]),
            Line::from(""),
        ];

        for (i, rule) in self.keymap_cfg.remaps.iter().enumerate() {
            let marker = if i == self.keymap_idx { "▸ " } else { "  " };
            let state = if rule.enabled { "[ON] " } else { "[OFF]" };
            let state_col = if rule.enabled { OK } else { MUTED };
            lines.push(Line::from(vec![
                Span::styled(format!("  {marker}"), Style::default().fg(ACCENT)),
                Span::styled(state, Style::default().fg(state_col)),
                Span::styled(
                    format!(" {:<18} → ", rule.source.display_string()),
                    Style::default().fg(INK),
                ),
                Span::styled(rule.target.display_string(), Style::default().fg(ACCENT)),
            ]));
        }

        if !self.keymap_conflicts.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "  Conflicts:",
                Style::default().fg(HOT).add_modifier(Modifier::BOLD),
            )));
            for c in self.keymap_conflicts.iter().take(4) {
                let col = match c.severity {
                    ConflictSeverity::Error => HOT,
                    ConflictSeverity::Warning => WARN,
                };
                lines.push(Line::from(Span::styled(
                    format!("   • {}", c.summary),
                    Style::default().fg(col),
                )));
            }
        }

        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "  ↑↓ select  ·  Space toggle  ·  c add Copilot preset  ·  g open CPUI GUI  ·  Esc/m close",
            Style::default().fg(MUTED),
        )));

        let modal = Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::default()
                .title(" Key Remaps & Shortcuts ")
                .title_style(Style::default().fg(INK).add_modifier(Modifier::BOLD))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(HAIRLINE))
                .style(Style::default().bg(SURFACE)),
        );
        f.render_widget(modal, popup);
    }
}

fn tile_block(right_divider: bool) -> Block<'static> {
    let borders = if right_divider {
        Borders::RIGHT
    } else {
        Borders::NONE
    };
    Block::default()
        .borders(borders)
        .border_style(Style::default().fg(HAIRLINE))
        .style(Style::default().bg(BG))
        .padding(ratatui::widgets::Padding::new(1, 1, 1, 0))
}

fn label_span(text: &str) -> Span<'static> {
    Span::styled(format!("  {:<22}", text), Style::default().fg(INK_SOFT))
}

fn title_case(s: &str) -> String {
    let clean = s.replace('_', " ");
    let mut chars = clean.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn status_dot(status: CheckStatus) -> (&'static str, Color) {
    match status {
        CheckStatus::Pass => ("●", OK),
        CheckStatus::Warn => ("●", WARN),
        CheckStatus::Fail => ("●", HOT),
    }
}

fn to_color(rgb: Rgb) -> Color {
    Color::Rgb(rgb[0], rgb[1], rgb[2])
}

fn temp_color(temp: Option<f32>) -> Color {
    match temp {
        Some(t) if t >= 85.0 => HOT,
        Some(t) if t >= 72.0 => WARN,
        Some(_) => INK,
        None => MUTED,
    }
}

fn make_thin_bar(pct: Option<f32>, width: usize, color: Color) -> Vec<Span<'static>> {
    match pct {
        Some(p) => {
            let clamped = p.clamp(0.0, 100.0);
            let filled = ((clamped / 100.0) * width as f32).round() as usize;
            vec![
                Span::styled("━".repeat(filled), Style::default().fg(color)),
                Span::styled("─".repeat(width - filled), Style::default().fg(HAIRLINE)),
                Span::styled(format!("  {:3.0}%", clamped), Style::default().fg(INK_SOFT)),
            ]
        }
        None => vec![
            Span::styled("─".repeat(width), Style::default().fg(HAIRLINE)),
            Span::styled("    —", Style::default().fg(MUTED)),
        ],
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

pub fn run_tui(demo: bool, config_path: Option<PathBuf>) -> Result<(), String> {
    enable_raw_mode().map_err(|e| format!("Failed enabling raw mode: {}", e))?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)
        .map_err(|e| format!("Failed entering alternate screen: {}", e))?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal =
        Terminal::new(backend).map_err(|e| format!("Failed creating terminal: {}", e))?;

    let mut app = UiApp::new(demo, config_path);
    let result = run_loop(&mut terminal, &mut app);

    let _ = app.worker.tx.send(WorkerCommand::Shutdown);
    let _ = disable_raw_mode();
    let _ = execute!(terminal.backend_mut(), LeaveAlternateScreen);
    let _ = terminal.show_cursor();
    result
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut UiApp,
) -> Result<(), String> {
    loop {
        app.drain_events();
        terminal
            .draw(|f| app.render(f))
            .map_err(|e| format!("Draw error: {}", e))?;

        if event::poll(Duration::from_millis(60)).map_err(|e| format!("Poll error: {}", e))?
            && let Event::Key(key) = event::read().map_err(|e| format!("Read error: {}", e))?
        {
            if key.kind != KeyEventKind::Press {
                continue;
            }

            if let Some(mut buf) = app.hex_modal.take() {
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => match parse_color(&buf) {
                        Ok(rgb) => {
                            let target = LIGHTING_TARGETS[app.selected_target_idx].0.to_string();
                            let _ = app
                                .worker
                                .tx
                                .send(WorkerCommand::SetZoneColor { target, rgb });
                        }
                        Err(e) => {
                            app.toast = e;
                            app.toast_error = true;
                        }
                    },
                    KeyCode::Backspace => {
                        buf.pop();
                        app.hex_modal = Some(buf);
                    }
                    KeyCode::Char(c) if buf.len() < 12 => {
                        buf.push(c);
                        app.hex_modal = Some(buf);
                    }
                    _ => {
                        app.hex_modal = Some(buf);
                    }
                }
                continue;
            }

            if app.show_doctor {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('d') | KeyCode::Char('q') => {
                        app.show_doctor = false;
                    }
                    KeyCode::Char('r') => {
                        let _ = app.worker.tx.send(WorkerCommand::RunDoctor);
                    }
                    _ => {}
                }
                continue;
            }

            if app.show_keymaps {
                match key.code {
                    KeyCode::Esc | KeyCode::Char('m') | KeyCode::Char('q') => {
                        app.show_keymaps = false;
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.keymap_idx = app.keymap_idx.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        if !app.keymap_cfg.remaps.is_empty() {
                            app.keymap_idx =
                                (app.keymap_idx + 1).min(app.keymap_cfg.remaps.len() - 1);
                        }
                    }
                    KeyCode::Char(' ') | KeyCode::Enter => {
                        if let Some(rule) = app.keymap_cfg.remaps.get_mut(app.keymap_idx) {
                            rule.enabled = !rule.enabled;
                            if !app.demo {
                                let _ = app.keymap_cfg.save(&app.keymap_path);
                            }
                            app.refresh_keymaps_state();
                        }
                    }
                    KeyCode::Char('c') => {
                        let id = format!("copilot-{}", app.keymap_cfg.remaps.len() + 1);
                        app.keymap_cfg.remaps.push(RemapRule {
                            id,
                            name: "Copilot Key → Ctrl+Space".to_string(),
                            enabled: true,
                            source: KeyCombo::copilot_chord(),
                            target: RemapTarget::KeyCombo {
                                combo: KeyCombo::parse("Ctrl+Space").unwrap(),
                            },
                        });
                        if !app.demo {
                            let _ = app.keymap_cfg.save(&app.keymap_path);
                        }
                        app.refresh_keymaps_state();
                        app.toast = "Added Copilot (Super+Shift+F23) → Ctrl+Space".into();
                        app.toast_error = false;
                    }
                    KeyCode::Char('g') => {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = std::process::Command::new(exe)
                                .arg("--gui")
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .spawn();
                            app.toast = "Launched PredatorSense CPUI GUI".into();
                            app.toast_error = false;
                        }
                    }
                    _ => {}
                }
                continue;
            }

            match key.code {
                KeyCode::Char('q') => return Ok(()),
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    return Ok(());
                }
                KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
                KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
                KeyCode::Left | KeyCode::Char('h') => app.adjust(-1),
                KeyCode::Right | KeyCode::Char('l') => app.adjust(1),
                KeyCode::Enter | KeyCode::Char(' ') => app.activate(),
                KeyCode::Char('d') => {
                    app.show_doctor = true;
                    let _ = app.worker.tx.send(WorkerCommand::RunDoctor);
                }
                KeyCode::Char('m') => {
                    app.refresh_keymaps_state();
                    app.show_keymaps = true;
                }
                KeyCode::Char('w') => {
                    let _ = app.worker.tx.send(WorkerCommand::SyncWallpaper(None));
                }
                KeyCode::Char('t') => {
                    let _ = app.worker.tx.send(WorkerCommand::SetZoneColor {
                        target: "all".into(),
                        rgb: [0x00, 0xAE, 0xC7],
                    });
                }
                KeyCode::Char('0') => {
                    let _ = app.worker.tx.send(WorkerCommand::SetZoneColor {
                        target: "all".into(),
                        rgb: [0, 0, 0],
                    });
                }
                KeyCode::Char('r') => {
                    let _ = app.worker.tx.send(WorkerCommand::RefreshTelemetry);
                    app.toast = "Telemetry refreshed".into();
                    app.toast_error = false;
                }
                KeyCode::Char('+') | KeyCode::Char('=') => {
                    let next = (app.lighting.brightness + 1).min(10);
                    let _ = app.worker.tx.send(WorkerCommand::SetBrightness(next));
                }
                KeyCode::Char('-') => {
                    let next = app.lighting.brightness.saturating_sub(1);
                    let _ = app.worker.tx.send(WorkerCommand::SetBrightness(next));
                }
                _ => {}
            }
        }
    }
}
