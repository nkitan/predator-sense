"""
Wallpaper Color Extraction & Lighting Sync for Acer Predator Helios 16.
Uses pywal or Pillow to extract dominant color palettes from the active desktop wallpaper
and maps them smoothly to the laptop's lighting zones (Keyboard 4Z, Rear Lightbar 7Z,
Cover Logo 3Z, Base Logo).
"""

import os
import re
import sys
import json
import subprocess
from pathlib import Path
from typing import List, Tuple, Dict, Any, Optional

RGBColor = Tuple[int, int, int]


def hex_to_rgb(hex_str: str) -> RGBColor:
    hex_str = hex_str.strip().lstrip("#")
    if len(hex_str) == 3:
        hex_str = "".join(c * 2 for c in hex_str)
    return int(hex_str[0:2], 16), int(hex_str[2:4], 16), int(hex_str[4:6], 16)


def rgb_to_hex(r: int, g: int, b: int) -> str:
    return f"#{r:02X}{g:02X}{b:02X}"


def interpolate_color(c1: RGBColor, c2: RGBColor, factor: float) -> RGBColor:
    """Linear interpolation between two RGB colors (factor: 0.0 to 1.0)."""
    factor = max(0.0, min(1.0, factor))
    return (
        int(round(c1[0] + (c2[0] - c1[0]) * factor)),
        int(round(c1[1] + (c2[1] - c1[1]) * factor)),
        int(round(c1[2] + (c2[2] - c1[2]) * factor)),
    )


def generate_gradient(colors: List[RGBColor], count: int) -> List[RGBColor]:
    """Generates an N-step gradient across a list of key colors."""
    if not colors:
        return [(0, 174, 199)] * count
    if len(colors) == 1 or count <= 1:
        return [colors[0]] * count

    result = []
    num_segments = len(colors) - 1
    for i in range(count):
        pos = (i / (count - 1)) * num_segments
        idx = min(int(pos), num_segments - 1)
        factor = pos - idx
        result.append(interpolate_color(colors[idx], colors[idx + 1], factor))
    return result


def detect_desktop_wallpaper() -> Optional[str]:
    """
    Auto-detects the currently active desktop wallpaper on Linux (GNOME, KDE, XFCE,
    Hyprland/Sway, feh) or Windows.
    """
    # 1. Windows detection
    if sys.platform.startswith("win"):
        try:
            import winreg
            key = winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Control Panel\Desktop")
            val, _ = winreg.QueryValueEx(key, "Wallpaper")
            if val and os.path.exists(val):
                return val
        except Exception:
            pass
        return None

    # 2. Linux GNOME / Cinnamon / MATE
    try:
        cmd = ["gsettings", "get", "org.gnome.desktop.background", "picture-uri"]
        out = subprocess.check_output(cmd, stderr=subprocess.DEVNULL).decode().strip().strip("'\" ")
        if not out or out == "file://":
            cmd = ["gsettings", "get", "org.gnome.desktop.background", "picture-uri-dark"]
            out = subprocess.check_output(cmd, stderr=subprocess.DEVNULL).decode().strip().strip("'\" ")
        if out.startswith("file://"):
            raw_path = out[7:]
            # Handle GNOME dynamic wallpaper XML
            if raw_path.endswith(".xml") and os.path.exists(raw_path):
                xml_txt = Path(raw_path).read_text(errors="ignore")
                matches = re.findall(r"<file>(.*?)</file>", xml_txt)
                for f in matches:
                    if os.path.exists(f):
                        return f
            if os.path.exists(raw_path):
                return raw_path
    except Exception:
        pass

    # 3. Linux KDE Plasma
    plasma_cfg = Path.home() / ".config" / "plasma-org.kde.plasma.desktop-appletsrc"
    if plasma_cfg.exists():
        try:
            txt = plasma_cfg.read_text(errors="ignore")
            matches = re.findall(r"Image=(file://)?(/[^\n\r]+)", txt)
            for _, path in reversed(matches):
                if os.path.exists(path) and not path.endswith(".directory"):
                    return path
        except Exception:
            pass

    # 4. Sway / Hyprland (swww, hyprpaper)
    try:
        swww_out = subprocess.check_output(["swww", "query"], stderr=subprocess.DEVNULL).decode()
        m = re.search(r"image:\s*(/[^\s]+)", swww_out)
        if m and os.path.exists(m.group(1)):
            return m.group(1)
    except Exception:
        pass

    try:
        hypr_out = subprocess.check_output(["hyprctl", "hyprpaper", "listloaded"], stderr=subprocess.DEVNULL).decode()
        for line in hypr_out.splitlines():
            p = line.strip()
            if os.path.exists(p):
                return p
    except Exception:
        pass

    # 5. Feh wallpaper
    feh_file = Path.home() / ".fehbg"
    if feh_file.exists():
        try:
            txt = feh_file.read_text(errors="ignore")
            m = re.search(r"feh\s+.*?'(/[^']+)'", txt)
            if m and os.path.exists(m.group(1)):
                return m.group(1)
        except Exception:
            pass

    # 6. Check pywal cached wallpaper
    wal_cache = Path.home() / ".cache" / "wal" / "colors.json"
    if wal_cache.exists():
        try:
            data = json.loads(wal_cache.read_text())
            wp = data.get("wallpaper")
            if wp and os.path.exists(wp):
                return wp
        except Exception:
            pass

    return None


