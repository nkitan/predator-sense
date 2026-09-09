"""
Acer Predator Helios 16 (PH16-72) USB Lighting Controller
Reversed from SunrexUSBKeyboard.dll and DarfonUSBController.dll
"""

import ctypes
from ctypes import c_void_p, c_char_p, c_int, c_size_t, POINTER, Structure, c_ushort

# Load hidapi bundled with PredatorSense DriverStore
HIDAPI_PATH = r"C:\Users\nkitan\Work\predator-sense-reverse-eng\binaries\DriverStore\hidapi.dll"

class HIDDevice:
    def __init__(self, vid, pid, usage_page=None):
        self.vid = vid
        self.pid = pid
        self.usage_page = usage_page
        self.handle = None
        self._load_hidapi()

    def _load_hidapi(self):
        self.hid = ctypes.CDLL(HIDAPI_PATH)
        self.hid.hid_init.restype = c_int
        self.hid.hid_open.restype = c_void_p
        self.hid.hid_open.argtypes = [c_ushort, c_ushort, c_void_p]
        self.hid.hid_send_feature_report.restype = c_int
        self.hid.hid_send_feature_report.argtypes = [c_void_p, c_char_p, c_size_t]
        self.hid.hid_write.restype = c_int
        self.hid.hid_write.argtypes = [c_void_p, c_char_p, c_size_t]
        self.hid.hid_close.argtypes = [c_void_p]
        self.hid.hid_exit.restype = c_int

    def open(self):
        self.hid.hid_init()
        self.handle = self.hid.hid_open(self.vid, self.pid, None)
        return self.handle is not None

    def close(self):
        if self.handle:
            self.hid.hid_close(self.handle)
            self.handle = None
        self.hid.hid_exit()

    @staticmethod
    def calc_checksum(payload_7bytes):
        """Two's complement checksum: (-sum(payload)) & 0xFF"""
        return (-sum(payload_7bytes)) & 0xFF

    def send_feature_report(self, payload_7bytes):
        """Sends a 9-byte report: [Report ID 0x00, byte 1..7, Checksum]"""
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
    STATIC = 0x00
    BREATHING = 0x05
    WAVE = 0x06
    ZOOM = 0x08
    SHIFTER = 0x0A
    NEON = 0x12
    METEOR = 0x22
    TWINKLE = 0x25
    RIPPLE = 0x26

print("Predator USB Lighting Module defined successfully.")
