# Architecture & Hardware Integration (PH16-72)

## Module Overview

```text
src/
├── main.rs        # Clap CLI entrypoint (--tui / --gui / --daemon / --demo / --doctor / --status / --restore)
├── tui.rs         # Arch-Sense Layout C Ratatui TUI (thermals, lighting, keymaps modal, diagnostics)
├── worker.rs      # Background mpsc worker thread for non-blocking HID, sysfs, and telemetry I/O
├── lighting.rs    # Sunrex USB HID, Darfon USB HID, and EC sysfs lighting controller
├── sense.rs       # Linuwu-Sense (acer-wmi) profiles, fan control, toggles, telemetry, and Doctor checks
├── wallpaper.rs   # Desktop wallpaper detection (GNOME/swww/hyprpaper/pywal) & native image quantization
├── config.rs      # Persistent XDG JSON state (~/.config/predator-lights/settings.json) & color parsing
├── upgrade.rs     # Git/Cargo self-upgrade (`--upgrade`, `--check-update`) with service stop/restart
├── remap_gui.rs   # Unified CPU-rendered CPUI GUI (PredatorSense + Key Remaps, Shortcuts, Conflicts, Service)
├── remap_daemon.rs# Pure-Rust evdev + uinput key/chord remapping daemon (PredatorSense, Copilot, etc.)
├── shortcuts.rs   # System keyboard shortcuts hook (GNOME gsettings custom-keybindings & scanner)
└── keymap.rs      # Persistent keymap/shortcut config (~/.config/predator-lights/keymaps.json) & conflict checker

kernel/
├── predator_lighting.c  # Linux ACPI/WMI platform driver for 7-zone Rear Lightbar & Base Logo
├── Makefile             # Out-of-tree kbuild Makefile
└── dkms.conf            # DKMS definition for automatic rebuilds across kernel upgrades

scripts/
├── install.sh             # One-step installer (deps, DKMS, udev, atomic binary install, systemd units)
├── install-module.sh      # DKMS build/install + unified udev rules for HID, EC lighting, acer-wmi, and uinput
├── bump-version.sh        # Idempotent version bumper for Cargo.toml/Cargo.lock (with `--install-hooks`)
├── predator-sense.service # Optional systemd oneshot unit running `predator-sense --restore` on boot
└── predator-remap.service # Optional systemd daemon unit running `predator-sense --daemon` on boot
```

## Hardware Interfaces

| Subsystem | Physical Hardware | Linux Interface | Driver |
| :--- | :--- | :--- | :--- |
| Thermal Profiles | Eco / Quiet / Balanced / Performance / Turbo | `/sys/devices/platform/acer-wmi/platform-profile/*/profile` | `linuwu_sense` |
| Fan Control & RPM | CPU & GPU Fans (Auto / Max / Custom %) | `/sys/devices/platform/acer-wmi/predator_sense/fan_speed`, `hwmon*/fan{1,2}_input` | `linuwu_sense` |
| Hardware Toggles | Battery 80% Limit, LCD Overdrive, USB Charging, Backlight Timeout, Boot Sound, Calibration | `/sys/devices/platform/acer-wmi/predator_sense/*` | `linuwu_sense` |
| Rear Lightbar | 7 physical zones + 5 EC animation modes | `/sys/devices/platform/predator-lighting/{lightbar,lightbar_mode}` | `predator_lighting` (DKMS) |
| Base Logo | 1 zone below display / near keyboard | `/sys/devices/platform/predator-lighting/base_logo` | `predator_lighting` (DKMS) |
| Rear Cover Logo | 3 zones (Left Wing, Crown, Right Wing) | USB HID `0x0D62:0xBA51` (Interface 0, `hidraw`) | Direct HID (`hidapi`) |
| Keyboard & MagKey | 126-key matrix, 4 zones, WASD MagKey 3.0, 25 effects | USB HID `0x05AF:0x666A` (Interface 3, `hidraw`) | Direct HID (`hidapi`) |

## Persistence & Boot Restore

1. Every lighting, thermal profile, fan speed, and hardware toggle update (excluding one-shot `battery_calibration`) persists to `~/.config/predator-lights/settings.json` atomically via write-then-rename.
2. `predator-sense --save` snapshots live thermal profile, fan speeds, hardware
   toggles, and all lighting colours (per-zone colours, animation modes, speed,
   and per-device brightness) into `settings.json`, so `predator-sense --restore`
   can rebuild the full lighting state on boot. `--config <PATH>` (or
   `PREDATOR_SENSE_CONFIG`) overrides the config file path.
3. When `predator-sense --restore` runs at boot as `root` via `systemd`, it resolves the config path in order: `--config` / `PREDATOR_SENSE_CONFIG` → `SUDO_USER` home → `/root/.config/predator-lights/settings.json` → `/etc/predator-sense/settings.json` → newest `/home/*/.config/predator-lights/settings.json`. Restore is read-only on `settings.json` and applies thermal profile before fan speeds so profile transitions do not reset custom fan curves.
4. Create an initial config if none exists yet, then enable automatic boot restore:
   ```bash
   predator-sense --save
   sudo cp scripts/predator-sense.service /etc/systemd/system/
   sudo systemctl enable --now predator-sense.service
   ```
