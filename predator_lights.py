"""
Acer Predator Helios 16 (PH16-72) USB Lighting Controller
Reversed from SunrexUSBKeyboard.dll and DarfonUSBController.dll
"""

import os
import sys
import ctypes
from ctypes import c_void_p, c_char_p, c_int, c_size_t, POINTER, Structure, c_ushort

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

def _find_hidapi():
    if sys.platform.startswith("linux"):
        for name in ('libhidapi-hidraw.so.0', 'libhidapi-hidraw.so', 'libhidapi-libusb.so.0', 'libhidapi-libusb.so'):
            try:
                ctypes.CDLL(name)
                return name
            except Exception:
                pass
    script_dir = os.path.dirname(os.path.abspath(__file__))
    cand_paths = [
        os.path.join(script_dir, "binaries", "DriverStore", "hidapi.dll"),
        os.path.join(script_dir, "hidapi.dll"),
        r"C:\Program Files\PredatorSense\Prerequisites\hidapi.dll",
    ]
    for p in cand_paths:
        if os.path.exists(p):
            return p
    return "hidapi"

class HIDDevice:
    def __init__(self, vid, pid, interface_num=None, usage_page=None):
        self.vid = vid
        self.pid = pid
        self.interface_num = interface_num
        self.usage_page = usage_page
        self.handle = None
        self._load_hidapi()

    def _load_hidapi(self):
        self.hid = ctypes.CDLL(_find_hidapi())
        self.hid.hid_init.restype = c_int
        self.hid.hid_open.restype = c_void_p
        self.hid.hid_open.argtypes = [c_ushort, c_ushort, c_void_p]
        self.hid.hid_open_path.restype = c_void_p
        self.hid.hid_open_path.argtypes = [c_char_p]
        self.hid.hid_send_feature_report.restype = c_int
        self.hid.hid_send_feature_report.argtypes = [c_void_p, c_char_p, c_size_t]
        self.hid.hid_write.restype = c_int
        self.hid.hid_write.argtypes = [c_void_p, c_char_p, c_size_t]
        self.hid.hid_close.argtypes = [c_void_p]
        self.hid.hid_enumerate.restype = POINTER(hid_device_info)
        self.hid.hid_enumerate.argtypes = [c_ushort, c_ushort]
        self.hid.hid_free_enumeration.argtypes = [POINTER(hid_device_info)]
        self.hid.hid_exit.restype = c_int

    def open(self):
        self.hid.hid_init()
        cur = self.hid.hid_enumerate(self.vid, self.pid)
        target_path = None
        start = cur
        while cur:
            d = cur.contents
            if self.interface_num is not None and d.interface_number == self.interface_num:
                target_path = d.path
                break
            elif self.usage_page is not None and d.usage_page == self.usage_page:
                target_path = d.path
                break
            cur = d.next
        if target_path is None and start:
            target_path = start.contents.path

        if target_path:
            self.handle = self.hid.hid_open_path(target_path)

        if not self.handle:
            self.handle = self.hid.hid_open(self.vid, self.pid, None)

        return self.handle is not None

    def close(self):
        if self.handle:
            self.hid.hid_close(self.handle)
            self.handle = None
        self.hid.hid_exit()

    @staticmethod
    def calc_checksum(payload_7bytes):
        """One's complement bitwise NOT checksum: (~sum(payload)) & 0xFF"""
        return (~sum(payload_7bytes)) & 0xFF

    def send_feature_report(self, payload_7bytes):
        """Sends a 9-byte report: [Report ID 0x00, byte 1..7, One's-Complement Checksum]"""
        if len(payload_7bytes) != 7:
            raise ValueError("Payload must be exactly 7 bytes")
        cs = self.calc_checksum(payload_7bytes)
        report = bytearray([0x00]) + bytearray(payload_7bytes) + bytearray([cs])
        buf = (ctypes.c_char * len(report))(*report)
        return self.hid.hid_send_feature_report(self.handle, buf, len(report))

    def write_output_report(self, data):
        """Sends an output report via hid_write"""
        buf = (ctypes.c_char * len(data))(*data)
        return self.hid.hid_write(self.handle, buf, len(data))

# Keyboard Modes (Sunrex USB Keyboard: VID 0x05AF, PID 0x666A)
class SunrexKeyboardModes:
    OFF = 0x00
    STATIC = 0x01
    BREATHING = 0x03
    WAVE = 0x05
    ZOOM = 0x06
    SHIFTER = 0x08
    NEON = 0x12
    METEOR = 0x22
    TWINKLE = 0x25
    RIPPLE = 0x26
    SNAKE = 0x27
    RAINBOW = 0x28
    FIREBALL = 0x29
    SNOW = 0x2A
    HEARTBEAT = 0x2B
    SLASH = 0x2C
    BLASTING = 0x2D
    STACK = 0x2E
    MOTION_POINT = 0x2F
    DAZZLING = 0x30
    MATRIX = 0x31
    SNAKE_RAINBOW = 0x32
    MAG_STATIC = 0x41
    MAG_WAVE = 0x43
    MAG_NEON = 0x45

print("Predator USB Lighting Module loaded successfully.")
