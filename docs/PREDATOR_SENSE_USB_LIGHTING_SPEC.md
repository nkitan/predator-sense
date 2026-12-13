# Acer Predator Helios 16 (PH16-72) Complete Hardware Lighting Specification

## 1. System Overview & Hardware Topology

On the Acer Predator Helios 16 (`PH16-72`), lighting spans two USB HID controllers and the ACPI/WMI Embedded Controller (EC):

| Peripheral Component | Physical Elements | Bus / Address | Interface / Path | Addressing Scheme | Responsible Controller |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Rear Cover Logo** | **3 Distinct Zones** (Left Wing, Crown, Right Wing) | USB `0x0D62:0xBA51` (`0xFF01`) | Interface `0` (`hidraw`) | Subsystem `0x01`, Zone Index `1..3` | `DarfonUSBController.dll` / `src/lighting.rs` |
| **Rear Lightbar** | **7 Distinct Zones** (Far Left to Far Right) | ACPI WMI `7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56` | `/sys/devices/platform/predator-lighting/{lightbar,lightbar_mode}` | WMI Methods `2`, `6`, `20` | `AcerECLightbarController.dll` / `predator_lighting` DKMS |
| **Base Logo** | **1 Single Color Zone** (below display / near keyboard) | ACPI WMI `7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56` | `/sys/devices/platform/predator-lighting/base_logo` | WMI Methods `10`, `12` | `AcerGamingFunction` / `predator_lighting` DKMS |
| **Keyboard** | **Per-Key RGB Matrix** (126 keys) & **4 Global Zones** | USB `0x05AF:0x666A` (`0xFF02`) | Interface `3` (`hidraw`) | 504-byte streaming matrix (8× 65B OUT reports) or mode opcodes | `SunrexUSBKeyboard.dll` / `src/lighting.rs` |
| **MagKey 3.0 Cluster** | **Dedicated WASD Buttons** (`W`, `A`, `S`, `D`) | USB `0x05AF:0x666A` (`0xFF02`) | Interface `3` (`hidraw`) | MagKey modes (`0x41`, `0x43`, `0x45`) or `0x13` matrix preamble | `SunrexUSBKeyboard.dll` / `src/lighting.rs` |

> [!IMPORTANT]
> The Sunrex Keyboard device (`0x05AF:0x666A`) exposes 4 USB interfaces. Interface 0 is the standard OS boot keyboard input (`usage_page: 0xFF89`). The lighting controller is exclusively located on **Interface 3** (`usage_page: 0xFF02`). Sending lighting commands to Interface 0 will fail silently.

---

## 2. Common Protocol Framing & Checksum Calculation

### 9-Byte HID Feature Report Layout
All mode, brightness, speed, and zone configuration commands are sent via 9-byte Feature Reports:
```
Byte 0: Report ID (Always 0x00)
Byte 1: Command Opcode (0x08 = Mode/Config, 0x14 = Direct Color/Zone, 0xB1 = Commit/Latch, 0x12/0x13 = Stream Preamble)
Byte 2: Target Subsystem / Device Identifier
Byte 3: Parameter 1 (Zone Index / Mode ID / Red)
Byte 4: Parameter 2 (Speed / 10 - Brightness / Green)
Byte 5: Parameter 3 (Brightness / Blue / Flags)
Byte 6: Parameter 4 (Direction / Flags)
Byte 7: Parameter 5 (Color Mode / Padding)
Byte 8: Checksum Byte
```

### One's Complement Bitwise NOT Checksum Formula
Reversed directly from the x86 assembly of `SunrexUSBKeyboard.dll` and `DarfonUSBController.dll` (which use instructions `add reg, ...` followed by `not reg`):

$$\text{Checksum} = (\sim \sum_{i=1}^{7} \text{byte}[i]) \pmod{256}$$

In Python:
```python
def calc_checksum(payload_7bytes: list[int]) -> int:
    return (~sum(payload_7bytes)) & 0xFF
```

*(Note: Prior documentation incorrectly stated two's complement `(-sum) & 0xFF`. Two's complement produces checksum values that are off by 1, causing the device MCU to reject all packets.)*

---

## 3. Rear Cover Logo (3 Zones) (`0x0D62:0xBA51`)

### 3.1 Initialization Sequence
Before transmitting reports, the Darfon controller requires an initial 65-byte output write:
`[0x00, 0x41, 0x01, 0x00 ... (padded to 65 bytes)]`

### 3.2 3-Zone Cover Logo Transmission
The rear predator cover logo features 3 individually addressable segments:
- **Zone 1**: Left Wing / Horn
- **Zone 2**: Center Crown / Forehead
- **Zone 3**: Right Wing / Horn

