# AGENTS.md

Hardware control suite for the **Acer Predator Helios 16 (PH16-72)** on Linux: native Rust CLI/TUI (`predator-sense` / `predator-lights`), an out-of-tree DKMS kernel module (`kernel/predator_lighting.c`), and `linuwu_sense` (`acer-wmi`) integration.

## Build, Lint & Test

- Rust toolchain lives in `$HOME/.local/share/cargo/bin` (`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`).
- Safe UI verification without touching hardware: `cargo run -- --demo` and `cargo run -- --doctor`.
- Kernel module build check: `make -C kernel`. Install/reload via DKMS + udev: `sudo bash scripts/install-module.sh`.

## Hardware & Protocol Invariants

- **HID backend**: Use `hidraw` (`hidapi` crate with `linux-native` feature). Avoid `libusb` backends that detach the kernel HID driver and reset lighting.
- **Checksums**: Sunrex (`0x05AF:0x666A`) and Darfon (`0x0D62:0xBA51`) 9-byte feature reports require **one's complement** bitwise NOT (`(!sum) & 0xFF`). Two's complement is off by 1 and silently rejected by firmware.
- **Sunrex interface**: Always target **Interface 3** (`usage_page = 0xFF02`). Interface 0 is boot keyboard input and silently drops lighting reports.
- **EC lighting isolation**: Rear Lightbar (7 zones) and Base Logo (1 zone) are EC/WMI-only (`/sys/devices/platform/predator-lighting/`). Never fall back to Darfon USB (`0x0D62:0xBA51`) for lightbar or base logo commands.
- **EC sysfs zero-state**: Freshly loaded `predator_lighting` initializes sysfs colors to `000000`. Always persist colors in `~/.config/predator-lights/settings.json` and replay saved colors during brightness updates or `--restore`.
- **Non-blocking TUI**: Execute all USB HID, sysfs, and `nvidia-smi` I/O on the background worker thread (`src/worker.rs`) over `mpsc` channels; keep the Ratatui event loop (`src/tui.rs`) non-blocking.
- **Documentation layout**: Keep all documentation inside `docs/` except `README.md` and `AGENTS.md`.

## Context Pointers

- [docs/PREDATOR_SENSE_USB_LIGHTING_SPEC.md](docs/PREDATOR_SENSE_USB_LIGHTING_SPEC.md) — Read when modifying USB HID packet framing, opcodes, checksums, or Sunrex matrix indices.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Read when changing module boundaries, sysfs contracts, DKMS packaging, or systemd boot restore.
