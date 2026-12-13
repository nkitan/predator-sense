#!/usr/bin/env python3
"""
PredatorSense Hardware Control & Telemetry Backend for Acer Predator Helios 16 (PH16-72).
Interfaces with the Linux `linuwu_sense` / `acer-wmi` platform driver, hwmon,
ACPI power_supply, /proc, and nvidia-smi to provide full PredatorSense parity on Linux:
  - Scenario / Thermal Profiles (Eco, Quiet, Balanced, Performance, Turbo)
  - Fan Control (Auto, Max, Custom CPU/GPU %) & live RPM readouts
  - Live Telemetry (CPU/GPU/System temps, CPU/RAM usage, NVIDIA VRAM/Power, Battery/AC)
  - Hardware Toggles (Battery 80% Limiter, LCD Overdrive, Power-off USB Charging,
    Keyboard Backlight Timeout, Boot Animation & Sound, Battery Calibration)
"""

import os
import platform
import shutil
import subprocess
from pathlib import Path
from typing import Dict, List, Optional, Tuple, Any

ACER_WMI_BASE = Path("/sys/devices/platform/acer-wmi")
PREDATOR_LIGHTING_BASE = Path("/sys/devices/platform/predator-lighting")

# Friendly UI name -> Linux platform-profile sysfs value
THERMAL_PROFILES: Dict[str, str] = {
    "eco": "low-power",
    "quiet": "quiet",
    "balanced": "balanced",
    "performance": "balanced-performance",
    "turbo": "performance",
}

SYSFS_TO_PROFILE: Dict[str, str] = {v: k for k, v in THERMAL_PROFILES.items()}

PROFILE_META: Dict[str, Dict[str, str]] = {
    "eco": {"label": "Eco", "desc": "Max battery life & minimal fan noise", "color": "#00E676"},
    "quiet": {"label": "Quiet", "desc": "Whisper-quiet acoustic profile", "color": "#4FC3F7"},
    "balanced": {"label": "Balanced", "desc": "Everyday performance & thermals", "color": "#00D4FF"},
    "performance": {"label": "Performance", "desc": "High sustained clocks for gaming", "color": "#FFB300"},
    "turbo": {"label": "Turbo", "desc": "Maximum CPU/GPU boost & cooling", "color": "#FF2E54"},
}

SYSTEM_TOGGLES: Dict[str, Dict[str, str]] = {
    "battery_limiter": {
        "label": "Battery 80% Charge Limit",
        "desc": "Caps charge at 80% to preserve long-term battery health",
    },
    "lcd_override": {
        "label": "LCD Overdrive",
        "desc": "Reduces panel response time for fast-paced gaming",
    },
    "usb_charging": {
        "label": "Power-Off USB Charging",
        "desc": "Keep USB ports powered while the laptop is shut down",
    },
    "backlight_timeout": {
        "label": "Keyboard 30s Timeout",
        "desc": "Auto-dim keyboard RGB after 30 seconds of inactivity",
    },
    "boot_animation_sound": {
        "label": "Boot Animation & Sound",
        "desc": "Play Predator logo animation & startup chime on boot",
    },
    "battery_calibration": {
        "label": "Battery Calibration",
        "desc": "Run full discharge/recharge cycle to recalibrate gauge",
    },
}


