# Acer Predator Helios 16 (PH16-72) — PredatorSense Linux Control Center

[![Platform: Linux](https://img.shields.io/badge/Platform-Linux-blue.svg)](#installation)
[![Rust: Edition 2024](https://img.shields.io/badge/Rust-Ratatui%20TUI-orange.svg)](#usage)
[![Hardware: Acer Predator PH16-72](https://img.shields.io/badge/Hardware-Acer%20Predator%20PH16--72-00D4FF.svg)](#architecture)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

A native **Rust + Ratatui** PredatorSense replacement and full RGB lighting controller for the **Acer Predator Helios 16 (PH16-72)** on Linux.

Inspired by **Arch-Sense** (Layout C dashboard, keyboard-first live controls, background worker thread, built-in Doctor diagnostics, and `--demo` mode) and unified with full PH16-72 hardware support:

- **Scenario / Thermal Profiles (`linuwu_sense`)**: Eco, Quiet, Balanced, Performance, Turbo.
- **Fans & Cooling (`linuwu_sense` + `hwmon`)**: Live CPU/GPU RPM & temps, Auto / Max / Presets, and independent custom CPU/GPU fan speeds.
- **Hardware Toggles (`linuwu_sense`)**: Battery 80% Charge Limit, LCD Overdrive, Power-Off USB Charging, Keyboard 30s Backlight Timeout, Boot Animation & Sound, Battery Calibration.
- **Rear Lightbar (7 Zones) & Base Logo (1 Zone)**: Dedicated DKMS Linux kernel driver (`predator_lighting`) over ACPI/WMI — automatically rebuilds across kernel upgrades.
- **Rear Cover Logo (3 Zones)**: Direct `hidraw` USB HID (`0x0D62:0xBA51`) control over Left Wing, Crown, and Right Wing + 5 dynamic modes.
- **Per-Key Keyboard & MagKey 3.0 WASD**: Direct `hidraw` USB HID (`0x05AF:0x666A`, Interface 3) for static, 4-zone, MagKey WASD, and 25 hardware animation modes.
- **Wallpaper Color Sync**: Reads `pywal` cache or extracts dominant colors natively in Rust via the `image` crate.
- **Built-in Doctor (`--doctor` / `d`) & Demo Mode (`--demo`)**.

---

## Installation

### 1. Install DKMS Kernel Module & udev Rules (Required for Rear Lightbar, Base Logo & Non-Root Controls)
```bash
sudo bash scripts/install-module.sh
```
This installs `predator_lighting` via DKMS (so it survives Arch/kernel updates) and configures unified udev permissions for `hidraw`, `/sys/devices/platform/predator-lighting/*`, and `/sys/devices/platform/acer-wmi/*`.

### 2. Build & Install Native Rust Binary
```bash
cargo build --release
sudo cp target/release/predator-sense /usr/local/bin/predator-sense
sudo ln -sf /usr/local/bin/predator-sense /usr/local/bin/predator-lights
```
*(Or run `sudo ./install.sh` to automate dependencies, DKMS, udev rules, and binary installation in one step.)*

### 3. Optional: Restore Lighting Automatically on Boot
```bash
sudo cp scripts/predator-sense.service /etc/systemd/system/
sudo systemctl enable predator-sense.service
```

---

## Usage

### Interactive TUI (Arch-Sense Layout C)
```bash
predator-sense          # Launch full-screen TUI
predator-sense --demo   # Preview TUI on simulated PH16-72 hardware
predator-sense --doctor # Run hardware/kernel/udev diagnostics
```

**TUI Keybindings:**
- `↑`/`↓` or `j`/`k`: Navigate controls
- `←`/`→` or `h`/`l`: Live-adjust profile, fan speed, brightness, color swatch, effect mode, or toggle
- `Enter` / `Space`: Apply / open custom `#RRGGBB` input modal
- `w`: Wallpaper color sync &nbsp;|&nbsp; `t`: Predator Teal &nbsp;|&nbsp; `0`: All lights off
- `d`: Open Doctor diagnostics overlay &nbsp;|&nbsp; `r`: Refresh telemetry &nbsp;|&nbsp; `q`: Quit

### CLI Examples
```bash
# Live telemetry & driver status
predator-sense --status

# Thermal profiles & fans
predator-sense --profile turbo
predator-sense --fans max
predator-sense --fans 60,70
predator-sense --fans auto

# Hardware toggles
predator-sense --battery-limit on --lcd-overdrive on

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
│   ├── main.rs       # CLI entry point (clap) + --doctor diagnostics
│   ├── tui.rs        # Ratatui full-screen TUI (Arch-Sense Layout C)
│   ├── worker.rs     # Background worker thread (HID/sysfs/nvidia-smi I/O off the UI loop)
│   ├── sense.rs      # linuwu_sense / acer-wmi profiles, fans, toggles, hwmon telemetry
│   ├── lighting.rs   # USB HID lighting (Sunrex keyboard/MagKey, Darfon cover logo) + EC lightbar
│   ├── wallpaper.rs  # pywal cache / dominant-color wallpaper sync
│   └── config.rs     # Color parsing, settings persistence
├── kernel/           # DKMS module `predator_lighting` (rear lightbar + base logo over ACPI/WMI)
│                     #   predator_lighting.c, Makefile, dkms.conf
├── scripts/
│   ├── install-module.sh        # DKMS + udev installer
│   └── predator-sense.service   # Optional systemd boot-restore unit
├── docs/             # ARCHITECTURE.md, PREDATOR_SENSE_USB_LIGHTING_SPEC.md
├── install.sh        # One-step installer (deps, DKMS, udev, binary)
└── Cargo.toml
```

## Development

```bash
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- --demo      # safe TUI preview on simulated hardware (no writes)
cargo run -- --doctor    # hardware/kernel/udev diagnostics
make -C kernel           # kernel module build check
```

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Crate layout, hardware interfaces, DKMS packaging, and systemd boot restore.
- [docs/PREDATOR_SENSE_USB_LIGHTING_SPEC.md](docs/PREDATOR_SENSE_USB_LIGHTING_SPEC.md) — Reverse-engineered USB HID packet framing, checksums, opcodes, and matrix index tables.
- [AGENTS.md](AGENTS.md) — Developer & coding-agent invariants and verification commands.

## License

MIT License. Reverse-engineered vendor binaries (not tracked in git) remain property of Acer Inc. and respective vendors.
