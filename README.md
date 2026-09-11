# Acer Predator Helios 16 (PH16-72) Lighting Controller & Reverse Engineering Suite

[![Platform: Windows & Linux](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux-blue.svg)](#installation)
[![Python: 3.9+](https://img.shields.io/badge/Python-3.9%2B-brightgreen.svg)](https://www.python.org/)
[![Hardware: Acer Predator PH16-72](https://img.shields.io/badge/Hardware-Acer%20Predator%20PH16--72-orange.svg)](#hardware-architecture)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

A complete reverse-engineered hardware control suite and cross-platform CLI tool for controlling the full RGB lighting ecosystem on the **Acer Predator Helios 16 (PH16-72)** laptop without needing the proprietary PredatorSense UI.

---

## Features

- **Interactive Terminal User Interface (TUI)**: Beautiful full-screen TUI with real-time chassis layout visualizer, clickable zone pickers, color presets, brightness sliders, and animation selectors.
- **Wallpaper Color Synchronization (pywal / Pillow)**: Automatically extracts color palettes from your active desktop wallpaper and seamlessly applies harmonized gradients across all laptop lighting zones with a single click or command (`--wallpaper`).
- **Single-Step Installation**: One-click / one-command installers for both Linux (`sudo ./install.sh`) and Windows (`install.bat`).
- **Rear Exhaust Lightbar**: Full independent control over all **7 physical lighting zones** (Far Left to Far Right) or uniform solid/effect modes.
- **Rear Cover Logo (Predator Shield)**: Full independent control over all **3 physical zones** (Left Wing, Center Crown, Right Wing).
- **Base / Chassis Logo**: Single-zone dedicated color control.
- **MagKey 3.0 Cluster (WASD)**: Dedicated firmware mode control (MAG_STATIC, MAG_Wave, etc.) as well as individual per-key color assignments for W, A, S, and D.
- **Keyboard RGB**: Full per-key individually addressable LED matrix (126+ keys), 4-zone split mode, and 20+ hardware effect presets.
- **Unified Laptop Sync**: Synchronize all lights across the entire chassis with a single command.
- **Multi-Interface Hardware Control**:
  - Direct **USB HID** for the Per-Key Keyboard, MagKey cluster, and Cover Logo.
  - Dedicated **Linux Kernel Driver (`predator_lighting`)** exposing sysfs attributes for the ACPI/WMI Embedded Controller (EC) controlling the Rear Lightbar (7 physical zones) and Base Logo.
  - Optional **OpenRGB SDK Protocol (127.0.0.1:6742)** support when Acer services or an OpenRGB server are running.

---

## Hardware Architecture

```mermaid
flowchart TD
    subgraph HostSystem["Host Operating System (Linux / Windows)"]
        CLI["predator_ctl.py (CLI / Interactive Menu)"]

        subgraph DirectControl["Direct Linux Hardware Control"]
            HIDAPI["hidapi (USB HID Reports)"]
            KMOD["predator_lighting.ko (WMI /sys attributes)"]
        end

        subgraph OpenRGBMode["Optional OpenRGB Mode (TCP:6742)"]
            ORGBClient["OpenRGB SDK Client"]
            ALS["AcerLightingService / OpenRGB.exe"]
            ORGBClient -->|TCP 6742| ALS
        end

        CLI --> HIDAPI
        CLI --> KMOD
        CLI -.->|Fallback / Optional| ORGBClient
    end

    subgraph Hardware["Acer Predator Helios 16 (PH16-72) Hardware"]
        subgraph Sunrex["Sunrex Keyboard (USB VID: 0x05AF, PID: 0x666A)"]
            PerKeyKB["Per-Key RGB Matrix (126 LEDs)"]
            MagKey["MagKey 3.0 Cluster (WASD)"]
        end

        subgraph Darfon["Darfon Logo Controller (USB VID: 0x0D62, PID: 0xBA51)"]
            CoverLogo["Cover Logo (3 Zones: Left Wing, Center, Right Wing)"]
        end

        subgraph EC["Embedded Controller (EC via ACPI/WMI AcerGamingFunction)"]
            Lightbar["Rear Lightbar (7 Physical Zones: Z1 - Z7)"]
            BaseLogo["Base Logo (Chassis Front)"]
        end
    end

    HIDAPI -->|Interface 3 HID Reports| Sunrex
    HIDAPI -->|Direct HID Reports| Darfon
    KMOD -->|WMI GUID 7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56| EC
```

---

## Peripheral Mapping

| Peripheral | Hardware Element Count | Physical Topology | Interface / Path | Controller / Driver |
| :--- | :--- | :--- | :--- | :--- |
| **Rear Lightbar** | **7 Zones** | Z1 (Far Left), Z2 (Mid-Left Outer), Z3 (Mid-Left Inner), Z4 (Center), Z5 (Mid-Right Inner), Z6 (Mid-Right Outer), Z7 (Far Right) | EC / WMI Method 2, 6, 20 (`/sys/devices/platform/predator-lighting/lightbar`) | `predator_lighting.ko` / `AcerECLightbarController.dll` |
| **Base Logo** | **1 Zone** | Dedicated front chassis indicator | EC / WMI Method 10, 12 (`/sys/devices/platform/predator-lighting/base_logo`) | `predator_lighting.ko` / `AcerGamingFunction` |
| **Cover Logo** | **3 Zones** | Zone 1 (Left Wing), Zone 2 (Center Crown), Zone 3 (Right Wing) | USB `0x0D62:0xBA51` | Direct HID / `DarfonUSBController.dll` |
| **MagKey 3.0** | **4 Keys** | Mechanical/tactile WASD buttons (W, A, S, D) | USB `0x05AF:0x666A` (Interface 3) | Direct HID / `SunrexUSBKeyboard.dll` |
| **Keyboard** | **126 LEDs** | Per-key matrix + 4-zone splitting | USB `0x05AF:0x666A` (Interface 3) | Direct HID / `SunrexUSBKeyboard.dll` |

---

## Protocol & Lighting Pipeline

```mermaid
sequenceDiagram
    autonumber
    actor User as User / Script
    participant Tool as predator_ctl.py
    participant KMod as predator-lighting sysfs (/sys/devices/platform/predator-lighting/)
    participant HID as hidapi Direct HID
    participant DevS as Sunrex Keyboard (0x05AF:0x666A)
    participant DevD as Darfon Logo (0x0D62:0xBA51)
    participant DevEC as Embedded Controller (ACPI WMI)

    User->>Tool: predator_ctl.py --all "#0000FF"
    Tool->>KMod: Write BGR zone colors to /sys/.../lightbar & /sys/.../base_logo
    KMod->>DevEC: WMI Method 6 (SetGamingRgbKb) & Method 12 (SetGamingLEDColor)
    DevEC-->>User: Rear Exhaust (7 zones) & Base Logo Turn Blue

    Tool->>HID: Send 9-byte Feature Report (Cover Logo Zone Colors)
    HID->>DevD: Subsystem 0x05 (Zones 1..3)
    DevD-->>User: Cover Logo Turns Blue

    Tool->>HID: Send Keyboard Matrix & MagKey Reports
    HID->>DevS: 65-byte Matrix Reports (Keys 0..127) + Latch (0xB1)
    DevS-->>User: Keyboard & MagKey Turn Blue
```

---

## Installation

### Prerequisites
- Python 3.9 or higher
- Linux kernel headers (for building the EC kernel module on Linux)
- Windows 10/11 or modern Linux distribution (Ubuntu/Debian, Fedora, Arch, etc.)

### Linux Setup (Single Step)

Run the automated one-step installer:
```bash
chmod +x install.sh
sudo ./install.sh
```

The installer completely automates:
1. Installing system dependencies (`hidapi`, `python3`, `linux-headers`).
2. Configuring Python environment and libraries (`hidapi`, `pywal`, `pillow`, `textual`, `rich`).
3. Configuring udev rules for unprivileged access to USB HID and sysfs platform devices.
4. Compiling and loading the `predator_lighting` ACPI/WMI Embedded Controller driver.
5. Creating the global command `/usr/local/bin/predator-lights`.

### Windows Setup (Single Step)

Run or double-click the one-step installer:
```bat
install.bat
```
*(Or via PowerShell: `.\install.bat`)*

The installer completely automates:
1. Verifying Python 3 installation.
2. Upgrading pip and installing all dependencies (`hidapi`, `openrgb-python`, `pywal`, `pillow`, `textual`, `rich`, `windows-curses`).
3. Creating the command launcher `predator-lights.bat`.
4. Prompting to launch the graphical TUI.

---

## Usage

### 1. Terminal User Interface (TUI)
Simply run without arguments (or with `--tui`):
```bash
predator-lights
# Or:
python predator_ctl.py
```
*(On Windows: run `predator-lights.bat`)*

The full-screen TUI provides:
- **Chassis Visualization**: Live Unicode color blocks representing the Rear Lightbar (7Z), Cover Logo (3Z), Keyboard (4Z), and Base Logo.
- **One-Click Presets**: Predator Teal, Cyber Red, Matrix Green, Amber Gold, Deep Purple, Ice White, Off.
- **Wallpaper Sync**: 1-click wallpaper palette extraction and lighting adaptation.
- **Individual Zone Pickers**: Full customization for all 15 discrete physical lighting segments.
- **Animation Controls**: Speed and hardware animation mode selectors.

### 2. Wallpaper Lighting Sync (pywal / Pillow)
Synchronize all lighting on the laptop with your active desktop wallpaper:
```bash
# Auto-detects active wallpaper (GNOME, KDE Plasma, Sway/Hyprland, feh, or Windows):
predator-lights --wallpaper

# Or specify any custom image or wallpaper:
predator-lights --wallpaper /path/to/wallpaper.jpg
```
This automatically extracts dominant accent colors using `pywal` (or Pillow quantization fallback) and sets a harmonized colorway across the 4-zone keyboard, 7-zone rear lightbar gradient, 3-zone cover logo, and base logo!

### 3. Interactive Text Menu
If you prefer a lightweight numbered text menu instead of the TUI:
```bash
predator-lights --cli
```

```text
====================================================================
  Acer Predator Helios 16 (PH16-72) Complete Lighting Suite
====================================================================

Select light to configure:
  --- Rear Lightbar (7 Zones) ---
  1. Set all 7 zones to same color
  2. Set 7 zones individually (custom gradient / each zone distinct)
  3. Set rear lightbar animation mode (breathing, wave, zoom, neon)
  --- Rear Cover Logo (3 Zones) ---
  4. Set entire cover logo to one color
  5. Set 3 cover logo zones individually (Left Horn, Center, Right Horn)
  6. Set cover logo animation mode
  --- Base Logo (1 Zone) ---
  7. Set base logo color
  --- MagKey 3.0 (WASD Buttons) ---
  8. Set all MagKey buttons (WASD) together
  9. Set MagKey buttons individually (W, A, S, D)
  --- Keyboard Lighting ---
  10. Set keyboard static color (all keys)
  11. Set 4 keyboard zones (Left, Mid-Left, Mid-Right, Numpad)
  12. Set single key color (e.g. esc, space, enter, w, a)
  13. Set keyboard animation mode (wave, ripple, neon, snake, matrix...)
  --- Entire Laptop Sync ---
  14. Synchronize ALL laptop lights to one color
  0. Exit
```

### 2. Command-Line Examples

#### Synchronize Entire Laptop
```bash
# Set all zones (Keyboard, MagKey, Lightbar, Logos) to Pure Red:
python predator_ctl.py --all "#FF0000"

# Set all zones to Pure Blue:
python predator_ctl.py --all "#0000FF"

# Set all zones using Predator Teal (#00AEC7):
python predator_ctl.py --all "#00AEC7"
```

#### Rear Lightbar (7 Zones via EC)
```bash
# Set a custom 7-color rainbow gradient from left to right:
python predator_ctl.py --lightbar-7zones "#FF0000" "#FF7F00" "#FFFF00" "#00FF00" "#0000FF" "#4B0082" "#8B00FF"

# Set all 7 zones to a single uniform color:
python predator_ctl.py --lightbar "#FF00FF"

# Set built-in animation effect (static, breathing, neon, wave, shifting, zoom):
python predator_ctl.py --lightbar-mode wave --speed 5 --brightness 80
```

#### Rear Cover Logo (3 Zones)
```bash
# Set 3 distinct colors (Left Wing, Center Crown, Right Wing):
python predator_ctl.py --cover-logo-3zones "#FF0000" "#FFFFFF" "#0000FF"

# Set uniform color:
python predator_ctl.py --cover-logo "#00AEC7"
```

#### Base Logo (via EC)
```bash
python predator_ctl.py --base-logo "#00AEC7"
```

#### MagKey 3.0 Cluster (WASD)
```bash
# Set all WASD buttons together:
python predator_ctl.py --magkey "#00FF00"

# Set individual colors for W, A, S, and D:
python predator_ctl.py --magkey-wasd "#FF0000" "#00FF00" "#0000FF" "#FFFF00"
```

#### Keyboard Lighting
```bash
# 4-Zone keyboard setup (Zone 1 Far Left, Zone 2 Mid-Left, Zone 3 Mid-Right, Zone 4 Numpad):
python predator_ctl.py --kb-zones "#FF0000" "#00FF00" "#0000FF" "#FF00FF"

# Set individual key (e.g. Esc key to Red):
python predator_ctl.py --key esc "#FF0000"

# Set hardware keyboard animation:
python predator_ctl.py --kb-mode wave --speed 5 --brightness 7
```

---

## Project Structure

```text
predator-sense-reverse-eng/
├── docs/
│   └── PREDATOR_SENSE_USB_LIGHTING_SPEC.md  # Comprehensive technical & reverse engineering specification
├── kernel/
│   ├── Makefile                             # Out-of-tree kernel module build Makefile
│   └── predator_lighting.c                  # Linux WMI/EC platform driver for rear lightbar & base logo
├── scripts/
│   └── install-module.sh                    # Automated kernel module build, install, & udev setup script
├── install.sh                               # Single-step automated Linux installer
├── install.bat                              # Single-step automated Windows installer
├── install_linux.sh                         # Linux setup compatibility forwarder
├── install_windows.bat                      # Windows setup compatibility forwarder
├── predator_ctl.py                          # Unified CLI controller with dual-backend and sysfs support
├── predator_tui.py                          # Full-screen interactive Terminal User Interface (Textual)
├── wallpaper_sync.py                        # Wallpaper color extraction & theme generator (pywal / Pillow)
├── predator_lights.py                       # Low-level direct HID module reference
├── requirements.txt                         # Python dependencies
├── test_lighting.py                         # Test suite for lighting commands, sysfs formats, & wallpaper sync
├── .gitignore                               # Git ignore configuration
└── README.md                                # Project documentation
```

---

## Technical Documentation & References

- Detailed reverse engineering findings, USB packet captures, HID descriptor analyses, and packet breakdowns are available in [docs/PREDATOR_SENSE_USB_LIGHTING_SPEC.md](docs/PREDATOR_SENSE_USB_LIGHTING_SPEC.md).
- [OpenRGB Project](https://openrgb.org/): Open source RGB lighting control that provided foundational protocol documentation.
- [libusb / hidapi](https://github.com/libusb/hidapi): Multi-platform library for USB HID peripheral communication.

---

## License

This project is licensed under the MIT License - see the LICENSE file for details. Reverse-engineered binary files in inaries/ remain property of Acer Inc. / respective vendors and are included solely for interoperability and protocol analysis purposes.