class PredatorSense:
    """Complete PredatorSense hardware, thermal, fan, and telemetry controller."""

    def __init__(
        self,
        acer_wmi_base: Optional[Path] = None,
        lighting_base: Optional[Path] = None,
    ):
        self.acer_wmi_base = Path(acer_wmi_base) if acer_wmi_base else ACER_WMI_BASE
        self.lighting_base = Path(lighting_base) if lighting_base else PREDATOR_LIGHTING_BASE
        self.predator_sense_dir = self.acer_wmi_base / "predator_sense"
        self._prev_cpu_stat: Optional[Tuple[int, int]] = None
        self._has_nvidia_smi = shutil.which("nvidia-smi") is not None

    # ------------------------------------------------------------------
    # Path Discovery Helpers
    # ------------------------------------------------------------------

    def _find_platform_profile_dir(self) -> Optional[Path]:
        pp_root = self.acer_wmi_base / "platform-profile"
        if pp_root.exists():
            for child in sorted(pp_root.iterdir()):
                if (child / "profile").exists():
                    return child
        fallback = Path("/sys/firmware/acpi/platform_profile")
        if fallback.exists():
            return fallback.parent
        return None

    def _find_profile_file(self) -> Optional[Path]:
        pp_dir = self._find_platform_profile_dir()
        if pp_dir:
            if (pp_dir / "profile").exists():
                return pp_dir / "profile"
            if (pp_dir / "platform_profile").exists():
                return pp_dir / "platform_profile"
        return None

    def _find_choices_file(self) -> Optional[Path]:
        pp_dir = self._find_platform_profile_dir()
        if pp_dir:
            if (pp_dir / "choices").exists():
                return pp_dir / "choices"
            if (pp_dir / "platform_profile_choices").exists():
                return pp_dir / "platform_profile_choices"
        return None

    def _find_hwmon_dir(self) -> Optional[Path]:
        hwmon_root = self.acer_wmi_base / "hwmon"
        if hwmon_root.exists():
            for child in sorted(hwmon_root.iterdir()):
                if child.name.startswith("hwmon") and child.is_dir():
                    return child
        return None

    @staticmethod
    def _read_text(path: Optional[Path]) -> Optional[str]:
        if not path or not path.exists():
            return None
        try:
            return path.read_text().strip()
        except Exception:
            return None

    @staticmethod
    def _write_text(path: Optional[Path], value: str) -> Tuple[bool, str]:
        if not path or not path.exists():
            return False, f"Interface not available ({path})"
        try:
            path.write_text(value + "\n")
            return True, "OK"
        except PermissionError:
            return (
                False,
                f"Permission denied writing {path.name}. Run 'sudo bash scripts/install-module.sh' to apply udev rules.",
            )
        except OSError as e:
            return False, f"Failed writing {path.name}: {e}"

    # ------------------------------------------------------------------
    # Thermal / Performance Scenario Profiles
    # ------------------------------------------------------------------

    def get_available_profiles(self) -> List[str]:
        raw = self._read_text(self._find_choices_file())
        if not raw:
            return list(THERMAL_PROFILES.keys())
        profiles = []
        for token in raw.split():
            friendly = SYSFS_TO_PROFILE.get(token, token)
            if friendly not in profiles:
                profiles.append(friendly)
        return profiles

    def get_thermal_profile(self) -> Optional[str]:
        raw = self._read_text(self._find_profile_file())
        if not raw:
            return None
        return SYSFS_TO_PROFILE.get(raw, raw)

    def set_thermal_profile(self, profile_name: str) -> Tuple[bool, str]:
        key = profile_name.strip().lower()
        sysfs_val = THERMAL_PROFILES.get(key, key)
        prof_file = self._find_profile_file()
        ok, msg = self._write_text(prof_file, sysfs_val)
        if ok:
            label = PROFILE_META.get(key, {}).get("label", key.capitalize())
            return True, f"Thermal profile set to {label} ({sysfs_val})"
        return False, msg

    # ------------------------------------------------------------------
    # Fan Control & RPM Monitoring
    # ------------------------------------------------------------------

    def get_fan_rpm(self) -> Tuple[Optional[int], Optional[int]]:
        hwmon = self._find_hwmon_dir()
        if not hwmon:
            return None, None
        f1 = self._read_text(hwmon / "fan1_input")
        f2 = self._read_text(hwmon / "fan2_input")
        return (
            int(f1) if f1 and f1.isdigit() else None,
            int(f2) if f2 and f2.isdigit() else None,
        )

    def get_fan_speed(self) -> Optional[Tuple[int, int]]:
        raw = self._read_text(self.predator_sense_dir / "fan_speed")
        if not raw or "," not in raw:
            return None
        parts = [p.strip() for p in raw.split(",")]
        if len(parts) == 2 and all(p.isdigit() for p in parts):
            return int(parts[0]), int(parts[1])
        return None

    def set_fan_speed(self, cpu_pct: int, gpu_pct: int) -> Tuple[bool, str]:
        if not (0 <= cpu_pct <= 100 and 0 <= gpu_pct <= 100):
            return False, "Fan speed must be between 0 and 100%"
        ok, msg = self._write_text(self.predator_sense_dir / "fan_speed", f"{cpu_pct},{gpu_pct}")
        if ok:
            if cpu_pct == 0 and gpu_pct == 0:
                return True, "Fans set to Auto"
            if cpu_pct == 100 and gpu_pct == 100:
                return True, "Fans set to Max (100%)"
            return True, f"Fans set to Custom (CPU {cpu_pct}%, GPU {gpu_pct}%)"
        return False, msg

    def set_fan_auto(self) -> Tuple[bool, str]:
        return self.set_fan_speed(0, 0)

    def set_fan_max(self) -> Tuple[bool, str]:
        return self.set_fan_speed(100, 100)

    # ------------------------------------------------------------------
    # PredatorSense Hardware Toggles
    # ------------------------------------------------------------------

    def get_toggle(self, name: str) -> Optional[bool]:
        if name not in SYSTEM_TOGGLES:
            return None
        raw = self._read_text(self.predator_sense_dir / name)
        if raw is None or raw == "":
            return None
        if raw in ("1", "true", "on", "enabled"):
            return True
        if raw in ("0", "false", "off", "disabled"):
            return False
        try:
            return int(raw) != 0
        except ValueError:
            return None

    def set_toggle(self, name: str, enabled: bool) -> Tuple[bool, str]:
        if name not in SYSTEM_TOGGLES:
            return False, f"Unknown setting: {name}"
        val = "1" if enabled else "0"
        ok, msg = self._write_text(self.predator_sense_dir / name, val)
        if ok:
            label = SYSTEM_TOGGLES[name]["label"]
            return True, f"{label} {'enabled' if enabled else 'disabled'}"
        return False, msg

    def get_all_toggles(self) -> Dict[str, Optional[bool]]:
        return {k: self.get_toggle(k) for k in SYSTEM_TOGGLES}

    # ------------------------------------------------------------------
    # Live System Telemetry
    # ------------------------------------------------------------------

    def _read_cpu_usage(self) -> Optional[float]:
        try:
            line = Path("/proc/stat").read_text().splitlines()[0]
            parts = [int(x) for x in line.split()[1:]]
            idle = parts[3] + (parts[4] if len(parts) > 4 else 0)
            total = sum(parts)
            if self._prev_cpu_stat is not None:
                prev_idle, prev_total = self._prev_cpu_stat
                d_total = total - prev_total
                d_idle = idle - prev_idle
                self._prev_cpu_stat = (idle, total)
                if d_total > 0:
                    return round((1.0 - d_idle / d_total) * 100.0, 1)
            self._prev_cpu_stat = (idle, total)
        except Exception:
            pass
        return None

    @staticmethod
    def _read_ram_usage() -> Tuple[Optional[float], Optional[float], Optional[float]]:
        try:
            info = {}
            for line in Path("/proc/meminfo").read_text().splitlines():
                if ":" in line:
                    k, v = line.split(":", 1)
                    info[k.strip()] = int(v.strip().split()[0])
            total_kb = info.get("MemTotal", 0)
            avail_kb = info.get("MemAvailable", info.get("MemFree", 0))
            if total_kb > 0:
                used_kb = total_kb - avail_kb
                total_gb = round(total_kb / (1024 * 1024), 1)
                used_gb = round(used_kb / (1024 * 1024), 1)
                pct = round((used_kb / total_kb) * 100.0, 1)
                return used_gb, total_gb, pct
        except Exception:
            pass
        return None, None, None

    @staticmethod
    def _read_battery() -> Tuple[Optional[int], Optional[str], Optional[bool]]:
        ps_root = Path("/sys/class/power_supply")
        if not ps_root.exists():
            return None, None, None
        bat_pct = None
        bat_status = None
        ac_online = None
        for entry in sorted(ps_root.iterdir()):
            name = entry.name.upper()
            if name.startswith("BAT") and bat_pct is None:
                cap = PredatorSense._read_text(entry / "capacity")
                st = PredatorSense._read_text(entry / "status")
                if cap and cap.isdigit():
                    bat_pct = int(cap)
                bat_status = st
            elif (name.startswith("AC") or name.startswith("ADP")) and ac_online is None:
                onl = PredatorSense._read_text(entry / "online")
                if onl in ("0", "1"):
                    ac_online = onl == "1"
        return bat_pct, bat_status, ac_online

    def _read_nvidia_gpu(self) -> Dict[str, Any]:
        if not self._has_nvidia_smi:
            return {}
        try:
            out = subprocess.check_output(
                [
                    "nvidia-smi",
                    "--query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total,power.draw",
                    "--format=csv,noheader,nounits",
                ],
                stderr=subprocess.DEVNULL,
                timeout=1.5,
            ).decode().strip()
            if not out:
                return {}
            parts = [p.strip() for p in out.splitlines()[0].split(",")]
            if len(parts) >= 6:
                def _flt(s: str) -> Optional[float]:
                    try:
                        return float(s)
                    except ValueError:
                        return None

                return {
                    "gpu_name": parts[0],
                    "gpu_nvidia_temp_c": _flt(parts[1]),
                    "gpu_util_pct": _flt(parts[2]),
                    "gpu_vram_used_mb": _flt(parts[3]),
                    "gpu_vram_total_mb": _flt(parts[4]),
                    "gpu_power_w": _flt(parts[5]),
                }
        except Exception:
            pass
        return {}

    def get_telemetry(self, include_gpu: bool = True) -> Dict[str, Any]:
        hwmon = self._find_hwmon_dir()

        def _read_temp(fname: str) -> Optional[float]:
            if not hwmon:
                return None
            raw = self._read_text(hwmon / fname)
            if raw and raw.lstrip("-").isdigit():
                return round(int(raw) / 1000.0, 1)
            return None

        cpu_rpm, gpu_rpm = self.get_fan_rpm()
        ram_used, ram_total, ram_pct = self._read_ram_usage()
        bat_pct, bat_status, ac_online = self._read_battery()

        data: Dict[str, Any] = {
            "profile": self.get_thermal_profile(),
            "cpu_temp_c": _read_temp("temp1_input"),
            "gpu_temp_c": _read_temp("temp2_input"),
            "sys_temp_c": _read_temp("temp3_input"),
            "cpu_fan_rpm": cpu_rpm,
            "gpu_fan_rpm": gpu_rpm,
            "fan_speed_pct": self.get_fan_speed(),
            "cpu_usage_pct": self._read_cpu_usage(),
            "ram_used_gb": ram_used,
            "ram_total_gb": ram_total,
            "ram_pct": ram_pct,
            "battery_pct": bat_pct,
            "battery_status": bat_status,
            "ac_online": ac_online,
        }
        if include_gpu:
            gpu_info = self._read_nvidia_gpu()
            data.update(gpu_info)
            if data["gpu_temp_c"] is None and gpu_info.get("gpu_nvidia_temp_c") is not None:
                data["gpu_temp_c"] = gpu_info["gpu_nvidia_temp_c"]
        return data

    # ------------------------------------------------------------------
    # Driver Diagnostics
    # ------------------------------------------------------------------

    def get_driver_diagnostics(self) -> Dict[str, Any]:
        ps_exists = self.predator_sense_dir.exists()
        fan_file = self.predator_sense_dir / "fan_speed"
        prof_file = self._find_profile_file()
        lb_file = self.lighting_base / "lightbar"
        base_file = self.lighting_base / "base_logo"
        return {
            "kernel": platform.release(),
            "linuwu_sense_loaded": ps_exists,
            "linuwu_sense_writable": ps_exists and os.access(fan_file, os.W_OK),
            "profile_writable": bool(prof_file and os.access(prof_file, os.W_OK)),
            "ec_lighting_loaded": self.lighting_base.exists(),
            "ec_lighting_writable": lb_file.exists() and os.access(lb_file, os.W_OK) and os.access(base_file, os.W_OK),
        }
