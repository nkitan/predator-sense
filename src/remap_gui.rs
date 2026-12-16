use crate::keymap::{
    Conflict, ConflictSeverity, CustomShortcut, KeyCombo, KeymapConfig, RemapRule, RemapTarget,
    SystemShortcut, detect_conflicts,
};
use crate::remap_daemon::{is_daemon_running, spawn_capture_thread};
use crate::shortcuts::{
    is_gnome_available, list_system_shortcuts, sync_custom_shortcuts_to_gnome,
};
use cpui::{App, Color, Options, Style, Ui, Waker};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuiTab {
    Remaps,
    Shortcuts,
    Conflicts,
    Daemon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetKind {
    KeyCombo,
    OpenPredatorSense,
    RunCommand,
    Disabled,
}

pub struct RemapGuiApp {
    config_path: PathBuf,
    config: KeymapConfig,
    system_shortcuts: Vec<SystemShortcut>,
    conflicts: Vec<Conflict>,
    tab: GuiTab,
    status_msg: String,
    status_is_err: bool,
    // Add-remap form
    new_name: String,
    new_source: String,
    new_target_kind: TargetKind,
    new_target_val: String,
    capture_rx: Option<Receiver<Result<KeyCombo, String>>>,
    // Add-shortcut form
    sc_name: String,
    sc_binding: String,
    sc_command: String,
    sc_filter: String,
    // Daemon status
    daemon_running: bool,
    gnome_available: bool,
}

impl RemapGuiApp {
    pub fn new(config_path: PathBuf) -> Self {
        let config = KeymapConfig::load(&config_path);
        let gnome_available = is_gnome_available();
        let system_shortcuts = list_system_shortcuts();
        let conflicts = detect_conflicts(&config, &system_shortcuts);
        let daemon_running = is_daemon_running();
        Self {
            config_path,
            config,
            system_shortcuts,
            conflicts,
            tab: GuiTab::Remaps,
            status_msg: "Ready — CPUI CPU-rendered key remapper".to_string(),
            status_is_err: false,
            new_name: String::new(),
            new_source: "KEY_PROG1".to_string(),
            new_target_kind: TargetKind::OpenPredatorSense,
            new_target_val: "Escape".to_string(),
            capture_rx: None,
            sc_name: String::new(),
            sc_binding: "<Super><Shift>p".to_string(),
            sc_command: "predator-sense".to_string(),
            sc_filter: String::new(),
            daemon_running,
            gnome_available,
        }
    }

    fn save_and_refresh(&mut self) {
        match self.config.save(&self.config_path) {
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
        self.status_msg = "Press any key or chord on your keyboard (10s timeout)...".to_string();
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
                    self.status_msg = format!("Captured key: {}", self.new_source);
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
        self.save_and_refresh();
        self.status_msg = "Added PredatorSense Key → Open PredatorSense.".to_string();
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
        self.save_and_refresh();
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
        self.save_and_refresh();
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
        self.save_and_refresh();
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

        // Check for immediate conflict before hooking
        let mut candidate = self.config.clone();
        candidate.custom_shortcuts.push(CustomShortcut {
            id: id.clone(),
            name: name.clone(),
            binding: gnome_accel.clone(),
            command: cmd.clone(),
            enabled: true,
        });
        let new_conflicts = detect_conflicts(&candidate, &self.system_shortcuts);

        self.config = candidate;
        self.save_and_refresh();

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

    fn render_remaps_tab(&mut self, ui: &mut Ui<'_>) {
        let waker = ui.waker();
        let border_col = Color::hex(0x404856);

        // Presets bar
        ui.flow().gap(8).children(|ui| {
            ui.text("Quick Presets:").muted();
            if ui.button("PredatorSense → Launch App").clicked() {
                self.add_preset_predator_sense();
            }
            if ui.button("Copilot → Ctrl+Space").clicked() {
                self.add_preset_copilot();
            }
            if ui.button("CapsLock → Escape").clicked() {
                self.add_preset_capslock_esc();
            }
        });

        // Add Remap Form
        ui.container(Style::column().p(12).gap(8).rounded(8).border(1.0, border_col))
            .children(|ui| {
                ui.text("Add Key / Chord Remap");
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
                    if ui.button(cap_label).clicked() && self.capture_rx.is_none() {
                        self.start_key_capture(waker);
                    }
                });
                ui.row().w_fill().gap(8).children(|ui| {
                    let kinds = [
                        (TargetKind::OpenPredatorSense, "Open PredatorSense"),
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
                    if ui.button("Add Remap").primary().clicked() {
                        self.add_custom_remap();
                    }
                });
            });

        // Active remaps list
        let mut toggle_idx: Option<usize> = None;
        let mut delete_idx: Option<usize> = None;

        ui.scroll().h_fill().w_fill().children(|ui| {
            ui.column().w_fill().gap(6).children(|ui| {
                for (idx, rule) in self.config.remaps.iter().enumerate() {
                    ui.key(rule.id.as_str(), |ui| {
                        ui.row()
                            .w_fill()
                            .p(10)
                            .gap(10)
                            .rounded(6)
                            .border(1.0, border_col)
                            .children(|ui| {
                                let mut en = rule.enabled;
                                if ui.switch(&mut en, "").changed() {
                                    toggle_idx = Some(idx);
                                }
                                ui.kbd(rule.source.display_string());
                                ui.text("→").muted();
                                ui.badge(rule.target.display_string());
                                ui.text(&rule.name).muted();
                                ui.spacer();
                                if ui.button("Delete").danger().clicked() {
                                    delete_idx = Some(idx);
                                }
                            });
                    });
                }
            });
        });

        if let Some(i) = toggle_idx {
            self.config.remaps[i].enabled = !self.config.remaps[i].enabled;
            self.save_and_refresh();
        }
        if let Some(i) = delete_idx {
            let removed = self.config.remaps.remove(i);
            self.save_and_refresh();
            self.status_msg = format!("Removed remap '{}'", removed.name);
            self.status_is_err = false;
        }
    }

    fn render_shortcuts_tab(&mut self, ui: &mut Ui<'_>) {
        let border_col = Color::hex(0x404856);
        // Hooked custom shortcut creator
        ui.container(Style::column().p(12).gap(8).rounded(8).border(1.0, border_col))
            .children(|ui| {
                ui.row().gap(8).children(|ui| {
                    ui.text("Add System Keyboard Shortcut");
                    if self.gnome_available {
                        ui.badge("Hooks into GNOME Settings").success();
                    } else {
                        ui.badge("Local keymaps.json").warning();
                    }
                });
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.text_input(&mut self.sc_name)
                        .placeholder("Name (e.g. Open PredatorSense)");
                    ui.text_input(&mut self.sc_binding)
                        .placeholder("Binding (e.g. <Super><Shift>p or Ctrl+Alt+P)");
                    ui.text_input(&mut self.sc_command)
                        .placeholder("Command (e.g. predator-sense)");
                    if ui.button("Add & Hook").primary().clicked() {
                        self.add_and_hook_shortcut();
                    }
                });
            });

        let mut delete_sc: Option<usize> = None;
        if !self.config.custom_shortcuts.is_empty() {
            ui.text("Managed Custom Shortcuts");
            for (idx, cs) in self.config.custom_shortcuts.iter().enumerate() {
                ui.key(cs.id.as_str(), |ui| {
                    ui.row()
                        .w_fill()
                        .p(8)
                        .gap(10)
                        .rounded(6)
                        .border(1.0, border_col)
                        .children(|ui| {
                            ui.kbd(&cs.binding);
                            ui.text(&cs.name);
                            ui.text(&cs.command).muted();
                            ui.spacer();
                            if ui.button("Remove").danger().clicked() {
                                delete_sc = Some(idx);
                            }
                        });
                });
            }
        }
        if let Some(i) = delete_sc {
            let removed = self.config.custom_shortcuts.remove(i);
            self.save_and_refresh();
            if self.gnome_available {
                let _ = sync_custom_shortcuts_to_gnome(&self.config.custom_shortcuts);
                self.refresh_system_shortcuts();
            }
            self.status_msg = format!("Removed shortcut '{}'", removed.name);
            self.status_is_err = false;
        }

        ui.row().w_fill().gap(8).children(|ui| {
            ui.text(format_args!(
                "System Keyboard Shortcuts ({})",
                self.system_shortcuts.len()
            ));
            ui.text_input(&mut self.sc_filter)
                .placeholder("Filter shortcuts...");
            if ui.button("Refresh").clicked() {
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
                            ui.kbd(&sc.binding);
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
            if ui.button("Re-scan Conflicts").clicked() {
                self.refresh_system_shortcuts();
                self.status_msg = format!("Scan complete: {} conflict(s) found.", self.conflicts.len());
                self.status_is_err = !self.conflicts.is_empty();
            }
        });

        if self.conflicts.is_empty() {
            ui.alert("No conflicts detected across your remaps and system keyboard shortcuts.")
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
                                ui.alert(msg).danger();
                            }
                            ConflictSeverity::Warning => {
                                ui.alert(msg).warning();
                            }
                        }
                    });
                }
            });
        });
    }

    fn render_daemon_tab(&mut self, ui: &mut Ui<'_>) {
        let border_col = Color::hex(0x404856);
        ui.container(Style::column().p(12).gap(10).rounded(8).border(1.0, border_col))
            .children(|ui| {
                ui.text("Predator Remap Daemon (evdev + uinput)");
                ui.row().gap(8).children(|ui| {
                    if self.daemon_running {
                        ui.badge("Running").success();
                    } else {
                        ui.badge("Stopped").warning();
                    }
                    ui.text(format_args!("Config: {}", self.config_path.display()))
                        .muted();
                });

                ui.row().w_fill().gap(8).children(|ui| {
                    ui.text("PredatorSense Key Action:");
                    ui.text_input(&mut self.config.predator_sense_command)
                        .placeholder("predator-remap --gui");
                    if ui.button("Save Command").clicked() {
                        self.save_and_refresh();
                        self.status_msg = "Saved PredatorSense launch command.".to_string();
                        self.status_is_err = false;
                    }
                });

                ui.row().gap(8).children(|ui| {
                    if ui.button("Start Daemon").primary().clicked() {
                        let exe = std::env::current_exe()
                            .unwrap_or_else(|_| PathBuf::from("predator-remap"));
                        match Command::new(exe)
                            .arg("--daemon")
                            .arg("--config")
                            .arg(&self.config_path)
                            .spawn()
                        {
                            Ok(_) => {
                                self.daemon_running = true;
                                self.status_msg = "Started predator-remap daemon.".to_string();
                                self.status_is_err = false;
                            }
                            Err(e) => {
                                self.status_msg = format!("Failed starting daemon: {e}");
                                self.status_is_err = true;
                            }
                        }
                    }
                    if ui.button("Stop Daemon").danger().clicked() {
                        let _ = Command::new("pkill")
                            .args(["-f", "predator-remap.*--daemon"])
                            .status();
                        self.daemon_running = is_daemon_running();
                        self.status_msg = "Stopped predator-remap daemon.".to_string();
                        self.status_is_err = false;
                    }
                    if ui.button("Refresh Status").clicked() {
                        self.daemon_running = is_daemon_running();
                    }
                });
            });
    }
}

