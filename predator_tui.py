"""
PredatorSense Linux Control Center (TUI) for Acer Predator Helios 16 (PH16-72).
Built with Textual. Complete PredatorSense replacement providing:
  - Live Telemetry & Scenario / Thermal Profiles (Eco, Quiet, Balanced, Performance, Turbo)
  - Fan Control (Auto, Max, Custom CPU/GPU %) & live RPM monitoring
  - Pulsar Lighting Studio (Live Chassis Visualizer, 7Z Lightbar, 3Z Cover Logo,
    4Z Keyboard, Individual MagKey WASD, Base Logo, Dynamic Effects with Speed, Wallpaper Sync)
  - System Hardware Settings (Battery 80% Limiter, LCD Overdrive, USB Charging,
    Backlight Timeout, Boot Sound, Battery Calibration) & Driver Diagnostics
"""

import os
from typing import Optional, List, Tuple, Dict, Any

from textual.app import App, ComposeResult
from textual.containers import Container, Horizontal, Vertical, VerticalScroll, Grid
from textual.widgets import (
    Header,
    Footer,
    Static,
    Button,
    Input,
    TabbedContent,
    TabPane,
    Label,
    Switch,
)
from textual.reactive import reactive
from textual import on

from predator_ctl import (
    PredatorLighting,
    parse_color,
    EC_LIGHTBAR_MODES,
    DARFON_MODES,
    KEYBOARD_MODES,
)
from predator_sense import (
    PredatorSense,
    PROFILE_META,
    SYSTEM_TOGGLES,
)
import wallpaper_sync


PRESET_COLORS: List[Tuple[str, str]] = [
    ("Predator Cyan", "#00D4FF"),
    ("Predator Teal", "#00AEC7"),
    ("Turbo Red", "#FF1744"),
    ("Cyber Blue", "#2979FF"),
    ("Matrix Green", "#00E676"),
    ("Amber Gold", "#FFB300"),
    ("Hyper Violet", "#AA00FF"),
    ("Synth Pink", "#FF2A85"),
    ("Ice White", "#FFFFFF"),
    ("All Off", "#000000"),
]

KB_EFFECT_BUTTONS = [
    "static", "breathing", "wave", "zoom", "shifter", "neon",
    "rainbow", "ripple", "matrix", "meteor", "twinkle", "snake",
    "fireball", "snow", "heartbeat", "mag_static", "mag_wave", "mag_neon",
]


def _rgb_to_hex(rgb: Tuple[int, int, int]) -> str:
    return f"#{rgb[0]:02X}{rgb[1]:02X}{rgb[2]:02X}"


def _make_bar(pct: Optional[float], width: int = 18, color: str = "#00D4FF") -> str:
    if pct is None:
        return f"[dim]{'░' * width}[/dim] N/A"
    clamped = max(0.0, min(100.0, pct))
    filled = int(round((clamped / 100.0) * width))
    return f"[{color}]{'█' * filled}[/{color}][#263245]{'░' * (width - filled)}[/#263245] [bold]{clamped:4.0f}%[/bold]"


def _temp_color(temp: Optional[float]) -> str:
    if temp is None:
        return "#7A8CA5"
    if temp >= 85:
        return "#FF2E54"
    if temp >= 70:
        return "#FFB300"
    return "#00E676"


class TelemetryStrip(Static):
    """Compact live status bar showing active profile, temps, fans, battery, and driver health."""

    telemetry: reactive[Dict[str, Any]] = reactive(dict, always_update=True)
    diagnostics: reactive[Dict[str, Any]] = reactive(dict, always_update=True)

    def render(self) -> str:
        t = self.telemetry or {}
        d = self.diagnostics or {}

        prof = (t.get("profile") or "unknown").lower()
        pmeta = PROFILE_META.get(prof, {"label": prof.upper(), "color": "#00D4FF"})
        p_badge = f"[bold {pmeta['color']}]● {pmeta['label'].upper()}[/bold {pmeta['color']}]"

        cpu_t = t.get("cpu_temp_c")
        gpu_t = t.get("gpu_temp_c")
        cpu_tc = _temp_color(cpu_t)
        gpu_tc = _temp_color(gpu_t)
        cpu_str = f"[{cpu_tc}]{cpu_t:.0f}°C[/{cpu_tc}]" if cpu_t is not None else "[dim]--°C[/dim]"
        gpu_str = f"[{gpu_tc}]{gpu_t:.0f}°C[/{gpu_tc}]" if gpu_t is not None else "[dim]--°C[/dim]"

        f1 = t.get("cpu_fan_rpm")
        f2 = t.get("gpu_fan_rpm")
        fans_str = f"{f1 if f1 is not None else '--'}/{f2 if f2 is not None else '--'} RPM"

        bat = t.get("battery_pct")
        bat_str = f"{bat}%" if bat is not None else "--%"
        if t.get("ac_online"):
            bat_str += " ⚡"

        ec_ok = d.get("ec_lighting_loaded", False) and d.get("ec_lighting_writable", False)
        ec_pill = "[bold #00E676]EC:OK[/bold #00E676]" if ec_ok else (
            "[bold #FFB300]EC:RO[/bold #FFB300]" if d.get("ec_lighting_loaded") else "[bold #FF2E54]EC:OFF[/bold #FF2E54]"
        )
        ls_ok = d.get("linuwu_sense_loaded", False) and d.get("linuwu_sense_writable", False)
        ls_pill = "[bold #00E676]SENSE:OK[/bold #00E676]" if ls_ok else (
            "[bold #FFB300]SENSE:RO[/bold #FFB300]" if d.get("linuwu_sense_loaded") else "[bold #FF2E54]SENSE:OFF[/bold #FF2E54]"
        )

        return (
            f"  {p_badge}   │   "
            f"[bold]CPU[/bold] {cpu_str}   "
            f"[bold]GPU[/bold] {gpu_str}   │   "
            f"[bold]FANS[/bold] [#00D4FF]{fans_str}[/#00D4FF]   │   "
            f"[bold]BAT[/bold] {bat_str}   │   "
            f"{ec_pill}  {ls_pill}"
        )


