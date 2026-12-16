#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

SUDO=""
if [ "$EUID" -ne 0 ]; then
    SUDO="sudo"
fi

echo "============================================================"
echo "  Acer Predator Helios 16 (PH16-72) PredatorSense Installer"
echo "============================================================"

# 1. System build & HID dependencies
echo "[*] Checking system dependencies..."
if command -v pacman &>/dev/null; then
    $SUDO pacman -S --noconfirm --needed hidapi dkms base-devel linux-headers 2>/dev/null || true
elif command -v apt-get &>/dev/null; then
    $SUDO apt-get update -qq
    $SUDO apt-get install -y -qq libhidapi-dev dkms build-essential "linux-headers-$(uname -r)" 2>/dev/null || true
elif command -v dnf &>/dev/null; then
    $SUDO dnf install -y hidapi-devel dkms kernel-devel gcc make 2>/dev/null || true
fi

# 2. Install predator_lighting DKMS module + unified udev rules
echo "[*] Installing predator_lighting kernel module & udev rules..."
bash "$SCRIPT_DIR/scripts/install-module.sh"

# 3. Build & install native Rust binary
CARGO_BIN="$(command -v cargo || echo "$HOME/.local/share/cargo/bin/cargo")"
if [ ! -x "$CARGO_BIN" ]; then
    echo "[!] Rust toolchain (cargo) not found. Install via https://rustup.rs and re-run."
    exit 1
fi

echo "[*] Building native Rust release binary..."
"$CARGO_BIN" build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"

# Remove any stale user-local Python wrapper that could shadow /usr/local/bin
rm -f "$HOME/.local/bin/predator-lights"

$SUDO cp "$SCRIPT_DIR/target/release/predator-sense" /usr/local/bin/predator-sense
$SUDO cp "$SCRIPT_DIR/target/release/predator-remap" /usr/local/bin/predator-remap
$SUDO ln -sf /usr/local/bin/predator-sense /usr/local/bin/predator-lights
$SUDO chmod +x /usr/local/bin/predator-sense /usr/local/bin/predator-remap

if [ -d /etc/systemd/system ]; then
    $SUDO cp "$SCRIPT_DIR/scripts/predator-sense.service" /etc/systemd/system/predator-sense.service
    $SUDO cp "$SCRIPT_DIR/scripts/predator-remap.service" /etc/systemd/system/predator-remap.service
    $SUDO systemctl daemon-reload 2>/dev/null || true
fi

echo
echo "[+] Installation complete!"
echo "    Launch TUI:     predator-sense"
echo "    Key Remapper:   predator-remap (or predator-sense --remap-gui)"
echo "    Diagnostics:    predator-sense --doctor"
echo "    Boot restore:   sudo systemctl enable --now predator-sense.service"
echo "    Remap daemon:   sudo systemctl enable --now predator-remap.service"
