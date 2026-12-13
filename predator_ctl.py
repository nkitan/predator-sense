#!/usr/bin/env python3
"""
Acer Predator Helios 16 (PH16-72) Comprehensive Lighting Controller & CLI
Full hardware support for:
  - Rear Lightbar: 7 distinct physical zones (Far Left to Far Right)
  - Cover Logo (Rear Acer Predator Logo): 3 distinct physical zones
  - Base Logo: 1 dedicated color zone
  - MagKey 3.0 Cluster: Dedicated WASD buttons (collective or individual W, A, S, D)
  - Keyboard: Per-key RGB (individually addressable LED matrix), 4-zone RGB, and hardware effect modes
  - Unified Sync: Synchronize all zones across the entire laptop
Works cross-platform on Linux and Windows.
"""

import os
import sys
import argparse
import ctypes
import ctypes.util
import time
import json
import tempfile
from pathlib import Path
from typing import List, Tuple, Dict, Optional, Union

# Hardware USB Identifiers
KEYBOARD_VID = 0x05AF
KEYBOARD_PID = 0x666A
KEYBOARD_USAGE_PAGE = 0xFF02
KEYBOARD_INTERFACE = 3

DARFON_VID = 0x0D62
DARFON_PID = 0xBA51
DARFON_USAGE_PAGE = 0xFF01
DARFON_INTERFACE = 0