impl App for RemapGuiApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.poll_capture();

        ui.column().w_fill().h_fill().p(16).gap(12).children(|ui| {
            // Header
            ui.row().w_fill().gap(10).children(|ui| {
                ui.heading("PredatorSense Key Remapper");
                ui.badge("CPUI");
                if self.daemon_running {
                    ui.badge("Daemon ON").success();
                } else {
                    ui.badge("Daemon OFF").warning();
                }
                ui.spacer();
                if self.conflicts.is_empty() {
                    ui.badge("0 Conflicts").success();
                } else {
                    ui.badge(format!("{} Conflict(s)", self.conflicts.len()))
                        .danger();
                }
            });

            // Tabs
            let tabs = [
                (GuiTab::Remaps, "Key Remaps"),
                (GuiTab::Shortcuts, "System Shortcuts"),
                (GuiTab::Conflicts, "Conflicts"),
                (GuiTab::Daemon, "Daemon & Settings"),
            ];
            ui.tabs(&mut self.tab, &tabs);

            // Body
            match self.tab {
                GuiTab::Remaps => self.render_remaps_tab(ui),
                GuiTab::Shortcuts => self.render_shortcuts_tab(ui),
                GuiTab::Conflicts => self.render_conflicts_tab(ui),
                GuiTab::Daemon => self.render_daemon_tab(ui),
            }

            // Footer status bar
            if self.status_is_err {
                ui.alert(&self.status_msg).danger();
            } else {
                ui.text(&self.status_msg).muted();
            }
        });
    }
}

pub fn run_gui(config_path: PathBuf) -> Result<(), String> {
    let options = Options::new("PredatorSense Key Remapper")
        .size(960, 660)
        .min_size(760, 520)
        .centered();
    cpui::run(options, RemapGuiApp::new(config_path))
        .map_err(|e| format!("Failed launching CPUI GUI: {e:?}"))
}
