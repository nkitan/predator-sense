# Acer Predator Helios 16 (PH16-72) Lighting Controller & Reverse Engineering Suite

[![Platform: Windows & Linux](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux-blue.svg)](#installation)
[![Python: 3.9+](https://img.shields.io/badge/Python-3.9%2B-brightgreen.svg)](https://www.python.org/)
[![Hardware: Acer Predator PH16-72](https://img.shields.io/badge/Hardware-Acer%20Predator%20PH16--72-orange.svg)](#hardware-architecture)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

A complete reverse-engineered hardware control suite and cross-platform CLI tool for controlling the full RGB lighting ecosystem on the **Acer Predator Helios 16 (PH16-72)** laptop without needing the proprietary PredatorSense UI.

---

## Features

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

### Linux Setup

1. **Install Dependencies and Kernel Driver**:
   Run the all-in-one setup script:
   ```bash
   chmod +x install_linux.sh
   ./install_linux.sh
   ```

   To manually install or rebuild the `predator_lighting` kernel module:
   ```bash
   sudo bash scripts/install-module.sh
   ```

   The installation script automatically:
   - Builds `predator_lighting.ko` against your running kernel and installs it to `/lib/modules/$(uname -r)/extra/`.
   - Adds `predator_lighting` to `/etc/modules-load.d/predator_lighting.conf` for auto-load on boot.
   - Installs udev rules in `/etc/udev/rules.d/98-predator-lighting.rules` and `/etc/udev/rules.d/99-acer-predator-lighting.rules` granting unprivileged user access to both USB HID interfaces and `/sys/devices/platform/predator-lighting/*`.
   - Sets up Python dependencies via `uv` or `pip`.

2. **Verify Module Loading**:
   ```bash
   lsmod | grep predator_lighting
   ls -la /sys/devices/platform/predator-lighting/
   ```

### Windows Setup

Run the automated installer:
```bat
install_windows.bat
```
Or via PowerShell:
```powershell
Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass
.\install_windows.ps1
```
The installer automatically:
1. Verifies Python 3 installation.
2. Installs required Python libraries: `pip install -r requirements.txt`.
3. Creates a quick launcher wrapper `predator-lights.bat`.
4. Opens the interactive lighting menu.

### Quick Install with `uv`

If you use [uv](https://github.com/astral-sh/uv), you can run or install directly:
```bash
# Install globally as a CLI tool:
uv tool install --editable .

# Or run instantly:
uv run predator-lights -i
```

---

## Usage

### 1. Interactive Menu
Launch the guided CLI interface:
```bash
python predator_ctl.py -i
# Or using the shortcut on Windows:
predator-lights.bat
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
├── predator_ctl.py                          # Unified CLI controller with dual-backend and sysfs support
├── predator_lights.py                       # Low-level direct HID module reference
├── install_windows.bat                      # Automated Windows batch setup script
├── install_windows.ps1                      # Windows PowerShell installation script
├── install_linux.sh                         # Linux setup script with module & udev deployment
├── requirements.txt                         # Python dependencies (hidapi, openrgb-python)
├── test_lighting.py                         # Test suite for lighting commands and sysfs formats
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
