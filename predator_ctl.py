#!/usr/bin/env python3
"""
Acer Predator Helios 16 (PH16-72) Comprehensive Lighting Controller & CLI
Full hardware support for:
  - Rear Lightbar: 7 distinct physical zones (Far Left to Far Right)
  - Cover Logo (Rear Acer Predator Logo): 3 distinct physical zones
  - Base Logo: 1 dedicated color zone
  - MagKey 3.0 Cluster: Dedicated WASD buttons (collective or individual W, A, S, D)
  - Keyboard: Per-key RGB (individually set-able), 4-zone RGB, and 20+ hardware effect modes
  - Unified Sync: Synchronize all zones across the entire laptop
Works cross-platform on Windows, Linux, and macOS.
"""

import os
import sys
import argparse
import ctypes
import time
from typing import List, Tuple, Dict, Optional, Union

# Hardware USB Identifiers
KEYBOARD_VID = 0x05AF
KEYBOARD_PID = 0x666A

DARFON_VID = 0x0D62
DARFON_PID = 0xBA51

# Keyboard Hardware Mode IDs
KEYBOARD_MODES = {
    "static": 0x00,
    "breathing": 0x03,
    "wave": 0x05,
    "zoom": 0x06,
    "shifter": 0x08,
    "neon": 0x12,
    "meteor": 0x22,
    "twinkle": 0x25,
    "ripple": 0x26,
    "snake": 0x27,
    "rainbow": 0x28,
    "fireball": 0x29,
    "snow": 0x2A,
    "heartbeat": 0x2B,
    "slash": 0x2C,
    "blasting": 0x2D,
    "stack": 0x2E,
    "motion_point": 0x2F,
    "dazzling": 0x30,
    "matrix": 0x31,
    "snake_rainbow": 0x32,
    "mag_static": 0x41,
    "mag_wave": 0x43,
    "mag_neon": 0x45,
}

# Darfon Dynamic Animation Modes
DARFON_MODES = {
    "static": 0x00,
    "breathing": 0x01,
    "wave": 0x02,
    "zoom": 0x03,
    "neon": 0x04,
}

# Common Key Index Mapping for Per-Key Addressing
KEY_NAME_MAP = {
    "esc": 0, "f1": 1, "f2": 2, "f3": 3, "f4": 4, "f5": 5, "f6": 6, "f7": 7,
    "f8": 8, "f9": 9, "f10": 10, "f11": 11, "f12": 12, "prtsc": 13, "pause": 14, "del": 15,
    "tilde": 16, "1": 17, "2": 18, "3": 19, "4": 20, "5": 21, "6": 22, "7": 23,
    "8": 24, "9": 25, "0": 26, "minus": 27, "equal": 28, "backspace": 29,
    "tab": 30, "q": 31, "w": 32, "e": 33, "r": 34, "t": 35, "y": 36, "u": 37,
    "i": 38, "o": 39, "p": 40, "lbracket": 41, "rbracket": 42, "backslash": 43,
    "capslock": 44, "a": 45, "s": 46, "d": 47, "f": 48, "g": 49, "h": 50,
    "j": 51, "k": 52, "l": 53, "semicolon": 54, "quote": 55, "enter": 56,
    "lshift": 57, "z": 58, "x": 59, "c": 60, "v": 61, "b": 62, "n": 63,
    "m": 64, "comma": 65, "dot": 66, "slash": 67, "rshift": 68,
    "lctrl": 69, "win": 70, "lalt": 71, "space": 72, "ralt": 73, "fn": 74,
    "rctrl": 75, "up": 76, "down": 77, "left": 78, "right": 79,
    # Numpad
    "numlock": 80, "num_slash": 81, "num_star": 82, "num_minus": 83,
    "num7": 84, "num8": 85, "num9": 86, "num_plus": 87,
    "num4": 88, "num5": 89, "num6": 90,
    "num1": 91, "num2": 92, "num3": 93, "num_enter": 94,
    "num0": 95, "num_dot": 96,
}

def parse_color(c_str: str) -> Tuple[int, int, int]:
    """Parse hex code (#RRGGBB, RRGGBB) or comma-separated R,G,B into (R, G, B) tuple."""
    c_str = c_str.strip().lstrip("#")
    if "," in c_str:
        parts = [int(p.strip()) for p in c_str.split(",")]
        if len(parts) != 3 or any(p < 0 or p > 255 for p in parts):
            raise ValueError(f"Invalid RGB format: {c_str}. Expected R,G,B (0-255)")
        return (parts[0], parts[1], parts[2])
    if len(c_str) == 6:
        return (int(c_str[0:2], 16), int(c_str[2:4], 16), int(c_str[4:6], 16))
    if len(c_str) == 3:
        return (int(c_str[0]*2, 16), int(c_str[1]*2, 16), int(c_str[2]*2, 16))
    raise ValueError(f"Invalid color format: '{c_str}'. Use '#RRGGBB', 'RRGGBB', or 'R,G,B'")


