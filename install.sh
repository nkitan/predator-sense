#!/usr/bin/env bash
set -e

echo "============================================================"
echo "  Acer Predator Helios 16 (PH16-72) Lighting Suite Installer"
echo "============================================================"
echo

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Determine sudo requirement
SUDO=""
if [ "$EUID" -ne 0 ]; then
    if command -v sudo &>/dev/null; then
        SUDO="sudo"
    else
        echo "[!] Note: Root privileges are required to install udev rules and kernel modules."
        echo "    If prompted, please provide your sudo password."
    fi
fi

# 1. Detect System Package Manager & Check Prerequisites
echo "[*] Checking system dependencies..."
if command -v pacman &>/dev/null; then
    MISSING_PKGS=()
    for pkg in hidapi python; do
        if ! pacman -Q "$pkg" &>/dev/null; then
            MISSING_PKGS+=("$pkg")
        fi
    done
    if [ ${#MISSING_PKGS[@]} -gt 0 ]; then
        echo "[*] Installing missing packages: ${MISSING_PKGS[*]}..."
        $SUDO pacman -S --noconfirm --needed "${MISSING_PKGS[@]}" base-devel linux-headers 2>/dev/null || true
    fi
elif command -v apt-get &>/dev/null; then
    if ! dpkg -s libhidapi-hidraw0 &>/dev/null; then
        echo "[*] Installing libhidapi-hidraw0 and build dependencies..."
        $SUDO apt-get update -qq
        $SUDO apt-get install -y -qq libhidapi-hidraw0 python3 python3-pip python3-venv build-essential "linux-headers-$(uname -r)" 2>/dev/null || true
    fi
elif command -v dnf &>/dev/null; then
    if ! rpm -q hidapi &>/dev/null; then
        echo "[*] Installing hidapi and kernel development tools..."
        $SUDO dnf install -y hidapi python3 python3-pip kernel-devel gcc make 2>/dev/null || true
    fi
fi

# 2. Configure Python Dependencies
echo "[*] Setting up Python dependencies (hidapi, pywal, pillow, textual, rich)..."
if command -v uv &>/dev/null; then
    echo "[+] Using uv..."
    uv pip install -e "$SCRIPT_DIR" --quiet 2>/dev/null || uv tool install --editable "$SCRIPT_DIR" --force 2>/dev/null || true
fi

# Also ensure virtual environment has dependencies
if [ -f "$SCRIPT_DIR/.venv/bin/pip" ]; then
    "$SCRIPT_DIR/.venv/bin/pip" install -r "$SCRIPT_DIR/requirements.txt" --quiet 2>/dev/null || true
else
    pip3 install -r "$SCRIPT_DIR/requirements.txt" --quiet --user 2>/dev/null || pip3 install -r "$SCRIPT_DIR/requirements.txt" --break-system-packages --quiet 2>/dev/null || true
fi
echo "[+] Python dependencies configured."

# 3. Configure udev rules for unprivileged device & sysfs access
UDEV_RULE_FILE="/etc/udev/rules.d/99-acer-predator-lighting.rules"
echo "[*] Installing udev rules to $UDEV_RULE_FILE..."
$SUDO rm -f /etc/udev/rules.d/98-predator-lighting.rules

$SUDO tee "$UDEV_RULE_FILE" > /dev/null << 'EOF'
# Acer Predator Helios 16 (PH16-72) Lighting & PredatorSense Controls

# Sunrex RGB Keyboard (VID: 05af, PID: 666a)
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="05af", ATTRS{idProduct}=="666a", MODE="0666", TAG+="uaccess"

# Darfon Cover Logo (VID: 0d62, PID: ba51)
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="0d62", ATTRS{idProduct}=="ba51", MODE="0666", TAG+="uaccess"

# EC Chassis Lighting (Rear Lightbar & Base Logo via predator_lighting)
ACTION=="add|change", SUBSYSTEM=="platform", KERNEL=="predator-lighting", RUN+="/bin/chmod 0666 /sys/devices/platform/predator-lighting/lightbar /sys/devices/platform/predator-lighting/lightbar_mode /sys/devices/platform/predator-lighting/base_logo"

# Linuwu-Sense / acer-wmi PredatorSense Controls (fans, battery limiter, LCD overdrive, thermal profile)
ACTION=="add|change", SUBSYSTEM=="platform", KERNEL=="acer-wmi", RUN+="/bin/sh -c 'chmod 0666 /sys/devices/platform/acer-wmi/predator_sense/* /sys/devices/platform/acer-wmi/platform-profile/platform-profile-*/profile 2>/dev/null || true'"
EOF

$SUDO udevadm control --reload-rules 2>/dev/null || true
$SUDO udevadm trigger 2>/dev/null || true
echo "[+] Udev rules active."

# 4. Compile and install predator_lighting kernel module (Rear Lightbar & Base Logo)
if [ -d "$SCRIPT_DIR/kernel" ]; then
    echo "[*] Building and loading predator_lighting kernel module..."
    bash "$SCRIPT_DIR/scripts/install-module.sh" || echo "[!] Kernel module build notice (sysfs may already be loaded)."
fi

# 5. Create user and system command wrappers
mkdir -p "$HOME/.local/bin"
USER_RUNNER="$HOME/.local/bin/predator-lights"
cat > "$USER_RUNNER" << EOF
#!/usr/bin/env bash
if [ -f "$SCRIPT_DIR/.venv/bin/python" ]; then
    exec "$SCRIPT_DIR/.venv/bin/python" "$SCRIPT_DIR/predator_ctl.py" "\$@"
elif command -v uv &>/dev/null; then
    exec uv run --directory "$SCRIPT_DIR" predator-lights "\$@"
else
    exec python3 "$SCRIPT_DIR/predator_ctl.py" "\$@"
fi
EOF
chmod +x "$USER_RUNNER"
echo "[+] Created $USER_RUNNER"

if [ -n "$SUDO" ] || [ "$EUID" -eq 0 ]; then
    GLOBAL_RUNNER="/usr/local/bin/predator-lights"
    $SUDO cp "$USER_RUNNER" "$GLOBAL_RUNNER" 2>/dev/null || true
    $SUDO chmod +x "$GLOBAL_RUNNER" 2>/dev/null || true
    echo "[+] Created $GLOBAL_RUNNER"
fi

echo
echo "============================================================"
echo "  Installation Successful!"
echo "============================================================"
echo "  Run the graphical TUI:        predator-lights"
echo "  Sync with active wallpaper:   predator-lights --wallpaper"
echo "  Set static color:             predator-lights --all '#00AEC7'"
echo "  Show all CLI options:         predator-lights --help"
echo "============================================================"
echo
