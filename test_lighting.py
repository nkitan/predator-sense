"""Regression checks: python -m unittest -q test_lighting."""
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch, MagicMock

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
            self.assertEqual(packet[4], 0x05)
            self.assertEqual(packet[5], 3)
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


    def test_set_lightbar_color_without_explicit_brightness_keeps_existing_brightness(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend'), patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            state = Path(tmp) / 'settings.json'
            bar_file = Path(tmp) / 'lightbar'
            # Hardware/sysfs currently has brightness 4
            bar_file.write_text("4 000000 000000 000000 000000 000000 000000 000000\n")
            with patch.object(ctl, 'SYSFS_LIGHTBAR', bar_file):
                pl = ctl.PredatorLighting(state_path=state)
                # Setting color without explicit brightness
                self.assertTrue(pl.set_lightbar_uniform(255, 0, 0))
                # Must keep brightness 4 as is, not reset to default 9
                parts = bar_file.read_text().split()
                self.assertEqual(parts[0], "4")
                self.assertEqual(parts[1], "ff0000")

    def test_set_base_logo_color_without_explicit_brightness_keeps_existing_brightness(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend'), patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            state = Path(tmp) / 'settings.json'
            base_file = Path(tmp) / 'base_logo'
            # Hardware/sysfs currently has brightness 2
            base_file.write_text("2 00aec7\n")
            with patch.object(ctl, 'SYSFS_BASE_LOGO', base_file):
                pl = ctl.PredatorLighting(state_path=state)
                # Setting color without explicit brightness
                self.assertTrue(pl.set_base_logo(255, 0, 0))
                # Must keep brightness 2 as is
                self.assertEqual(base_file.read_text(), "2 ff0000\n")

    def test_independent_device_brightness_preserved_across_color_changes(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend'), patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            state = Path(tmp) / 'settings.json'
            bar_file = Path(tmp) / 'lightbar'
            bar_file.write_text("4 000000 000000 000000 000000 000000 000000 000000\n")
            base_file = Path(tmp) / 'base_logo'
            base_file.write_text("2 00aec7\n")
            with patch.object(ctl, 'SYSFS_LIGHTBAR', bar_file), \
                 patch.object(ctl, 'SYSFS_BASE_LOGO', base_file):
                # First, explicitly set keyboard brightness to 6
                pl = ctl.PredatorLighting(state_path=state)
                pl.set_keyboard_static(0, 0, 255, brightness=6)
                self.assertEqual(pl.get_device_brightness('keyboard'), 6)
                self.assertEqual(pl.get_device_brightness('lightbar'), 4)
                self.assertEqual(pl.get_device_brightness('base_logo'), 2)

                # Now set lightbar color without brightness
                pl.set_lightbar_uniform(0, 255, 0)
                # Lightbar brightness must remain 4
                self.assertEqual(bar_file.read_text().split()[0], "4")
                # Keyboard brightness must still be 6
                self.assertEqual(pl.get_device_brightness('keyboard'), 6)

                # Now set keyboard color without brightness
                pl.set_keyboard_static(255, 255, 0)
                # Keyboard brightness must still be 6
                self.assertEqual(pl.get_device_brightness('keyboard'), 6)

    def test_cover_logo_direct_hid_brightness_scaling(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend') as hid_backend_cls, \
             patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            mock_dev = MagicMock()
            hid_backend_cls.return_value.open_device.return_value = mock_dev
            state = Path(tmp) / 'settings.json'

            pl = ctl.PredatorLighting(state_path=state)
            # Set with brightness 10 (100% -> 100 in preamble)
            self.assertTrue(pl.set_cover_logo_uniform(0, 174, 199, brightness=10))

            # Verify preamble report sent to dev.send_feature
            # Expected preamble: [0x00, 0x08, 0x01, 0x01, 0x05, 100, 0x01, 0x00, 0x8B]
            preamble = mock_dev.send_feature.call_args_list[0][0][0]
            self.assertEqual(preamble[0], 0x00)
            self.assertEqual(preamble[1:8], bytes([0x08, 0x01, 0x01, 0x05, 100, 0x01, 0x00]))
            self.assertEqual(preamble[8], ctl.calc_checksum([0x08, 0x01, 0x01, 0x05, 100, 0x01, 0x00]))

            # Set with brightness 5 (50% -> 50 in preamble)
            mock_dev.send_feature.reset_mock()
            self.assertTrue(pl.set_cover_logo_uniform(255, 0, 0, brightness=5))
            preamble50 = mock_dev.send_feature.call_args_list[0][0][0]
            self.assertEqual(preamble50[1:8], bytes([0x08, 0x01, 0x01, 0x05, 50, 0x01, 0x00]))

            # Set color without explicit brightness -> keeps 5 (50%)
            mock_dev.send_feature.reset_mock()
            self.assertTrue(pl.set_cover_logo_uniform(0, 255, 0))
            preamble_kept = mock_dev.send_feature.call_args_list[0][0][0]
            self.assertEqual(preamble_kept[1:8], bytes([0x08, 0x01, 0x01, 0x05, 50, 0x01, 0x00]))

    def test_wallpaper_sync_creates_complete_lighting_theme(self):
        with tempfile.TemporaryDirectory() as tmp:
            from PIL import Image
            img_path = Path(tmp) / "test_wp.png"
            # Create a simple test image
            im = Image.new("RGB", (64, 64), color=(0, 174, 199))
            im.save(img_path)

            import wallpaper_sync
            theme = wallpaper_sync.create_lighting_theme_from_wallpaper(str(img_path))
            self.assertEqual(len(theme["keyboard_zones"]), 4)
            self.assertEqual(len(theme["lightbar_zones"]), 7)
            self.assertEqual(len(theme["cover_logo_zones"]), 3)
            self.assertEqual(len(theme["base_logo"]), 3)

            # Test sync_wallpaper call on PredatorLighting
            with patch.object(ctl, 'OpenRGBBackend') as orgb, \
                 patch.object(ctl, 'HIDBackend') as hid_backend, \
                 patch.object(ctl.time, 'sleep'):
                orgb.return_value.is_available.return_value = False
                mock_dev = MagicMock()
                hid_backend.return_value.open_device.return_value = mock_dev

                bar_file = Path(tmp) / 'lightbar'
                bar_file.write_text("5 000000 000000 000000 000000 000000 000000 000000\n")
                base_file = Path(tmp) / 'base_logo'
                base_file.write_text("5 00aec7\n")

                with patch.object(ctl, 'SYSFS_LIGHTBAR', bar_file), \
                     patch.object(ctl, 'SYSFS_BASE_LOGO', base_file):
                    pl = ctl.PredatorLighting(state_path=Path(tmp) / "settings.json")
                    self.assertTrue(pl.sync_wallpaper(str(img_path), preview=False))
                    self.assertTrue(bar_file.exists())
                    self.assertTrue(base_file.exists())

    def test_apply_brightness_updates_all_zones(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend') as hid_backend, \
             patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            mock_dev = MagicMock()
            hid_backend.return_value.open_device.return_value = mock_dev

            bar_file = Path(tmp) / 'lightbar'
            bar_file.write_text("5 000000 000000 000000 000000 000000 000000 000000\n")
            base_file = Path(tmp) / 'base_logo'
            base_file.write_text("5 00aec7\n")

            with patch.object(ctl, 'SYSFS_LIGHTBAR', bar_file), \
                 patch.object(ctl, 'SYSFS_BASE_LOGO', base_file):
                pl = ctl.PredatorLighting(state_path=Path(tmp) / "settings.json")
                self.assertTrue(pl.apply_brightness(10))
                self.assertEqual(bar_file.read_text().split()[0], "10")
                self.assertEqual(base_file.read_text().split()[0], "10")
                self.assertEqual(pl.brightness, 10)

    def test_lightbar_mode_does_not_fallback_to_darfon_when_ec_missing(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend') as hid_backend, \
             patch.object(ctl, 'SYSFS_LIGHTBAR_MODE', Path(tmp) / 'missing_mode'):
            orgb.return_value.is_available.return_value = False
            pl = ctl.PredatorLighting(state_path=Path(tmp) / "settings.json")
            self.assertFalse(pl.set_lightbar_mode('wave', speed=5))
            hid_backend.return_value.open_device.assert_not_called()

    def test_apply_brightness_uses_saved_colors_when_sysfs_is_zero(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend') as hid_backend, \
             patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            hid_backend.return_value.open_device.return_value = MagicMock()
            state = Path(tmp) / "settings.json"
            bar_file = Path(tmp) / 'lightbar'
            base_file = Path(tmp) / 'base_logo'
            bar_file.write_text("9 000000 000000 000000 000000 000000 000000 000000\n")
            base_file.write_text("9 000000\n")
            with patch.object(ctl, 'SYSFS_LIGHTBAR', bar_file), \
                 patch.object(ctl, 'SYSFS_BASE_LOGO', base_file):
                pl = ctl.PredatorLighting(state_path=state)
                pl.set_lightbar_uniform(255, 0, 128)
                pl.set_base_logo(0, 255, 64)
                # Simulate kernel module reload where sysfs resets to zeros
                bar_file.write_text("9 000000 000000 000000 000000 000000 000000 000000\n")
                base_file.write_text("9 000000\n")
                pl2 = ctl.PredatorLighting(state_path=state)
                pl2.apply_brightness(6)
                self.assertEqual(bar_file.read_text().split()[0], "6")
                self.assertEqual(bar_file.read_text().split()[1], "ff0080")
                self.assertEqual(base_file.read_text().strip(), "6 00ff40")

    def test_predator_sense_profiles_fans_and_toggles(self):
        import predator_sense as ps_mod
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp) / "acer-wmi"
            pp = base / "platform-profile" / "platform-profile-0"
            hw = base / "hwmon" / "hwmon12"
            ps_dir = base / "predator_sense"
            pp.mkdir(parents=True)
            hw.mkdir(parents=True)
            ps_dir.mkdir(parents=True)

            (pp / "choices").write_text("low-power quiet balanced balanced-performance performance\n")
            (pp / "profile").write_text("balanced\n")
            (hw / "fan1_input").write_text("2400\n")
            (hw / "fan2_input").write_text("2500\n")
            (hw / "temp1_input").write_text("61000\n")
            (hw / "temp2_input").write_text("50000\n")
            (hw / "temp3_input").write_text("55000\n")
            (ps_dir / "fan_speed").write_text("0,0\n")
            for t in ps_mod.SYSTEM_TOGGLES:
                (ps_dir / t).write_text("0\n")

            ps = ps_mod.PredatorSense(acer_wmi_base=base, lighting_base=Path(tmp) / "no-lighting")
            self.assertEqual(ps.get_thermal_profile(), "balanced")
            ok, _ = ps.set_thermal_profile("turbo")
            self.assertTrue(ok)
            self.assertEqual((pp / "profile").read_text().strip(), "performance")
            self.assertEqual(ps.get_thermal_profile(), "turbo")

            ok, _ = ps.set_fan_speed(70, 80)
            self.assertTrue(ok)
            self.assertEqual((ps_dir / "fan_speed").read_text().strip(), "70,80")

            ok, _ = ps.set_toggle("battery_limiter", True)
            self.assertTrue(ok)
            self.assertTrue(ps.get_toggle("battery_limiter"))

            tel = ps.get_telemetry(include_gpu=False)
            self.assertEqual(tel["cpu_temp_c"], 61.0)
            self.assertEqual(tel["cpu_fan_rpm"], 2400)
            self.assertEqual(tel["gpu_fan_rpm"], 2500)

    def test_tui_mounts_and_handles_interactions_headlessly(self):
        import asyncio
        import predator_tui
        import predator_sense as ps_mod

        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(ctl, 'OpenRGBBackend') as orgb, \
             patch.object(ctl, 'HIDBackend') as hid_backend, \
             patch.object(ctl.time, 'sleep'):
            orgb.return_value.is_available.return_value = False
            hid_backend.return_value.open_device.return_value = MagicMock()
            pl = ctl.PredatorLighting(state_path=Path(tmp) / "settings.json")
            ps = ps_mod.PredatorSense(acer_wmi_base=Path(tmp) / "none", lighting_base=Path(tmp) / "none2")

            async def _run():
                app = predator_tui.PredatorTUIApp(pl=pl, ps=ps)
                async with app.run_test(size=(120, 40)) as pilot:
                    await pilot.pause()
                    await pilot.press("2")
                    await pilot.press("3")
                    await pilot.press("4")
                    await pilot.press("1")
                    # Invalid hex should notify error without crashing
                    app.query_one("#base-color-input").value = "NOT_A_COLOR"
                    await pilot.click("#btn-apply-base")
                    await pilot.pause()

            asyncio.run(_run())


if __name__ == '__main__':
    unittest.main()
