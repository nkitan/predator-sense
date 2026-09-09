# Acer Predator Helios 16 (PH16-72) Complete Hardware Lighting Specification

## 1. System Overview & Hardware Topology

On the Acer Predator Helios 16 (`PH16-72`), PredatorSense controls all lighting zones across two primary USB HID controllers:

| Peripheral Component | Physical Elements | USB VID:PID | HID Usage Page | Addressing Scheme | Responsible Controller |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Rear Lightbar** | **7 Distinct Zones** (Far Left to Far Right) | `0x0D62:0xBA51` | `0xFF01` | Subsystem `0x01`, Zone Index `1..7` | `DarfonUSBController.dll` |
| **Cover Logo (Rear)** | **3 Distinct Zones** (Left Horn, Crown, Right Horn) | `0x0D62:0xBA51` | `0xFF01` | Subsystem `0x05`, Zone Index `1..3` | `DarfonUSBController.dll` |
| **Base Logo** | **1 Single Color Zone** | `0x0D62:0xBA51` | `0xFF01` | Subsystem `0x00` (Direct) | `DarfonUSBController.dll` / ACPI EC |
| **Keyboard** | **Per-Key RGB** (104+ individual keys) & **4 Global Zones** | `0x05AF:0x666A` | `0xFF02` | 65-byte matrix stream or 4-zone reports | `SunrexUSBKeyboard.dll` |
| **MagKey 3.0 Cluster** | **Dedicated WASD Buttons** (`W`, `A`, `S`, `D`) | `0x05AF:0x666A` | `0xFF02` | MagKey modes (`0x41`, `0x43`, `0x45`) or individual key stream | `SunrexUSBKeyboard.dll` |

---

## 2. Common Protocol Framing & Checksum Calculation

### 9-Byte HID Feature Report Layout
All mode, brightness, speed, and zone configuration commands are sent via 9-byte Feature Reports:
```
Byte 0: Report ID (Always 0x00)
Byte 1: Command Opcode (0x08 = Mode/Config, 0x14 = Direct Color/Zone, 0xB1 = Commit/Latch)
Byte 2: Target Subsystem / Device Identifier
Byte 3: Parameter 1 (Zone Index / Mode ID / Red)
Byte 4: Parameter 2 (Speed / Green)
Byte 5: Parameter 3 (Brightness / Blue)
Byte 6: Parameter 4 (Direction / Flags)
Byte 7: Parameter 5 (Color Mode / Padding)
Byte 8: Checksum Byte
```

### Two's Complement Checksum Formula
$$\text{Checksum} = (- \sum_{i=1}^{7} \text{byte}[i]) \pmod{256}$$
$$\sum_{i=1}^{8} \text{byte}[i] \equiv 0 \pmod{256}$$

---

## 3. Rear Lightbar Protocol: 7 Physical Zones (`0x0D62:0xBA51`)

The rear lightbar has **7 physical LEDs / zones** spanning the rear exhaust grill from left to right:
- **Zone 1**: Far Left
- **Zone 2**: Mid-Left Outer
- **Zone 3**: Mid-Left Inner
- **Zone 4**: Center
- **Zone 5**: Mid-Right Inner
- **Zone 6**: Mid-Right Outer
- **Zone 7**: Far Right

### 7-Zone Direct Color Transmission
1. **Multi-Zone Preamble**:
   `[0x00, 0x08, 0x01, 0x01, 0x05, 0x01, 0x00, 0x00, Checksum]`
2. **Zone Packets (1 through 7)**:
   - Zone 1: `[0x00, 0x14, 0x01, 0x01, R1, G1, B1, 0x03, Checksum]`
   - Zone 2: `[0x00, 0x14, 0x01, 0x02, R2, G2, B2, 0x03, Checksum]`
   - Zone 3: `[0x00, 0x14, 0x01, 0x03, R3, G3, B3, 0x03, Checksum]`
   - Zone 4: `[0x00, 0x14, 0x01, 0x04, R4, G4, B4, 0x03, Checksum]`
   - Zone 5: `[0x00, 0x14, 0x01, 0x05, R5, G5, B5, 0x03, Checksum]`
   - Zone 6: `[0x00, 0x14, 0x01, 0x06, R6, G6, B6, 0x03, Checksum]`
   - Zone 7: `[0x00, 0x14, 0x01, 0x07, R7, G7, B7, 0x03, Checksum]`

### Lightbar Animation Modes
- Opcode 1: `[0x00, 0x08, 0x00, 0x02, 0x05, Speed, Brightness, 0x01, Checksum]`
- Opcode 2: `[0x00, 0x14, 0x00, ModeID, 0x01, 0x00, 0x00, 0x00, Checksum]`
  - `ModeID`: `0x00`=Static, `0x01`=Breathing, `0x02`=Wave, `0x03`=Zoom, `0x04`=Neon

---

## 4. Cover Logo (3 Zones) & Base Logo Protocol (`0x0D62:0xBA51`)