# Keyboard Hardware Mode IDs (Reversed directly from SunrexUSBKeyboard.dll jump table)
KEYBOARD_MODES = {
    "off": 0x00,
    "static": 0x01,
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
SunrexKeyboardModes = KEYBOARD_MODES

# Darfon Dynamic Animation Modes (Cover Logo)
DARFON_MODES = {
    "static": 0x00,
    "breathing": 0x01,
    "wave": 0x02,
    "zoom": 0x03,
    "neon": 0x04,
}

# EC Chassis Lighting (Rear Lightbar & Base Logo via predator_lighting kernel module)
SYSFS_PLATFORM = Path("/sys/devices/platform/predator-lighting")
SYSFS_LIGHTBAR = SYSFS_PLATFORM / "lightbar"
SYSFS_LIGHTBAR_MODE = SYSFS_PLATFORM / "lightbar_mode"
SYSFS_BASE_LOGO = SYSFS_PLATFORM / "base_logo"

EC_LIGHTBAR_MODES = {
    "static": 0,
    "breathing": 1,
    "wave": 2,
    "zoom": 3,
    "neon": 4,
}

# Hardware Matrix Index Table for Sunrex Keyboard (PID 0x666A, 128 positions)
# Extracted from SunrexUSBKeyboard.dll @ 0x18000F8F0
MATRIX_INDICES_666A = [
    5, 4, 3, 2, 1, 0, 11, -1, -1, -1, 7, 6, 17, 92, -1, 8,
    13, 12, 23, 16, 9, 14, 19, 18, 41, 22, 15, 20, 25, 24, -1, 28,
    21, 26, 31, 30, -1, 34, 27, 32, 37, 36, -1, 40, 33, 38, 43, 42,
    -1, 46, 39, 44, 49, 48, -1, 52, 45, 50, 55, 54, 59, 58, 51, 56,
    61, 60, -1, 64, 57, 62, 67, 66, 65, 70, 63, 68, 73, 72, 83, -1,
    69, 74, 91, 78, 89, 88, 93, -1, -1, 84, 94, -1, -1, -1, -1, 90,
    95, -1, -1, 98, 100, 99, 101, 108, 96, 102, 97, 114, 107, 106, 105, 104,
    103, -1, 113, 112, 111, 110, 109, -1, 119, -1, 117, 116, 115, -1, -1, -1
]

# Mapping friendly key names to internal LED index (0..121)
KEY_NAME_MAP = {
    "lctrl": 0, "ctrl": 0, "left control": 0,
    "lshift": 1, "shift": 1, "left shift": 1,
    "caps": 2, "capslock": 2, "caps lock": 2,
    "tab": 3,
    "tilde": 4, "`": 4, "~": 4,
    "esc": 5, "escape": 5,
    "fn": 6, "lfn": 6, "left fn": 6,
    "1": 7,
    "f1": 8,
    "win": 9, "lwin": 9, "windows": 9, "left windows": 9,
    "q": 11,
    "2": 12,
    "f2": 13,
    "lalt": 14, "alt": 14, "left alt": 14,
    "z": 15,
    "a": 16,
    "w": 17,
    "3": 18,
    "f3": 19,
    "space": 20,
    "x": 21,
    "s": 22,
    "e": 23,
    "4": 24,
    "f4": 25,
    "c": 26,
    "d": 27,
    "r": 28,
    "5": 29,
    "f5": 30,
    "v": 31,
    "f": 32,
    "t": 33,
    "6": 34,
    "f6": 35,
    "b": 36,
    "g": 37,
    "y": 38,
    "7": 39,
    "f7": 40,
    "n": 41,
    "h": 42,
    "u": 43,
    "8": 44,
    "f8": 45,
    "m": 46,
    "j": 47,
    "i": 48,
    "9": 49,
    "f9": 50,
    "ralt": 51, "right alt": 51,
    "comma": 52, ",": 52,
    "k": 53,
    "o": 54,
    "0": 55,
    "f10": 56,
    "dot": 58, ".": 58,
    "l": 59,
    "p": 60,
    "minus": 61, "-": 61,
    "f11": 62,
    "slash": 64, "/": 64,
    "semicolon": 65, ";": 65,
    "lbracket": 66, "[": 66,
    "equal": 67, "=": 67,
    "f12": 68,
    "rctrl": 69, "right control": 69,
    "quote": 70, "'": 70,
    "rbracket": 71, "]": 71,
    "backspace": 72,
    "prtsc": 73, "printscreen": 73,
    "left": 74, "left arrow": 74,
    "rshift": 75, "right shift": 75,
    "enter": 76, "return": 76,
    "insert": 78, "ins": 78,
    "up": 79, "up arrow": 79,
    "del": 80, "delete": 80,
    "down": 81, "down arrow": 81,
    "pause": 82, "break": 82,
    "home": 83,
    "num7": 84,
    "num1": 85,
    "num4": 86,
    "right": 87, "right arrow": 87,
    "mute": 88,
    "voldown": 89,
    "volup": 90,
    "predatorsense": 91, "ps": 91,
    "power": 92,
    "num0": 93,
    "num2": 94,
    "num5": 95,
    "num8": 96,
    "numlock": 97,
    "pgup": 98, "page up": 98,
    "num_dot": 99,
    "num3": 100,
    "num6": 101,
    "num9": 102,
    "num_slash": 103,
    "pgdn": 104, "page down": 104,
    "num_enter": 105,
    "num_plus": 106,
    "num_minus": 107,
    "num_star": 108,
    "menu": 109,
    "backslash": 110, "\\": 110,
}
# Inverted lookup: Key ID -> Matrix Slot index (0..127) in Sunrex 504-byte streaming buffer
KEY_TO_SLOT_666A = {key_id: slot for slot, key_id in enumerate(MATRIX_INDICES_666A) if key_id >= 0}

# 4 Keyboard Zones assignment: mapping key index to zone (0=Far-Left, 1=Mid-Left, 2=Mid-Right, 3=Numpad)
KEY_ZONE_ASSIGNMENT = {
    # Zone 1: Far Left
    5: 0, 4: 0, 3: 0, 2: 0, 1: 0, 0: 0, 7: 0, 12: 0, 11: 0, 17: 0, 16: 0, 22: 0, 15: 0, 21: 0, 9: 0, 14: 0,
    # Zone 2: Mid-Left
    8: 1, 13: 1, 19: 1, 25: 1, 18: 1, 24: 1, 29: 1, 23: 1, 28: 1, 33: 1, 27: 1, 32: 1, 37: 1, 26: 1, 31: 1, 36: 1, 20: 1, 6: 1,
    # Zone 3: Mid-Right
    30: 2, 35: 2, 40: 2, 45: 2, 34: 2, 39: 2, 44: 2, 49: 2, 55: 2, 61: 2, 67: 2, 72: 2, 38: 2, 43: 2, 48: 2, 54: 2, 60: 2, 66: 2, 71: 2, 110: 2, 42: 2, 47: 2, 53: 2, 59: 2, 65: 2, 70: 2, 76: 2, 41: 2, 46: 2, 52: 2, 58: 2, 64: 2, 75: 2, 51: 2, 69: 2,
    # Zone 4: Numpad / Navigation
    50: 3, 56: 3, 62: 3, 68: 3, 73: 3, 82: 3, 80: 3, 78: 3, 83: 3, 98: 3, 104: 3, 91: 3, 92: 3, 88: 3, 89: 3, 90: 3,
    74: 3, 79: 3, 81: 3, 87: 3, 97: 3, 103: 3, 108: 3, 107: 3, 84: 3, 96: 3, 102: 3, 106: 3, 86: 3, 95: 3, 101: 3,
    85: 3, 94: 3, 100: 3, 105: 3, 93: 3, 99: 3, 109: 3,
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

def calc_checksum(payload_7bytes: List[int]) -> int:
    """One's complement bitwise NOT checksum (~sum(payload)) & 0xFF as expected by Sunrex and Darfon MCU firmware."""
    return (~sum(payload_7bytes)) & 0xFF

def make_9byte_report(payload_7bytes: List[int]) -> bytes:
    """Creates a standard 9-byte HID report: [Report ID 0x00, Byte1..7, One's-Complement Checksum]."""
    if len(payload_7bytes) != 7:
        raise ValueError("Expected exactly 7 payload bytes")
    cs = calc_checksum(payload_7bytes)
    return bytes([0x00] + payload_7bytes + [cs])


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
                name_lower = ''.join(c for c in d.name.lower() if c.isalnum())
                if 'rearlightbar' in name_lower or 'infinity' in name_lower:
                    self.devices['lightbar'] = d
                elif 'eclogoled' in name_lower or 'baselogo' in name_lower:
                    self.devices['base_logo'] = d
                elif 'usblogo' in name_lower or ('logo' in name_lower and 'ec' not in name_lower):
                    self.devices['cover_logo'] = d
                elif 'keyboard' in name_lower:
                    self.devices['keyboard'] = d
        except Exception:
            self.connected = False

    def is_available(self) -> bool:
        return self.connected and len(self.devices) > 0

    @staticmethod
    def apply_brightness(mode, brightness):
        if mode.brightness is not None:
            low, high = mode.brightness_min, mode.brightness_max
            if low is not None and high is not None:
                mode.brightness = round(low + (high - low) * brightness / 10)

    def set_device_static(self, dev_key, r, g, b, brightness=9):
        from openrgb.utils import RGBColor
        dev = self.devices.get(dev_key)
        if dev is None:
            return False
        for mode in dev.modes:
            if mode.name.upper() == 'STATIC':
                self.apply_brightness(mode, brightness)
                mode.colors = [RGBColor(r, g, b)]
                dev.set_mode(mode)
                try:
                    dev.save_mode()
                except (NotImplementedError, AttributeError):
                    pass
                return True
        return self.set_device_leds(dev_key, [(r, g, b)] * len(dev.leds), brightness)

    def set_device_leds(self, dev_key: str, colors: List[Tuple[int, int, int]], brightness=9) -> bool:
        from openrgb.utils import RGBColor
        dev = self.devices.get(dev_key)
        if not dev:
            return False
        dev.set_mode(0)
        rgb_colors = [RGBColor(*(round(v * brightness / 10) for v in c)) for c in colors]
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
                self.apply_brightness(m, brightness)
                dev.set_mode(m)
                try:
                    dev.save_mode()
                except Exception:
                    pass
                return True
        return False


# =========================================================================
# DIRECT HID BACKEND (Cross-Platform with hidapi & ctypes)
# =========================================================================

class hid_device_info(ctypes.Structure):
    pass

hid_device_info._fields_ = [
    ('path', ctypes.c_char_p),
    ('vendor_id', ctypes.c_ushort),
    ('product_id', ctypes.c_ushort),
    ('serial_number', ctypes.c_wchar_p),
    ('release_number', ctypes.c_ushort),
    ('manufacturer_string', ctypes.c_wchar_p),
    ('product_string', ctypes.c_wchar_p),
    ('usage_page', ctypes.c_ushort),
    ('usage', ctypes.c_ushort),
    ('interface_number', ctypes.c_int),
    ('next', ctypes.POINTER(hid_device_info)),
]

class HIDBackend:
    def __init__(self):
        self._mode = None
        self._hid = None
        self._cdll = None

        # 1. On Linux, strictly prioritize hidraw to prevent kernel driver detaching and hardware resets
        if sys.platform.startswith("linux"):
            # A. Try Python 'hidraw' module (provided by PyPI hidapi package on Linux)
            try:
                import hidraw
                self._hid = hidraw
                self._mode = "pip_hidraw"
                return
            except ImportError:
                pass

            # B. Try system libhidapi-hidraw shared library via ctypes
            for lib_name in ('libhidapi-hidraw.so.0', 'libhidapi-hidraw.so'):
                try:
                    self._load_ctypes_hidapi(lib_name)
                    self._mode = "ctypes_posix"
                    return
                except Exception:
                    pass

        # 2. On Windows, try python 'hid' or local/system hidapi DLL
        if sys.platform.startswith("win"):
            try:
                import hid
                self._hid = hid
                self._mode = "pip_hid"
                return
            except ImportError:
                pass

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

        # 3. Fallback for non-Linux or systems without hidraw: try pip 'hid'
        try:
            import hid
            self._hid = hid
            self._mode = "pip_hid"
            if sys.platform.startswith("linux"):
                print("[!] Warning: Using libusb backend (pip hid). Kernel driver rebind may reset lighting.")
            return
        except ImportError:
            pass

        # 4. Fallback for ctypes libusb on Linux if nothing else matched
        if sys.platform.startswith("linux"):
            for lib_name in ('libhidapi-libusb.so.0', 'libhidapi-libusb.so'):
                try:
                    self._load_ctypes_hidapi(lib_name)
                    self._mode = "ctypes_posix"
                    print("[!] Warning: Using libusb backend (ctypes). Kernel driver rebind may reset lighting.")
                    return
                except Exception:
                    pass

        raise RuntimeError(
            "Could not find an operational HID backend.\n"
            "Please install the cross-platform HID library: pip install hidapi (or run via: uv run predator-lights)"
        )

    def _load_ctypes_hidapi(self, path: str):
        self._cdll = ctypes.CDLL(path)
        self._cdll.hid_init.restype = ctypes.c_int
        self._cdll.hid_open.restype = ctypes.c_void_p
        self._cdll.hid_open.argtypes = [ctypes.c_ushort, ctypes.c_ushort, ctypes.c_void_p]
        self._cdll.hid_open_path.restype = ctypes.c_void_p
        self._cdll.hid_open_path.argtypes = [ctypes.c_char_p]
        self._cdll.hid_send_feature_report.restype = ctypes.c_int
        self._cdll.hid_send_feature_report.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t]
        self._cdll.hid_write.restype = ctypes.c_int
        self._cdll.hid_write.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t]
        self._cdll.hid_close.argtypes = [ctypes.c_void_p]
        self._cdll.hid_enumerate.restype = ctypes.POINTER(hid_device_info)
        self._cdll.hid_enumerate.argtypes = [ctypes.c_ushort, ctypes.c_ushort]
        self._cdll.hid_free_enumeration.argtypes = [ctypes.POINTER(hid_device_info)]
        self._cdll.hid_exit.restype = ctypes.c_int
        self._cdll.hid_init()

    def open_device(self, vid: int, pid: int, interface_num: Optional[int] = None, usage_page: Optional[int] = None):
        """Opens a specific HID interface matching VID/PID and optionally interface number or usage page."""
        if self._mode in ("pip_hidraw", "pip_hid"):
            matched_paths = []
            fallback_paths = []
            for d in self._hid.enumerate(vid, pid):
                iface = d.get('interface_number')
                up = d.get('usage_page', 0)
                p = d.get('path')
                if not p:
                    continue
                if interface_num is not None and iface == interface_num:
                    matched_paths.append(p)
                elif usage_page is not None and up == usage_page:
                    matched_paths.append(p)
                elif interface_num is None and usage_page is None:
                    matched_paths.append(p)
                else:
                    fallback_paths.append(p)

            candidates = matched_paths if matched_paths else (fallback_paths if interface_num is None else [])
            for path in candidates:
                try:
                    dev = self._hid.device()
                    p_arg = path.encode('utf-8') if isinstance(path, str) else path
                    dev.open_path(p_arg)
                    return PipHIDHandle(dev)
                except Exception:
                    continue

            return None

        elif self._mode in ("ctypes_posix", "ctypes_win"):
            cur = self._cdll.hid_enumerate(vid, pid)
            start_cur = cur
            matched_paths = []
            fallback_paths = []
            while cur:
                d = cur.contents
                iface = d.interface_number
                up = d.usage_page
                p = bytes(d.path) if d.path else None
                if p:
                    if interface_num is not None and iface == interface_num:
                        matched_paths.append(p)
                    elif usage_page is not None and up == usage_page:
                        matched_paths.append(p)
                    elif interface_num is None and usage_page is None:
                        matched_paths.append(p)
                    else:
                        fallback_paths.append(p)
                cur = d.next

            if start_cur:
                self._cdll.hid_free_enumeration(start_cur)

            candidates = matched_paths if matched_paths else (fallback_paths if interface_num is None else [])
            for path in candidates:
                handle = self._cdll.hid_open_path(path)
                if handle:
                    return CtypesHIDHandle(self._cdll, handle)

            return None

        return None