class ChassisVisualizer(Static):
    """Live visual diagram of all PH16-72 lighting zones."""

    lightbar_colors = reactive(["#00AEC7"] * 7)
    cover_colors = reactive(["#00AEC7"] * 3)
    kb_colors = reactive(["#00AEC7"] * 4)
    magkey_colors = reactive(["#00AEC7"] * 4)
    base_color = reactive("#00AEC7")

    def render(self) -> str:
        lb_blocks = " ".join(f"[{c}]████[/{c}]" for c in self.lightbar_colors)
        cv = (
            f"[{self.cover_colors[0]}]◄◄[/{self.cover_colors[0]}] "
            f"[{self.cover_colors[1]}]▼▼▼[/{self.cover_colors[1]}] "
            f"[{self.cover_colors[2]}]►►[/{self.cover_colors[2]}]"
        )
        kb_blocks = " ".join(f"[{c}]███████[/{c}]" for c in self.kb_colors)
        w, a, s, d = self.magkey_colors
        mg = f"[{w}][W][/{w}] [{a}][A][/{a}] [{s}][S][/{s}] [{d}][D][/{d}]"
        bs = f"[{self.base_color}]████████████[/{self.base_color}]"

        return (
            "[bold #00D4FF]CHASSIS LIGHTING MAP[/bold #00D4FF]\n"
            f"  [bold]Rear Lightbar (7Z)[/bold]   {lb_blocks}\n"
            f"  [bold]Cover Logo    (3Z)[/bold]   [dim]Left[/dim] {cv} [dim]Right[/dim]\n"
            f"  [bold]Keyboard      (4Z)[/bold]   {kb_blocks}\n"
            f"  [bold]MagKey 3.0  (WASD)[/bold]   {mg}\n"
            f"  [bold]Base Logo     (1Z)[/bold]   {bs}  [dim](below display / near keyboard)[/dim]"
        )


