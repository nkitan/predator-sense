use evdev::KeyCode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Known keys available in the remapper UI and CLI.
/// `(display_label, canonical_name, gnome_name, evdev_code)`
pub const KEY_CATALOG: &[(&str, &str, &str, KeyCode)] = &[
    // Predator / Special Laptop Keys
    ("PredatorSense (PROG1)", "KEY_PROG1", "XF86Launch1", KeyCode::KEY_PROG1),
    ("Predator / Launch2 (PROG2)", "KEY_PROG2", "XF86Launch2", KeyCode::KEY_PROG2),
    ("Copilot / Assistant", "KEY_ASSISTANT", "XF86Assistant", KeyCode::KEY_ASSISTANT),
    ("F23 (Copilot Chord Key)", "KEY_F23", "F23", KeyCode::KEY_F23),
    ("F24", "KEY_F24", "F24", KeyCode::KEY_F24),
    ("Fn / Menu (Compose)", "KEY_COMPOSE", "Menu", KeyCode::KEY_COMPOSE),
    // Common Remap Sources & Targets
    ("Caps Lock", "KEY_CAPSLOCK", "Caps_Lock", KeyCode::KEY_CAPSLOCK),
    ("Escape", "KEY_ESC", "Escape", KeyCode::KEY_ESC),
    ("Left Ctrl", "KEY_LEFTCTRL", "Control_L", KeyCode::KEY_LEFTCTRL),
    ("Right Ctrl", "KEY_RIGHTCTRL", "Control_R", KeyCode::KEY_RIGHTCTRL),
    ("Left Alt", "KEY_LEFTALT", "Alt_L", KeyCode::KEY_LEFTALT),
    ("Right Alt (AltGr)", "KEY_RIGHTALT", "Alt_R", KeyCode::KEY_RIGHTALT),
    ("Left Shift", "KEY_LEFTSHIFT", "Shift_L", KeyCode::KEY_LEFTSHIFT),
    ("Right Shift", "KEY_RIGHTSHIFT", "Shift_R", KeyCode::KEY_RIGHTSHIFT),
    ("Left Super (Meta)", "KEY_LEFTMETA", "Super_L", KeyCode::KEY_LEFTMETA),
    ("Right Super (Meta)", "KEY_RIGHTMETA", "Super_R", KeyCode::KEY_RIGHTMETA),
    ("Tab", "KEY_TAB", "Tab", KeyCode::KEY_TAB),
    ("Space", "KEY_SPACE", "space", KeyCode::KEY_SPACE),
    ("Enter", "KEY_ENTER", "Return", KeyCode::KEY_ENTER),
    ("Backspace", "KEY_BACKSPACE", "BackSpace", KeyCode::KEY_BACKSPACE),
    ("Delete", "KEY_DELETE", "Delete", KeyCode::KEY_DELETE),
    ("Insert", "KEY_INSERT", "Insert", KeyCode::KEY_INSERT),
    ("Home", "KEY_HOME", "Home", KeyCode::KEY_HOME),
    ("End", "KEY_END", "End", KeyCode::KEY_END),
    ("Page Up", "KEY_PAGEUP", "Page_Up", KeyCode::KEY_PAGEUP),
    ("Page Down", "KEY_PAGEDOWN", "Page_Down", KeyCode::KEY_PAGEDOWN),
    ("Print Screen", "KEY_SYSRQ", "Print", KeyCode::KEY_SYSRQ),
    ("Up Arrow", "KEY_UP", "Up", KeyCode::KEY_UP),
    ("Down Arrow", "KEY_DOWN", "Down", KeyCode::KEY_DOWN),
    ("Left Arrow", "KEY_LEFT", "Left", KeyCode::KEY_LEFT),
    ("Right Arrow", "KEY_RIGHT", "Right", KeyCode::KEY_RIGHT),
    // Function keys
    ("F1", "KEY_F1", "F1", KeyCode::KEY_F1),
    ("F2", "KEY_F2", "F2", KeyCode::KEY_F2),
    ("F3", "KEY_F3", "F3", KeyCode::KEY_F3),
    ("F4", "KEY_F4", "F4", KeyCode::KEY_F4),
    ("F5", "KEY_F5", "F5", KeyCode::KEY_F5),
    ("F6", "KEY_F6", "F6", KeyCode::KEY_F6),
    ("F7", "KEY_F7", "F7", KeyCode::KEY_F7),
    ("F8", "KEY_F8", "F8", KeyCode::KEY_F8),
    ("F9", "KEY_F9", "F9", KeyCode::KEY_F9),
    ("F10", "KEY_F10", "F10", KeyCode::KEY_F10),
    ("F11", "KEY_F11", "F11", KeyCode::KEY_F11),
    ("F12", "KEY_F12", "F12", KeyCode::KEY_F12),
    ("F13", "KEY_F13", "F13", KeyCode::KEY_F13),
    ("F14", "KEY_F14", "F14", KeyCode::KEY_F14),
    ("F15", "KEY_F15", "F15", KeyCode::KEY_F15),
    ("F16", "KEY_F16", "F16", KeyCode::KEY_F16),
    // Media & Hardware keys
    ("Mute", "KEY_MUTE", "XF86AudioMute", KeyCode::KEY_MUTE),
    ("Volume Down", "KEY_VOLUMEDOWN", "XF86AudioLowerVolume", KeyCode::KEY_VOLUMEDOWN),
    ("Volume Up", "KEY_VOLUMEUP", "XF86AudioRaiseVolume", KeyCode::KEY_VOLUMEUP),
    ("Mic Mute", "KEY_MICMUTE", "XF86AudioMicMute", KeyCode::KEY_MICMUTE),
    ("Play / Pause", "KEY_PLAYPAUSE", "XF86AudioPlay", KeyCode::KEY_PLAYPAUSE),
    ("Next Track", "KEY_NEXTSONG", "XF86AudioNext", KeyCode::KEY_NEXTSONG),
    ("Prev Track", "KEY_PREVIOUSSONG", "XF86AudioPrev", KeyCode::KEY_PREVIOUSSONG),
    ("Brightness Down", "KEY_BRIGHTNESSDOWN", "XF86MonBrightnessDown", KeyCode::KEY_BRIGHTNESSDOWN),
    ("Brightness Up", "KEY_BRIGHTNESSUP", "XF86MonBrightnessUp", KeyCode::KEY_BRIGHTNESSUP),
    ("Keyboard Backlight", "KEY_KBDILLUMTOGGLE", "XF86KbdLightOnOff", KeyCode::KEY_KBDILLUMTOGGLE),
    ("Touchpad Toggle", "KEY_TOUCHPAD_TOGGLE", "XF86TouchpadToggle", KeyCode::KEY_TOUCHPAD_TOGGLE),
    ("Calculator", "KEY_CALC", "XF86Calculator", KeyCode::KEY_CALC),
    // Letters & Digits
    ("A", "KEY_A", "a", KeyCode::KEY_A),
    ("B", "KEY_B", "b", KeyCode::KEY_B),
    ("C", "KEY_C", "c", KeyCode::KEY_C),
    ("D", "KEY_D", "d", KeyCode::KEY_D),
    ("E", "KEY_E", "e", KeyCode::KEY_E),
    ("F", "KEY_F", "f", KeyCode::KEY_F),
    ("G", "KEY_G", "g", KeyCode::KEY_G),
    ("H", "KEY_H", "h", KeyCode::KEY_H),
    ("I", "KEY_I", "i", KeyCode::KEY_I),
    ("J", "KEY_J", "j", KeyCode::KEY_J),
    ("K", "KEY_K", "k", KeyCode::KEY_K),
    ("L", "KEY_L", "l", KeyCode::KEY_L),
    ("M", "KEY_M", "m", KeyCode::KEY_M),
    ("N", "KEY_N", "n", KeyCode::KEY_N),
    ("O", "KEY_O", "o", KeyCode::KEY_O),
    ("P", "KEY_P", "p", KeyCode::KEY_P),
    ("Q", "KEY_Q", "q", KeyCode::KEY_Q),
    ("R", "KEY_R", "r", KeyCode::KEY_R),
    ("S", "KEY_S", "s", KeyCode::KEY_S),
    ("T", "KEY_T", "t", KeyCode::KEY_T),
    ("U", "KEY_U", "u", KeyCode::KEY_U),
    ("V", "KEY_V", "v", KeyCode::KEY_V),
    ("W", "KEY_W", "w", KeyCode::KEY_W),
    ("X", "KEY_X", "x", KeyCode::KEY_X),
    ("Y", "KEY_Y", "y", KeyCode::KEY_Y),
    ("Z", "KEY_Z", "z", KeyCode::KEY_Z),
    ("0", "KEY_0", "0", KeyCode::KEY_0),
    ("1", "KEY_1", "1", KeyCode::KEY_1),
    ("2", "KEY_2", "2", KeyCode::KEY_2),
    ("3", "KEY_3", "3", KeyCode::KEY_3),
    ("4", "KEY_4", "4", KeyCode::KEY_4),
    ("5", "KEY_5", "5", KeyCode::KEY_5),
    ("6", "KEY_6", "6", KeyCode::KEY_6),
    ("7", "KEY_7", "7", KeyCode::KEY_7),
    ("8", "KEY_8", "8", KeyCode::KEY_8),
    ("9", "KEY_9", "9", KeyCode::KEY_9),
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
}