def get_wallpaper_palette(wallpaper_path: Optional[str] = None) -> Tuple[str, List[RGBColor]]:
    """
    Extracts color palette from the given wallpaper path or current desktop wallpaper.
    Returns (resolved_wallpaper_path, list_of_rgb_colors).
    """
    resolved_path = wallpaper_path
    if not resolved_path:
        resolved_path = detect_desktop_wallpaper()

    # Check if ~/.cache/wal/colors.json matches or is available
    wal_json = Path.home() / ".cache" / "wal" / "colors.json"
    if wal_json.exists():
        try:
            data = json.loads(wal_json.read_text())
            cached_wp = data.get("wallpaper")
            # If no path given or matches cached wallpaper, use cached pywal colors
            if not resolved_path or (cached_wp and os.path.abspath(cached_wp) == os.path.abspath(resolved_path)):
                colors = [hex_to_rgb(data["colors"][f"color{i}"]) for i in range(16) if f"color{i}" in data["colors"]]
                if colors:
                    return cached_wp or "pywal-cache", colors
        except Exception:
            pass

    # If wallpaper path is still None, error
    if not resolved_path or not os.path.exists(resolved_path):
        raise FileNotFoundError(
            "Could not detect active desktop wallpaper. "
            "Please specify the path directly: predator_ctl.py --wallpaper /path/to/image.jpg"
        )

    # 1. Try pywal Python package
    try:
        import pywal
        data = pywal.colors.get(resolved_path)
        colors_dict = data.get("colors", {})
        colors = [hex_to_rgb(colors_dict[f"color{i}"]) for i in range(16) if f"color{i}" in colors_dict]
        if colors:
            return resolved_path, colors
    except Exception:
        pass

    # 2. Try pywal CLI (wal)
    try:
        subprocess.run(["wal", "-i", resolved_path, "-s", "-t", "-n", "-q"], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if wal_json.exists():
            data = json.loads(wal_json.read_text())
            colors = [hex_to_rgb(data["colors"][f"color{i}"]) for i in range(16) if f"color{i}" in data["colors"]]
            if colors:
                return resolved_path, colors
    except Exception:
        pass

    # 3. Fallback: Pillow quantization
    try:
        from PIL import Image
        im = Image.open(resolved_path).convert("RGB")
        im = im.resize((128, 128))
        q = im.quantize(colors=16)
        raw_pal = q.getpalette()[:48]
        colors = [tuple(raw_pal[i * 3 : (i + 1) * 3]) for i in range(16)]  # type: ignore
        return resolved_path, colors
    except Exception as e:
        raise RuntimeError(f"Failed to extract colors from {resolved_path}: {e}")


def create_lighting_theme_from_wallpaper(wallpaper_path: Optional[str] = None) -> Dict[str, Any]:
    """
    Extracts wallpaper colors and generates a tailored lighting scheme for
    the Acer Predator Helios 16.
    """
    wp_path, palette = get_wallpaper_palette(wallpaper_path)

    # In standard pywal palette:
    # color0: dark background
    # color1..color6: primary accent colors
    # color7: light foreground
    # color8..color14: brighter variants

    accents = [c for i, c in enumerate(palette) if i in (1, 2, 3, 4, 5, 6)]
    if not accents:
        accents = palette[:6] if len(palette) >= 6 else [(0, 174, 199)] * 6

    # Sort accents by saturation/brightness to avoid muddy colors
    def color_richness(c: RGBColor) -> float:
        r, g, b = c
        max_c = max(r, g, b)
        min_c = min(r, g, b)
        sat = (max_c - min_c) / max(1, max_c)
        val = max_c / 255.0
        return sat * 0.7 + val * 0.3

    sorted_accents = sorted(accents, key=color_richness, reverse=True)
    primary = sorted_accents[0] if len(sorted_accents) > 0 else (0, 174, 199)
    secondary = sorted_accents[1] if len(sorted_accents) > 1 else primary
    tertiary = sorted_accents[2] if len(sorted_accents) > 2 else secondary
    quaternary = sorted_accents[3] if len(sorted_accents) > 3 else tertiary

    # 1. Keyboard 4 Zones: Harmonious 4-color gradient
    kb_zones = generate_gradient([primary, secondary, tertiary, quaternary], 4)

    # 2. Rear Lightbar 7 Zones: Full continuous back gradient
    lightbar_zones = generate_gradient([primary, secondary, tertiary, primary], 7)

    # 3. Cover Logo 3 Zones:
    # Left Wing, Center Crown, Right Wing
    cover_logo_zones = [secondary, primary, secondary]

    # 4. Base Logo:
    # Prominent Primary Accent
    base_logo = primary

    return {
        "wallpaper": wp_path,
        "palette": palette,
        "keyboard_zones": kb_zones,
        "lightbar_zones": lightbar_zones,
        "cover_logo_zones": cover_logo_zones,
        "base_logo": base_logo,
        "primary": primary,
        "secondary": secondary,
    }


def render_swatch(rgb: RGBColor, label: str = "") -> str:
    """Renders a 24-bit ANSI truecolor swatch string for terminal display."""
    r, g, b = rgb
    hex_code = rgb_to_hex(r, g, b)
    return f"\033[48;2;{r};{g};{b}m\033[38;2;255;255;255m  {label:^5}  \033[0m {hex_code}"