#### Packet Sequence:
1. **Preamble**:
   `[0x00, 0x08, 0x01, 0x01, 0x05, Brightness (0..100), 0x01, 0x00, Checksum]` (50ms delay)
2. **Zone 1 Report**:
   `[0x00, 0x14, 0x01, 0x01, R1, G1, B1, 0x03, Checksum]` (50ms delay)
3. **Zone 2 Report**:
   `[0x00, 0x14, 0x01, 0x02, R2, G2, B2, 0x03, Checksum]` (50ms delay)
4. **Zone 3 Report**:
   `[0x00, 0x14, 0x01, 0x03, R3, G3, B3, 0x03, Checksum]` (50ms delay)

### 3.3 EC Chassis Lighting (Rear Lightbar & Base Logo)
On PH16-72, both the 7-zone Rear Lightbar and Base Logo are exclusively EC/WMI-controlled (`GUID 7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56`) via `kernel/predator_lighting.c`:
- **Rear Lightbar static**: WMI Method `2` (zone enable bitmask) → Method `20` (static mode + brightness `0..100`) → 7× Method `6` (`[0, R, G, B, 8, 1<<zone, 0, 0]`).
- **Rear Lightbar modes**: WMI Method `2` (all zones enabled) → Method `20` (`[mode(0..4), speed(1..9), brightness*10, 0, 0, 0, 0, 0, 3, 2]`).
- **Base Logo**: WMI Method `12` (`[1, R, G, B, brightness*10, 0, 0, 0]`) → Method `10` (`[1, 0, 1, 0, 0, 0, 0, 0]`).

---

## 4. Keyboard Lighting Protocol (`0x05AF:0x666A`, Interface 3)

### 4.1 Static Mode & Global Modes
Global effect modes are set via a 5-packet feature report sequence:
1. **Latch Unlock Report**:
   `[0x00, 0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x4E]`
2. **Configuration Report**:
   `[0x00, 0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF5]`
3. **Mode Report**:
   `[0x00, 0x08, 0x02, ModeID, 10 - Brightness, Speed, Direction, 0x00, Checksum]`
   *(For static color: `ModeID = 0x01`, `ModeID = 0x00` is backlight off)*
4. **Color Report**:
   `[0x00, 0x14, 0x00, 0x00, Red, Green, Blue, 0x00, Checksum]`
5. **Latch Commit Report**:
   `[0x00, 0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x4E]`

### 4.2 Per-Key Matrix Stream (Individually Addressable 126 Keys)
Each key corresponds to a matrix index mapped via the `0x666A` hardware table at `0x18000F8F0`. Each entry takes 4 bytes: `[0x00, Red, Green, Blue]`.

#### Transmission Sequence:
1. **Stream Preamble**:
   `[0x00, 0x12, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0xE5]`
2. **Stream 8 Chunks via Interrupt OUT Reports (`hid_write`)**:
   - Total buffer size: 504 bytes (126 LEDs * 4 bytes)
   - Each chunk sent as a 65-byte packet: `[0x00] + 64_bytes_data`
   - Inter-chunk delay: ~2ms
3. **Stream Commit Report**:
   `[0x00, 0x08, 0x02, 0x33, 0x05, 0x00, 0x08, 0x01, 0xB4]`

### 4.3 MagKey 3.0 Cluster (WASD)
- Hardware Static Mode `0x41` (MAG_STATIC) set via Opcode 0x08
- Individual per-key coloring for `W`, `A`, `S`, `D` handled directly via matrix streaming at LED indices 17 (`W`), 16 (`A`), 22 (`S`), 27 (`D`).

---

## 5. Verified Hardware Mode IDs

| Mode Name | Mode ID | Description |
| :--- | :--- | :--- |
| `off` | `0x00` | Backlight disabled |
| `static` | `0x01` | Uniform static color |
| `breathing` | `0x03` | Breathing pulse |
| `wave` | `0x05` | Linear RGB wave |
| `zoom` | `0x06` | Center zoom pulse |
| `shifter` | `0x08` | Color shifting |
| `neon` | `0x12` | Neon color spectrum |
| `meteor` | `0x22` | Falling meteors |
| `twinkle` | `0x25` | Twinkling stars |
| `ripple` | `0x26` | Reactive key ripple |
| `snake` | `0x27` | Snake line animation |
| `rainbow` | `0x28` | Multi-color rainbow |
| `fireball` | `0x29` | Fireball burst |
| `snow` | `0x2A` | Falling snow |
| `heartbeat` | `0x2B` | Double pulse heartbeat |
| `matrix` | `0x31` | Digital rain matrix |
| `mag_static` | `0x41` | Dedicated WASD MagKey static |
| `mag_wave` | `0x43` | Dedicated WASD MagKey wave |
| `mag_neon` | `0x45` | Dedicated WASD MagKey neon |