def checked_write(result, expected):
    if result != expected:
        raise OSError(f"HID write failed: expected {expected} bytes, wrote {result}")
    return result


class PipHIDHandle:
    def __init__(self, dev):
        self.dev = dev

    def send_feature(self, data: bytes) -> int:
        return checked_write(self.dev.send_feature_report(data), len(data))

    def write(self, data: bytes) -> int:
        return checked_write(self.dev.write(data), len(data))

    def close(self):
        try:
            self.dev.close()
        except Exception:
            pass


class CtypesHIDHandle:
    def __init__(self, cdll, handle):
        self.cdll = cdll
        self.handle = handle

    def send_feature(self, data: bytes) -> int:
        buf = (ctypes.c_char * len(data))(*data)
        return checked_write(self.cdll.hid_send_feature_report(self.handle, buf, len(data)), len(data))

    def write(self, data: bytes) -> int:
        buf = (ctypes.c_char * len(data))(*data)
        return checked_write(self.cdll.hid_write(self.handle, buf, len(data)), len(data))

    def close(self):
        if self.handle:
            try:
                self.cdll.hid_close(self.handle)
            except Exception:
                pass
            self.handle = None


def _kb_b_inv(ui_level: int) -> int:
    """Convert UI brightness 0-10 to keyboard hardware b_inv value.
    In Sunrex firmware (0x05AF:0x666A):
      ui=10 -> b_inv=0 (brightest / max hardware brightness)
      ui=9  -> b_inv=1
      ...
      ui=0  -> b_inv=10 (dimmest / off)
    """
    return max(0, min(10, 10 - ui_level))


# =========================================================================
# MAIN PREDATOR LIGHTING CONTROLLER
# =========================================================================

