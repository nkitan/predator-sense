#[allow(dead_code)]
mod config;
mod keymap;
mod remap_daemon;
mod remap_gui;
mod shortcuts;

use clap::Parser;
use keymap::{ConflictSeverity, KeymapConfig, detect_conflicts};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "predator-remap",
    version,
    about = "Ultra-lightweight CPUI Key Remapper & System Shortcut Manager for Acer Predator Helios 16"
)]
struct Cli {
    /// Launch the CPU-rendered CPUI GUI (default when no flags are passed)
    #[arg(long)]
    gui: bool,

    /// Run the evdev + uinput key remapping daemon
    #[arg(long)]
    daemon: bool,

    /// Listen to keyboard events and print evdev keycodes & chords
    #[arg(long)]
    detect_key: bool,

    /// List all detected system keyboard shortcuts
    #[arg(long)]
    list_shortcuts: bool,

    /// Scan remaps and system shortcuts for conflicts
    #[arg(long)]
    conflicts: bool,

    /// Sync managed custom shortcuts into GNOME system keyboard shortcuts
    #[arg(long)]
    sync_shortcuts: bool,

    /// Path to keymaps.json
    #[arg(long)]
    config: Option<PathBuf>,
}

fn resolve_keymaps_path(explicit: Option<PathBuf>) -> PathBuf {
    explicit.unwrap_or_else(KeymapConfig::default_path)
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let config_path = resolve_keymaps_path(cli.config);

    let has_cli = cli.daemon
        || cli.detect_key
        || cli.list_shortcuts
        || cli.conflicts
        || cli.sync_shortcuts;

    if cli.gui || !has_cli {
        return remap_gui::run_gui(config_path);
    }

    if cli.detect_key {
        return remap_daemon::detect_keys_cli();
    }

    if cli.daemon {
        return remap_daemon::run_daemon(config_path);
    }

    if cli.list_shortcuts {
        let sys = shortcuts::list_system_shortcuts();
        println!("=== System Keyboard Shortcuts ({}) ===", sys.len());
        for sc in sys {
            println!("  {:<24} {:<30} ({})", sc.binding, sc.name, sc.source);
        }
    }

    if cli.sync_shortcuts {
        let cfg = KeymapConfig::load(&config_path);
        let n = shortcuts::sync_custom_shortcuts_to_gnome(&cfg.custom_shortcuts)?;
        println!("[+] Synced {n} custom shortcut(s) into GNOME keyboard settings.");
    }

    if cli.conflicts {
        let cfg = KeymapConfig::load(&config_path);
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

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("[!] Error: {e}");
        std::process::exit(1);
    }
}
