#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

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

# Stop running key-remapper service/daemon before replacing binary (avoids ETXTBSY)
WAS_REMAP_ACTIVE=0
if command -v systemctl &>/dev/null && systemctl is-active --quiet predator-remap.service 2>/dev/null; then
    WAS_REMAP_ACTIVE=1
    echo "[*] Stopping predator-remap.service before binary replacement..."
    $SUDO systemctl stop predator-remap.service || true
fi
$SUDO pkill -f "predator-(sense|remap).*--daemon" 2>/dev/null || true

# Remove any stale user-local Python wrapper or legacy separate remapper binary
rm -f "$HOME/.local/bin/predator-lights"
$SUDO rm -f /usr/local/bin/predator-remap

# Use `install` (atomic unlink + copy) so even a running GUI won't cause Text file busy
$SUDO install -m 0755 "$SCRIPT_DIR/target/release/predator-sense" /usr/local/bin/predator-sense
$SUDO ln -sf /usr/local/bin/predator-sense /usr/local/bin/predator-lights

if [ -d /etc/systemd/system ]; then
    $SUDO cp "$SCRIPT_DIR/scripts/predator-sense.service" /etc/systemd/system/predator-sense.service
    $SUDO cp "$SCRIPT_DIR/scripts/predator-remap.service" /etc/systemd/system/predator-remap.service
    $SUDO systemctl daemon-reload 2>/dev/null || true
    if [ "$WAS_REMAP_ACTIVE" -eq 1 ]; then
        echo "[*] Restarting predator-remap.service..."
        $SUDO systemctl start predator-remap.service || true
    fi
fi

# Ensure an initial settings.json exists before the user enables predator-sense.service
TARGET_USER="${SUDO_USER:-${USER:-$(id -un)}}"
TARGET_HOME="$(getent passwd "$TARGET_USER" 2>/dev/null | cut -d: -f6 || echo "$HOME")"
if [ "$EUID" -eq 0 ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
    TARGET_CONFIG="$TARGET_HOME/.config/predator-lights/settings.json"
else
    TARGET_CONFIG="${XDG_CONFIG_HOME:-$TARGET_HOME/.config}/predator-lights/settings.json"
fi

if [ ! -f "$TARGET_CONFIG" ] && [ ! -f /etc/predator-sense/settings.json ]; then
    echo "[*] Creating initial config at $TARGET_CONFIG..."
    if [ "$EUID" -eq 0 ] && [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
        sudo -u "$SUDO_USER" /usr/local/bin/predator-sense --save || true
    else
        /usr/local/bin/predator-sense --save || true
    fi
fi

echo
echo "[+] Installation complete!"
echo "    Launch TUI:     predator-sense"
echo "    Launch CPUI:    predator-sense --gui"
echo "    Diagnostics:    predator-sense --doctor"
echo "    Self-upgrade:   predator-sense --upgrade"
echo "    Boot restore:   sudo systemctl enable --now predator-sense.service"
echo "    Remap daemon:   sudo systemctl enable --now predator-remap.service"
