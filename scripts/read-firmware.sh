#!/usr/bin/env bash
set -euo pipefail
# Read-only firmware collection. A fresh directory avoids /tmp protected_regular.
dump_dir=$(mktemp -d /tmp/predator-firmware.XXXXXX)
cat /sys/firmware/dmi/tables/DMI > "$dump_dir/dmi.bin"
cat /sys/firmware/acpi/tables/DSDT > "$dump_dir/dsdt.aml"
for entry in /sys/bus/wmi/devices/05901221-*/bmof; do
    device=${entry%/bmof}
    cat "$entry" > "$dump_dir/${device##*/}.bmof"
done
chmod 755 "$dump_dir"
chmod 644 "$dump_dir"/*
printf 'Firmware saved to %s\n' "$dump_dir"
