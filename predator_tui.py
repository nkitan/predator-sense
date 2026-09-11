"""
Terminal User Interface (TUI) for Acer Predator Helios 16 Lighting Control.
Built with Textual. Provides live chassis visualization, zone color customization,
wallpaper/pywal synchronization, animation modes, and brightness control.
"""

import sys
import os
from typing import Optional, List, Tuple

from textual.app import App, ComposeResult
from textual.containers import Container, Horizontal, Vertical, Grid
from textual.widgets import (
    Header,
    Footer,
    Static,
    Button,
    Input,
    TabbedContent,
    TabPane,
    Label,
    Select,
)
from textual.reactive import reactive
from textual import on

from predator_ctl import (
    PredatorLighting,
    parse_color,
    EC_LIGHTBAR_MODES,
    DARFON_MODES,
    SunrexKeyboardModes,
)
import wallpaper_sync

PRESET_COLORS = [
    ("Predator Teal", "#00AEC7"),
    ("Cyber Red", "#FF1744"),
    ("Cyber Blue", "#2979FF"),
    ("Matrix Green", "#00E676"),
    ("Amber Gold", "#FFD600"),
    ("Deep Purple", "#AA00FF"),
    ("Ice White", "#FFFFFF"),
    ("Off / Black", "#000000"),
]


class ChassisVisualizer(Static):
    """Visual diagram of the laptop lighting zones with live colors."""

    lightbar_colors = reactive(["#00AEC7"] * 7)
    cover_colors = reactive(["#00AEC7"] * 3)
    kb_colors = reactive(["#00AEC7"] * 4)
    magkey_color = reactive("#00AEC7")
    base_color = reactive("#00AEC7")

    def render(self) -> str:
        lb = "".join(f"[{c}]████[/{c}]" for c in self.lightbar_colors)
        cv = (
            f"[{self.cover_colors[0]}]◄◄[/{self.cover_colors[0]}] "
            f"[{self.cover_colors[1]}]▼▼▼[/{self.cover_colors[1]}] "
            f"[{self.cover_colors[2]}]►►[/{self.cover_colors[2]}]"
        )
        kb = "".join(f"[{c}]██████[/{c}]" for c in self.kb_colors)
        mg = f"[{self.magkey_color}][W][A][S][D][/{self.magkey_color}]"
        bs = f"[{self.base_color}]████████[/{self.base_color}]"

        return (
            "╭───────────────────────── [bold cyan]CHASSIS LIGHTING MAP[/bold cyan] ─────────────────────────╮\n"
            f"│  [bold white]Rear Lightbar (7Z):[/bold white]  {lb}       │\n"
            f"│  [bold white]Cover Logo (3Z):[/bold white]     [dim]Left Horn[/dim] {cv} [dim]Right Horn[/dim]               │\n"
            f"│  [bold white]Keyboard (4Z):[/bold white]       {kb}             │\n"
            f"│  [bold white]MagKey 3.0 (WASD):[/bold white]   {mg}                                 │\n"
            f"│  [bold white]Base Logo (1Z):[/bold white]      {bs}                               │\n"
            "╰─────────────────────────────────────────────────────────────────────────────╯"
        )


