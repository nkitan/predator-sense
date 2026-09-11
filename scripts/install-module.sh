#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
KERNEL_DIR="$SCRIPT_DIR/kernel"
KVER="$(uname -r)"
MOD_DEST="/lib/modules/$KVER/extra"

echo "[*] Building predator_lighting kernel module..."
make -C "$KERNEL_DIR" clean
make -C "$KERNEL_DIR"

echo "[*] Installing predator_lighting.ko to $MOD_DEST..."
sudo mkdir -p "$MOD_DEST"
sudo cp "$KERNEL_DIR/predator_lighting.ko" "$MOD_DEST/"
sudo depmod -a

echo "[*] Configuring module auto-load at boot..."
echo "predator_lighting" | sudo tee /etc/modules-load.d/predator_lighting.conf > /dev/null

echo "[*] Configuring udev rules for non-root sysfs access..."
sudo tee /etc/udev/rules.d/98-predator-lighting.rules > /dev/null << 'EOF'
ACTION=="add", SUBSYSTEM=="platform", KERNEL=="predator-lighting", RUN+="/bin/chmod 0666 /sys/devices/platform/predator-lighting/lightbar /sys/devices/platform/predator-lighting/lightbar_mode /sys/devices/platform/predator-lighting/base_logo"
EOF
sudo udevadm control --reload-rules
sudo udevadm trigger

echo "[*] Loading predator_lighting module..."
if lsmod | grep -q predator_lighting; then
    sudo rmmod predator_lighting || true
fi
sudo modprobe predator_lighting || sudo insmod "$MOD_DEST/predator_lighting.ko"

if [ -d "/sys/devices/platform/predator-lighting" ]; then
    sudo chmod 0666 /sys/devices/platform/predator-lighting/* 2>/dev/null || true
    echo "[+] SUCCESS: predator_lighting loaded and initialized."
    echo "[+] Sysfs attributes active at /sys/devices/platform/predator-lighting/"
else
    echo "[!] Warning: /sys/devices/platform/predator-lighting not found. Check dmesg."
    exit 1
fi