class PredatorTUIApp(App):
    CSS = """
    Screen {
        background: #090D14;
        color: #E2E8F0;
    }
    Header {
        background: #0F1623;
        color: #00D4FF;
        text-style: bold;
    }
    Footer {
        background: #0F1623;
        color: #94A3B8;
    }
    #telemetry-strip {
        height: 3;
        content-align: left middle;
        background: #111927;
        border-bottom: solid #1E2D42;
        padding: 0 1;
    }
    TabbedContent {
        height: 1fr;
    }
    Tabs {
        background: #0F1623;
    }
    Tab.-active {
        color: #00D4FF;
        text-style: bold;
    }
    .panel {
        background: #111827;
        border: solid #1E2D42;
        padding: 1 2;
        margin: 0 0 1 0;
        height: auto;
    }
    .panel-accent {
        background: #111827;
        border: heavy #00D4FF;
        padding: 1 2;
        margin: 0 0 1 0;
        height: auto;
    }
    .panel-warn {
        background: #23171B;
        border: solid #FF2E54;
        color: #FCA5A5;
        padding: 1 2;
        margin: 0 0 1 0;
        height: auto;
    }
    .section-title {
        color: #00D4FF;
        text-style: bold;
        margin: 0 0 1 0;
    }
    .sub-title {
        color: #94A3B8;
        text-style: bold;
        margin: 1 0 0 0;
    }
    #profile-row {
        height: auto;
        margin: 0 0 1 0;
    }
    .profile-btn {
        width: 1fr;
        min-width: 14;
        margin: 0 1 0 0;
        height: 3;
    }
    .profile-btn.-active-profile {
        background: #00AEC7;
        color: #090D14;
        text-style: bold;
    }
    #telemetry-grid {
        grid-size: 2;
        grid-gutter: 1 2;
        height: auto;
        margin: 0 0 1 0;
    }
    .metric-card {
        background: #111827;
        border: solid #1E2D42;
        padding: 1 2;
        height: auto;
    }
    .btn-row {
        height: auto;
        margin: 0 0 1 0;
    }
    .preset-btn {
        margin: 0 1 1 0;
        min-width: 15;
    }
    .bright-btn {
        min-width: 4;
        width: 5;
        margin: 0 1 0 0;
    }
    .bright-btn.-active-bright {
        background: #00D4FF;
        color: #090D14;
        text-style: bold;
    }
    .speed-btn {
        min-width: 4;
        width: 5;
        margin: 0 1 0 0;
    }
    .speed-btn.-active-speed {
        background: #00D4FF;
        color: #090D14;
        text-style: bold;
    }
    .zone-input {
        width: 13;
        margin: 0 1 0 0;
    }
    .zone-input-sm {
        width: 11;
        margin: 0 1 0 0;
    }
    .fan-step-btn {
        min-width: 6;
        margin: 0 1 0 0;
    }
    .fan-val-label {
        width: 14;
        content-align: center middle;
        text-style: bold;
        color: #00D4FF;
        margin: 1 1 0 0;
    }
    .toggle-row {
        height: 3;
        align: left middle;
        padding: 0 1;
        margin: 0 0 1 0;
        background: #161F30;
        border: solid #1E2D42;
    }
    .toggle-text {
        width: 1fr;
        margin: 0 2 0 1;
    }
    .effect-grid {
        grid-size: 6;
        grid-gutter: 1 1;
        height: auto;
        margin: 0 0 1 0;
    }
    .effect-btn {
        width: 1fr;
        min-width: 12;
    }
    """

    TITLE = "PREDATOR SENSE  •  Helios 16 (PH16-72)"
    SUB_TITLE = "Thermal • Fans • Pulsar RGB • System"

    BINDINGS = [
        ("q", "quit", "Quit"),
        ("1", "switch_tab('tab-dashboard')", "Dashboard"),
        ("2", "switch_tab('tab-fans')", "Fans"),
        ("3", "switch_tab('tab-lighting')", "Lighting"),
        ("4", "switch_tab('tab-system')", "System"),
        ("s", "sync_wallpaper", "Wallpaper Sync"),
        ("t", "preset_teal", "Predator Teal"),
        ("0", "lights_off", "Lights Off"),
        ("+", "bright_up", "Bright +"),
        ("=", "bright_up", "Bright +"),
        ("-", "bright_down", "Bright -"),
        ("r", "refresh_now", "Refresh"),
    ]

    def __init__(
        self,
        pl: Optional[PredatorLighting] = None,
        ps: Optional[PredatorSense] = None,
    ):
        super().__init__()
        self.pl = pl or PredatorLighting()
        self.ps = ps or PredatorSense()
        self.anim_speed = 5
        self.cpu_fan_target = 50
        self.gpu_fan_target = 50
        self._suppress_switch_events = True

    def compose(self) -> ComposeResult:
        colors = self.pl.get_current_colors()
        kb_hex = [_rgb_to_hex(c) for c in colors["keyboard_zones"]]  # type: ignore
        lb_hex = [_rgb_to_hex(c) for c in colors["lightbar_zones"]]  # type: ignore
        cv_hex = [_rgb_to_hex(c) for c in colors["cover_logo_zones"]]  # type: ignore
        mag_hex = _rgb_to_hex(colors["magkey_rgb"])  # type: ignore
        base_hex = _rgb_to_hex(colors["base_logo_rgb"])  # type: ignore
        diag = self.ps.get_driver_diagnostics()

        yield Header(show_clock=True)
        yield TelemetryStrip(id="telemetry-strip")

        with TabbedContent(id="main-tabs"):
            # ==============================================================
            # TAB 1: DASHBOARD (SCENARIO PROFILES + TELEMETRY + QUICK RGB)
            # ==============================================================
            with TabPane("Dashboard [1]", id="tab-dashboard"):
                with VerticalScroll():
                    with Container(classes="panel"):
                        yield Label("SCENARIO / THERMAL PROFILE", classes="section-title")
                        with Horizontal(id="profile-row"):
                            for key, meta in PROFILE_META.items():
                                yield Button(
                                    meta["label"],
                                    id=f"btn-prof-{key}",
                                    classes="profile-btn",
                                )
                        yield Static("", id="lbl-prof-desc")

                    with Grid(id="telemetry-grid"):
                        yield Static("Loading CPU telemetry...", id="card-cpu", classes="metric-card")
                        yield Static("Loading GPU telemetry...", id="card-gpu", classes="metric-card")
                        yield Static("Loading System telemetry...", id="card-sys", classes="metric-card")
                        yield Static("Loading Power telemetry...", id="card-pwr", classes="metric-card")

                    with Container(classes="panel"):
                        yield Label("QUICK PULSAR LIGHTING", classes="section-title")
                        with Horizontal(classes="btn-row"):
                            yield Label("Master Brightness: ", classes="sub-title")
                            yield Label(f"[bold #00D4FF]{self.pl.brightness}/10[/bold #00D4FF]", id="lbl-bright-dash")
                            for b in range(11):
                                cls = "bright-btn -active-bright" if b == self.pl.brightness else "bright-btn"
                                yield Button(str(b), id=f"btn-bright-{b}", classes=cls)
                        with Horizontal(classes="btn-row"):
                            for name, hx in PRESET_COLORS[:5]:
                                yield Button(name, id=f"btn-preset-{hx.lstrip('#')}", classes="preset-btn")
                        with Horizontal(classes="btn-row"):
                            for name, hx in PRESET_COLORS[5:]:
                                yield Button(name, id=f"btn-preset-{hx.lstrip('#')}", classes="preset-btn")
                        with Horizontal(classes="btn-row"):
                            yield Button("Sync Active Wallpaper", id="btn-sync-wp", variant="primary", classes="preset-btn")
                            yield Button("All Lights Off", id="btn-turn-off", variant="error", classes="preset-btn")
                        yield Static("", id="wp-status")

            # ==============================================================
            # TAB 2: FANS & COOLING
            # ==============================================================
            with TabPane("Fans & Cooling [2]", id="tab-fans"):
                with VerticalScroll():
                    yield Static("Loading fan telemetry...", id="card-fans-live", classes="panel-accent")

                    with Container(classes="panel"):
                        yield Label("FAN MODE PRESETS", classes="section-title")
                        with Horizontal(classes="btn-row"):
                            yield Button("Auto (EC Controlled)", id="btn-fan-auto", variant="primary", classes="preset-btn")
                            yield Button("Quiet (35%)", id="btn-fan-35", classes="preset-btn")
                            yield Button("Balanced (55%)", id="btn-fan-55", classes="preset-btn")
                            yield Button("Gaming (75%)", id="btn-fan-75", classes="preset-btn")
                            yield Button("Max Boost (100%)", id="btn-fan-max", variant="error", classes="preset-btn")

                    with Container(classes="panel"):
                        yield Label("CUSTOM INDEPENDENT FAN SPEEDS", classes="section-title")
                        with Horizontal(classes="btn-row"):
                            yield Label("CPU Fan:", classes="fan-val-label")
                            yield Button("-10", id="btn-cpu-m10", classes="fan-step-btn")
                            yield Button("-5", id="btn-cpu-m5", classes="fan-step-btn")
                            yield Label(f"{self.cpu_fan_target}%", id="lbl-cpu-fan-pct", classes="fan-val-label")
                            yield Button("+5", id="btn-cpu-p5", classes="fan-step-btn")
                            yield Button("+10", id="btn-cpu-p10", classes="fan-step-btn")

                        with Horizontal(classes="btn-row"):
                            yield Label("GPU Fan:", classes="fan-val-label")
                            yield Button("-10", id="btn-gpu-m10", classes="fan-step-btn")
                            yield Button("-5", id="btn-gpu-m5", classes="fan-step-btn")
                            yield Label(f"{self.gpu_fan_target}%", id="lbl-gpu-fan-pct", classes="fan-val-label")
                            yield Button("+5", id="btn-gpu-p5", classes="fan-step-btn")
                            yield Button("+10", id="btn-gpu-p10", classes="fan-step-btn")

                        with Horizontal(classes="btn-row"):
                            yield Button("Apply Custom Fan Speeds", id="btn-fan-apply-custom", variant="success", classes="preset-btn")

            # ==============================================================
            # TAB 3: PULSAR LIGHTING STUDIO
            # ==============================================================
            with TabPane("Pulsar Lighting [3]", id="tab-lighting"):
                with VerticalScroll():
                    yield ChassisVisualizer(id="visualizer", classes="panel-accent")

                    if not diag["ec_lighting_loaded"] or not diag["ec_lighting_writable"]:
                        reason = (
                            "Kernel module 'predator_lighting' is not loaded for this kernel "
                            f"({diag['kernel']})."
                            if not diag["ec_lighting_loaded"]
                            else "EC lighting sysfs files are not writable (udev permissions needed)."
                        )
                        yield Static(
                            f"[bold]Rear Lightbar & Base Logo Notice:[/bold] {reason}\n"
                            "Run [bold white]sudo bash scripts/install-module.sh[/bold white] to install via DKMS & apply udev rules.",
                            id="ec-warning",
                            classes="panel-warn",
                        )

                    with Container(classes="panel"):
                        yield Label("UNIFIED SYNC & ZONE COLORS", classes="section-title")
                        with Horizontal(classes="btn-row"):
                            yield Input(value=kb_hex[0], placeholder="#RRGGBB", id="all-color-input", classes="zone-input")
                            yield Button("Sync All Zones", id="btn-apply-all-hex", variant="primary", classes="preset-btn")
                            yield Button("Wallpaper Sync", id="btn-sync-wp-2", classes="preset-btn")

                        yield Label("Keyboard — 4 Zones (Left → Numpad):", classes="sub-title")
                        with Horizontal(classes="btn-row"):
                            for i in range(4):
                                yield Input(value=kb_hex[i], placeholder=f"Z{i+1}", id=f"kb-z{i+1}", classes="zone-input")
                            yield Button("Apply 4-Zone", id="btn-apply-kb", variant="primary")
                            yield Button("Uniform Z1", id="btn-apply-kb-uniform")

                        yield Label("MagKey 3.0 — Individual WASD (W, A, S, D):", classes="sub-title")
                        with Horizontal(classes="btn-row"):
                            for key_lbl in ("w", "a", "s", "d"):
                                yield Input(value=mag_hex, placeholder=key_lbl.upper(), id=f"mag-{key_lbl}", classes="zone-input-sm")
                            yield Button("Apply WASD", id="btn-apply-magkey-ind", variant="primary")
                            yield Button("Uniform W", id="btn-apply-magkey-uni")

                        yield Label("Rear Lightbar — 7 Zones (Left → Right, EC):", classes="sub-title")
                        with Horizontal(classes="btn-row"):
                            for i in range(7):
                                yield Input(value=lb_hex[i], placeholder=f"Z{i+1}", id=f"lb-z{i+1}", classes="zone-input-sm")
                            yield Button("Apply 7Z", id="btn-apply-lb", variant="primary")
                            yield Button("Uniform Z1", id="btn-apply-lb-uni")

                        yield Label("Rear Cover Logo — 3 Zones (Left Wing, Crown, Right Wing):", classes="sub-title")
                        with Horizontal(classes="btn-row"):
                            for i, lbl in enumerate(("Left", "Crown", "Right"), 1):
                                yield Input(value=cv_hex[i - 1], placeholder=lbl, id=f"cv-z{i}", classes="zone-input")
                            yield Button("Apply Cover", id="btn-apply-cv", variant="primary")

                        yield Label("Base Logo — Chassis Front Near Keyboard (1 Zone, EC):", classes="sub-title")
                        with Horizontal(classes="btn-row"):
                            yield Input(value=base_hex, placeholder="#RRGGBB", id="base-color-input", classes="zone-input")
                            yield Button("Apply Base Logo", id="btn-apply-base", variant="primary")

                    with Container(classes="panel"):
                        yield Label("DYNAMIC ANIMATIONS & SPEED", classes="section-title")
                        with Horizontal(classes="btn-row"):
                            yield Label("Animation Speed (1-9): ", classes="sub-title")
                            for sp in range(1, 10):
                                cls = "speed-btn -active-speed" if sp == self.anim_speed else "speed-btn"
                                yield Button(str(sp), id=f"btn-speed-{sp}", classes=cls)

                        yield Label("Rear Lightbar Effects (EC):", classes="sub-title")
                        with Horizontal(classes="btn-row"):
                            for m in EC_LIGHTBAR_MODES:
                                yield Button(m.capitalize(), id=f"btn-lb-mode-{m}", classes="preset-btn")

                        yield Label("Cover Logo Effects (Darfon USB):", classes="sub-title")
                        with Horizontal(classes="btn-row"):
                            for m in DARFON_MODES:
                                yield Button(m.capitalize(), id=f"btn-cv-mode-{m}", classes="preset-btn")

                        yield Label("Keyboard Effects (Sunrex USB):", classes="sub-title")
                        with Grid(classes="effect-grid"):
                            for m in KB_EFFECT_BUTTONS:
                                if m in KEYBOARD_MODES:
                                    yield Button(m.replace("_", " ").title(), id=f"btn-kb-mode-{m}", classes="effect-btn")

            # ==============================================================
            # TAB 4: SYSTEM SETTINGS & DRIVER DIAGNOSTICS
            # ==============================================================
            with TabPane("System & Info [4]", id="tab-system"):
                with VerticalScroll():
                    with Container(classes="panel"):
                        yield Label("PREDATORSENSE HARDWARE SETTINGS (LINUWU-SENSE)", classes="section-title")
                        toggles = self.ps.get_all_toggles()
                        for key, meta in SYSTEM_TOGGLES.items():
                            val = bool(toggles.get(key))
                            with Horizontal(classes="toggle-row"):
                                yield Switch(value=val, id=f"sw-{key}")
                                yield Static(
                                    f"[bold]{meta['label']}[/bold]  [dim]— {meta['desc']}[/dim]",
                                    classes="toggle-text",
                                )

                    yield Static("Loading diagnostics...", id="card-diagnostics", classes="panel")

        yield Footer()

    # ------------------------------------------------------------------
    # Lifecycle & Periodic Telemetry Refresh
    # ------------------------------------------------------------------

    def on_mount(self) -> None:
        self._suppress_switch_events = False
        self.refresh_visualizer()
        self.update_wallpaper_status()
        self.refresh_telemetry()
        self.refresh_diagnostics()
        self.set_interval(2.0, self.refresh_telemetry)

    def action_switch_tab(self, tab_id: str) -> None:
        self.query_one("#main-tabs", TabbedContent).active = tab_id

    def action_refresh_now(self) -> None:
        self.refresh_telemetry()
        self.refresh_diagnostics()
        self.notify("Telemetry & driver status refreshed.")

    def refresh_telemetry(self) -> None:
        tel = self.ps.get_telemetry(include_gpu=True)
        diag = self.ps.get_driver_diagnostics()

        strip = self.query_one("#telemetry-strip", TelemetryStrip)
        strip.telemetry = tel
        strip.diagnostics = diag

        # Update active thermal profile buttons
        active_prof = (tel.get("profile") or "").lower()
        for key, meta in PROFILE_META.items():
            try:
                btn = self.query_one(f"#btn-prof-{key}", Button)
                if key == active_prof:
                    btn.add_class("-active-profile")
                else:
                    btn.remove_class("-active-profile")
            except Exception:
                pass

        pmeta = PROFILE_META.get(active_prof)
        if pmeta:
            self.query_one("#lbl-prof-desc", Static).update(
                f"Active: [bold {pmeta['color']}]{pmeta['label']}[/bold {pmeta['color']}] — {pmeta['desc']}"
            )
        else:
            self.query_one("#lbl-prof-desc", Static).update("[dim]Thermal profile unavailable (linuwu_sense not active)[/dim]")

        # CPU Card
        cpu_t = tel.get("cpu_temp_c")
        cpu_tc = _temp_color(cpu_t)
        cpu_u = tel.get("cpu_usage_pct")
        f1 = tel.get("cpu_fan_rpm")
        self.query_one("#card-cpu", Static).update(
            "[bold #00D4FF]CPU TELEMETRY[/bold #00D4FF]\n"
            f"  Temp:  [bold {cpu_tc}]{f'{cpu_t:.1f}°C' if cpu_t is not None else 'N/A'}[/bold {cpu_tc}]\n"
            f"  Load:  {_make_bar(cpu_u, color='#00D4FF')}\n"
            f"  Fan:   [bold]{f'{f1} RPM' if f1 is not None else 'N/A'}[/bold]"
        )

        # GPU Card
        gpu_t = tel.get("gpu_temp_c")
        gpu_tc = _temp_color(gpu_t)
        gpu_u = tel.get("gpu_util_pct")
        f2 = tel.get("gpu_fan_rpm")
        gname = tel.get("gpu_name") or "Dedicated GPU"
        v_used = tel.get("gpu_vram_used_mb")
        v_tot = tel.get("gpu_vram_total_mb")
        vram_s = f"{v_used:.0f}/{v_tot:.0f} MiB" if v_used is not None and v_tot else "N/A"
        pwr = tel.get("gpu_power_w")
        pwr_s = f"{pwr:.1f} W" if pwr is not None else "N/A"
        self.query_one("#card-gpu", Static).update(
            f"[bold #00D4FF]GPU — {gname[:28]}[/bold #00D4FF]\n"
            f"  Temp:  [bold {gpu_tc}]{f'{gpu_t:.1f}°C' if gpu_t is not None else 'N/A'}[/bold {gpu_tc}]   "
            f"Power: [bold]{pwr_s}[/bold]   Fan: [bold]{f'{f2} RPM' if f2 is not None else 'N/A'}[/bold]\n"
            f"  Load:  {_make_bar(gpu_u, color='#00E676')}\n"
            f"  VRAM:  [bold]{vram_s}[/bold]"
        )

        # System & RAM Card
        sys_t = tel.get("sys_temp_c")
        sys_tc = _temp_color(sys_t)
        r_used = tel.get("ram_used_gb")
        r_tot = tel.get("ram_total_gb")
        r_pct = tel.get("ram_pct")
        ram_txt = f"{r_used:.1f}/{r_tot:.1f} GB" if r_used is not None and r_tot else "N/A"
        self.query_one("#card-sys", Static).update(
            "[bold #00D4FF]SYSTEM & MEMORY[/bold #00D4FF]\n"
            f"  Chassis Temp: [bold {sys_tc}]{f'{sys_t:.1f}°C' if sys_t is not None else 'N/A'}[/bold {sys_tc}]\n"
            f"  Memory:       {_make_bar(r_pct, color='#FFB300')}\n"
            f"  Used / Total: [bold]{ram_txt}[/bold]"
        )

        # Power & Battery Card
        bat = tel.get("battery_pct")
        bst = tel.get("battery_status") or "Unknown"
        ac = "Plugged In (AC)" if tel.get("ac_online") else ("Battery Power" if tel.get("ac_online") is False else "Unknown")
        self.query_one("#card-pwr", Static).update(
            "[bold #00D4FF]POWER & BATTERY[/bold #00D4FF]\n"
            f"  Charge: {_make_bar(float(bat) if bat is not None else None, color='#00E676')}\n"
            f"  Status: [bold]{bst}[/bold]\n"
            f"  Source: [bold]{ac}[/bold]"
        )

        # Fans tab live card
        f_set = tel.get("fan_speed_pct")
        mode_lbl = "Auto" if not f_set or f_set == (0, 0) else (
            "Max (100%)" if f_set == (100, 100) else f"Custom (CPU {f_set[0]}%, GPU {f_set[1]}%)"
        )
        self.query_one("#card-fans-live", Static).update(
            "[bold #00D4FF]LIVE COOLING TELEMETRY[/bold #00D4FF]\n"
            f"  Fan Mode:   [bold]{mode_lbl}[/bold]\n"
            f"  CPU Fan:    [bold #00D4FF]{f'{f1} RPM' if f1 is not None else 'N/A'}[/bold #00D4FF]   (CPU Temp: [{cpu_tc}]{f'{cpu_t:.1f}°C' if cpu_t is not None else 'N/A'}[/{cpu_tc}])\n"
            f"  GPU Fan:    [bold #00D4FF]{f'{f2} RPM' if f2 is not None else 'N/A'}[/bold #00D4FF]   (GPU Temp: [{gpu_tc}]{f'{gpu_t:.1f}°C' if gpu_t is not None else 'N/A'}[/{gpu_tc}])"
        )

    def refresh_diagnostics(self) -> None:
        diag = self.ps.get_driver_diagnostics()
        hw = self.pl.get_hardware_status()
        ec_status = (
            "[bold #00E676]Loaded & Writable (/sys/devices/platform/predator-lighting)[/bold #00E676]"
            if diag["ec_lighting_writable"]
            else (
                "[bold #FFB300]Loaded (Read-Only — apply udev rules)[/bold #FFB300]"
                if diag["ec_lighting_loaded"]
                else "[bold #FF2E54]NOT LOADED — run: sudo bash scripts/install-module.sh[/bold #FF2E54]"
            )
        )
        ls_status = (
            "[bold #00E676]Loaded & Writable (/sys/devices/platform/acer-wmi/predator_sense)[/bold #00E676]"
            if diag["linuwu_sense_writable"]
            else (
                "[bold #FFB300]Loaded (Read-Only — run sudo bash scripts/install-module.sh for udev rules)[/bold #FFB300]"
                if diag["linuwu_sense_loaded"]
                else "[bold #FF2E54]NOT LOADED (install linuwu-sense)[/bold #FF2E54]"
            )
        )
        txt = (
            "[bold #00D4FF]HARDWARE & DRIVER DIAGNOSTICS[/bold #00D4FF]\n"
            f"  [bold]Kernel Version:[/bold]        {diag['kernel']}\n"
            f"  [bold]USB Lighting Backend:[/bold]  {hw['backend']}\n"
            f"  [bold]Keyboard Controller:[/bold]   Sunrex USB HID (0x05AF:0x666A, Interface 3)\n"
            f"  [bold]Cover Logo Controller:[/bold] Darfon USB HID (0x0D62:0xBA51, Interface 0)\n"
            f"  [bold]EC Lighting Driver:[/bold]    {ec_status}\n"
            f"  [bold]Linuwu-Sense Driver:[/bold]   {ls_status}\n"
            f"  [bold]State Config File:[/bold]     {self.pl.state_path}"
        )
        self.query_one("#card-diagnostics", Static).update(txt)

    def refresh_visualizer(self) -> None:
        vis = self.query_one("#visualizer", ChassisVisualizer)
        try:
            def _safe_hex(widget_id: str, fallback: str = "#00AEC7") -> str:
                raw = self.query_one(widget_id, Input).value.strip()
                try:
                    return _rgb_to_hex(parse_color(raw))
                except ValueError:
                    return fallback

            vis.kb_colors = [_safe_hex(f"#kb-z{i}") for i in range(1, 5)]
            vis.magkey_colors = [_safe_hex(f"#mag-{k}") for k in ("w", "a", "s", "d")]
            vis.lightbar_colors = [_safe_hex(f"#lb-z{i}") for i in range(1, 8)]
            vis.cover_colors = [_safe_hex(f"#cv-z{i}") for i in range(1, 4)]
            vis.base_color = _safe_hex("#base-color-input")
            vis.refresh()
        except Exception:
            pass

    def update_wallpaper_status(self) -> None:
        try:
            detected = wallpaper_sync.detect_desktop_wallpaper()
            txt = (
                f"[bold #00E676]Detected Wallpaper:[/bold #00E676] {detected or '[dim]None auto-detected[/dim]'}  "
                "[dim](Press 's' or click Sync Active Wallpaper)[/dim]"
            )
            self.query_one("#wp-status", Static).update(txt)
        except Exception:
            pass

    # ------------------------------------------------------------------
    # Helpers
    # ------------------------------------------------------------------

    def _parse_input_color(self, widget_id: str) -> Optional[Tuple[int, int, int]]:
        raw = self.query_one(widget_id, Input).value.strip()
        try:
            return parse_color(raw)
        except ValueError as e:
            self.notify(f"Invalid color '{raw}': {e}", severity="error")
            return None

    def set_master_brightness(self, val: int) -> None:
        self.pl.apply_brightness(val)
        self.query_one("#lbl-bright-dash", Label).update(f"[bold #00D4FF]{val}/10[/bold #00D4FF]")
        for b in range(11):
            btn = self.query_one(f"#btn-bright-{b}", Button)
            if b == val:
                btn.add_class("-active-bright")
            else:
                btn.remove_class("-active-bright")
        self.notify(f"Master brightness set to {val}/10.")

    def set_anim_speed(self, speed: int) -> None:
        self.anim_speed = max(1, min(9, speed))
        for sp in range(1, 10):
            btn = self.query_one(f"#btn-speed-{sp}", Button)
            if sp == self.anim_speed:
                btn.add_class("-active-speed")
            else:
                btn.remove_class("-active-speed")

    def apply_all_color(self, hex_code: str) -> None:
        try:
            r, g, b = parse_color(hex_code)
        except ValueError as e:
            self.notify(str(e), severity="error")
            return

        results = self.pl.set_all(r, g, b)
        norm = _rgb_to_hex((r, g, b))

        self.query_one("#all-color-input", Input).value = norm
        for i in range(1, 5):
            self.query_one(f"#kb-z{i}", Input).value = norm
        for k in ("w", "a", "s", "d"):
            self.query_one(f"#mag-{k}", Input).value = norm
        for i in range(1, 8):
            self.query_one(f"#lb-z{i}", Input).value = norm
        for i in range(1, 4):
            self.query_one(f"#cv-z{i}", Input).value = norm
        self.query_one("#base-color-input", Input).value = norm
        self.refresh_visualizer()

        failed = [k for k, ok in results.items() if not ok]
        if failed:
            self.notify(
                f"Applied {norm} with warnings — failed: {', '.join(failed)} (check EC driver)",
                severity="warning",
            )
        else:
            self.notify(f"All lighting zones synced to {norm}.")

    # ------------------------------------------------------------------
    # Actions & Event Handlers
    # ------------------------------------------------------------------

    def action_bright_up(self) -> None:
        self.set_master_brightness(min(10, self.pl.brightness + 1))

    def action_bright_down(self) -> None:
        self.set_master_brightness(max(0, self.pl.brightness - 1))

    def action_lights_off(self) -> None:
        self.apply_all_color("#000000")

    def action_preset_teal(self) -> None:
        self.apply_all_color("#00AEC7")

    def action_sync_wallpaper(self) -> None:
        try:
            theme = wallpaper_sync.create_lighting_theme_from_wallpaper()
            results = self.pl.sync_wallpaper(preview=False, theme=theme)

            kb_hex = [_rgb_to_hex(c) for c in theme["keyboard_zones"]]
            lb_hex = [_rgb_to_hex(c) for c in theme["lightbar_zones"]]
            cv_hex = [_rgb_to_hex(c) for c in theme["cover_logo_zones"]]
            mag_hex = _rgb_to_hex(theme["primary"])
            base_hex = _rgb_to_hex(theme["base_logo"])

            for i, h in enumerate(kb_hex, 1):
                self.query_one(f"#kb-z{i}", Input).value = h
            for k in ("w", "a", "s", "d"):
                self.query_one(f"#mag-{k}", Input).value = mag_hex
            for i, h in enumerate(lb_hex, 1):
                self.query_one(f"#lb-z{i}", Input).value = h
            for i, h in enumerate(cv_hex, 1):
                self.query_one(f"#cv-z{i}", Input).value = h
            self.query_one("#base-color-input", Input).value = base_hex
            self.refresh_visualizer()

            wp_name = os.path.basename(theme["wallpaper"])
            failed = [k for k, ok in results.items() if not ok]
            if failed:
                self.notify(
                    f"Wallpaper '{wp_name}' synced — failed: {', '.join(failed)}",
                    severity="warning",
                )
            else:
                self.notify(f"Synced all lights with wallpaper: {wp_name}")
        except Exception as e:
            self.notify(f"Wallpaper sync error: {e}", severity="error")

    @on(Switch.Changed)
    def handle_switch(self, event: Switch.Changed) -> None:
        if self._suppress_switch_events:
            return
        sw_id = event.switch.id or ""
        if sw_id.startswith("sw-"):
            key = sw_id[3:]
            ok, msg = self.ps.set_toggle(key, event.value)
            if ok:
                self.notify(msg)
            else:
                self.notify(msg, severity="error")

    @on(Button.Pressed)
    def handle_button(self, event: Button.Pressed) -> None:
        btn_id = event.button.id or ""

        # Thermal profiles
        if btn_id.startswith("btn-prof-"):
            prof = btn_id.replace("btn-prof-", "")
            ok, msg = self.ps.set_thermal_profile(prof)
            self.notify(msg, severity="information" if ok else "error")
            self.refresh_telemetry()
            return

        # Fan presets
        if btn_id == "btn-fan-auto":
            ok, msg = self.ps.set_fan_auto()
            self.notify(msg, severity="information" if ok else "error")
            self.refresh_telemetry()
            return
        if btn_id == "btn-fan-max":
            ok, msg = self.ps.set_fan_max()
            self.notify(msg, severity="information" if ok else "error")
            self.refresh_telemetry()
            return
        if btn_id in ("btn-fan-35", "btn-fan-55", "btn-fan-75"):
            pct = int(btn_id.split("-")[-1])
            self.cpu_fan_target = pct
            self.gpu_fan_target = pct
            self.query_one("#lbl-cpu-fan-pct", Label).update(f"{pct}%")
            self.query_one("#lbl-gpu-fan-pct", Label).update(f"{pct}%")
            ok, msg = self.ps.set_fan_speed(pct, pct)
            self.notify(msg, severity="information" if ok else "error")
            self.refresh_telemetry()
            return

        # Custom fan steppers
        fan_deltas = {
            "btn-cpu-m10": ("cpu", -10),
            "btn-cpu-m5": ("cpu", -5),
            "btn-cpu-p5": ("cpu", 5),
            "btn-cpu-p10": ("cpu", 10),
            "btn-gpu-m10": ("gpu", -10),
            "btn-gpu-m5": ("gpu", -5),
            "btn-gpu-p5": ("gpu", 5),
            "btn-gpu-p10": ("gpu", 10),
        }
        if btn_id in fan_deltas:
            which, delta = fan_deltas[btn_id]
            if which == "cpu":
                self.cpu_fan_target = max(0, min(100, self.cpu_fan_target + delta))
                self.query_one("#lbl-cpu-fan-pct", Label).update(f"{self.cpu_fan_target}%")
            else:
                self.gpu_fan_target = max(0, min(100, self.gpu_fan_target + delta))
                self.query_one("#lbl-gpu-fan-pct", Label).update(f"{self.gpu_fan_target}%")
            return

        if btn_id == "btn-fan-apply-custom":
            ok, msg = self.ps.set_fan_speed(self.cpu_fan_target, self.gpu_fan_target)
            self.notify(msg, severity="information" if ok else "error")
            self.refresh_telemetry()
            return

        # Brightness & Speed
        if btn_id.startswith("btn-bright-"):
            self.set_master_brightness(int(btn_id.split("-")[-1]))
            return
        if btn_id.startswith("btn-speed-"):
            self.set_anim_speed(int(btn_id.split("-")[-1]))
            return

        # Presets & Sync
        if btn_id.startswith("btn-preset-"):
            self.apply_all_color(f"#{btn_id.split('-')[-1]}")
            return
        if btn_id in ("btn-sync-wp", "btn-sync-wp-2"):
            self.action_sync_wallpaper()
            return
        if btn_id == "btn-turn-off":
            self.action_lights_off()
            return
        if btn_id == "btn-apply-all-hex":
            rgb = self._parse_input_color("#all-color-input")
            if rgb:
                self.apply_all_color(_rgb_to_hex(rgb))
            return

        # Keyboard
        if btn_id == "btn-apply-kb":
            zones = [self._parse_input_color(f"#kb-z{i}") for i in range(1, 5)]
            if any(z is None for z in zones):
                return
            ok = self.pl.set_keyboard_zones(zones)  # type: ignore
            self.refresh_visualizer()
            self.notify("Keyboard 4 zones applied." if ok else "Failed to apply keyboard zones.", severity="information" if ok else "error")
            return
        if btn_id == "btn-apply-kb-uniform":
            rgb = self._parse_input_color("#kb-z1")
            if not rgb:
                return
            hx = _rgb_to_hex(rgb)
            for i in range(2, 5):
                self.query_one(f"#kb-z{i}", Input).value = hx
            ok = self.pl.set_keyboard_static(*rgb)
            self.refresh_visualizer()
            self.notify(f"Keyboard set to {hx}." if ok else "Failed to set keyboard color.", severity="information" if ok else "error")
            return

        # MagKey WASD
        if btn_id == "btn-apply-magkey-ind":
            cols = [self._parse_input_color(f"#mag-{k}") for k in ("w", "a", "s", "d")]
            if any(c is None for c in cols):
                return
            ok = self.pl.set_magkey_individual(*cols)  # type: ignore
            self.refresh_visualizer()
            self.notify("MagKey WASD individual colors applied." if ok else "Failed to apply MagKey WASD.", severity="information" if ok else "error")
            return
        if btn_id == "btn-apply-magkey-uni":
            rgb = self._parse_input_color("#mag-w")
            if not rgb:
                return
            hx = _rgb_to_hex(rgb)
            for k in ("a", "s", "d"):
                self.query_one(f"#mag-{k}", Input).value = hx
            ok = self.pl.set_magkey_cluster(*rgb)
            self.refresh_visualizer()
            self.notify(f"MagKey WASD set to {hx}." if ok else "Failed to set MagKey WASD.", severity="information" if ok else "error")
            return

        # Rear Lightbar
        if btn_id == "btn-apply-lb":
            zones = [self._parse_input_color(f"#lb-z{i}") for i in range(1, 8)]
            if any(z is None for z in zones):
                return
            ok = self.pl.set_lightbar_7zones(zones)  # type: ignore
            self.refresh_visualizer()
            if ok:
                self.notify("Rear Lightbar 7 zones applied.")
            else:
                self.notify(
                    "Rear Lightbar failed — predator_lighting kernel module not loaded/writable.",
                    severity="error",
                )
            return
        if btn_id == "btn-apply-lb-uni":
            rgb = self._parse_input_color("#lb-z1")
            if not rgb:
                return
            hx = _rgb_to_hex(rgb)
            for i in range(2, 8):
                self.query_one(f"#lb-z{i}", Input).value = hx
            ok = self.pl.set_lightbar_uniform(*rgb)
            self.refresh_visualizer()
            if ok:
                self.notify(f"Rear Lightbar set to {hx}.")
            else:
                self.notify(
                    "Rear Lightbar failed — predator_lighting kernel module not loaded/writable.",
                    severity="error",
                )
            return

        # Cover Logo
        if btn_id == "btn-apply-cv":
            zones = [self._parse_input_color(f"#cv-z{i}") for i in range(1, 4)]
            if any(z is None for z in zones):
                return
            ok = self.pl.set_cover_logo_3zones(zones)  # type: ignore
            self.refresh_visualizer()
            self.notify("Cover Logo 3 zones applied." if ok else "Failed to open Darfon Cover Logo.", severity="information" if ok else "error")
            return

        # Base Logo
        if btn_id == "btn-apply-base":
            rgb = self._parse_input_color("#base-color-input")
            if not rgb:
                return
            ok = self.pl.set_base_logo(*rgb)
            self.refresh_visualizer()
            if ok:
                self.notify(f"Base Logo set to {_rgb_to_hex(rgb)}.")
            else:
                self.notify(
                    "Base Logo failed — predator_lighting kernel module not loaded/writable.",
                    severity="error",
                )
            return

        # Effects
        if btn_id.startswith("btn-lb-mode-"):
            m = btn_id.replace("btn-lb-mode-", "")
            ok = self.pl.set_lightbar_mode(m, speed=self.anim_speed)
            if ok:
                self.notify(f"Rear Lightbar mode: {m} (speed {self.anim_speed}).")
            else:
                self.notify("Rear Lightbar mode failed — EC driver not loaded/writable.", severity="error")
            return
        if btn_id.startswith("btn-cv-mode-"):
            m = btn_id.replace("btn-cv-mode-", "")
            ok = self.pl.set_cover_logo_mode(m, speed=self.anim_speed)
            self.notify(f"Cover Logo mode: {m} (speed {self.anim_speed})." if ok else "Cover Logo mode failed.", severity="information" if ok else "error")
            return
        if btn_id.startswith("btn-kb-mode-"):
            m = btn_id.replace("btn-kb-mode-", "")
            ok = self.pl.set_keyboard_mode(m, speed=self.anim_speed)
            self.notify(f"Keyboard mode: {m} (speed {self.anim_speed})." if ok else "Keyboard mode failed.", severity="information" if ok else "error")
            return


def run_tui(pl: Optional[PredatorLighting] = None, ps: Optional[PredatorSense] = None):
    app = PredatorTUIApp(pl=pl, ps=ps)
    app.run()


if __name__ == "__main__":
    run_tui()
