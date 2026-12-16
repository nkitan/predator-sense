#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
KERNEL_DIR="$SCRIPT_DIR/kernel"
KVER="$(uname -r)"
PKG_NAME="predator-lighting"
PKG_VER="1.0.0"
DKMS_SRC="/usr/src/${PKG_NAME}-${PKG_VER}"

install_via_dkms() {
    echo "[*] Installing ${PKG_NAME}/${PKG_VER} via DKMS (auto-rebuilds on kernel updates)..."
    sudo rm -rf "$DKMS_SRC"
    sudo mkdir -p "$DKMS_SRC"
    sudo cp "$KERNEL_DIR/predator_lighting.c" "$KERNEL_DIR/Makefile" "$KERNEL_DIR/dkms.conf" "$DKMS_SRC/"

    # Remove any previous DKMS registration cleanly
    if dkms status -m "$PKG_NAME" -v "$PKG_VER" 2>/dev/null | grep -q "$PKG_NAME"; then
        sudo dkms remove -m "$PKG_NAME" -v "$PKG_VER" --all || true
    fi

    sudo dkms add -m "$PKG_NAME" -v "$PKG_VER"
    sudo dkms build -m "$PKG_NAME" -v "$PKG_VER" -k "$KVER"
    sudo dkms install -m "$PKG_NAME" -v "$PKG_VER" -k "$KVER" --force
    echo "[+] DKMS installation complete for kernel ${KVER}."
}

install_direct() {
    local mod_dest="/lib/modules/$KVER/extra"
    echo "[*] Building predator_lighting kernel module directly (dkms not found)..."
    make -C "$KERNEL_DIR" clean
    make -C "$KERNEL_DIR"

    echo "[*] Installing predator_lighting.ko to $mod_dest..."
    sudo mkdir -p "$mod_dest"
    sudo cp "$KERNEL_DIR/predator_lighting.ko" "$mod_dest/"
    sudo depmod -a
}

if command -v dkms &>/dev/null; then
    install_via_dkms
else
    echo "[!] Tip: Install 'dkms' so predator_lighting automatically survives kernel upgrades."
    install_direct
fi

echo "[*] Configuring module auto-load at boot..."
echo "predator_lighting" | sudo tee /etc/modules-load.d/predator_lighting.conf > /dev/null

echo "[*] Configuring udev rules for non-root lighting and PredatorSense sysfs access..."
# Remove legacy duplicate rule file if present
sudo rm -f /etc/udev/rules.d/98-predator-lighting.rules
sudo tee /etc/udev/rules.d/99-acer-predator-lighting.rules > /dev/null << 'EOF'
# Acer Predator Helios 16 (PH16-72) Lighting & PredatorSense Controls

# Sunrex RGB Keyboard (VID: 05af, PID: 666a)
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="05af", ATTRS{idProduct}=="666a", MODE="0666", TAG+="uaccess"

# Darfon Cover Logo (VID: 0d62, PID: ba51)
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="0d62", ATTRS{idProduct}=="ba51", MODE="0666", TAG+="uaccess"

# EC Chassis Lighting (Rear Lightbar & Base Logo via predator_lighting)
ACTION=="add|change", SUBSYSTEM=="platform", KERNEL=="predator-lighting", RUN+="/bin/chmod 0666 /sys/devices/platform/predator-lighting/lightbar /sys/devices/platform/predator-lighting/lightbar_mode /sys/devices/platform/predator-lighting/base_logo"

# Linuwu-Sense / acer-wmi PredatorSense Controls (fans, battery limiter, LCD overdrive, thermal profile)
ACTION=="add|change", SUBSYSTEM=="platform", KERNEL=="acer-wmi", RUN+="/bin/sh -c 'chmod 0666 /sys/devices/platform/acer-wmi/predator_sense/* /sys/devices/platform/acer-wmi/platform-profile/platform-profile-*/profile 2>/dev/null || true'"

# Key Remapper (uinput virtual keyboard + evdev capture for active desktop user)
KERNEL=="uinput", SUBSYSTEM=="misc", MODE="0660", GROUP="input", TAG+="uaccess"
EOF
sudo udevadm control --reload-rules
sudo udevadm trigger

echo "[*] Loading predator_lighting module..."
if lsmod | grep -q '^predator_lighting\b'; then
    sudo rmmod predator_lighting || true
fi
sudo modprobe predator_lighting

if [ -d "/sys/devices/platform/predator-lighting" ]; then
    sudo chmod 0666 /sys/devices/platform/predator-lighting/lightbar \
        /sys/devices/platform/predator-lighting/lightbar_mode \
        /sys/devices/platform/predator-lighting/base_logo 2>/dev/null || true
    echo "[+] SUCCESS: predator_lighting loaded and initialized."
    echo "[+] Sysfs attributes active at /sys/devices/platform/predator-lighting/"
else
    echo "[!] Warning: /sys/devices/platform/predator-lighting not found. Check dmesg."
    exit 1
fi