impl Modifiers {
    pub fn is_empty(&self) -> bool {
        !self.ctrl && !self.alt && !self.shift && !self.super_key
    }
}

/// A key or modifier+key combination (e.g. `KEY_PROG1` or `Super+Shift+KEY_F23`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    pub mods: Modifiers,
    pub key: String,
}

impl KeyCombo {
    pub fn single(key: impl Into<String>) -> Self {
        Self {
            mods: Modifiers::default(),
            key: key.into(),
        }
    }

    pub fn copilot_chord() -> Self {
        Self {
            mods: Modifiers {
                ctrl: false,
                alt: false,
                shift: true,
                super_key: true,
            },
            key: "KEY_F23".to_string(),
        }
    }

    pub fn evdev_code(&self) -> Option<KeyCode> {
        parse_evdev_key(&self.key)
    }

    /// Format as human-readable combo, e.g. `Super+Shift+F23`.
    pub fn display_string(&self) -> String {
        self.keycap_tokens().join("+")
    }

    /// Return individual human-readable keycap labels (e.g. `["Super", "Shift", "F23"]`).
    pub fn keycap_tokens(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if self.mods.super_key {
            parts.push("Super".to_string());
        }
        if self.mods.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.mods.alt {
            parts.push("Alt".to_string());
        }
        if self.mods.shift {
            parts.push("Shift".to_string());
        }
        parts.push(human_key_label(&self.key));
        parts
    }

