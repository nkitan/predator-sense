use crate::keymap::{CustomShortcut, SystemShortcut};
use std::process::Command;

const GNOME_SCHEMAS: &[&str] = &[
    "org.gnome.desktop.wm.keybindings",
    "org.gnome.settings-daemon.plugins.media-keys",
    "org.gnome.shell.keybindings",
    "org.gnome.mutter.keybindings",
    "org.gnome.mutter.wayland.keybindings",
];

const CUSTOM_PREFIX: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
const MANAGED_TAG: &str = "predator-sense-";

pub fn is_gnome_available() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !desktop.to_uppercase().contains("GNOME") {
        return false;
    }
    Command::new("gsettings")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Parse a GVariant string array like `['<Super>l', '<Control><Alt>t']` or `@as []`.
pub fn parse_gvariant_str_list(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "@as []" || trimmed == "[]" {
        return Vec::new();
    }
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);

    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    let mut quote_char = '\'';
    let mut escape = false;

    for ch in inner.chars() {
        if escape {
            current.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && in_quote {
            escape = true;
            continue;
        }
        if !in_quote && (ch == '\'' || ch == '"') {
            in_quote = true;
            quote_char = ch;
            current.clear();
        } else if in_quote && ch == quote_char {
            in_quote = false;
            let val = current.trim().to_string();
            if !val.is_empty() {
                items.push(val);
            }
        } else if in_quote {
            current.push(ch);
        }
    }
    items
}

pub fn format_gvariant_str_list(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".to_string();
    }
    let escaped: Vec<String> = items
        .iter()
        .map(|s| format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", escaped.join(", "))
}

fn gsettings_get(schema: &str, key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn gsettings_set(schema: &str, key: &str, val: &str) -> Result<(), String> {
    let out = Command::new("gsettings")
        .args(["set", schema, key, val])
        .output()
        .map_err(|e| format!("Failed running gsettings: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("gsettings set {schema} {key} failed: {err}"));
    }
    Ok(())
}

fn strip_gvariant_str(raw: &str) -> String {
    let s = raw.trim();
    if (s.starts_with('\'') && s.ends_with('\'')) || (s.starts_with('"') && s.ends_with('"')) {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

/// Read all active system keyboard shortcuts (GNOME gsettings).
pub fn list_system_shortcuts() -> Vec<SystemShortcut> {
    if !is_gnome_available() {
        return Vec::new();
    }
    let mut shortcuts = Vec::new();

    for &schema in GNOME_SCHEMAS {
        let Ok(out) = Command::new("gsettings")
            .args(["list-recursively", schema])
            .output()
        else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let txt = String::from_utf8_lossy(&out.stdout);
        for line in txt.lines() {
            // Format: "<schema> <key> <value>"
            let mut parts = line.splitn(3, ' ');
            let (Some(sch), Some(key), Some(val)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if key == "custom-keybindings" {
                continue;
            }
            for binding in parse_gvariant_str_list(val) {
                if binding == "disabled" {
                    continue;
                }
                shortcuts.push(SystemShortcut {
                    source: sch.to_string(),
                    name: key.to_string(),
                    binding,
                    command: None,
                });
            }
        }
    }

    // Read custom-keybindings
    if let Some(raw_paths) = gsettings_get(
        "org.gnome.settings-daemon.plugins.media-keys",
        "custom-keybindings",
    ) {
        for path in parse_gvariant_str_list(&raw_paths) {
            let rel = format!("org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:{path}");
            let name = gsettings_get(&rel, "name")
                .map(|s| strip_gvariant_str(&s))
                .unwrap_or_else(|| path.clone());
            let binding = gsettings_get(&rel, "binding")
                .map(|s| strip_gvariant_str(&s))
                .unwrap_or_default();
            let command = gsettings_get(&rel, "command").map(|s| strip_gvariant_str(&s));
            if !binding.is_empty() && binding != "disabled" {
                shortcuts.push(SystemShortcut {
                    source: path,
                    name,
                    binding,
                    command,
                });
            }
        }
    }

    shortcuts
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
        .collect()
}

/// Hook custom shortcuts from `KeymapConfig` into GNOME's `custom-keybindings` registry.
/// Preserves existing non-predator-sense custom shortcuts.
pub fn sync_custom_shortcuts_to_gnome(customs: &[CustomShortcut]) -> Result<usize, String> {
    if !is_gnome_available() {
        return Err("GNOME gsettings not available in this session".to_string());
    }

    let existing_raw = gsettings_get(
        "org.gnome.settings-daemon.plugins.media-keys",
        "custom-keybindings",
    )
    .unwrap_or_else(|| "@as []".to_string());

    let mut paths: Vec<String> = parse_gvariant_str_list(&existing_raw)
        .into_iter()
        .filter(|p| !p.contains(MANAGED_TAG))
        .collect();

    let mut count = 0usize;
    for cs in customs.iter().filter(|c| c.enabled) {
        let slug = sanitize_id(&cs.id);
        let path = format!("{CUSTOM_PREFIX}{MANAGED_TAG}{slug}/");
        let rel = format!("org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:{path}");
        gsettings_set(&rel, "name", &cs.name)?;
        gsettings_set(&rel, "command", &cs.command)?;
        gsettings_set(&rel, "binding", &cs.binding)?;
        if !paths.contains(&path) {
            paths.push(path);
        }
        count += 1;
    }

    let list_val = format_gvariant_str_list(&paths);
    gsettings_set(
        "org.gnome.settings-daemon.plugins.media-keys",
        "custom-keybindings",
        &list_val,
    )?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_gvariant_lists() {
        assert!(parse_gvariant_str_list("@as []").is_empty());
        assert!(parse_gvariant_str_list("[]").is_empty());
        let parsed = parse_gvariant_str_list("['<Super>l', '<Control><Alt>t']");
        assert_eq!(parsed, vec!["<Super>l", "<Control><Alt>t"]);
        assert_eq!(
            format_gvariant_str_list(&parsed),
            "['<Super>l', '<Control><Alt>t']"
        );
        assert_eq!(format_gvariant_str_list(&[]), "@as []");
    }
}
