# Acer Predator Helios 16 (PH16-72) — PredatorSense Linux Control Center

[![Platform: Linux](https://img.shields.io/badge/Platform-Linux-blue.svg)](#installation)
[![Rust: Edition 2024](https://img.shields.io/badge/Rust-TUI%20%2B%20CPUI%20GUI-orange.svg)](#usage)
[![Hardware: Acer Predator PH16-72](https://img.shields.io/badge/Hardware-Acer%20Predator%20PH16--72-00AEC7.svg)](#architecture)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

A native **Rust** PredatorSense control center, Pulsar RGB lighting studio, full-system settings persistence suite, and `evdev`/`uinput` key remapper for the **Acer Predator Helios 16 (PH16-72)** on Linux — featuring both a **Ratatui TUI** and an ultra-lightweight CPU-rendered **CPUI GUI** (`predator-sense --gui`).

## Key Features

- **Scenario / Thermal Profiles (`linuwu_sense`)**: Eco, Quiet, Balanced, Performance, Turbo.
- **Fans & Cooling (`linuwu_sense` + `hwmon`)**: Live CPU/GPU RPM & temps, Auto / Max / Custom CPU & GPU fan speeds.
- **Hardware Toggles (`linuwu_sense`)**: Battery 80% Charge Limit, LCD Overdrive, Power-Off USB Charging, Keyboard 30s Backlight Timeout, Boot Animation & Sound, Battery Calibration.
- **Rear Lightbar (7 Zones) & Base Logo (1 Zone)**: Dedicated DKMS Linux kernel driver (`predator_lighting`) over ACPI/WMI — automatically rebuilds across kernel upgrades.
- **Rear Cover Logo (3 Zones)**: Direct `hidraw` USB HID (`0x0D62:0xBA51`) control over Left Wing, Crown, and Right Wing + 5 dynamic modes.
- **Per-Key Keyboard & MagKey 3.0 WASD**: Direct `hidraw` USB HID (`0x05AF:0x666A`, Interface 3) for static, 4-zone, MagKey WASD, and 25 hardware animation modes.
- **Full Settings Persistence & Boot Restore**: Saves thermal profile, fan speeds, hardware toggles, and lighting state to `~/.config/predator-lights/settings.json` and restores them at boot via `predator-sense --restore`.
- **Key Remapper & GNOME Shortcut Hook**:
  - Maps the **PredatorSense key** (`KEY_PROG1`) to launch the native CPUI GUI (`predator-sense --gui`).
  - Supports remapping the **Copilot chord** (`Super+Shift+F23`), single keys, modifier chords, and custom commands via a detached `evdev` + `uinput` background service (`predator-sense --daemon`).
  - Hooks custom keyboard shortcuts directly into GNOME `gsettings` and scans for conflicts across all remaps and system shortcuts.
- **Wallpaper Color Sync**: Reads `pywal` cache or extracts dominant colors natively in Rust via the `image` crate.
- **Self-Upgrade (`--upgrade` / `--check-update`), Doctor (`--doctor`), & Demo Mode (`--demo`)**.

---

## Installation

### One-Step Installer (Recommended)
```bash
bash scripts/install.sh
```
This installs build dependencies, builds/registers the `predator_lighting` DKMS kernel module + unified udev rules (`hidraw`, EC sysfs, `acer-wmi`, `/dev/uinput`), stops any active daemon before atomically installing `/usr/local/bin/predator-sense` (and `/usr/local/bin/predator-lights`), and installs the systemd units.

### Enable Boot Restore & Key Remapper Services
```bash
sudo systemctl enable --now predator-sense.service predator-remap.service
```

### Self-Upgrade Later
```bash
predator-sense --check-update   # Check GitHub for new commits
predator-sense --upgrade        # Pull, rebuild, and reinstall cleanly
```

---

## Usage

### Native CPUI GUI & Interactive TUI
```bash
predator-sense --gui          # Launch lightweight CPU-rendered CPUI GUI
predator-sense                # Launch full-screen Ratatui TUI
predator-sense --demo         # Safe preview without hardware writes (works with --gui or --tui)
predator-sense --doctor       # Run hardware/kernel/udev diagnostics
```
Closing the `--gui` window frees all UI resources while keeping `predator-sense --daemon` running independently in the background.

**TUI Keybindings:**
- `↑`/`↓` or `j`/`k`: Navigate controls
- `←`/`→` or `h`/`l`: Live-adjust profile, fan speed, brightness, color swatch, effect mode, or toggle
- `Enter` / `Space`: Apply / open custom `#RRGGBB` input modal
- `w`: Wallpaper color sync &nbsp;|&nbsp; `t`: Predator Teal &nbsp;|&nbsp; `0`: All lights off
- `m`: Key Remaps & Conflicts modal &nbsp;|&nbsp; `d`: Doctor diagnostics &nbsp;|&nbsp; `r`: Refresh &nbsp;|&nbsp; `q`: Quit

### CLI Examples
```bash
# Live telemetry & driver status
predator-sense --status

# Thermal profiles, fans & toggles (automatically persisted)
predator-sense --profile turbo
predator-sense --fans 60,70
predator-sense --battery-limit on --lcd-overdrive on

# Snapshot or restore saved settings
predator-sense --save
predator-sense --restore

# Key remapper & shortcuts
predator-sense --detect-key
predator-sense --list-shortcuts
predator-sense --conflicts
predator-sense --sync-shortcuts

# Lighting controls
predator-lights --all "#00AEC7"
predator-lights --wallpaper
predator-lights --lightbar-7zones "#FF0000" "#FF7F00" "#FFFF00" "#00FF00" "#0000FF" "#4B0082" "#8B00FF"
predator-lights --cover-logo-3zones "#FF0000" "#FFFFFF" "#0000FF"
predator-lights --base-logo "#00D4FF"
predator-lights --kb-zones "#FF0000" "#00FF00" "#0000FF" "#FF00FF"
predator-lights --magkey-wasd "#FF0000" "#00FF00" "#0000FF" "#FFFF00"
predator-lights --kb-mode wave --speed 5 --brightness 8
```

---

## Project Structure

```text
predator-sense/
├── src/
│   ├── main.rs         # CLI entry point (--tui / --gui / --daemon / --upgrade / --restore / --doctor)
│   ├── tui.rs          # Ratatui full-screen TUI + Key Remaps modal
│   ├── remap_gui.rs    # Unified CPU-rendered CPUI GUI (Dashboard, Pulsar RGB, Hardware, Remaps, Shortcuts, Conflicts, Service)
│   ├── remap_daemon.rs # Pure-Rust evdev + uinput key/chord remapping daemon
│   ├── shortcuts.rs    # GNOME gsettings custom-keybindings hook & system shortcut scanner
│   ├── keymap.rs       # Persistent keymaps (~/.config/predator-lights/keymaps.json) & conflict detector
│   ├── worker.rs       # Background worker thread with command coalescing
│   ├── sense.rs        # linuwu_sense / acer-wmi profiles, fans, toggles, hwmon telemetry
│   ├── lighting.rs     # USB HID lighting (Sunrex keyboard/MagKey, Darfon cover logo) + EC lightbar
│   ├── wallpaper.rs    # pywal cache / dominant-color wallpaper sync
│   ├── upgrade.rs      # Self-upgrade (--upgrade / --check-update)
│   └── config.rs       # Persistent XDG JSON state (~/.config/predator-lights/settings.json)
├── kernel/             # DKMS module `predator_lighting` (predator_lighting.c, Makefile, dkms.conf)
├── scripts/
│   ├── install.sh             # One-step installer (deps, DKMS, udev, binary, systemd units)
│   ├── install-module.sh      # DKMS + udev installer
│   ├── bump-version.sh        # Automatic patch/minor/major version bumper (+ pre-commit hook)
│   ├── predator-sense.service # Systemd oneshot unit for `predator-sense --restore`
│   └── predator-remap.service # Systemd service unit for `predator-sense --daemon`
├── docs/               # ARCHITECTURE.md, PREDATOR_SENSE_USB_LIGHTING_SPEC.md
└── Cargo.toml
```

## Development

```bash
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- --demo        # safe TUI preview on simulated hardware (no writes)
cargo run -- --gui --demo  # safe CPUI GUI preview on simulated hardware
make -C kernel             # kernel module build check
bash scripts/bump-version.sh --install-hooks  # auto-bump version on commit if not already bumped
```

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Crate layout, hardware interfaces, DKMS packaging, persistence, and systemd units.
- [docs/PREDATOR_SENSE_USB_LIGHTING_SPEC.md](docs/PREDATOR_SENSE_USB_LIGHTING_SPEC.md) — Reverse-engineered USB HID packet framing, checksums, opcodes, and matrix index tables.
- [AGENTS.md](AGENTS.md) — Developer & coding-agent invariants and verification commands.

## License

MIT — see [LICENSE](LICENSE).