    /// Format as GNOME gsettings accelerator, e.g. `<Super><Shift>F23`.
    pub fn to_gnome_accel(&self) -> String {
        let mut out = String::new();
        if self.mods.super_key {
            out.push_str("<Super>");
        }
        if self.mods.ctrl {
            out.push_str("<Control>");
        }
        if self.mods.alt {
            out.push_str("<Alt>");
        }
        if self.mods.shift {
            out.push_str("<Shift>");
        }
        let gnome_key = KEY_CATALOG
            .iter()
            .find(|(_, canon, _, _)| *canon == self.key)
            .map(|(_, _, gnome, _)| *gnome)
            .unwrap_or_else(|| key_short_name(&self.key));
        out.push_str(gnome_key);
        out
    }

    /// Parse either GNOME (`<Control><Alt>t`) or human (`Ctrl+Alt+T`, `KEY_PROG1`) syntax.
    pub fn parse(input: &str) -> Result<Self, String> {
        let raw = input.trim();
        if raw.is_empty() {
            return Err("Empty key combination".to_string());
        }

        let mut mods = Modifiers::default();
        let mut remainder = raw.to_string();

        // Parse <Mod> tags (GNOME style)
        while remainder.starts_with('<') {
            let Some(end) = remainder.find('>') else {
                break;
            };
            let tag = remainder[1..end].to_lowercase();
            match tag.as_str() {
                "control" | "ctrl" | "primary" => mods.ctrl = true,
                "alt" | "mod1" => mods.alt = true,
                "shift" => mods.shift = true,
                "super" | "meta" | "mod4" => mods.super_key = true,
                _ => return Err(format!("Unknown modifier '<{}>'", &remainder[1..end])),
            }
            remainder = remainder[end + 1..].to_string();
        }

        // Parse Plus-separated tokens (Human style)
        let key_part = if remainder.contains('+') {
            let tokens: Vec<&str> = remainder.split('+').map(|s| s.trim()).collect();
            for &tok in &tokens[..tokens.len() - 1] {
                match tok.to_lowercase().as_str() {
                    "ctrl" | "control" => mods.ctrl = true,
                    "alt" => mods.alt = true,
                    "shift" => mods.shift = true,
                    "super" | "meta" | "win" => mods.super_key = true,
                    _ => return Err(format!("Unknown modifier '{}'", tok)),
                }
            }
            tokens[tokens.len() - 1].trim().to_string()
        } else {
            remainder.trim().to_string()
        };

        let canon = canonicalize_key_name(&key_part)
            .ok_or_else(|| format!("Unknown key '{}'", key_part))?;
        Ok(Self { mods, key: canon })
    }
}

