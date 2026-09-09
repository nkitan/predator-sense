#!/usr/bin/env bash
set -e

echo "============================================================"
echo "  Acer Predator Helios 16 (PH16-72) Lighting Setup (Linux)"
echo "============================================================"
echo

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# 1. Check Python 3
if ! command -v python3 &>/dev/null; then
    echo "[!] Python 3 is not installed. Please install python3 first."
    exit 1
fi
echo "[+] Python detected: $(python3 --version)"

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

# Install Python hidapi library
pip3 install -r "/requirements.txt" --quiet --user || pip3 install hidapi --break-system-packages --quiet --user || true
echo "[+] Python hidapi configured."

# 3. Configure udev rules for unprivileged access
UDEV_RULE_FILE="/etc/udev/rules.d/99-acer-predator-lighting.rules"
echo "[*] Installing udev rules to $UDEV_RULE_FILE..."

sudo tee "$UDEV_RULE_FILE" > /dev/null << 'EOF'
# Acer Predator Helios 16 (PH16-72) Lighting Controllers

# Sunrex RGB Keyboard (VID: 05af, PID: 666a)
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="05af", ATTRS{idProduct}=="666a", MODE="0666", TAG+="uaccess"

# Darfon Rear Lightbar, Logo, and Accent Ring (VID: 0d62, PID: ba51)
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="0d62", ATTRS{idProduct}=="ba51", MODE="0666", TAG+="uaccess"
EOF

sudo udevadm control --reload-rules
sudo udevadm trigger
echo "[+] Udev rules applied successfully."

# 4. Create symlink in /usr/local/bin
chmod +x "$SCRIPT_DIR/predator_ctl.py"
sudo ln -sf "$SCRIPT_DIR/predator_ctl.py" /usr/local/bin/predator-lights
echo "[+] Global command created: 'predator-lights'"
echo

echo "============================================================"
echo "  Setup Complete!"
echo "  You can run this anytime by typing: predator-lights"
echo "============================================================"
echo

# 5. Launch interactive menu
python3 "$SCRIPT_DIR/predator_ctl.py" -i
