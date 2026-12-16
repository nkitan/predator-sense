use crate::config::{AppState, Rgb};
use crate::lighting::LightingController;
use crate::sense::{DoctorCheck, SenseController, Telemetry, is_persistent_toggle, normalize_thermal_profile};
use crate::wallpaper;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum WorkerCommand {
    RefreshTelemetry,
    RunDoctor,
    SetProfile(String),
    SetFans(u8, u8),
    SetToggle(String, bool),
    SetBrightness(u8),
    SetAnimSpeed(u8),
    SetZoneColor { target: String, rgb: Rgb },
    SetKeyboardMode { mode: String, speed: u8 },
    SetLightbarMode { mode: String, speed: u8 },
    SetCoverLogoMode { mode: String, speed: u8 },
    SyncWallpaper(Option<String>),
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum WorkerEvent {
    Telemetry(Telemetry),
    LightingState(AppState),
    Doctor(Vec<DoctorCheck>),
    Toast { message: String, is_error: bool },
}

pub struct WorkerHandle {
    pub tx: Sender<WorkerCommand>,
    pub rx: Receiver<WorkerEvent>,
}

pub fn spawn_worker(demo: bool, config_path: Option<PathBuf>) -> WorkerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCommand>();
    let (evt_tx, evt_rx) = mpsc::channel::<WorkerEvent>();

    thread::spawn(move || {
        let mut sense = SenseController::new(demo);
        let resolved_cfg = AppState::resolve_path(config_path.as_deref());
        let mut lighting = LightingController::with_config_path(resolved_cfg, demo);

        // Send initial state & telemetry immediately
        let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
        let _ = evt_tx.send(WorkerEvent::Telemetry(sense.get_telemetry(true)));
        let _ = evt_tx.send(WorkerEvent::Doctor(sense.run_doctor()));

        let mut last_poll = Instant::now();

        loop {
            match cmd_rx.recv_timeout(Duration::from_millis(250)) {
                Ok(WorkerCommand::Shutdown) => break,
                Ok(first) => {
                    let (batch, shutdown) = coalesce_commands(first, &cmd_rx);
                    for cmd in batch {
                        handle_command(cmd, &mut sense, &mut lighting, &evt_tx);
                    }
                    if shutdown {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            if last_poll.elapsed() >= Duration::from_secs(2) {
                last_poll = Instant::now();
                let _ = evt_tx.send(WorkerEvent::Telemetry(sense.get_telemetry(true)));
            }
        }
    });

    WorkerHandle {
        tx: cmd_tx,
        rx: evt_rx,
    }
}

fn coalesce_commands(
    first: WorkerCommand,
    rx: &Receiver<WorkerCommand>,
) -> (Vec<WorkerCommand>, bool) {
    let mut all = vec![first];
    while let Ok(c) = rx.try_recv() {
        all.push(c);
    }

    let mut shutdown = false;
    let mut last_brightness: Option<usize> = None;
    let mut last_speed: Option<usize> = None;
    let mut last_fans: Option<usize> = None;

    for (i, c) in all.iter().enumerate() {
        match c {
            WorkerCommand::Shutdown => shutdown = true,
            WorkerCommand::SetBrightness(_) => last_brightness = Some(i),
            WorkerCommand::SetAnimSpeed(_) => last_speed = Some(i),
            WorkerCommand::SetFans(_, _) => last_fans = Some(i),
            _ => {}
        }
    }

    let mut out = Vec::with_capacity(all.len());
    for (i, c) in all.into_iter().enumerate() {
        match c {
            WorkerCommand::Shutdown => {}
            WorkerCommand::SetBrightness(_) if last_brightness != Some(i) => {}
            WorkerCommand::SetAnimSpeed(_) if last_speed != Some(i) => {}
            WorkerCommand::SetFans(_, _) if last_fans != Some(i) => {}
            other => out.push(other),
        }
    }
    (out, shutdown)
}

fn handle_command(
    cmd: WorkerCommand,
    sense: &mut SenseController,
    lighting: &mut LightingController,
    evt_tx: &Sender<WorkerEvent>,
) {
    match cmd {
        WorkerCommand::RefreshTelemetry => {
            let _ = evt_tx.send(WorkerEvent::Telemetry(sense.get_telemetry(true)));
            let _ = evt_tx.send(WorkerEvent::Doctor(sense.run_doctor()));
        }
        WorkerCommand::RunDoctor => {
            let _ = evt_tx.send(WorkerEvent::Doctor(sense.run_doctor()));
        }
        WorkerCommand::SetProfile(prof) => match sense.set_thermal_profile(&prof) {
            Ok(msg) => {
                if let Some(norm) = normalize_thermal_profile(&prof) {
                    lighting.state.thermal_profile = Some(norm.to_string());
                    lighting.save_state();
                }
                let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: msg,
                    is_error: false,
                });
                let _ = evt_tx.send(WorkerEvent::Telemetry(sense.get_telemetry(false)));
            }
            Err(e) => {
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: e,
                    is_error: true,
                });
            }
        },
        WorkerCommand::SetFans(cpu, gpu) => match sense.set_fan_speed(cpu, gpu) {
            Ok(msg) => {
                lighting.state.fan_speed = Some((cpu.min(100), gpu.min(100)));
                lighting.save_state();
                let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: msg,
                    is_error: false,
                });
                let _ = evt_tx.send(WorkerEvent::Telemetry(sense.get_telemetry(false)));
            }
            Err(e) => {
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: e,
                    is_error: true,
                });
            }
        },
        WorkerCommand::SetToggle(key, enabled) => match sense.set_toggle(&key, enabled) {
            Ok(msg) => {
                if is_persistent_toggle(&key) {
                    lighting.state.toggles.insert(key, enabled);
                    lighting.save_state();
                }
                let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: msg,
                    is_error: false,
                });
                let _ = evt_tx.send(WorkerEvent::Telemetry(sense.get_telemetry(false)));
            }
            Err(e) => {
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: e,
                    is_error: true,
                });
            }
        },
        WorkerCommand::SetAnimSpeed(speed) => {
            let sp = speed.clamp(1, 9);
            let report = lighting.set_anim_speed(sp);
            let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
            if report.all_ok() {
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: format!("Effect speed → {}/9", sp),
                    is_error: false,
                });
            } else {
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: format!(
                        "Effect speed {}/9 (failed: {})",
                        sp,
                        report.failed_names().join(", ")
                    ),
                    is_error: true,
                });
            }
        }
        WorkerCommand::SetBrightness(val) => {
            let report = lighting.apply_brightness(val);
            let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
            if report.all_ok() {
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: format!("Master brightness → {}/10", val),
                    is_error: false,
                });
            } else {
                let _ = evt_tx.send(WorkerEvent::Toast {
                    message: format!(
                        "Brightness {}/10 applied (failed: {})",
                        val,
                        report.failed_names().join(", ")
                    ),
                    is_error: true,
                });
            }
        }
        WorkerCommand::SetZoneColor { target, rgb } => {
            let hx = crate::config::rgb_to_hex(rgb);
            let res: Result<String, String> = match target.as_str() {
                "all" => {
                    let rep = lighting.set_all(rgb, None);
                    if rep.all_ok() {
                        Ok(format!("All lighting zones → {}", hx))
                    } else {
                        Err(format!(
                            "Partial sync {} (failed: {} — press 'd' for Doctor)",
                            hx,
                            rep.failed_names().join(", ")
                        ))
                    }
                }
                "keyboard" => lighting
                    .set_keyboard_static(rgb, None)
                    .map(|_| format!("Keyboard → {}", hx)),
                "magkey" => lighting
                    .set_magkey_cluster(rgb, None)
                    .map(|_| format!("MagKey WASD → {}", hx)),
                "lightbar" => lighting
                    .set_lightbar_uniform(rgb, None)
                    .map(|_| format!("Rear Lightbar (7Z) → {}", hx)),
                "cover_logo" => lighting
                    .set_cover_logo_uniform(rgb, None)
                    .map(|_| format!("Cover Logo (3Z) → {}", hx)),
                "base_logo" => lighting
                    .set_base_logo(rgb, None)
                    .map(|_| format!("Base Logo → {}", hx)),
                _ => Err(format!("Unknown lighting target '{}'", target)),
            };
            let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
            match res {
                Ok(msg) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: msg,
                        is_error: false,
                    });
                }
                Err(e) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: e,
                        is_error: true,
                    });
                }
            }
        }
        WorkerCommand::SetKeyboardMode { mode, speed } => {
            let res = lighting.set_keyboard_mode(&mode, speed, None);
            let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
            match res {
                Ok(()) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: format!("Keyboard effect → {} (speed {})", mode, speed),
                        is_error: false,
                    });
                }
                Err(e) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: e,
                        is_error: true,
                    });
                }
            }
        }
        WorkerCommand::SetLightbarMode { mode, speed } => {
            let res = lighting.set_lightbar_mode(&mode, speed, None);
            let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
            match res {
                Ok(()) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: format!("Rear Lightbar effect → {} (speed {})", mode, speed),
                        is_error: false,
                    });
                }
                Err(e) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: e,
                        is_error: true,
                    });
                }
            }
        }
        WorkerCommand::SetCoverLogoMode { mode, speed } => {
            let res = lighting.set_cover_logo_mode(&mode, speed, None);
            let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
            match res {
                Ok(()) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: format!("Cover Logo effect → {} (speed {})", mode, speed),
                        is_error: false,
                    });
                }
                Err(e) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: e,
                        is_error: true,
                    });
                }
            }
        }
        WorkerCommand::SyncWallpaper(path) => {
            match wallpaper::create_theme_from_wallpaper(path.as_deref()) {
                Ok(theme) => {
                    let mut failed = Vec::new();
                    if lighting
                        .set_lightbar_7zones(theme.lightbar_zones, None)
                        .is_err()
                    {
                        failed.push("lightbar");
                    }
                    if lighting.set_base_logo(theme.base_logo, None).is_err() {
                        failed.push("base_logo");
                    }
                    if lighting.set_magkey_cluster(theme.primary, None).is_err() {
                        failed.push("magkey");
                    }
                    if lighting
                        .set_keyboard_zones(theme.keyboard_zones, None)
                        .is_err()
                    {
                        failed.push("keyboard");
                    }
                    if lighting
                        .set_cover_logo_3zones(theme.cover_logo_zones, None)
                        .is_err()
                    {
                        failed.push("cover_logo");
                    }
                    let _ = evt_tx.send(WorkerEvent::LightingState(lighting.state.clone()));
                    if failed.is_empty() {
                        let _ = evt_tx.send(WorkerEvent::Toast {
                            message: format!("Wallpaper synced: {}", theme.wallpaper),
                            is_error: false,
                        });
                    } else {
                        let _ = evt_tx.send(WorkerEvent::Toast {
                            message: format!("Wallpaper synced (failed: {})", failed.join(", ")),
                            is_error: true,
                        });
                    }
                }
                Err(e) => {
                    let _ = evt_tx.send(WorkerEvent::Toast {
                        message: e,
                        is_error: true,
                    });
                }
            }
        }
        WorkerCommand::Shutdown => {}
    }
}