class PredatorTUIApp(App):
    CSS = """
    Screen {
        background: #0f141c;
        color: #e0e6ed;
    }
    Header {
        background: #161e2b;
        color: #00aec7;
        text-style: bold;
    }
    Footer {
        background: #161e2b;
    }
    #visualizer-box {
        height: auto;
        margin: 1 2 0 2;
        border: heavy #00aec7;
        background: #131b26;
        padding: 0 1;
    }
    #master-controls {
        height: auto;
        margin: 1 2;
        padding: 0 1;
        background: #161e2b;
        border: solid #2a3b54;
    }
    .bright-row {
        height: auto;
        align: left middle;
    }
    .bright-label {
        margin: 1 1 0 0;
        text-style: bold;
    }
    #lbl-bright-val {
        margin: 1 2 0 0;
        min-width: 6;
    }
    .bright-btn {
        min-width: 4;
        margin: 0 1 0 0;
        height: 3;
    }
    .section-title {
        text-style: bold;
        color: #00aec7;
        margin: 1 0 0 0;
    }
    .preset-btn {
        margin: 0 1 1 0;
        min-width: 14;
    }
    .action-btn {
        margin: 1 1 0 0;
        min-width: 18;
    }
    .zone-input {
        width: 16;
        margin: 0 1 1 0;
    }
    .status-box {
        padding: 1;
        background: #1a2332;
        border: solid #2a3b54;
        margin: 1 0;
    }
    """

    TITLE = "Predator Helios 16 Lighting Control Suite"
    BINDINGS = [
        ("q", "quit", "Quit"),
        ("s", "sync_wallpaper", "Sync Wallpaper"),
        ("0", "lights_off", "Turn Off All"),
        ("t", "preset_teal", "Predator Teal"),
        ("+", "bright_up", "Brightness +"),
        ("=", "bright_up", "Brightness +"),
        ("-", "bright_down", "Brightness -"),
    ]

    def __init__(self, pl: Optional[PredatorLighting] = None):
        super().__init__()
        self.pl = pl or PredatorLighting()
        self.active_color_theme = None

    def compose(self) -> ComposeResult:
        yield Header(show_clock=True)
        yield Container(
            ChassisVisualizer(id="visualizer"),
            id="visualizer-box"
        )
        yield Container(
            Horizontal(
                Label("[bold cyan]Master Brightness:[/bold cyan] ", classes="bright-label"),
                Label(f"[bold white]{self.pl.brightness}/10[/bold white]", id="lbl-bright-val"),
                *[Button(str(b), id=f"btn-bright-{b}", classes="bright-btn") for b in range(11)],
                classes="bright-row",
            ),
            id="master-controls"
        )

        with TabbedContent():
            with TabPane("Dashboard & Presets", id="tab-dash"):
                yield Label("[bold cyan]Quick Presets:[/bold cyan]")
                with Horizontal():
                    for name, hex_code in PRESET_COLORS:
                        yield Button(name, id=f"btn-preset-{hex_code.lstrip('#')}", classes="preset-btn")
                
                yield Label("[bold cyan]Wallpaper Color Sync (pywal):[/bold cyan]", classes="section-title")
                with Horizontal():
                    yield Button("Sync Active Wallpaper", id="btn-sync-wp", variant="primary", classes="action-btn")
                    yield Button("Turn All Off", id="btn-turn-off", variant="error", classes="action-btn")
                yield Static(id="wp-status", classes="status-box")

            with TabPane("Zone Colors", id="tab-zones"):
                yield Label("[bold cyan]Keyboard (4 Zones - Left to Right):[/bold cyan]", classes="section-title")
                with Horizontal():
                    yield Input(placeholder="Zone 1", value="#00AEC7", id="kb-z1", classes="zone-input")
                    yield Input(placeholder="Zone 2", value="#00AEC7", id="kb-z2", classes="zone-input")
                    yield Input(placeholder="Zone 3", value="#00AEC7", id="kb-z3", classes="zone-input")
                    yield Input(placeholder="Zone 4", value="#00AEC7", id="kb-z4", classes="zone-input")
                    yield Button("Apply KB", id="btn-apply-kb", variant="primary")

                yield Label("[bold cyan]MagKey 3.0 (WASD Cluster):[/bold cyan]", classes="section-title")
                with Horizontal():
                    yield Input(placeholder="WASD Color", value="#00AEC7", id="magkey-input", classes="zone-input")
                    yield Button("Apply MagKey", id="btn-apply-magkey", variant="primary")

                yield Label("[bold cyan]Rear Lightbar (7 Zones):[/bold cyan]", classes="section-title")
                with Horizontal():
                    for i in range(1, 8):
                        yield Input(placeholder=f"Z{i}", value="#00AEC7", id=f"lb-z{i}", classes="zone-input")
                    yield Button("Apply Bar", id="btn-apply-lb", variant="primary")

                yield Label("[bold cyan]Cover Logo (Left Wing, Center, Right Wing):[/bold cyan]", classes="section-title")
                with Horizontal():
                    yield Input(placeholder="Left", value="#00AEC7", id="cv-z1", classes="zone-input")
                    yield Input(placeholder="Center", value="#00AEC7", id="cv-z2", classes="zone-input")
                    yield Input(placeholder="Right", value="#00AEC7", id="cv-z3", classes="zone-input")
                    yield Button("Apply Cover", id="btn-apply-cv", variant="primary")

                yield Label("[bold cyan]Base Logo (Chassis):[/bold cyan]", classes="section-title")
                with Horizontal():
                    yield Input(placeholder="Base Color", value="#00AEC7", id="base-color-input", classes="zone-input")
                    yield Button("Apply Base", id="btn-apply-base", variant="primary")

            with TabPane("Dynamic Animations", id="tab-modes"):
                yield Label("[bold cyan]Rear Lightbar Dynamic Effect:[/bold cyan]")
                with Horizontal():
                    for m in list(EC_LIGHTBAR_MODES.keys())[:6]:
                        yield Button(m.capitalize(), id=f"btn-lb-mode-{m}", classes="preset-btn")

                yield Label("[bold cyan]Cover Logo Dynamic Effect:[/bold cyan]", classes="section-title")
                with Horizontal():
                    for m in list(DARFON_MODES.keys())[:5]:
                        yield Button(m.capitalize(), id=f"btn-cv-mode-{m}", classes="preset-btn")

                yield Label("[bold cyan]Keyboard Dynamic Effect:[/bold cyan]", classes="section-title")
                with Horizontal():
                    for m in ("breathing", "wave", "zoom", "shifter", "neon", "matrix", "rainbow"):
                        yield Button(m.capitalize(), id=f"btn-kb-mode-{m}", classes="preset-btn")

            with TabPane("Hardware Info", id="tab-info"):
                info_text = (
                    f"[bold white]Active Backend:[/bold white] {self.pl.backend.__class__.__name__}\n"
                    f"[bold white]Kernel Driver (EC/WMI):[/bold white] {'Available (/sys/devices/platform/predator-lighting)' if os.path.exists('/sys/devices/platform/predator-lighting') else 'Not loaded (load with sudo ./install.sh)'}\n"
                    f"[bold white]Keyboard Controller:[/bold white] Sunrex USB MCU (0x05AF:0x666A)\n"
                    f"[bold white]Cover Logo Controller:[/bold white] Darfon USB MCU (0x0D62:0xBA51)\n"
                    f"[bold white]Chassis Lightbar / Base Logo:[/bold white] EC ACPI Gaming WMI & Sysfs\n"
                    f"[bold white]Persistent Settings:[/bold white] {self.pl.state_path}\n"
                )
                yield Static(info_text, classes="status-box")

        yield Footer()

    def on_mount(self) -> None:
        self.refresh_visualizer()
        self.update_wallpaper_status()

    def refresh_visualizer(self) -> None:
        vis = self.query_one("#visualizer", ChassisVisualizer)
        # Read colors from inputs or defaults
        try:
            vis.kb_colors = [
                self.query_one("#kb-z1", Input).value,
                self.query_one("#kb-z2", Input).value,
                self.query_one("#kb-z3", Input).value,
                self.query_one("#kb-z4", Input).value,
            ]
            vis.magkey_color = self.query_one("#magkey-input", Input).value
            vis.lightbar_colors = [
                self.query_one(f"#lb-z{i}", Input).value for i in range(1, 8)
            ]
            vis.cover_colors = [
                self.query_one(f"#cv-z{i}", Input).value for i in range(1, 4)
            ]
            vis.base_color = self.query_one("#base-color-input", Input).value
            vis.refresh()
        except Exception:
            pass

    def update_wallpaper_status(self) -> None:
        try:
            detected = wallpaper_sync.detect_desktop_wallpaper()
            txt = (
                f"[bold green]Active Wallpaper Detected:[/bold green] {detected or 'None detected'}\n"
                f"Press [bold cyan]Sync Active Wallpaper[/bold cyan] (or shortcut [bold cyan]'s'[/bold cyan]) to adapt all laptop lights automatically."
            )
            self.query_one("#wp-status", Static).update(txt)
        except Exception:
            pass

    def set_master_brightness(self, val: int) -> None:
        self.pl.apply_brightness(val)
        try:
            lbl = self.query_one("#lbl-bright-val", Label)
            lbl.update(f"[bold white]{val}/10[/bold white]")
        except Exception:
            pass
        self.notify(f"Brightness set to {val}/10 across all devices.")

    def action_bright_up(self) -> None:
        self.set_master_brightness(min(10, self.pl.brightness + 1))

    def action_bright_down(self) -> None:
        self.set_master_brightness(max(0, self.pl.brightness - 1))

    @on(Button.Pressed)
    def handle_button_press(self, event: Button.Pressed) -> None:
        btn_id = event.button.id or ""

        # Presets
        if btn_id.startswith("btn-preset-"):
            hex_code = f"#{btn_id.split('-')[-1]}"
            self.apply_all_color(hex_code)

        # Brightness
        elif btn_id.startswith("btn-bright-"):
            val = int(btn_id.split("-")[-1])
            self.set_master_brightness(val)

        # Wallpaper Sync
        elif btn_id == "btn-sync-wp":
            self.action_sync_wallpaper()

        # Turn off all
        elif btn_id == "btn-turn-off":
            self.action_lights_off()

        # Apply KB
        elif btn_id == "btn-apply-kb":
            z = [
                parse_color(self.query_one(f"#kb-z{i}", Input).value)
                for i in range(1, 5)
            ]
            self.pl.set_keyboard_zones(z)
            self.refresh_visualizer()
            self.notify("Keyboard zones applied.")

        # Apply MagKey
        elif btn_id == "btn-apply-magkey":
            r, g, b = parse_color(self.query_one("#magkey-input", Input).value)
            self.pl.set_magkey_cluster(r, g, b)
            self.refresh_visualizer()
            self.notify("MagKey 3.0 (WASD) applied.")

        # Apply Lightbar
        elif btn_id == "btn-apply-lb":
            z = [
                parse_color(self.query_one(f"#lb-z{i}", Input).value)
                for i in range(1, 8)
            ]
            self.pl.set_lightbar_7zones(z)
            self.refresh_visualizer()
            self.notify("Rear Lightbar 7 zones applied.")

        # Apply Cover
        elif btn_id == "btn-apply-cv":
            z = [
                parse_color(self.query_one(f"#cv-z{i}", Input).value)
                for i in range(1, 4)
            ]
            self.pl.set_cover_logo_3zones(z)
            self.refresh_visualizer()
            self.notify("Cover Logo 3 zones applied.")

        # Apply Base
        elif btn_id == "btn-apply-base":
            r, g, b = parse_color(self.query_one("#base-color-input", Input).value)
            self.pl.set_base_logo(r, g, b)
            self.refresh_visualizer()
            self.notify("Base Logo applied.")

        # Lightbar Mode
        elif btn_id.startswith("btn-lb-mode-"):
            m = btn_id.replace("btn-lb-mode-", "")
            self.pl.set_lightbar_mode(m)
            self.notify(f"Rear Lightbar mode set to {m}.")

        # Cover Logo Mode
        elif btn_id.startswith("btn-cv-mode-"):
            m = btn_id.replace("btn-cv-mode-", "")
            self.pl.set_cover_logo_mode(m)
            self.notify(f"Cover Logo mode set to {m}.")

        # Keyboard Mode
        elif btn_id.startswith("btn-kb-mode-"):
            m = btn_id.replace("btn-kb-mode-", "")
            self.pl.set_keyboard_mode(m)
            self.notify(f"Keyboard mode set to {m}.")

    def apply_all_color(self, hex_code: str) -> None:
        r, g, b = parse_color(hex_code)
        self.pl.set_all(r, g, b)

        # Update input fields
        for i in range(1, 5):
            self.query_one(f"#kb-z{i}", Input).value = hex_code
        self.query_one("#magkey-input", Input).value = hex_code
        for i in range(1, 8):
            self.query_one(f"#lb-z{i}", Input).value = hex_code
        for i in range(1, 4):
            self.query_one(f"#cv-z{i}", Input).value = hex_code
        self.query_one("#base-color-input", Input).value = hex_code

        self.refresh_visualizer()
        self.notify(f"All lighting set to {hex_code}")

    def action_sync_wallpaper(self) -> None:
        try:
            theme = wallpaper_sync.create_lighting_theme_from_wallpaper()
            kb_hex = [wallpaper_sync.rgb_to_hex(*c) for c in theme["keyboard_zones"]]
            lb_hex = [wallpaper_sync.rgb_to_hex(*c) for c in theme["lightbar_zones"]]
            cv_hex = [wallpaper_sync.rgb_to_hex(*c) for c in theme["cover_logo_zones"]]
            magkey_hex = wallpaper_sync.rgb_to_hex(*theme["primary"])
            base_hex = wallpaper_sync.rgb_to_hex(*theme["base_logo"])

            # Set hardware using sync_wallpaper (covers cover logo, keyboard, magkey, lightbar, base logo)
            self.pl.sync_wallpaper(preview=False)

            # Update inputs
            for i, h in enumerate(kb_hex, 1):
                self.query_one(f"#kb-z{i}", Input).value = h
            self.query_one("#magkey-input", Input).value = magkey_hex
            for i, h in enumerate(lb_hex, 1):
                self.query_one(f"#lb-z{i}", Input).value = h
            for i, h in enumerate(cv_hex, 1):
                self.query_one(f"#cv-z{i}", Input).value = h
            self.query_one("#base-color-input", Input).value = base_hex

            self.refresh_visualizer()
            self.notify(f"Synced with wallpaper: {os.path.basename(theme['wallpaper'])}")
        except Exception as e:
            self.notify(f"Wallpaper sync error: {e}", severity="error")

    def action_lights_off(self) -> None:
        self.apply_all_color("#000000")

    def action_preset_teal(self) -> None:
        self.apply_all_color("#00AEC7")


def run_tui(pl: Optional[PredatorLighting] = None):
    app = PredatorTUIApp(pl=pl)
    app.run()


if __name__ == "__main__":
    run_tui()