pub fn key_short_name(canon: &str) -> &str {
    canon.strip_prefix("KEY_").unwrap_or(canon)
}

/// Convert a canonical evdev/GNOME key name into a physical keyboard keycap label.
pub fn human_key_label(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_uppercase().as_str() {
        "KEY_PROG1" | "XF86LAUNCH1" => "PredatorSense".to_string(),
        "KEY_PROG2" | "XF86LAUNCH2" => "Launch 2".to_string(),
        "KEY_ASSISTANT" | "XF86ASSISTANT" => "Copilot".to_string(),
        "KEY_CAPSLOCK" | "CAPS_LOCK" => "Caps Lock".to_string(),
        "KEY_ESC" | "ESCAPE" => "Esc".to_string(),
        "KEY_LEFTCTRL" | "CONTROL_L" => "Left Ctrl".to_string(),
        "KEY_RIGHTCTRL" | "CONTROL_R" => "Right Ctrl".to_string(),
        "KEY_LEFTALT" | "ALT_L" => "Left Alt".to_string(),
        "KEY_RIGHTALT" | "ALT_R" => "Right Alt".to_string(),
        "KEY_LEFTSHIFT" | "SHIFT_L" => "Left Shift".to_string(),
        "KEY_RIGHTSHIFT" | "SHIFT_R" => "Right Shift".to_string(),
        "KEY_LEFTMETA" | "SUPER_L" => "Left Super".to_string(),
        "KEY_RIGHTMETA" | "SUPER_R" => "Right Super".to_string(),
        "KEY_SPACE" | "SPACE" => "Space".to_string(),
        "KEY_ENTER" | "RETURN" => "Enter".to_string(),
        "KEY_BACKSPACE" | "BACKSPACE" => "Backspace".to_string(),
        "KEY_DELETE" | "DELETE" => "Del".to_string(),
        "KEY_INSERT" | "INSERT" => "Ins".to_string(),
        "KEY_SYSRQ" | "PRINT" => "PrtSc".to_string(),
        "KEY_PAGEUP" | "PAGE_UP" => "PgUp".to_string(),
        "KEY_PAGEDOWN" | "PAGE_DOWN" => "PgDn".to_string(),
        "KEY_COMPOSE" | "MENU" => "Menu".to_string(),
        "KEY_VOLUMEUP" | "XF86AUDIORAISEVOLUME" => "Vol +".to_string(),
        "KEY_VOLUMEDOWN" | "XF86AUDIOLOWERVOLUME" => "Vol -".to_string(),
        "KEY_MUTE" | "XF86AUDIOMUTE" => "Mute".to_string(),
        "KEY_MICMUTE" | "XF86AUDIOMICMUTE" => "Mic Mute".to_string(),
        "KEY_PLAYPAUSE" | "XF86AUDIOPLAY" => "Play/Pause".to_string(),
        "KEY_NEXTSONG" | "XF86AUDIONEXT" => "Next".to_string(),
        "KEY_PREVIOUSSONG" | "XF86AUDIOPREV" => "Prev".to_string(),
        "KEY_BRIGHTNESSUP" | "XF86MONBRIGHTNESSUP" => "Bright +".to_string(),
        "KEY_BRIGHTNESSDOWN" | "XF86MONBRIGHTNESSDOWN" => "Bright -".to_string(),
        "KEY_KBDILLUMTOGGLE" | "XF86KBDLIGHTONOFF" => "Kbd Light".to_string(),
        "KEY_TOUCHPAD_TOGGLE" | "XF86TOUCHPADTOGGLE" => "Touchpad".to_string(),
        "KEY_CALC" | "XF86CALCULATOR" => "Calc".to_string(),
        _ => {
            let stripped = trimmed
                .strip_prefix("KEY_")
                .or_else(|| trimmed.strip_prefix("XF86"))
                .unwrap_or(trimmed);
            if stripped.len() == 1 {
                stripped.to_uppercase()
            } else {
                stripped.replace('_', " ")
            }
        }
    }
}