class PredatorLighting:
    def __init__(self, brightness=None, state_path=None):
        config = Path(os.environ.get('XDG_CONFIG_HOME', Path.home() / '.config'))
        if sys.platform.startswith('win'):
            config = Path(os.environ.get('APPDATA', config))
        self.state_path = Path(state_path) if state_path else config / 'predator-lights' / 'settings.json'
        self.brightness = 10
        self.keyboard_brightness = None
        self.lightbar_brightness = None
        self.cover_logo_brightness = None
        self.base_logo_brightness = None
        # Last set colors — used by apply_brightness & TUI initialization
        self._kb_r: int = 0
        self._kb_g: int = 174
        self._kb_b: int = 199
        self._kb_zones: Optional[List[Tuple[int, int, int]]] = None
        self._mag_r: int = 0
        self._mag_g: int = 174
        self._mag_b: int = 199
        self._cover_logo_zones: List[Tuple[int, int, int]] = [(0, 174, 199)] * 3
        self._lightbar_zones: List[Tuple[int, int, int]] = [(0, 174, 199)] * 7
        self._base_logo_rgb: Tuple[int, int, int] = (0, 174, 199)
        self._load_state()
        if brightness is not None:
            self._brightness(brightness)
        self.orgb = OpenRGBBackend()
        self.backend = HIDBackend()
        if self.orgb.is_available():
            print('[*] Active Backend: OpenRGB Server (127.0.0.1:6742)')
        else:
            print(f'[*] Active Backend: Direct HID ({self.backend._mode})')

    @staticmethod
    def _valid_rgb(val) -> Optional[Tuple[int, int, int]]:
        if isinstance(val, (list, tuple)) and len(val) == 3 and all(isinstance(x, int) and 0 <= x <= 255 for x in val):
            return (val[0], val[1], val[2])
        return None

    def _load_state(self):
        try:
            saved = json.loads(self.state_path.read_text())
            if isinstance(saved, dict):
                value = saved.get('brightness')
                if type(value) is int and 0 <= value <= 10:
                    self.brightness = value
                for dev in ('keyboard', 'lightbar', 'cover_logo', 'base_logo'):
                    val = saved.get(f'{dev}_brightness')
                    if type(val) is int and 0 <= val <= 10:
                        setattr(self, f'{dev}_brightness', val)
                kb_rgb = self._valid_rgb(saved.get('kb_rgb'))
                if kb_rgb:
                    self._kb_r, self._kb_g, self._kb_b = kb_rgb
                kb_zones = saved.get('kb_zones')
                if isinstance(kb_zones, list) and len(kb_zones) == 4:
                    parsed = [self._valid_rgb(c) for c in kb_zones]
                    if all(parsed):
                        self._kb_zones = parsed  # type: ignore
                mag_rgb = self._valid_rgb(saved.get('mag_rgb'))
                if mag_rgb:
                    self._mag_r, self._mag_g, self._mag_b = mag_rgb
                cv_zones = saved.get('cover_logo_zones')
                if isinstance(cv_zones, list) and len(cv_zones) == 3:
                    parsed = [self._valid_rgb(c) for c in cv_zones]
                    if all(parsed):
                        self._cover_logo_zones = parsed  # type: ignore
                lb_zones = saved.get('lightbar_zones')
                if isinstance(lb_zones, list) and len(lb_zones) == 7:
                    parsed = [self._valid_rgb(c) for c in lb_zones]
                    if all(parsed):
                        self._lightbar_zones = parsed  # type: ignore
                base_rgb = self._valid_rgb(saved.get('base_logo_rgb'))
                if base_rgb:
                    self._base_logo_rgb = base_rgb
        except FileNotFoundError:
            pass
        except (ValueError, KeyError, TypeError):
            print('[!] Invalid saved brightness; using 10.')

    def _save_state(self):
        self.state_path.parent.mkdir(parents=True, exist_ok=True)
        data = {
            'brightness': self.brightness,
            'keyboard_brightness': self.keyboard_brightness if self.keyboard_brightness is not None else self.brightness,
            'lightbar_brightness': self.lightbar_brightness if self.lightbar_brightness is not None else self.brightness,
            'cover_logo_brightness': self.cover_logo_brightness if self.cover_logo_brightness is not None else self.brightness,
            'base_logo_brightness': self.base_logo_brightness if self.base_logo_brightness is not None else self.brightness,
            'kb_rgb': [self._kb_r, self._kb_g, self._kb_b],
            'kb_zones': [list(c) for c in self._kb_zones] if self._kb_zones else None,
            'mag_rgb': [self._mag_r, self._mag_g, self._mag_b],
            'cover_logo_zones': [list(c) for c in self._cover_logo_zones],
            'lightbar_zones': [list(c) for c in self._lightbar_zones],
            'base_logo_rgb': list(self._base_logo_rgb),
        }
        with tempfile.NamedTemporaryFile(mode='w', dir=self.state_path.parent, delete=False) as f:
            json.dump(data, f)
        try:
            os.replace(f.name, self.state_path)
        finally:
            Path(f.name).unlink(missing_ok=True)

    def get_current_colors(self) -> Dict[str, object]:
        """Returns current known RGB tuples for all lighting zones (reading sysfs when non-zero)."""
        lb = list(self._lightbar_zones)
        if SYSFS_LIGHTBAR.exists():
            try:
                parts = SYSFS_LIGHTBAR.read_text().strip().split()
                if len(parts) >= 8 and any(p != '000000' for p in parts[1:8]):
                    lb = [parse_color(p) for p in parts[1:8]]
            except Exception:
                pass
        base = self._base_logo_rgb
        if SYSFS_BASE_LOGO.exists():
            try:
                parts = SYSFS_BASE_LOGO.read_text().strip().split()
                if len(parts) >= 2 and parts[1] != '000000':
                    base = parse_color(parts[1])
            except Exception:
                pass
        kb_zones = list(self._kb_zones) if self._kb_zones else [(self._kb_r, self._kb_g, self._kb_b)] * 4
        return {
            'keyboard_zones': kb_zones,
            'keyboard_rgb': (self._kb_r, self._kb_g, self._kb_b),
            'magkey_rgb': (self._mag_r, self._mag_g, self._mag_b),
            'lightbar_zones': lb,
            'cover_logo_zones': list(self._cover_logo_zones),
            'base_logo_rgb': base,
        }

    def get_hardware_status(self) -> Dict[str, object]:
        """Returns diagnostic availability for all lighting hardware interfaces."""
        ec_loaded = SYSFS_PLATFORM.exists()
        ec_writable = ec_loaded and os.access(SYSFS_LIGHTBAR, os.W_OK) and os.access(SYSFS_BASE_LOGO, os.W_OK)
        return {
            'backend': f"OpenRGB ({self.orgb.host}:{self.orgb.port})" if self.orgb.is_available() else f"Direct HID ({self.backend._mode})",
            'ec_loaded': ec_loaded,
            'ec_writable': ec_writable,
            'openrgb_available': self.orgb.is_available(),
        }

    def _brightness(self, value=None):
        if value is not None:
            if type(value) is not int or not 0 <= value <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.brightness = value
            self.keyboard_brightness = value
            self.lightbar_brightness = value
            self.cover_logo_brightness = value
            self.base_logo_brightness = value
            self._save_state()
        return self.brightness

    def apply_brightness(self, value: int):
        """Sets master brightness (0-10) and actively applies it across all physical hardware."""
        self._brightness(value)
        # 1. Rear Lightbar (EC sysfs — accepts 0-10 directly)
        if SYSFS_LIGHTBAR.exists():
            try:
                cur = SYSFS_LIGHTBAR.read_text().strip().split()
                if len(cur) >= 8 and any(c != "000000" for c in cur[1:8]):
                    colors = cur[1:8]
                else:
                    colors = [f"{r:02x}{g:02x}{b:02x}" for r, g, b in self._lightbar_zones]
                SYSFS_LIGHTBAR.write_text(f"{value} " + " ".join(colors) + "\n")
            except Exception:
                pass
        # 2. Base Logo (EC sysfs — accepts 0-10 directly)
        if SYSFS_BASE_LOGO.exists():
            try:
                cur = SYSFS_BASE_LOGO.read_text().strip().split()
                if len(cur) >= 2 and cur[1] != "000000":
                    color = cur[1]
                else:
                    r, g, b = self._base_logo_rgb
                    color = f"{r:02x}{g:02x}{b:02x}"
                SYSFS_BASE_LOGO.write_text(f"{value} {color}\n")
            except Exception:
                pass
        # 3. MagKey WASD Cluster
        try:
            self.set_magkey_cluster(self._mag_r, self._mag_g, self._mag_b, brightness=value)
        except Exception:
            pass
        # 4. Keyboard — re-send stored zones or static color at new brightness
        if self._kb_zones is not None:
            try:
                self.set_keyboard_zones(self._kb_zones, brightness=value)
            except Exception:
                pass
        else:
            dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID, interface_num=KEYBOARD_INTERFACE, usage_page=KEYBOARD_USAGE_PAGE)
            if dev:
                try:
                    b_inv = _kb_b_inv(value)
                    dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
                    dev.send_feature(make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]))
                    dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, self._kb_r, self._kb_g, self._kb_b, 0x00]))
                    dev.send_feature(make_9byte_report([0x08, 0x02, 0x01, b_inv, 0x05, 0x00, 0x00]))
                    dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
                except Exception:
                    pass
                finally:
                    dev.close()
        # 5. Cover Logo (Darfon 3 zones)
        try:
            self.set_cover_logo_3zones(self._cover_logo_zones, brightness=value)
        except Exception:
            pass
        print(f"[+] Brightness applied: {value}/10 across all hardware.")
        return True

    def get_device_brightness(self, device: str) -> int:
        if device == 'lightbar':
            if self.lightbar_brightness is not None:
                return self.lightbar_brightness
            sys_b = self._read_sysfs_first_int(SYSFS_LIGHTBAR)
            if sys_b is not None:
                return sys_b
        elif device == 'base_logo':
            if self.base_logo_brightness is not None:
                return self.base_logo_brightness
            sys_b = self._read_sysfs_first_int(SYSFS_BASE_LOGO)
            if sys_b is not None:
                return sys_b
        elif device == 'keyboard':
            if self.keyboard_brightness is not None:
                return self.keyboard_brightness
        elif device == 'cover_logo':
            if self.cover_logo_brightness is not None:
                return self.cover_logo_brightness
        return self.brightness

    @staticmethod
    def _read_sysfs_first_int(path: Path) -> Optional[int]:
        try:
            if path.exists():
                text = path.read_text().strip()
                if text:
                    first = text.split()[0]
                    if first.isdigit():
                        val = int(first)
                        if 0 <= val <= 10:
                            return val
        except Exception:
            pass
        return None

    # =========================================================================
    # REAR LIGHTBAR (7 ZONES)
    # =========================================================================

    def set_lightbar_7zones(self, zones: List[Tuple[int, int, int]], brightness: Optional[int] = None):
        """
        Sets all 7 physical zones of the rear lightbar from left to right:
        Z1 (Far Left), Z2 (Mid-Left Outer), Z3 (Mid-Left Inner),
        Z4 (Center), Z5 (Mid-Right Inner), Z6 (Mid-Right Outer), Z7 (Far Right)
        """
        if len(zones) != 7:
            if len(zones) == 1:
                zones = zones * 7
            elif len(zones) == 4:
                zones = [zones[0], zones[0], zones[1], zones[2], zones[2], zones[3], zones[3]]
            else:
                raise ValueError("Expected 7 RGB tuples for rear lightbar (or 1 for uniform, 4 for quad-split)")

        self._lightbar_zones = list(zones)

        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.lightbar_brightness = brightness
            active_b = brightness
        else:
            active_b = self.get_device_brightness('lightbar')
        self._save_state()

        if self.orgb.is_available() and 'lightbar' in self.orgb.devices:
            if len(set(zones)) == 1:
                self.orgb.set_device_static('lightbar', *zones[0], active_b)
            else:
                self.orgb.set_device_leds('lightbar', zones, active_b)
            print(f"[+] Rear Lightbar set across all 7 zones via OpenRGB: {zones}")
            return True

        if SYSFS_LIGHTBAR.exists():
            payload = f"{active_b} " + " ".join(f"{r:02x}{g:02x}{b:02x}" for r, g, b in zones)
            try:
                SYSFS_LIGHTBAR.write_text(payload + "\n")
                print(f"[+] Rear Lightbar set across all 7 zones via EC (predator-lighting): {zones}")
                return True
            except (OSError, PermissionError) as e:
                print(f"[!] Failed writing to {SYSFS_LIGHTBAR}: {e}")
                return False

        print("[!] Rear Lightbar on PH16-72 is EC-controlled. Kernel module 'predator_lighting' is not loaded.")
        print("    Run 'sudo bash scripts/install-module.sh' to build/install via DKMS and enable Rear Lightbar control.")
        return False

    def set_lightbar_uniform(self, r: int, g: int, b: int, brightness: Optional[int] = None):
        """Sets all 7 zones of the rear lightbar to the same color."""
        return self.set_lightbar_7zones([(r, g, b)] * 7, brightness=brightness)

    def set_lightbar_mode(self, mode_name: str, speed: int = 5, brightness: Optional[int] = None):
        """Sets built-in dynamic effect across the rear lightbar."""
        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.lightbar_brightness = brightness
            self._save_state()
            active_b = brightness
        else:
            active_b = self.get_device_brightness('lightbar')

        if self.orgb.is_available() and 'lightbar' in self.orgb.devices:
            if self.orgb.set_device_mode('lightbar', mode_name, speed, active_b):
                print(f"[+] Rear Lightbar mode set to '{mode_name}' via OpenRGB")
                return True

        mode_id = EC_LIGHTBAR_MODES.get(mode_name.lower())
        if mode_id is None:
            raise ValueError(f"Unknown lightbar mode: {mode_name}. Valid modes: {list(EC_LIGHTBAR_MODES.keys())}")
        if SYSFS_LIGHTBAR_MODE.exists():
            payload = f"{mode_id} {speed} {active_b}"
            try:
                SYSFS_LIGHTBAR_MODE.write_text(payload + "\n")
                print(f"[+] Rear Lightbar effect mode set to '{mode_name}' via EC (predator-lighting)")
                return True
            except (OSError, PermissionError) as e:
                print(f"[!] Failed writing to {SYSFS_LIGHTBAR_MODE}: {e}")
                return False

        print("[!] Rear Lightbar on PH16-72 is EC-controlled. Kernel module 'predator_lighting' is not loaded.")
        print("    Run 'sudo bash scripts/install-module.sh' to build/install via DKMS and enable Rear Lightbar control.")
        return False

    # =========================================================================
    # REAR COVER LOGO (3 ZONES) (Darfon: 0x0D62:0xBA51)
    # =========================================================================

    def set_cover_logo_3zones(self, zones: List[Tuple[int, int, int]], brightness: Optional[int] = None):
        """
        Sets the 3 physical zones of the rear Acer Predator cover logo:
        Zone 1: Left Wing / Horn
        Zone 2: Center Crown / Forehead
        Zone 3: Right Wing / Horn
        """
        if len(zones) != 3:
            if len(zones) == 1:
                zones = zones * 3
            else:
                raise ValueError("Expected 3 RGB tuples for Cover Logo (or 1 for uniform)")

        self._cover_logo_zones = list(zones)

        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.cover_logo_brightness = brightness
            active_b = brightness
        else:
            active_b = self.get_device_brightness('cover_logo')
        self._save_state()

        if self.orgb.is_available() and 'cover_logo' in self.orgb.devices:
            if len(set(zones)) == 1:
                self.orgb.set_device_static('cover_logo', *zones[0], active_b)
            else:
                self.orgb.set_device_leds('cover_logo', zones, active_b)
            print(f"[+] Cover Logo set across all 3 zones via OpenRGB: {zones}")
            return True

        dev = self.backend.open_device(DARFON_VID, DARFON_PID, interface_num=DARFON_INTERFACE, usage_page=DARFON_USAGE_PAGE)
        if not dev:
            print("[!] Failed to open Darfon Controller (VID: 0x0D62, PID: 0xBA51)")
            return False
        try:
            # 65-byte initialization OUT report
            init_pkt = bytearray([0x00, 0x41, 0x01]) + bytearray([0x00] * 62)
            dev.write(bytes(init_pkt))
            time.sleep(0.01)

            # Darfon hardware brightness: 0..100 scale (active_b is 0..10)
            b_byte = min(100, max(0, int(round(active_b * 10))))

            # Preamble report: [0x08, 0x01, 0x01, 0x05, brightness(0..100), 0x01, 0x00]
            dev.send_feature(make_9byte_report([0x08, 0x01, 0x01, 0x05, b_byte, 0x01, 0x00]))
            time.sleep(0.05)

            for idx, (r, g, b) in enumerate(zones, start=1):
                # Subsystem 0x01 with Zone 1..3
                dev.send_feature(make_9byte_report([0x14, 0x01, idx, r, g, b, 0x03]))
                time.sleep(0.05)

            print(f"[+] Cover Logo 3 zones set via Direct HID: Z1(Left)={zones[0]}, Z2(Center)={zones[1]}, Z3(Right)={zones[2]} (brightness={active_b}/10)")
            return True
        finally:
            dev.close()

    def set_cover_logo_uniform(self, r: int, g: int, b: int, brightness: Optional[int] = None):
        """Sets all 3 zones of the Cover Logo to the same color."""
        return self.set_cover_logo_3zones([(r, g, b)] * 3, brightness=brightness)

    def set_cover_logo_mode(self, mode_name: str, speed: int = 5, brightness: Optional[int] = None):
        """Sets built-in dynamic effect for the Cover Logo."""
        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.cover_logo_brightness = brightness
            self._save_state()
            active_b = brightness
        else:
            active_b = self.get_device_brightness('cover_logo')

        if self.orgb.is_available() and 'cover_logo' in self.orgb.devices:
            if self.orgb.set_device_mode('cover_logo', mode_name, speed, active_b):
                print(f"[+] Cover Logo mode set to '{mode_name}' via OpenRGB")
                return True

        mode_id = DARFON_MODES.get(mode_name.lower())
        if mode_id is None:
            raise ValueError(f"Unknown logo mode: {mode_name}. Valid modes: {list(DARFON_MODES.keys())}")
        dev = self.backend.open_device(DARFON_VID, DARFON_PID, interface_num=DARFON_INTERFACE, usage_page=DARFON_USAGE_PAGE)
        if not dev:
            print("[!] Failed to open Darfon Controller (VID: 0x0D62, PID: 0xBA51)")
            return False
        try:
            init_pkt = bytearray([0x00, 0x41, 0x01]) + bytearray([0x00] * 62)
            dev.write(bytes(init_pkt))
            time.sleep(0.01)

            b_byte = min(100, max(0, int(round(active_b * 10))))
            dev.send_feature(make_9byte_report([0x08, 0x00, 0x02, 0x05, speed, b_byte, 0x01]))
            time.sleep(0.02)
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x05, mode_id, speed, b_byte, 0x00]))
            print(f"[+] Cover Logo effect mode set to '{mode_name}' (ID: {hex(mode_id)}, brightness={active_b}/10)")
            return True
        finally:
            dev.close()

    # =========================================================================
    # BASE LOGO (1 COLOR) (Darfon: 0x0D62:0xBA51)
    # =========================================================================

    def set_base_logo(self, r: int, g: int, b: int, brightness: Optional[int] = None):
        """Sets the single-color Base Logo on the laptop chassis (near keyboard)."""
        self._base_logo_rgb = (r, g, b)
        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.base_logo_brightness = brightness
            active_b = brightness
        else:
            active_b = self.get_device_brightness('base_logo')
        self._save_state()

        if self.orgb.is_available() and 'base_logo' in self.orgb.devices:
            self.orgb.set_device_static('base_logo', r, g, b, active_b)
            print(f"[+] Base Logo set to RGB({r}, {g}, {b}) via OpenRGB")
            return True

        if SYSFS_BASE_LOGO.exists():
            payload = f"{active_b} {r:02x}{g:02x}{b:02x}"
            try:
                SYSFS_BASE_LOGO.write_text(payload + "\n")
                print(f"[+] Base Logo set to RGB({r}, {g}, {b}) via EC (predator-lighting)")
                return True
            except (OSError, PermissionError) as e:
                print(f"[!] Failed writing to {SYSFS_BASE_LOGO}: {e}")
                return False

        print("[!] Base Logo on PH16-72 is EC-controlled. Kernel module 'predator_lighting' is not loaded.")
        print("    Run 'sudo bash scripts/install-module.sh' to build/install via DKMS and enable Base Logo control.")
        return False

    # =========================================================================
    # KEYBOARD & MAGKEY 3.0 (Sunrex: 0x05AF:0x666A)
    # =========================================================================

    def _stream_keyboard_matrix(self, dev, matrix_504bytes: bytearray, is_mag: bool = False, brightness: Optional[int] = None):
        """
        Streams 504-byte RGB matrix to Sunrex MCU via 8x 65-byte interrupt OUT reports.
        Preceded by preamble 0x12 (or 0x13 for MagKey) and closed with commit report 0x08 0x02 0x33.
        """
        active_b = brightness if brightness is not None else self.get_device_brightness('keyboard')
        # 1. Preamble feature report
        pre_opcode = 0x13 if is_mag else 0x12
        pre = [pre_opcode, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00]
        dev.send_feature(make_9byte_report(pre))

        # 2. Stream 8 chunks of 64 bytes via dev.write
        for chunk_idx in range(8):
            chunk = matrix_504bytes[chunk_idx*64 : (chunk_idx+1)*64]
            if len(chunk) < 64:
                chunk = chunk + bytearray(64 - len(chunk))
            pkt = bytearray([0x00]) + chunk
            dev.write(bytes(pkt))
            time.sleep(0.002)

        # 3. Commit feature report
        commit = [0x08, 0x02, 0x33, 0x05, active_b, 0x08, 0x01]
        dev.send_feature(make_9byte_report(commit))

    def set_keyboard_static(self, r: int, g: int, b: int, brightness: Optional[int] = None):
        """Sets the entire keyboard to a static color.

        brightness: 0 (off) to 10 (max).
        If omitted, the current keyboard brightness is preserved.
        """
        self._kb_zones = None
        self._kb_r, self._kb_g, self._kb_b = r, g, b
        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.keyboard_brightness = brightness
            active_b = brightness
        else:
            active_b = self.get_device_brightness('keyboard')
        self._save_state()

        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            return self.orgb.set_device_static('keyboard', r, g, b, active_b)

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID, interface_num=KEYBOARD_INTERFACE, usage_page=KEYBOARD_USAGE_PAGE)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A, Interface: 3)")
            return False
        try:
            b_inv = _kb_b_inv(active_b)
            # Store color so apply_brightness can replay it
            self._kb_zones = None
            self._kb_r, self._kb_g, self._kb_b = r, g, b
            # 1. Unlock / latch report (0xB1)
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            # 2. Enter configuration mode
            dev.send_feature(make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]))
            # 3. Color report MUST come before mode activation — firmware renders on activation
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, r, g, b, 0x00]))
            # 4. Activate static mode (opcode 0x01) with brightness — this triggers the visual update
            dev.send_feature(make_9byte_report([0x08, 0x02, 0x01, b_inv, 0x05, 0x00, 0x00]))
            # 5. Commit / latch (0xB1)
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))

            msg = f"[+] Keyboard set to RGB({r}, {g}, {b})"
            if brightness is not None:
                msg += f" brightness={brightness}"
            print(msg)
            return True
        finally:
            dev.close()

    def set_keyboard_mode(self, mode_name: str, speed: int = 5, brightness: Optional[int] = None, direction: int = 1):
        """Sets any of the 20+ hardware animation modes."""
        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.keyboard_brightness = brightness
            self._save_state()
            active_b = brightness
        else:
            active_b = self.get_device_brightness('keyboard')

        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            if self.orgb.set_device_mode('keyboard', mode_name, speed, active_b):
                print(f"[+] Keyboard mode set to '{mode_name}' via OpenRGB")
                return True

        mode_id = KEYBOARD_MODES.get(mode_name.lower())
        if mode_id is None:
            raise ValueError(f"Unknown keyboard mode: {mode_name}. Valid modes: {list(KEYBOARD_MODES.keys())}")
        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID, interface_num=KEYBOARD_INTERFACE, usage_page=KEYBOARD_USAGE_PAGE)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A, Interface: 3)")
            return False
        try:
            b_inv = _kb_b_inv(active_b)
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0x08, 0x02, mode_id, b_inv, speed, direction, 0x00]))
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            print(f"[+] Keyboard effect mode set to '{mode_name}' (ID: {hex(mode_id)})")
            return True
        finally:
            dev.close()

    def set_keyboard_zones(self, zones: List[Tuple[int, int, int]], brightness: Optional[int] = None):
        """Sets 4 global keyboard zones (Left, Mid-Left, Mid-Right, Numpad) via per-key matrix mapping."""
        if len(zones) != 4:
            raise ValueError("Expected exactly 4 RGB tuples for keyboard zones")

        self._kb_zones = list(zones)

        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.keyboard_brightness = brightness
            active_b = brightness
        else:
            active_b = self.get_device_brightness('keyboard')
        self._save_state()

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
                new_colors.append(RGBColor(*(round(v * active_b / 10) for v in rgb)))
            dev.set_colors(new_colors, fast=True)
            print(f"[+] Keyboard 4 zones set via OpenRGB: Z1={zones[0]}, Z2={zones[1]}, Z3={zones[2]}, Z4={zones[3]}")
            return True

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID, interface_num=KEYBOARD_INTERFACE, usage_page=KEYBOARD_USAGE_PAGE)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A, Interface: 3)")
            return False
        try:
            buf = bytearray(504)
            for slot, key_id in enumerate(MATRIX_INDICES_666A):
                if key_id >= 0 and slot*4 + 3 < len(buf):
                    zone_idx = KEY_ZONE_ASSIGNMENT.get(key_id, 0)
                    rgb = zones[zone_idx]
                    buf[slot*4 + 0] = 0x00
                    buf[slot*4 + 1] = round(rgb[0] * active_b / 10)
                    buf[slot*4 + 2] = round(rgb[1] * active_b / 10)
                    buf[slot*4 + 3] = round(rgb[2] * active_b / 10)

            self._stream_keyboard_matrix(dev, buf, brightness=active_b)
            print(f"[+] Keyboard 4 zones set via Direct HID: Z1={zones[0]}, Z2={zones[1]}, Z3={zones[2]}, Z4={zones[3]}")
            return True
        finally:
            dev.close()

    def set_per_key_colors(self, key_color_map: Dict[str, Tuple[int, int, int]], default_rgb: Tuple[int, int, int] = (0, 0, 0), brightness: Optional[int] = None):
        """
        Sets individual per-key RGB colors.
        Accepts a dictionary mapping key name (e.g. 'w', 'space', 'esc') to (R, G, B).
        """
        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.keyboard_brightness = brightness
            self._save_state()
            active_b = brightness
        else:
            active_b = self.get_device_brightness('keyboard')

        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            dev = self.orgb.devices['keyboard']
            from openrgb.utils import RGBColor
            dev.set_mode(0)
            colors = list(dev.colors)
            for k_name, rgb in key_color_map.items():
                idx = KEY_NAME_MAP.get(k_name.lower())
                if idx is not None and idx < len(colors):
                    colors[idx] = RGBColor(*(round(v * active_b / 10) for v in rgb))
            dev.set_colors(colors, fast=True)
            print(f"[+] Per-key RGB colors updated via OpenRGB ({len(key_color_map)} custom keys set).")
            return True

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID, interface_num=KEYBOARD_INTERFACE, usage_page=KEYBOARD_USAGE_PAGE)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A, Interface: 3)")
            return False
        try:
            buf = bytearray(504)
            # Default background
            for slot, key_id in enumerate(MATRIX_INDICES_666A):
                if key_id >= 0 and slot*4 + 3 < len(buf):
                    buf[slot*4 + 0] = 0x00
                    buf[slot*4 + 1] = round(default_rgb[0] * active_b / 10)
                    buf[slot*4 + 2] = round(default_rgb[1] * active_b / 10)
                    buf[slot*4 + 3] = round(default_rgb[2] * active_b / 10)

            # Custom key overrides
            matched_count = 0
            for k_name, rgb in key_color_map.items():
                key_id = KEY_NAME_MAP.get(k_name.lower())
                if key_id is not None:
                    slot = KEY_TO_SLOT_666A.get(key_id)
                    if slot is not None and slot*4 + 3 < len(buf):
                        buf[slot*4 + 0] = 0x00
                        buf[slot*4 + 1] = round(rgb[0] * active_b / 10)
                        buf[slot*4 + 2] = round(rgb[1] * active_b / 10)
                        buf[slot*4 + 3] = round(rgb[2] * active_b / 10)
                        matched_count += 1

            self._stream_keyboard_matrix(dev, buf, brightness=active_b)
            print(f"[+] Per-key RGB colors updated via Direct HID ({matched_count} custom keys set).")
            return True
        finally:
            dev.close()

    def set_magkey_individual(self, w: Tuple[int,int,int], a: Tuple[int,int,int], s: Tuple[int,int,int], d: Tuple[int,int,int], brightness: Optional[int] = None):
        """Sets individual distinct colors on the MagKey 3.0 (W, A, S, D) via per-key matrix streaming.
        Uses preamble 0x13 (MagKey) with regular matrix buffer — only WASD slots are populated
        so the firmware only updates those 4 keys without touching the rest of the keyboard.
        """
        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.keyboard_brightness = brightness
            self._save_state()
            active_b = brightness
        else:
            active_b = self.get_device_brightness('keyboard')

        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            dev = self.orgb.devices['keyboard']
            from openrgb.utils import RGBColor
            dev.set_mode(0)
            wasd_map = [(17, w), (16, a), (22, s), (27, d)]
            for idx, col in wasd_map:
                if idx < len(dev.colors):
                    dev.colors[idx] = RGBColor(*(round(v * active_b / 10) for v in col))
            dev.show(fast=True, force=True)
            print(f"[+] MagKey WASD set via OpenRGB")
            return True

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID, interface_num=KEYBOARD_INTERFACE, usage_page=KEYBOARD_USAGE_PAGE)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A, Interface: 3)")
            return False
        try:
            # Build a sparse 504-byte matrix with only WASD slots filled.
            # WASD key_ids: W=17(slot 12), A=16(slot 19), S=22(slot 25), D=27(slot 38)
            buf = bytearray(504)
            for key_name, col in [('w', w), ('a', a), ('s', s), ('d', d)]:
                key_id = KEY_NAME_MAP.get(key_name)
                if key_id is not None:
                    slot = KEY_TO_SLOT_666A.get(key_id)
                    if slot is not None and slot * 4 + 3 < len(buf):
                        buf[slot*4 + 0] = 0x00
                        buf[slot*4 + 1] = round(col[0] * active_b / 10)
                        buf[slot*4 + 2] = round(col[1] * active_b / 10)
                        buf[slot*4 + 3] = round(col[2] * active_b / 10)
            # Stream via MagKey preamble (0x13) — only updates MagKey-controlled slots
            self._stream_keyboard_matrix(dev, buf, is_mag=True, brightness=active_b)
            print(f"[+] MagKey 3.0 WASD individual colors set (brightness={active_b}/10)")
            return True
        finally:
            dev.close()

    def set_magkey_cluster(self, r: int, g: int, b: int, brightness: Optional[int] = None):
        """Sets all MagKey 3.0 buttons (WASD) to the same color via mag_static firmware mode.
        Uses the mag_static feature-report (opcode 0x41) which controls only WASD
        without streaming and without corrupting the regular keyboard mode.
        """
        self._mag_r, self._mag_g, self._mag_b = r, g, b
        if brightness is not None:
            if type(brightness) is not int or not 0 <= brightness <= 10:
                raise ValueError('Brightness must be an integer from 0 to 10')
            self.keyboard_brightness = brightness
            active_b = brightness
        else:
            active_b = self.get_device_brightness('keyboard')
        self._save_state()

        if self.orgb.is_available() and 'keyboard' in self.orgb.devices:
            return self.set_magkey_individual((r,g,b),(r,g,b),(r,g,b),(r,g,b), brightness=brightness)

        dev = self.backend.open_device(KEYBOARD_VID, KEYBOARD_PID, interface_num=KEYBOARD_INTERFACE, usage_page=KEYBOARD_USAGE_PAGE)
        if not dev:
            print("[!] Failed to open Keyboard (VID: 0x05AF, PID: 0x666A, Interface: 3)")
            return False
        try:
            self._mag_r, self._mag_g, self._mag_b = r, g, b
            b_inv = _kb_b_inv(active_b)
            # mag_static (0x41): firmware mode that sets a static color for WASD only
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0x14, 0x00, 0x00, r, g, b, 0x00]))
            dev.send_feature(make_9byte_report([0x08, 0x02, 0x41, b_inv, 0x05, 0x00, 0x00]))
            dev.send_feature(make_9byte_report([0xB1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]))
            print(f"[+] MagKey 3.0 WASD set to RGB({r},{g},{b}) via mag_static (brightness={active_b}/10)")
            return True
        finally:
            dev.close()

    # =========================================================================
    # GLOBAL SYNCHRONIZATION
    # =========================================================================

    def set_all(self, r: int, g: int, b: int, brightness: Optional[int] = None) -> Dict[str, bool]:
        """Sets ALL lighting on the laptop (Keyboard, MagKey WASD, Rear Lightbar 7 Zones, Cover Logo 3 Zones, Base Logo) to one color."""
        if brightness is not None:
            self._brightness(brightness)
        # MagKey first — mag_static mode doesn't affect keyboard, but run it first
        # so keyboard_static (sent last) is the final mode command on the Sunrex MCU.
        results = {
            'magkey': bool(self.set_magkey_cluster(r, g, b, brightness=brightness)),
            'keyboard': bool(self.set_keyboard_static(r, g, b, brightness=brightness)),
            'lightbar': bool(self.set_lightbar_uniform(r, g, b, brightness=brightness)),
            'base_logo': bool(self.set_base_logo(r, g, b, brightness=brightness)),
            'cover_logo': bool(self.set_cover_logo_uniform(r, g, b, brightness=brightness)),
        }
        failed = [k for k, ok in results.items() if not ok]
        if failed:
            print(f"[!] Partial sync to RGB({r}, {g}, {b}) — failed: {', '.join(failed)}")
        else:
            print(f"[+] All laptop lighting zones synchronized to RGB({r}, {g}, {b})!")
        return results

    def sync_wallpaper(self, wallpaper_path: Optional[str] = None, brightness: Optional[int] = None,
                       preview: bool = True, theme: Optional[dict] = None) -> Dict[str, bool]:
        """
        Extracts dominant colors from the current desktop wallpaper (or specified image)
        using pywal/Pillow, and maps them across the laptop's lights (Keyboard 4 Zones,
        MagKey WASD, Rear Lightbar 7 Zones, Cover Logo 3 Zones, Base Logo).
        """
        import wallpaper_sync

        if theme is None:
            theme = wallpaper_sync.create_lighting_theme_from_wallpaper(wallpaper_path)
        wp_name = os.path.basename(theme["wallpaper"])

        if preview:
            print(f"\n[+] Synchronizing lighting with wallpaper: {theme['wallpaper']}")
            print("  Palette:")
            for i, c in enumerate(theme["palette"][:8]):
                print(f"    {wallpaper_sync.render_swatch(c, f'C{i}')}")
            print()

        results = {
            'lightbar': bool(self.set_lightbar_7zones(theme["lightbar_zones"], brightness=brightness)),
            'base_logo': bool(self.set_base_logo(*theme["base_logo"], brightness=brightness)),
            'magkey': bool(self.set_magkey_cluster(*theme["primary"], brightness=brightness)),
            'keyboard': bool(self.set_keyboard_zones(theme["keyboard_zones"], brightness=brightness)),
            'cover_logo': bool(self.set_cover_logo_3zones(theme["cover_logo_zones"], brightness=brightness)),
        }
        failed = [k for k, ok in results.items() if not ok]
        if failed:
            print(f"[!] Wallpaper '{wp_name}' synced with warnings — failed: {', '.join(failed)}")
        else:
            print(f"[+] All laptop lighting synced to wallpaper '{wp_name}' successfully!")
        return results