# =========================================================================
# OPENRGB SDK BACKEND
# =========================================================================
import socket

class OpenRGBBackend:
    """Client for OpenRGB SDK server running on 127.0.0.1:6742."""
    def __init__(self, host: str = '127.0.0.1', port: int = 6742):
        self.host = host
        self.port = port
        self.client = None
        self.connected = False
        self.devices = {}
        self._init_client()

    def _init_client(self):
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.settimeout(0.5)
        try:
            sock.connect((self.host, self.port))
            sock.close()
        except Exception:
            return

        try:
            import openrgb.network, openrgb.utils, openrgb.orgb
            orig_unpack = openrgb.utils.ModeData.unpack
            def safe_mode_unpack(data, version, offset):
                old_md = openrgb.utils.ModeDirections
                class SafeModeDirections:
                    def __init__(self, val):
                        self.value = val
                        self.name = str(val)
                    def __int__(self):
                        return self.value
                openrgb.utils.ModeDirections = lambda v: SafeModeDirections(v)
                try:
                    res = orig_unpack(data, version, offset)
                finally:
                    openrgb.utils.ModeDirections = old_md
                return res
            openrgb.utils.ModeData.unpack = safe_mode_unpack

            self.client = openrgb.orgb.OpenRGBClient(self.host, self.port)
            self.connected = True
            for d in self.client.devices:
                name_lower = d.name.lower()
                if 'rearlightbar' in name_lower or 'infinity' in name_lower:
                    self.devices['lightbar'] = d
                elif 'eclogoled' in name_lower or 'ec logo' in name_lower:
                    self.devices['base_logo'] = d
                elif 'usblogo' in name_lower or ('logo' in name_lower and 'ec' not in name_lower):
                    self.devices['cover_logo'] = d
                elif 'keyboard' in name_lower:
                    self.devices['keyboard'] = d
        except Exception:
            self.connected = False

    def is_available(self) -> bool:
        return self.connected and len(self.devices) > 0

    def set_device_static(self, dev_key: str, r: int, g: int, b: int) -> bool:
        from openrgb.utils import RGBColor
        dev = self.devices.get(dev_key)
        if not dev:
            return False
        col = RGBColor(r, g, b)
        # Direct mode per-LED update ensures all individual zones/keys turn the color immediately
        dev.set_mode(0)
        dev.set_colors([col] * len(dev.leds), fast=True)
        # Also persist to STATIC mode if supported so it survives reboot
        for m in dev.modes:
            if m.name.upper() == 'STATIC':
                try:
                    m.colors = [col]
                    dev.set_mode(m)
                    dev.save_mode()
                except Exception:
                    pass
                break
        return True

    def set_device_leds(self, dev_key: str, colors: List[Tuple[int, int, int]]) -> bool:
        from openrgb.utils import RGBColor
        dev = self.devices.get(dev_key)
        if not dev:
            return False
        dev.set_mode(0)
        rgb_colors = [RGBColor(c[0], c[1], c[2]) for c in colors]
        dev.set_colors(rgb_colors, fast=True)
        return True

    def set_device_mode(self, dev_key: str, mode_name: str, speed: int = 5, brightness: int = 5) -> bool:
        dev = self.devices.get(dev_key)
        if not dev:
            return False
        target = mode_name.upper()
        for m in dev.modes:
            if m.name.upper() == target or m.name.upper() == f'MAG_{target}':
                if m.speed is not None:
                    m.speed = speed
                if m.brightness is not None:
                    m.brightness = int(brightness * 11)
                dev.set_mode(m)
                try:
                    dev.save_mode()
                except Exception:
                    pass
                return True
        return False

class HIDBackend:
    def __init__(self):
        self._mode = None
        self._hid = None

        # 1. Try python 'hid' or 'hidapi' library (native pip package)
        try:
            import hid
            self._hid = hid
            self._mode = "pip_hid"
            return
        except ImportError:
            pass

        # 2. Try loading local/bundled hidapi DLL on Windows
        if sys.platform.startswith("win"):
            script_dir = os.path.dirname(os.path.abspath(__file__))
            cand_paths = [
                os.path.join(script_dir, "binaries", "DriverStore", "hidapi.dll"),
                os.path.join(script_dir, "hidapi.dll"),
                r"C:\Program Files\PredatorSense\Prerequisites\hidapi.dll",
                r"C:\WINDOWS\System32\DriverStore\FileRepository\predatorservice.inf_amd64_c634eb8e856fb962\hidapi.dll",
            ]
            for p in cand_paths:
                if os.path.exists(p):
                    try:
                        self._load_ctypes_hidapi(p)
                        self._mode = "ctypes_win"
                        return
                    except Exception:
                        pass

        raise RuntimeError(
            "Could not find an operational HID backend.\n"
            "Please install the cross-platform HID library: pip install hidapi"
        )

    def _load_ctypes_hidapi(self, path: str):
        self._cdll = ctypes.CDLL(path)
        self._cdll.hid_init.restype = ctypes.c_int
        self._cdll.hid_open.restype = ctypes.c_void_p
        self._cdll.hid_open.argtypes = [ctypes.c_ushort, ctypes.c_ushort, ctypes.c_void_p]
        self._cdll.hid_send_feature_report.restype = ctypes.c_int
        self._cdll.hid_send_feature_report.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t]
        self._cdll.hid_write.restype = ctypes.c_int
        self._cdll.hid_write.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t]
        self._cdll.hid_close.argtypes = [ctypes.c_void_p]
        self._cdll.hid_exit.restype = ctypes.c_int
        self._cdll.hid_init()

    def open_device(self, vid: int, pid: int):
        if self._mode == "pip_hid":
            dev = self._hid.device()
            try:
                dev.open(vid, pid)
                return PipHIDHandle(dev)
            except Exception:
                return None
        elif self._mode == "ctypes_win":
            handle = self._cdll.hid_open(vid, pid, None)
            if handle:
                return CtypesHIDHandle(self._cdll, handle)
        return None