/// Convert any GNOME (`<Control><Alt>t`) or human (`Super+Shift+F23`) binding into keycap tokens.
pub fn format_binding_tokens(binding: &str) -> Vec<String> {
    if let Ok(combo) = KeyCombo::parse(binding) {
        return combo.keycap_tokens();
    }
    let mut tokens = Vec::new();
    let mut rem = binding.trim().to_string();
    while rem.starts_with('<') {
        let Some(end) = rem.find('>') else {
            break;
        };
        let mod_name = match rem[1..end].to_lowercase().as_str() {
            "control" | "ctrl" | "primary" => "Ctrl",
            "alt" | "mod1" => "Alt",
            "shift" => "Shift",
            "super" | "meta" | "mod4" => "Super",
            other => {
                tokens.push(other.to_string());
                rem = rem[end + 1..].to_string();
                continue;
            }
        };
        tokens.push(mod_name.to_string());
        rem = rem[end + 1..].to_string();
    }
    if !rem.trim().is_empty() {
        tokens.push(human_key_label(rem.trim()));
    }
    if tokens.is_empty() {
        tokens.push(binding.to_string());
    }
    tokens
}

pub fn parse_evdev_key(name: &str) -> Option<KeyCode> {
    let upper = name.trim().to_uppercase();
    if let Some(&(_, _, _, code)) = KEY_CATALOG
        .iter()
        .find(|(_, c, g, _)| *c == upper || g.eq_ignore_ascii_case(name.trim()))
    {
        return Some(code);
    }
    if let Ok(code) = upper.parse::<KeyCode>() {
        return Some(code);
    }
    let prefixed = if upper.starts_with("KEY_") {
        upper
    } else {
        format!("KEY_{upper}")
    };
    prefixed.parse::<KeyCode>().ok()
}

