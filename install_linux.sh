#!/usr/bin/env bash
set -e

echo "============================================================"
echo "  Acer Predator Helios 16 (PH16-72) Lighting Setup (Linux)"
echo "============================================================"
echo

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# 1. Check Python 3 / uv
if command -v uv &>/dev/null; then
    echo "[+] uv detected: $(uv --version)"
elif command -v python3 &>/dev/null; then
    echo "[+] Python detected: $(python3 --version)"
else
    echo "[!] Neither uv nor Python 3 is installed. Please install uv or python3 first."
    exit 1
fi

# 2. Install Dependencies
echo "[*] Checking and installing hidapi dependency..."
if command -v apt-get &>/dev/null; then
    echo "[*] Debian/Ubuntu detected. Installing libhidapi-hidraw0..."
    sudo apt-get update -qq && sudo apt-get install -y -qq libhidapi-hidraw0 python3-pip python3-setuptools
elif command -v dnf &>/dev/null; then
    echo "[*] Fedora/RHEL detected. Installing hidapi..."
    sudo dnf install -y hidapi python3-pip
elif command -v pacman &>/dev/null; then
    echo "[*] Arch Linux detected. Installing hidapi..."
    sudo pacman -S --noconfirm hidapi python-pip
fi

# Install Python package and dependencies
if command -v uv &>/dev/null; then
    echo "[*] Installing project and dependencies with uv..."
    uv tool install --editable "$SCRIPT_DIR" --force
    echo "[+] Package and dependencies installed via uv tool."
    LAUNCH_CMD="$HOME/.local/bin/predator-lights"
else
    pip3 install -r "$SCRIPT_DIR/requirements.txt" --quiet --user || pip3 install -r "$SCRIPT_DIR/requirements.txt" --break-system-packages --quiet --user || pip3 install hidapi --break-system-packages --quiet --user || true
    echo "[+] Python hidapi configured."
    LAUNCH_CMD="python3 $SCRIPT_DIR/predator_ctl.py"
fi

# 3. Configure udev rules for unprivileged access
UDEV_RULE_FILE="/etc/udev/rules.d/99-acer-predator-lighting.rules"
echo "[*] Installing udev rules to $UDEV_RULE_FILE..."

sudo tee "$UDEV_RULE_FILE" > /dev/null << 'EOF'
# Acer Predator Helios 16 (PH16-72) Lighting Controllers

# Sunrex RGB Keyboard (VID: 05af, PID: 666a)
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="05af", ATTRS{idProduct}=="666a", MODE="0666", TAG+="uaccess"

# Darfon Cover Logo (VID: 0d62, PID: ba51)
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="0d62", ATTRS{idProduct}=="ba51", MODE="0666", TAG+="uaccess"

# EC Chassis Lighting (Rear Lightbar & Base Logo)
ACTION=="add", SUBSYSTEM=="platform", KERNEL=="predator-lighting", RUN+="/bin/chmod 0666 /sys/devices/platform/predator-lighting/lightbar /sys/devices/platform/predator-lighting/lightbar_mode /sys/devices/platform/predator-lighting/base_logo"
EOF

sudo udevadm control --reload-rules
sudo udevadm trigger
echo "[+] Udev rules applied successfully."

# 4. Install and load predator_lighting kernel module (Rear Lightbar & Base Logo)
echo "[*] Setting up predator_lighting kernel module..."
bash "$SCRIPT_DIR/scripts/install-module.sh"

# 5. Create symlink in /usr/local/bin
if command -v uv &>/dev/null && [ -f "$HOME/.local/bin/predator-lights" ]; then
    sudo ln -sf "$HOME/.local/bin/predator-lights" /usr/local/bin/predator-lights
else
    chmod +x "$SCRIPT_DIR/predator_ctl.py"
    sudo ln -sf "$SCRIPT_DIR/predator_ctl.py" /usr/local/bin/predator-lights
fi
echo "[+] Global command created: 'predator-lights'"
echo

echo "============================================================"
echo "  Setup Complete!"
echo "  You can run this anytime by typing: predator-lights"
echo "============================================================"
echo

# 5. Launch interactive menu
$LAUNCH_CMD -i