class PipHIDHandle:
    def __init__(self, dev):
        self.dev = dev

    def send_feature(self, data: bytes) -> int:
        return self.dev.send_feature_report(data)

    def write(self, data: bytes) -> int:
        return self.dev.write(data)

    def close(self):
        self.dev.close()

class CtypesHIDHandle:
    def __init__(self, cdll, handle):
        self.cdll = cdll
        self.handle = handle

    def send_feature(self, data: bytes) -> int:
        buf = (ctypes.c_char * len(data))(*data)
        return self.cdll.hid_send_feature_report(self.handle, buf, len(data))

    def write(self, data: bytes) -> int:
        buf = (ctypes.c_char * len(data))(*data)
        return self.cdll.hid_write(self.handle, buf, len(data))

    def close(self):
        if self.handle:
            self.cdll.hid_close(self.handle)
            self.handle = None

def calc_checksum(payload_7bytes: List[int]) -> int:
    return (-sum(payload_7bytes)) & 0xFF

def make_9byte_report(payload_7bytes: List[int]) -> bytes:
    cs = calc_checksum(payload_7bytes)
    return bytes([0x00] + payload_7bytes + [cs])

class PredatorLighting:
    def __init__(self):
        self.orgb = OpenRGBBackend()
        self.backend = HIDBackend()
        if self.orgb.is_available():
            print('[*] Active Backend: OpenRGB Server (127.0.0.1:6742)')
        else:
            print('[*] Active Backend: Direct HID Protocol (hidapi)')

    # =========================================================================
    # REAR LIGHTBAR (7 ZONES) (Darfon: 0x0D62:0xBA51)
    # =========================================================================

    def set_lightbar_7zones(self, zones: List[Tuple[int, int, int]]):
        """
        Sets all 7 physical zones of the rear lightbar from left to right:
        Z1 (Far Left), Z2 (Mid-Left Outer), Z3 (Mid-Left Inner),
        Z4 (Center), Z5 (Mid-Right Inner), Z6 (Mid-Right Outer), Z7 (Far Right)
        """
        if len(zones) != 7:
            # If fewer provided, pad or interpolate
            if len(zones) == 1:
                zones = zones * 7
            elif len(zones) == 4:
                # Map 4 user zones to 7 hardware zones: [Z1, Z1, Z2, Z2, Z3, Z3, Z4]
                zones = [zones[0], zones[0], zones[1], zones[2], zones[2], zones[3], zones[3]]
            else:
                raise ValueError("Expected 7 RGB tuples for rear lightbar (or 1 for uniform, 4 for quad-split)")

        if self.orgb.is_available() and 'lightbar' in self.orgb.devices:
            if len(set(zones)) == 1:
                self.orgb.set_device_static('lightbar', zones[0][0], zones[0][1], zones[0][2])
            else:
                self.orgb.set_device_leds('lightbar', zones)
            print(f"[+] Rear Lightbar set across all 7 zones via OpenRGB: {zones}")
            return True

        if self.orgb.is_available() and 'cover_logo' in self.orgb.devices:
            if len(set(zones)) == 1:
                self.orgb.set_device_static('cover_logo', zones[0][0], zones[0][1], zones[0][2])
            else:
                self.orgb.set_device_leds('cover_logo', zones)
            print(f"[+] Cover Logo set across all 3 zones via OpenRGB: {zones}")
            return True

        if self.orgb.is_available() and 'base_logo' in self.orgb.devices:
            self.orgb.set_device_static('base_logo', r, g, b)
            print(f"[+] Base Logo set to RGB({r}, {g}, {b}) via OpenRGB")
            return True

        dev = self.backend.open_device(DARFON_VID, DARFON_PID)
        if not dev:
            print("[!] Failed to open Darfon Controller (VID: 0x0D62, PID: 0xBA51)")
            return False
        try:
            # Multi-zone direct mode initialization preamble
            dev.send_feature(make_9byte_report([0x08, 0x01, 0x01, 0x05, 0x01, 0x00, 0x00]))
            for idx, rgb in enumerate(zones, start=1):
                # [0x14, 0x01, ZoneIndex (1..7), Red, Green, Blue, 0x03]
                dev.send_feature(make_9byte_report([0x14, 0x01, idx, rgb[0], rgb[1], rgb[2], 0x03]))
            print(f"[+] Rear Lightbar set across all 7 zones: {zones}")
            return True
        finally:
            dev.close()

    def set_lightbar_uniform(self, r: int, g: int, b: int):
        """Sets all 7 zones of the rear lightbar to the same color."""
        return self.set_lightbar_7zones([(r, g, b)] * 7)

    def set_lightbar_mode(self, mode_name: str, speed: int = 5, brightness: int = 5):
        """Sets built-in dynamic effect across the rear lightbar."""
        if self.orgb.is_available() and 'lightbar' in self.orgb.devices:
            if self.orgb.set_device_mode('lightbar', mode_name, speed, brightness):
                print(f"[+] Rear Lightbar mode set to '{mode_name}' via OpenRGB")
                return True

        mode_id = DARFON_MODES.get(mode_name.lower())
        if mode_id is None:
            raise ValueError(f"Unknown lightbar mode: {mode_name}. Valid modes: {list(DARFON_MODES.keys())}")
        dev = self.backend.open_device(DARFON_VID, DARFON_PID)
        if not dev:
            print("[!] Failed to open Darfon Controller (VID: 0x0D62, PID: 0xBA51)")
            return False
        try:
            dev.send_feature(make_9byte_report([0x08, 0x00, 0x02, 0x05, speed, brightness, 0x01]))
            dev.send_feature(make_9byte_report([0x14, 0x00, mode_id, 0x01, 0x00, 0x00, 0x00]))
            print(f"[+] Rear Lightbar effect mode set to '{mode_name}' (ID: {hex(mode_id)})")
            return True
        finally:
            dev.close()

    # =========================================================================
    # REAR COVER LOGO (3 ZONES) (Darfon: 0x0D62:0xBA51)
    # =========================================================================

    def set_cover_logo_3zones(self, zones: List[Tuple[int, int, int]]):
        """
        Sets the 3 physical zones of the rear Acer Predator cover logo:
        Zone 1: Left Horn / Wing
        Zone 2: Center Crown / Forehead
        Zone 3: Right Horn / Wing
        """
        if len(zones) != 3:
            if len(zones) == 1:
                zones = zones * 3
            else:
                raise ValueError("Expected 3 RGB tuples for Cover Logo (or 1 for uniform)")

        if self.orgb.is_available() and 'cover_logo' in self.orgb.devices:
            if len(set(zones)) == 1:
                self.orgb.set_device_static('cover_logo', zones[0][0], zones[0][1], zones[0][2])
            else:
                self.orgb.set_device_leds('cover_logo', zones)
            print(f"[+] Cover Logo set across all 3 zones via OpenRGB: {zones}")
            return True

        dev = self.backend.open_device(DARFON_VID, DARFON_PID)
        if not dev:
            print("[!] Failed to open Darfon Controller (VID: 0x0D62, PID: 0xBA51)")
            return False
        try:
            dev.send_feature(make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]))
            for idx, (r, g, b) in enumerate(zones, start=1):
                # Subsystem 0x05 with ZoneIndex 1..3
                dev.send_feature(make_9byte_report([0x14, 0x05, idx, r, g, b, 0x00]))
            print(f"[+] Cover Logo 3 zones set via Direct HID: Z1(Left)={zones[0]}, Z2(Center)={zones[1]}, Z3(Right)={zones[2]}")
            return True
        finally:
            dev.close()

    def set_cover_logo_uniform(self, r: int, g: int, b: int):
        """Sets all 3 zones of the Cover Logo to the same color."""
        return self.set_cover_logo_3zones([(r, g, b)] * 3)

    def set_cover_logo_mode(self, mode_name: str, speed: int = 5, brightness: int = 5):
        """Sets built-in dynamic effect for the Cover Logo."""
        if self.orgb.is_available() and 'cover_logo' in self.orgb.devices:
            if self.orgb.set_device_mode('cover_logo', mode_name, speed, brightness):
                print(f"[+] Cover Logo mode set to '{mode_name}' via OpenRGB")
                return True

        mode_id = DARFON_MODES.get(mode_name.lower())
        if mode_id is None:
            raise ValueError(f"Unknown logo mode: {mode_name}. Valid modes: {list(DARFON_MODES.keys())}")
        dev = self.backend.open_device(DARFON_VID, DARFON_PID)
        if not dev:
            print("[!] Failed to open Darfon Controller (VID: 0x0D62, PID: 0xBA51)")
            return False
        try:
            dev.send_feature(make_9byte_report([0x08, 0x05, 0x02, 0x05, speed, brightness, 0x01]))
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x05, mode_id, speed, brightness, 0x00]))
            print(f"[+] Cover Logo effect mode set to '{mode_name}' (ID: {hex(mode_id)})")
            return True
        finally:
            dev.close()

    # =========================================================================
    # BASE LOGO (1 COLOR) (Darfon: 0x0D62:0xBA51)
    # =========================================================================

    def set_base_logo(self, r: int, g: int, b: int):
        """Sets the single-color Base Logo on the laptop chassis."""
        if self.orgb.is_available() and 'base_logo' in self.orgb.devices:
            self.orgb.set_device_static('base_logo', r, g, b)
            print(f"[+] Base Logo set to RGB({r}, {g}, {b}) via OpenRGB")
            return True

        dev = self.backend.open_device(DARFON_VID, DARFON_PID)
        if not dev:
            print("[!] Failed to open Darfon Controller (VID: 0x0D62, PID: 0xBA51)")
            return False
        try:
            dev.send_feature(make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, r, g, b, 0x00]))
            print(f"[+] Base Logo set to RGB({r}, {g}, {b}) via Direct HID")
            return True
        finally:
            dev.close()

    # =========================================================================
    # MAGKEY 3.0 CLUSTER (WASD BUTTONS) (Sunrex: 0x05AF:0x666A)
    # =========================================================================

    def set_magkey_cluster(self, r: int, g: int, b: int, mode: str = "static"):
        """Sets all MagKey 3.0 buttons (WASD) together."""
        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            dev = self.orgb.devices['keyboard']
            from openrgb.utils import RGBColor
            col = RGBColor(r, g, b)
            # 1. Update MAG mode in firmware if static
            for m in dev.modes:
                if m.name.upper() == 'MAG_STATIC':
                    try:
                        m.colors = [col]
                        dev.set_mode(m)
                        dev.save_mode()
                    except Exception:
                        pass
                    break
            # 2. Update Direct mode LEDs
            dev.set_mode(0)
            wasd_indices = [15, 8, 14, 20]
            for idx in wasd_indices:
                if idx < len(dev.colors):
                    dev.colors[idx] = col
            dev.show(fast=True, force=True)
            print(f"[+] MagKey 3.0 Cluster (WASD) set to RGB({r}, {g}, {b}) via OpenRGB")
            return True

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A)")
            return False
        try:
            mode_byte = 0x41 if mode == "static" else KEYBOARD_MODES.get(f"mag_{mode}", 0x41)
            dev.send_feature(make_9byte_report([0x08, 0x01, mode_byte, 0x05, 0x05, 0x01, 0x00]))
            dev.send_feature(make_9byte_report([0x08, 0x02, r, g, b, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            print(f"[+] MagKey 3.0 Cluster (WASD) set to RGB({r}, {g}, {b}) [Mode: {mode}]")
            return True
        finally:
            dev.close()

    def set_magkey_individual(self, w: Tuple[int,int,int], a: Tuple[int,int,int], s: Tuple[int,int,int], d: Tuple[int,int,int]):
        """Sets individual distinct colors on the MagKey buttons: W, A, S, and D."""
        return self.set_per_key_colors({
            "w": w,
            "a": a,
            "s": s,
            "d": d
        })

    # =========================================================================
    # KEYBOARD: PER-KEY & GLOBAL (Sunrex: 0x05AF:0x666A)
    # =========================================================================

    def set_keyboard_static(self, r: int, g: int, b: int, brightness: int = 5):
        """Sets the entire keyboard to a static color."""
        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            dev = self.orgb.devices['keyboard']
            from openrgb.utils import RGBColor
            col = RGBColor(r, g, b)
            # Direct mode
            dev.set_mode(0)
            dev.set_colors([col] * len(dev.leds), fast=True)
            # Also sync both STATIC and MAG_STATIC modes in firmware
            for m in dev.modes:
                if m.name.upper() in ('STATIC', 'MAG_STATIC'):
                    try:
                        m.colors = [col]
                        dev.set_mode(m)
                        dev.save_mode()
                    except Exception:
                        pass
            print(f"[+] Keyboard & MagKey set to RGB({r}, {g}, {b}) via OpenRGB")
            return True

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A)")
            return False
        try:
            dev.send_feature(make_9byte_report([0x08, 0x01, 0x00, 0x05, brightness, 0x01, 0x00]))
            dev.send_feature(make_9byte_report([0x08, 0x02, r, g, b, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            # Also set MagKey hardware static
            dev.send_feature(make_9byte_report([0x08, 0x01, 0x41, 0x05, brightness, 0x01, 0x00]))
            dev.send_feature(make_9byte_report([0x08, 0x02, r, g, b, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            print(f"[+] Keyboard set to RGB({r}, {g}, {b}) brightness={brightness}")
            return True
        finally:
            dev.close()

    def set_keyboard_zones(self, zones: List[Tuple[int, int, int]]):
        """Sets 4 global keyboard zones (Left, Mid-Left, Mid-Right, Numpad)."""
        if len(zones) != 4:
            raise ValueError("Expected exactly 4 RGB tuples for keyboard zones")

        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            dev = self.orgb.devices['keyboard']
            from openrgb.utils import RGBColor
            dev.set_mode(0)
            total = len(dev.leds)
            q = total // 4
            new_colors = []
            for i in range(total):
                z_idx = min(3, i // q)
                rgb = zones[z_idx]
                new_colors.append(RGBColor(rgb[0], rgb[1], rgb[2]))
            dev.set_colors(new_colors, fast=True)
            print(f"[+] Keyboard 4 zones set via OpenRGB: Z1={zones[0]}, Z2={zones[1]}, Z3={zones[2]}, Z4={zones[3]}")
            return True

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A)")
            return False
        try:
            dev.send_feature(make_9byte_report([0x08, 0x01, 0x00, 0x05, 0x05, 0x01, 0x00]))
            for idx, (r, g, b) in enumerate(zones, start=1):
                dev.send_feature(make_9byte_report([0x14, idx, r, g, b, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            print(f"[+] Keyboard 4 zones set via Direct HID: Z1={zones[0]}, Z2={zones[1]}, Z3={zones[2]}, Z4={zones[3]}")
            return True
        finally:
            dev.close()

    def set_keyboard_mode(self, mode_name: str, speed: int = 5, brightness: int = 5, direction: int = 1):
        """Sets any of the 20+ hardware animation modes."""
        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            if self.orgb.set_device_mode('keyboard', mode_name, speed, brightness):
                print(f"[+] Keyboard mode set to '{mode_name}' via OpenRGB")
                return True

        mode_id = KEYBOARD_MODES.get(mode_name.lower())
        if mode_id is None:
            raise ValueError(f"Unknown keyboard mode: {mode_name}. Valid modes: {list(KEYBOARD_MODES.keys())}")
        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A)")
            return False
        try:
            dev.send_feature(make_9byte_report([0x08, 0x01, mode_id, speed, brightness, direction, 0x01]))
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            print(f"[+] Keyboard effect mode set to '{mode_name}' (ID: {hex(mode_id)})")
            return True
        finally:
            dev.close()

    def set_per_key_colors(self, key_color_map: Dict[str, Tuple[int, int, int]], default_rgb: Tuple[int, int, int] = (0, 0, 0)):
        """
        Sets individual per-key RGB colors.
        Accepts a dictionary mapping key name (e.g., 'w', 'space', 'esc') to (R, G, B).
        """
        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            dev = self.orgb.devices['keyboard']
            from openrgb.utils import RGBColor
            dev.set_mode(0)
            colors = list(dev.colors)
            for k_name, rgb in key_color_map.items():
                idx = KEY_NAME_MAP.get(k_name.lower())
                if idx is not None and idx < len(colors):
                    colors[idx] = RGBColor(rgb[0], rgb[1], rgb[2])
            dev.set_colors(colors, fast=True)
            print(f"[+] Per-key RGB colors updated via OpenRGB ({len(key_color_map)} custom keys set).")
            return True

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A)")
            return False
        try:
            dev.send_feature(make_9byte_report([0x08, 0x01, 0x00, 0x05, 0x05, 0x01, 0x00]))
            matrix = [default_rgb] * 128
            for k_name, rgb in key_color_map.items():
                idx = KEY_NAME_MAP.get(k_name.lower())
                if idx is not None and idx < len(matrix):
                    matrix[idx] = rgb

            raw_data = bytearray()
            for r, g, b in matrix:
                raw_data.extend([r, g, b])

            chunk_size = 60
            for block_idx in range(0, len(raw_data), chunk_size):
                chunk = raw_data[block_idx : block_idx + chunk_size]
                pkt = bytearray([0x00, 0x41, (block_idx // chunk_size) + 1]) + chunk
                if len(pkt) < 65:
                    pkt.extend([0x00] * (65 - len(pkt)))
                dev.write(bytes(pkt[:65]))
                time.sleep(0.005)

            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            print(f"[+] Per-key RGB colors updated via Direct HID ({len(key_color_map)} custom keys set).")
            return True
        finally:
            dev.close()

    # =========================================================================
    # GLOBAL SYNCHRONIZATION
    # =========================================================================

    def set_all(self, r: int, g: int, b: int, brightness: int = 5):
        """Sets ALL lighting on the laptop (Keyboard, 7 Lightbar Zones, Cover Logo 3 Zones, Base Logo) to one color."""
        self.set_keyboard_static(r, g, b, brightness)
        self.set_lightbar_uniform(r, g, b)
        self.set_cover_logo_uniform(r, g, b)
        self.set_base_logo(r, g, b)
        print(f"[+] All laptop lighting zones synchronized to RGB({r}, {g}, {b})!")

def interactive_cli():
    print("=" * 68)
    print("  Acer Predator Helios 16 (PH16-72) Complete Lighting Suite  ")
    print("=" * 68)
    pl = PredatorLighting()

    while True:
        print("\nSelect light to configure:")
        print("  1) Rear Lightbar - 7 Individual Zones (Far Left to Far Right)")
        print("  2) Rear Lightbar - Uniform Color (All 7 Zones)")
        print("  3) Rear Lightbar - Dynamic Effect Mode")
        print("  4) Cover Logo (Rear Acer Predator Logo) - 3 Individual Zones")
        print("  5) Cover Logo - Uniform Color")
        print("  6) Cover Logo - Dynamic Effect Mode")
        print("  7) Base Logo - 1 Color")
        print("  8) MagKey 3.0 (WASD) - All 4 Keys Together")
        print("  9) MagKey 3.0 (WASD) - Individual W, A, S, D Colors")
        print(" 10) Keyboard - Entire Static Color")
        print(" 11) Keyboard - 4 Global Zones")
        print(" 12) Keyboard - Individual Key (Per-Key RGB)")
        print(" 13) Keyboard - Animation Effect Mode")
        print(" 14) Synchronize ALL Lights (Keyboard, 7 Lightbar Zones, Both Logos)")
        print("  q) Exit")
        try:
            choice = input("Choice [1-14, q]: ").strip().lower()
        except (KeyboardInterrupt, EOFError):
            print("\nExiting.")
            break

        if choice in ("q", "exit"):
            break
        elif choice == "1":
            print("Configure 7 Rear Lightbar Zones (Left -> Right):")
            zones = []
            for i in range(1, 8):
                c = input(f"  Zone {i} [#RRGGBB]: ").strip() or "#00AEC7"
                zones.append(parse_color(c))
            pl.set_lightbar_7zones(zones)
        elif choice == "2":
            c = input("Enter Rear Lightbar Color [#RRGGBB] [Default: #00AEC7]: ").strip() or "#00AEC7"
            r, g, b = parse_color(c)
            pl.set_lightbar_uniform(r, g, b)
        elif choice == "3":
            print("Lightbar modes:", ", ".join(DARFON_MODES.keys()))
            m = input("Mode: ").strip().lower()
            if m in DARFON_MODES:
                pl.set_lightbar_mode(m)
        elif choice == "4":
            print("Configure Cover Logo 3 Zones:")
            z1 = parse_color(input("  Zone 1 (Left Horn) [#RRGGBB]: ").strip() or "#00AEC7")
            z2 = parse_color(input("  Zone 2 (Center Crown) [#RRGGBB]: ").strip() or "#00AEC7")
            z3 = parse_color(input("  Zone 3 (Right Horn) [#RRGGBB]: ").strip() or "#00AEC7")
            pl.set_cover_logo_3zones([z1, z2, z3])
        elif choice == "5":
            c = input("Enter Cover Logo Color [#RRGGBB]: ").strip() or "#00AEC7"
            r, g, b = parse_color(c)
            pl.set_cover_logo_uniform(r, g, b)
        elif choice == "6":
            print("Logo modes:", ", ".join(DARFON_MODES.keys()))
            m = input("Mode: ").strip().lower()
            if m in DARFON_MODES:
                pl.set_cover_logo_mode(m)
        elif choice == "7":
            c = input("Enter Base Logo Color [#RRGGBB]: ").strip() or "#00AEC7"
            r, g, b = parse_color(c)
            pl.set_base_logo(r, g, b)
        elif choice == "8":
            c = input("Enter MagKey (WASD) Color [#RRGGBB] [Default: #FF0000]: ").strip() or "#FF0000"
            r, g, b = parse_color(c)
            pl.set_magkey_cluster(r, g, b)
        elif choice == "9":
            print("Configure MagKey 3.0 Keys Individually:")
            w = parse_color(input("  W Key Color [#RRGGBB]: ").strip() or "#FF0000")
            a = parse_color(input("  A Key Color [#RRGGBB]: ").strip() or "#00FF00")
            s = parse_color(input("  S Key Color [#RRGGBB]: ").strip() or "#0000FF")
            d = parse_color(input("  D Key Color [#RRGGBB]: ").strip() or "#FFFF00")
            pl.set_magkey_individual(w, a, s, d)
        elif choice == "10":
            c = input("Enter Keyboard Color [#RRGGBB]: ").strip() or "#00AEC7"
            b = int(input("Brightness (0-9) [Default: 5]: ").strip() or "5")
            r, g, b_val = parse_color(c)
            pl.set_keyboard_static(r, g, b_val, b)
        elif choice == "11":
            print("Configure 4 Keyboard Zones:")
            z1 = parse_color(input("  Zone 1 (Far Left): ").strip() or "#00AEC7")
            z2 = parse_color(input("  Zone 2 (Mid-Left): ").strip() or "#00AEC7")
            z3 = parse_color(input("  Zone 3 (Mid-Right): ").strip() or "#00AEC7")
            z4 = parse_color(input("  Zone 4 (Numpad): ").strip() or "#00AEC7")
            pl.set_keyboard_zones([z1, z2, z3, z4])
        elif choice == "12":
            k_name = input("Enter key name (e.g. esc, space, enter, w, a): ").strip().lower()
            c = input("Enter Color [#RRGGBB]: ").strip() or "#FF0000"
            if k_name in KEY_NAME_MAP:
                pl.set_per_key_colors({k_name: parse_color(c)})
            else:
                print(f"[!] Unknown key name '{k_name}'.")
        elif choice == "13":
            print("\nAvailable keyboard modes:\n  " + ", ".join(KEYBOARD_MODES.keys()))
            m = input("Enter mode: ").strip().lower()
            if m in KEYBOARD_MODES:
                pl.set_keyboard_mode(m)
        elif choice == "14":
            c = input("Enter Unified Sync Color [#RRGGBB]: ").strip() or "#00AEC7"
            r, g, b = parse_color(c)
            pl.set_all(r, g, b)

def main():
    parser = argparse.ArgumentParser(description="Acer Predator Helios 16 (PH16-72) Full Lighting Suite")
    parser.add_argument("--all", help="Sync all zones (Keyboard, 7 Lightbar zones, Logos) to one color")
    parser.add_argument("--lightbar", help="Set uniform color for all 7 rear lightbar zones")
    parser.add_argument("--lightbar-7zones", nargs=7, help="Set 7 lightbar zones: Z1 Z2 Z3 Z4 Z5 Z6 Z7")
    parser.add_argument("--lightbar-mode", help="Set rear lightbar mode (breathing, wave, zoom, neon)")
    parser.add_argument("--cover-logo", help="Set uniform color for rear cover logo")
    parser.add_argument("--cover-logo-3zones", nargs=3, help="Set 3 cover logo zones: Left Center Right")
    parser.add_argument("--cover-logo-mode", help="Set cover logo mode")
    parser.add_argument("--base-logo", help="Set base logo color (#RRGGBB)")
    parser.add_argument("--magkey", help="Set all MagKey WASD keys to one color")
    parser.add_argument("--magkey-wasd", nargs=4, help="Set individual MagKey buttons: W A S D")
    parser.add_argument("--keyboard", help="Set entire keyboard to static color")
    parser.add_argument("--kb-zones", nargs=4, help="Set 4 keyboard zones: Z1 Z2 Z3 Z4")
    parser.add_argument("--kb-mode", help="Set keyboard animation mode")
    parser.add_argument("--key", nargs=2, metavar=("KEY", "COLOR"), help="Set individual key color (e.g. --key esc '#FF0000')")
    parser.add_argument("--brightness", type=int, default=5, help="Brightness 0-9 (default: 5)")
    parser.add_argument("--speed", type=int, default=5, help="Speed 1-9 (default: 5)")
    parser.add_argument("--interactive", "-i", action="store_true", help="Launch interactive menu")

    args = parser.parse_args()

    if args.interactive or len(sys.argv) == 1:
        interactive_cli()
        return

    pl = PredatorLighting()

    if args.all:
        r, g, b = parse_color(args.all)
        pl.set_all(r, g, b, args.brightness)

    if args.lightbar:
        r, g, b = parse_color(args.lightbar)
        pl.set_lightbar_uniform(r, g, b)

    if args.lightbar_7zones:
        zones = [parse_color(z) for z in args.lightbar_7zones]
        pl.set_lightbar_7zones(zones)

    if args.lightbar_mode:
        pl.set_lightbar_mode(args.lightbar_mode, speed=args.speed, brightness=args.brightness)

    if args.cover_logo:
        r, g, b = parse_color(args.cover_logo)
        pl.set_cover_logo_uniform(r, g, b)

    if args.cover_logo_3zones:
        zones = [parse_color(z) for z in args.cover_logo_3zones]
        pl.set_cover_logo_3zones(zones)

    if args.cover_logo_mode:
        pl.set_cover_logo_mode(args.cover_logo_mode, speed=args.speed, brightness=args.brightness)

    if args.base_logo:
        r, g, b = parse_color(args.base_logo)
        pl.set_base_logo(r, g, b)

    if args.magkey:
        r, g, b = parse_color(args.magkey)
        pl.set_magkey_cluster(r, g, b)

    if args.magkey_wasd:
        w = parse_color(args.magkey_wasd[0])
        a = parse_color(args.magkey_wasd[1])
        s = parse_color(args.magkey_wasd[2])
        d = parse_color(args.magkey_wasd[3])
        pl.set_magkey_individual(w, a, s, d)

    if args.keyboard:
        r, g, b = parse_color(args.keyboard)
        pl.set_keyboard_static(r, g, b, args.brightness)

    if args.kb_zones:
        zones = [parse_color(z) for z in args.kb_zones]
        pl.set_keyboard_zones(zones)

    if args.kb_mode:
        pl.set_keyboard_mode(args.kb_mode, speed=args.speed, brightness=args.brightness)

    if args.key:
        k_name, c = args.key
        pl.set_per_key_colors({k_name: parse_color(c)})

if __name__ == "__main__":
    main()