pub fn canonicalize_key_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(&(_, canon, _, _)) = KEY_CATALOG.iter().find(|(label, canon, gnome, _)| {
        canon.eq_ignore_ascii_case(trimmed)
            || gnome.eq_ignore_ascii_case(trimmed)
            || label.eq_ignore_ascii_case(trimmed)
            || key_short_name(canon).eq_ignore_ascii_case(trimmed)
    }) {
        return Some(canon.to_string());
    }
    parse_evdev_key(trimmed).map(|k| format!("{k:?}"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RemapTarget {
    /// Emit a single key or modifier+key combination.
    KeyCombo { combo: KeyCombo },
    /// Launch PredatorSense (GUI or TUI).
    OpenPredatorSense,
    /// Run a custom shell command as the desktop user.
    RunCommand { command: String },
    /// Disable/swallow the key completely.
    Disabled,
}

impl RemapTarget {
    pub fn display_string(&self) -> String {
        match self {
            RemapTarget::KeyCombo { combo } => combo.display_string(),
            RemapTarget::OpenPredatorSense => "Open PredatorSense".to_string(),
            RemapTarget::RunCommand { command } => format!("Run: {}", command),
            RemapTarget::Disabled => "Disabled (Swallow)".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemapRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub source: KeyCombo,
    pub target: RemapTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomShortcut {
    pub id: String,
    pub name: String,
    pub binding: String,
    pub command: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeymapConfig {
    pub remaps: Vec<RemapRule>,
    pub custom_shortcuts: Vec<CustomShortcut>,
    /// Command executed when `OpenPredatorSense` is triggered.
    pub predator_sense_command: String,
}

impl Default for KeymapConfig {
    fn default() -> Self {
        Self {
            remaps: vec![RemapRule {
                id: "predator-sense-key".to_string(),
                name: "PredatorSense Key → Open PredatorSense".to_string(),
                enabled: true,
                source: KeyCombo::single("KEY_PROG1"),
                target: RemapTarget::OpenPredatorSense,
            }],
            custom_shortcuts: Vec::new(),
            predator_sense_command: "predator-sense --gui".to_string(),
        }
    }
}

impl KeymapConfig {
    pub fn default_path() -> PathBuf {
        let base = crate::config::AppState::resolve_path(None);
        base.parent()
            .unwrap_or_else(|| Path::new("."))
            .join("keymaps.json")
    }

    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(txt) => serde_json::from_str(&txt).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating keymap dir {:?}: {}", parent, e))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed serializing keymaps: {}", e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("Failed writing temp keymaps: {}", e))?;
        fs::rename(&tmp, path).map_err(|e| format!("Failed saving keymaps: {}", e))?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemShortcut {
    pub source: String,
    pub name: String,
    pub binding: String,
    pub command: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub severity: ConflictSeverity,
    pub binding: String,
    pub summary: String,
    pub suggestion: String,
}

/// Normalize any accelerator string into a canonical comparable form (`super+shift+KEY_F23`).
pub fn normalize_binding(binding: &str) -> Option<String> {
    let combo = KeyCombo::parse(binding).ok()?;
    let mut parts = Vec::new();
    if combo.mods.super_key {
        parts.push("super");
    }
    if combo.mods.ctrl {
        parts.push("ctrl");
    }
    if combo.mods.alt {
        parts.push("alt");
    }
    if combo.mods.shift {
        parts.push("shift");
    }
    parts.push(&combo.key);
    Some(parts.join("+"))
}

/// Check all active remaps and system keyboard shortcuts for conflicts.
pub fn detect_conflicts(
    config: &KeymapConfig,
    system_shortcuts: &[SystemShortcut],
) -> Vec<Conflict> {
    let mut conflicts = Vec::new();

    // 1. Duplicate remap sources
    let mut seen_sources: HashMap<String, &RemapRule> = HashMap::new();
    for rule in config.remaps.iter().filter(|r| r.enabled) {
        let key = normalize_binding(&rule.source.display_string())
            .unwrap_or_else(|| rule.source.display_string());
        if let Some(prev) = seen_sources.get(&key) {
            conflicts.push(Conflict {
                severity: ConflictSeverity::Error,
                binding: rule.source.display_string(),
                summary: format!(
                    "Duplicate remap source: '{}' and '{}' both intercept {}",
                    prev.name,
                    rule.name,
                    rule.source.display_string()
                ),
                suggestion: "Disable or delete one of the duplicate remap rules.".to_string(),
            });
        } else {
            seen_sources.insert(key, rule);
        }
    }

    // 2. Chained / circular remaps (target of one rule == source of another)
    for rule in config.remaps.iter().filter(|r| r.enabled) {
        if let RemapTarget::KeyCombo { ref combo } = rule.target
            && let Some(target_norm) = normalize_binding(&combo.display_string())
            && let Some(other) = seen_sources.get(&target_norm)
            && other.id != rule.id
        {
            conflicts.push(Conflict {
                severity: ConflictSeverity::Warning,
                binding: combo.display_string(),
                summary: format!(
                    "Chained remap: '{}' outputs {}, which is intercepted by '{}'",
                    rule.name,
                    combo.display_string(),
                    other.name
                ),
                suggestion: "Point the first remap directly to the final target.".to_string(),
            });
        }
    }

    // 3. System shortcut collisions (duplicate system shortcuts + remap output vs system)
    let mut sys_by_binding: HashMap<String, Vec<&SystemShortcut>> = HashMap::new();
    for sc in system_shortcuts {
        if sc.binding.is_empty() || sc.binding == "disabled" {
            continue;
        }
        if let Some(norm) = normalize_binding(&sc.binding) {
            sys_by_binding.entry(norm).or_default().push(sc);
        }
    }

    for (norm, list) in &sys_by_binding {
        if list.len() > 1 {
            let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
            conflicts.push(Conflict {
                severity: ConflictSeverity::Error,
                binding: list[0].binding.clone(),
                summary: format!(
                    "System shortcut conflict on {}: {}",
                    norm,
                    names.join(" vs ")
                ),
                suggestion: "Rebind or remove one of the conflicting system shortcuts."
                    .to_string(),
            });
        }
    }

    // 4. Custom shortcuts in KeymapConfig vs existing system shortcuts (excluding itself)
    for cs in config.custom_shortcuts.iter().filter(|c| c.enabled) {
        if let Some(norm) = normalize_binding(&cs.binding)
            && let Some(list) = sys_by_binding.get(&norm)
        {
            for sc in list {
                let is_self = sc.source.contains(&cs.id) && sc.name == cs.name;
                if !is_self {
                    conflicts.push(Conflict {
                        severity: ConflictSeverity::Error,
                        binding: cs.binding.clone(),
                        summary: format!(
                            "Custom shortcut '{}' ({}) conflicts with system '{}' ({})",
                            cs.name, cs.binding, sc.name, sc.source
                        ),
                        suggestion: "Choose a different key combination for your custom shortcut."
                            .to_string(),
                    });
                }
            }
        }
    }

    // 5. Remap output vs system shortcut
    for rule in config.remaps.iter().filter(|r| r.enabled) {
        if let RemapTarget::KeyCombo { ref combo } = rule.target
            && let Some(norm) = normalize_binding(&combo.display_string())
            && let Some(list) = sys_by_binding.get(&norm)
        {
            let names: Vec<&str> = list.iter().map(|s| s.name.as_str()).collect();
            conflicts.push(Conflict {
                severity: ConflictSeverity::Warning,
                binding: combo.display_string(),
                summary: format!(
                    "Remap '{}' outputs {}, which triggers system shortcut(s): {}",
                    rule.name,
                    combo.display_string(),
                    names.join(", ")
                ),
                suggestion: "Verify this is intentional, or pick a non-colliding target."
                    .to_string(),
            });
        }
    }

    conflicts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_gnome_and_human_combos() {
        let g = KeyCombo::parse("<Super><Shift>F23").unwrap();
        assert_eq!(g, KeyCombo::copilot_chord());
        assert_eq!(g.display_string(), "Super+Shift+F23");
        assert_eq!(g.to_gnome_accel(), "<Super><Shift>F23");

        let h = KeyCombo::parse("Ctrl+Alt+T").unwrap();
        assert!(h.mods.ctrl && h.mods.alt && !h.mods.shift);
        assert_eq!(h.key, "KEY_T");
        assert_eq!(h.to_gnome_accel(), "<Control><Alt>t");
        assert_eq!(
            format_binding_tokens("<Control><Alt>t"),
            vec!["Ctrl", "Alt", "T"]
        );
        assert_eq!(
            format_binding_tokens("KEY_PROG1"),
            vec!["PredatorSense"]
        );
        assert_eq!(
            format_binding_tokens("<Super><Shift>F23"),
            vec!["Super", "Shift", "F23"]
        );
    }

    #[test]
    fn detects_duplicate_remap_and_system_conflict() {
        let mut cfg = KeymapConfig::default();
        cfg.remaps.push(RemapRule {
            id: "dup".into(),
            name: "Duplicate PROG1".into(),
            enabled: true,
            source: KeyCombo::single("KEY_PROG1"),
            target: RemapTarget::Disabled,
        });
        cfg.custom_shortcuts.push(CustomShortcut {
            id: "term".into(),
            name: "My Terminal".into(),
            binding: "<Control><Alt>t".into(),
            command: "ghostty".into(),
            enabled: true,
        });

        let sys = vec![SystemShortcut {
            source: "org.gnome.settings-daemon.plugins.media-keys".into(),
            name: "terminal".into(),
            binding: "<Control><Alt>t".into(),
            command: None,
        }];

        let conflicts = detect_conflicts(&cfg, &sys);
        assert!(conflicts.iter().any(|c| c.summary.contains("Duplicate")));
        assert!(conflicts
            .iter()
            .any(|c| c.summary.contains("My Terminal") && c.summary.contains("terminal")));
    }
}
