"""Regression checks: python -m unittest -q test_lighting."""
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

import predator_ctl as ctl


class LightingTests(unittest.TestCase):
    def test_openrgb_static_honors_brightness(self):
        mode = SimpleNamespace(name='STATIC', brightness=100, brightness_min=0,
                               brightness_max=100, colors=[])
        dev = Mock(modes=[mode], leds=[0, 1])
        backend = ctl.OpenRGBBackend.__new__(ctl.OpenRGBBackend)
        backend.devices = {'keyboard': dev}
        backend.set_device_static('keyboard', 255, 0, 0, brightness=3)
        self.assertEqual(mode.brightness, 30)
        self.assertIs(dev.set_mode.call_args.args[0], mode)

    def test_brightness_survives_new_controller_and_matrix(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend'), patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            state = Path(tmp) / 'settings.json'
            first = ctl.PredatorLighting(brightness=3, state_path=state)
            first.set_keyboard_static(255, 0, 0)
            second = ctl.PredatorLighting(state_path=state)
            second.set_keyboard_zones([(255, 0, 0)] * 4)
            packet = second.backend.open_device.return_value.send_feature.call_args.args[0]
            self.assertEqual(packet[4], 7)
            self.assertEqual(second.brightness, 3)

    def test_failed_hid_write_is_not_success(self):
        dev = Mock()
        dev.send_feature_report.return_value = -1
        with self.assertRaises(OSError):
            ctl.PipHIDHandle(dev).send_feature(bytes(9))

    def test_lightbar_sysfs_format_and_brightness(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend'), patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            state = Path(tmp) / 'settings.json'
            bar_file = Path(tmp) / 'lightbar'
            bar_file.write_text('')
            with patch.object(ctl, 'SYSFS_LIGHTBAR', bar_file):
                pl = ctl.PredatorLighting(brightness=7, state_path=state)
                # 7 distinct zones
                zones = [(i * 10, i * 20, i * 30) for i in range(1, 8)]
                self.assertTrue(pl.set_lightbar_7zones(zones))
                expected = "7 0a141e 14283c 1e3c5a 285078 326496 3c78b4 468cd2\n"
                self.assertEqual(bar_file.read_text(), expected)

    def test_lightbar_mode_sysfs(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend'), patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            state = Path(tmp) / 'settings.json'
            mode_file = Path(tmp) / 'lightbar_mode'
            mode_file.write_text('')
            with patch.object(ctl, 'SYSFS_LIGHTBAR_MODE', mode_file):
                pl = ctl.PredatorLighting(brightness=8, state_path=state)
                self.assertTrue(pl.set_lightbar_mode('wave', speed=6))
                # mode 'wave' is 2, speed 6, brightness 8
                self.assertEqual(mode_file.read_text(), "2 6 8\n")

    def test_base_logo_sysfs(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend'), patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            state = Path(tmp) / 'settings.json'
            base_file = Path(tmp) / 'base_logo'
            base_file.write_text('')
            with patch.object(ctl, 'SYSFS_BASE_LOGO', base_file):
                pl = ctl.PredatorLighting(brightness=5, state_path=state)
                self.assertTrue(pl.set_base_logo(0x00, 0xAE, 0xC7))
                self.assertEqual(base_file.read_text(), "5 00aec7\n")


if __name__ == '__main__':
    unittest.main()