### 4.1 Cover Logo (Rear Acer Predator Logo - 3 Zones)
The rear lid predator logo features **3 addressable segments**:
- **Zone 1**: Left Wing / Horn
- **Zone 2**: Center Crown / Forehead
- **Zone 3**: Right Wing / Horn

#### Packet Sequence:
1. `[0x00, 0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, Checksum]`
2. Zone Reports:
   - Zone 1: `[0x00, 0x14, 0x05, 0x01, R1, G1, B1, 0x00, Checksum]`
   - Zone 2: `[0x00, 0x14, 0x05, 0x02, R2, G2, B2, 0x00, Checksum]`
   - Zone 3: `[0x00, 0x14, 0x05, 0x03, R3, G3, B3, 0x00, Checksum]`
   *(Or uniform cover logo: `[0x00, 0x14, 0x00, 0x05, R, G, B, 0x00, Checksum]`)*

### 4.2 Base Logo (Chassis Logo - 1 Color)
- `[0x00, 0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, Checksum]`
- `[0x00, 0x14, 0x00, 0x00, Red, Green, Blue, 0x00, Checksum]`

---

## 5. Keyboard & MagKey 3.0 Protocol (`0x05AF:0x666A`)

### 5.1 MagKey 3.0 Cluster (WASD Buttons)
Dedicated control for the swappable MagKey 3.0 switch set:
- **MagKey Static**:
  `[0x00, 0x08, 0x01, 0x41, 0x05, Brightness, 0x01, 0x00, Checksum]`
  `[0x00, 0x08, 0x02, R, G, B, 0x00, 0x00, Checksum]`
  `[0x00, 0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0xEC]`
  `[0x00, 0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x4F]`
- **MagKey Wave**: Mode `0x43`
- **MagKey Neon**: Mode `0x45`
- **Individual WASD Colors**: Handled via discrete per-key matrix addresses for `W`, `A`, `S`, and `D`.

### 5.2 Per-Key Individually Addressable RGB
Each key on the keyboard is set via streaming 65-byte interrupt OUT reports:
- Packet Format:
  `[0x00, 0x41, BlockIndex, (R, G, B) * 20 keys, Padding to 65 bytes]`
- Up to 128 discrete key positions streamed in successive blocks, terminated by the latch report `[0x00, 0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x4F]`.

### 5.3 Global Keyboard Animation Modes
- `0x00`: Static
- `0x03`: Breathing
- `0x05`: Wave
- `0x06`: Zoom
- `0x08`: Shifter
- `0x12`: Neon Spectrum
- `0x22`: Meteor
- `0x25`: Twinkle
- `0x26`: Ripple
- `0x27`–`0x32`: Snake, Rainbow, Fireball, Snow, Heartbeat, Slash, Blasting, Stack, Motion Point, Dazzling, Matrix

---

## 6. Using the Tool: `predator_ctl.py`

### Interactive Mode
```bash
python predator_ctl.py -i
```

### Scripting Examples:

```bash
# Set 7 individual zones on the Rear Lightbar:
python predator_ctl.py --lightbar-7zones "#FF0000" "#FF7F00" "#FFFF00" "#00FF00" "#0000FF" "#4B0082" "#9400D3"

# Set 3 individual zones on the Cover Logo:
python predator_ctl.py --cover-logo-3zones "#FF0000" "#00FF00" "#0000FF"

# Set Base Logo:
python predator_ctl.py --base-logo "#00AEC7"

# Set MagKey 3.0 (WASD) keys individually:
python predator_ctl.py --magkey-wasd "#FF0000" "#00FF00" "#0000FF" "#FFFF00"

# Set individual keyboard key (e.g. Esc):
python predator_ctl.py --key esc "#FF0000"

# Synchronize ALL lights across the entire laptop:
python predator_ctl.py --all "#00AEC7"
```

---

## 7. Dual-Architecture & OpenRGB SDK Bridge (Port 6742)

On Windows, Acer PredatorSense installs `AcerLightingService` which continuously runs `OpenRGB.exe --server` on `127.0.0.1:6742`. When this service is active, it holds exclusive locks on the USB HID devices (`0x05AF:0x666A` and `0x0D62:0xBA51`).

`predator_ctl.py` provides an automatic **dual-backend architecture**:
1. **OpenRGB SDK Backend (TCP 6742)**:
   - Queries `127.0.0.1:6742` via the OpenRGB network protocol.
   - Detects all 4 hardware controllers:
     - **Device 0**: `AcerECRearLightbar Device` (7 individual LEDs)
     - **Device 1**: `AcerECLogoLED Device` (1 base LED)
     - **Device 2**: `AcerUSBLogo Device` (3 cover logo LEDs)
     - **Device 3**: `AcerUSBKeyboard Device` (126 per-key LEDs including WASD)
   - Dispatches per-LED packets (`NET_PACKET_TYPE_RGBCONTROLLER_UPDATELEDS` = 1050) and mode updates seamlessly without process conflicts.
2. **Direct HID Backend (`hidapi`)**:
   - If port 6742 is inactive (standalone Linux installation or `AcerLightingService` stopped), the tool automatically falls back to raw 9-byte feature reports and 65-byte streaming OUT reports directly against the USB endpoints.