def interactive_cli(brightness=None):
    print("=" * 68)
    print("  Acer Predator Helios 16 (PH16-72) Complete Lighting Suite  ")
    print("=" * 68)
    pl = PredatorLighting(brightness=brightness)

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
            modes_list = list(EC_LIGHTBAR_MODES.keys())
            print("Lightbar modes:", ", ".join(modes_list))
            m = input("Mode: ").strip().lower()
            if m in EC_LIGHTBAR_MODES or m in DARFON_MODES:
                pl.set_lightbar_mode(m)
        elif choice == "4":
            print("Configure Cover Logo 3 Zones:")
            z1 = parse_color(input("  Zone 1 (Left Wing) [#RRGGBB]: ").strip() or "#00AEC7")
            z2 = parse_color(input("  Zone 2 (Center Crown) [#RRGGBB]: ").strip() or "#00AEC7")
            z3 = parse_color(input("  Zone 3 (Right Wing) [#RRGGBB]: ").strip() or "#00AEC7")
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
            curr_b = pl.get_device_brightness('keyboard')
            b_in = input(f"Brightness (0-10) [Current: {curr_b}, Enter to keep]: ").strip()
            b = int(b_in) if b_in else None
            r, g, b_val = parse_color(c)
            pl.set_keyboard_static(r, g, b_val, brightness=b)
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
        elif choice == "15":
            wp = input("Enter Wallpaper Image Path (leave empty for auto-detect): ").strip()
            pl.sync_wallpaper(wp if wp else None)
        elif choice == "16":
            try:
                import predator_tui
                predator_tui.run_tui(pl)
            except Exception as e:
                print(f"[!] Could not start TUI: {e}")


def main():
    parser = argparse.ArgumentParser(description="Acer Predator Helios 16 (PH16-72) Full Lighting Suite")
    parser.add_argument("--all", help="Sync all zones (Keyboard, 7 Lightbar zones, Logos) to one color")
    parser.add_argument("--wallpaper", "--sync-wallpaper", nargs="?", const="", default=None, metavar="PATH",
                        help="Sync all lights with active wallpaper (or specified image) using pywal/Pillow")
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
    parser.add_argument("--brightness", "-b", type=int, choices=range(11), default=None, help="Brightness 0-10 (retained between commands; initial default 10)")
    parser.add_argument("--speed", type=int, default=5, help="Speed 1-9 (default: 5)")
    # PredatorSense Hardware / Thermal / Fan controls (via linuwu_sense)
    parser.add_argument("--status", action="store_true", help="Show live PredatorSense telemetry, profile, fans, and driver status")
    parser.add_argument("--profile", choices=["eco", "quiet", "balanced", "performance", "turbo"],
                        help="Set thermal/performance profile (eco, quiet, balanced, performance, turbo)")
    parser.add_argument("--fans", help="Set fan speed: 'auto', 'max', or 'CPU,GPU' percentages (e.g. '60,70')")
    parser.add_argument("--battery-limit", choices=["on", "off"], help="Enable/disable 80%% battery charge limiter")
    parser.add_argument("--lcd-overdrive", choices=["on", "off"], help="Enable/disable LCD overdrive")
    parser.add_argument("--usb-charging", choices=["on", "off"], help="Enable/disable power-off USB charging")
    parser.add_argument("--backlight-timeout", choices=["on", "off"], help="Enable/disable 30s keyboard backlight timeout")
    parser.add_argument("--boot-sound", choices=["on", "off"], help="Enable/disable boot animation and sound")
    parser.add_argument("--tui", action="store_true", help="Launch full-screen Terminal User Interface (TUI)")
    parser.add_argument("--cli", action="store_true", help="Launch interactive text menu instead of TUI")
    parser.add_argument("--interactive", "-i", action="store_true", help="Launch interactive menu or TUI")

    args = parser.parse_args()

    if args.tui or (len(sys.argv) == 1 and sys.stdin.isatty() and not args.cli):
        try:
            import predator_tui
            pl = PredatorLighting(brightness=args.brightness)
            predator_tui.run_tui(pl)
            return
        except Exception as e:
            print(f"[*] Falling back to text menu (TUI not available: {e})")
            interactive_cli(args.brightness)
            return

    if args.interactive or (len(sys.argv) == 1 and args.cli):
        interactive_cli(args.brightness)
        return

    # Handle PredatorSense hardware commands (no HID init required if only hardware flags passed)
    has_sense_cmd = any([
        args.status, args.profile, args.fans,
        args.battery_limit, args.lcd_overdrive, args.usb_charging,
        args.backlight_timeout, args.boot_sound,
    ])
    has_lighting_cmd = any([
        args.all, args.wallpaper is not None, args.lightbar, args.lightbar_7zones, args.lightbar_mode,
        args.cover_logo, args.cover_logo_3zones, args.cover_logo_mode,
        args.base_logo, args.magkey, args.magkey_wasd,
        args.keyboard, args.kb_zones, args.kb_mode, args.key,
    ])

    if has_sense_cmd:
        import predator_sense
        ps = predator_sense.PredatorSense()
        if args.profile:
            ok, msg = ps.set_thermal_profile(args.profile)
            print(f"[{'+'if ok else '!'}] {msg}")
        if args.fans:
            f_arg = args.fans.strip().lower()
            if f_arg == "auto":
                ok, msg = ps.set_fan_auto()
            elif f_arg == "max":
                ok, msg = ps.set_fan_max()
            elif "," in f_arg:
                c_str, g_str = f_arg.split(",", 1)
                ok, msg = ps.set_fan_speed(int(c_str), int(g_str))
            else:
                v = int(f_arg)
                ok, msg = ps.set_fan_speed(v, v)
            print(f"[{'+'if ok else '!'}] {msg}")
        for flag, key in [
            (args.battery_limit, "battery_limiter"),
            (args.lcd_overdrive, "lcd_override"),
            (args.usb_charging, "usb_charging"),
            (args.backlight_timeout, "backlight_timeout"),
            (args.boot_sound, "boot_animation_sound"),
        ]:
            if flag is not None:
                ok, msg = ps.set_toggle(key, flag == "on")
                print(f"[{'+'if ok else '!'}] {msg}")
        if args.status:
            tel = ps.get_telemetry()
            diag = ps.get_driver_diagnostics()
            print("=== Acer Predator Helios 16 (PH16-72) Status ===")
            print(f"  Kernel:             {diag['kernel']}")
            print(f"  Thermal Profile:    {tel.get('profile') or 'N/A'}")
            print(f"  CPU / GPU / Sys:    {tel.get('cpu_temp_c') or '?'}°C / {tel.get('gpu_temp_c') or '?'}°C / {tel.get('sys_temp_c') or '?'}°C")
            print(f"  CPU / GPU Fans:     {tel.get('cpu_fan_rpm') or '?'} RPM / {tel.get('gpu_fan_rpm') or '?'} RPM")
            if tel.get('gpu_name'):
                print(f"  GPU:                {tel['gpu_name']} ({tel.get('gpu_util_pct') or 0:.0f}% util, {tel.get('gpu_vram_used_mb') or 0:.0f}/{tel.get('gpu_vram_total_mb') or 0:.0f} MiB, {tel.get('gpu_power_w') or 0:.1f}W)")
            if tel.get('battery_pct') is not None:
                print(f"  Battery:            {tel['battery_pct']}% ({tel.get('battery_status') or 'Unknown'})")
            print(f"  Linuwu-Sense:       {'Loaded' if diag['linuwu_sense_loaded'] else 'Not loaded'} ({'writable' if diag['linuwu_sense_writable'] else 'read-only/needs udev'})")
            print(f"  EC Lighting Driver: {'Loaded' if diag['ec_lighting_loaded'] else 'NOT LOADED (run sudo bash scripts/install-module.sh)'}")
        if not has_lighting_cmd and args.brightness is None:
            return

    pl = PredatorLighting(brightness=args.brightness)

    if args.brightness is not None and not has_lighting_cmd:
        pl.apply_brightness(args.brightness)
        return

    if args.wallpaper is not None:
        wp_target = args.wallpaper if args.wallpaper != "" else None
        pl.sync_wallpaper(wp_target, brightness=args.brightness)

    if args.all:
        r, g, b = parse_color(args.all)
        pl.set_all(r, g, b, brightness=args.brightness)

    if args.lightbar:
        r, g, b = parse_color(args.lightbar)
        pl.set_lightbar_uniform(r, g, b, brightness=args.brightness)

    if args.lightbar_7zones:
        zones = [parse_color(z) for z in args.lightbar_7zones]
        pl.set_lightbar_7zones(zones, brightness=args.brightness)

    if args.lightbar_mode:
        pl.set_lightbar_mode(args.lightbar_mode, speed=args.speed, brightness=args.brightness)

    if args.cover_logo:
        r, g, b = parse_color(args.cover_logo)
        pl.set_cover_logo_uniform(r, g, b, brightness=args.brightness)

    if args.cover_logo_3zones:
        zones = [parse_color(z) for z in args.cover_logo_3zones]
        pl.set_cover_logo_3zones(zones, brightness=args.brightness)

    if args.cover_logo_mode:
        pl.set_cover_logo_mode(args.cover_logo_mode, speed=args.speed, brightness=args.brightness)

    if args.base_logo:
        r, g, b = parse_color(args.base_logo)
        pl.set_base_logo(r, g, b, brightness=args.brightness)

    if args.magkey:
        r, g, b = parse_color(args.magkey)
        pl.set_magkey_cluster(r, g, b, brightness=args.brightness)

    if args.magkey_wasd:
        w = parse_color(args.magkey_wasd[0])
        a = parse_color(args.magkey_wasd[1])
        s = parse_color(args.magkey_wasd[2])
        d = parse_color(args.magkey_wasd[3])
        pl.set_magkey_individual(w, a, s, d, brightness=args.brightness)

    if args.keyboard:
        r, g, b = parse_color(args.keyboard)
        pl.set_keyboard_static(r, g, b, brightness=args.brightness)

    if args.kb_zones:
        zones = [parse_color(z) for z in args.kb_zones]
        pl.set_keyboard_zones(zones, brightness=args.brightness)

    if args.kb_mode:
        pl.set_keyboard_mode(args.kb_mode, speed=args.speed, brightness=args.brightness)

    if args.key:
        k_name, c = args.key
        pl.set_per_key_colors({k_name: parse_color(c)}, brightness=args.brightness)

if __name__ == "__main__":
    main()
