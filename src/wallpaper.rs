use crate::config::{parse_color, Rgb};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct WallpaperTheme {
    pub wallpaper: String,
    pub primary: Rgb,
    pub keyboard_zones: [Rgb; 4],
    pub lightbar_zones: [Rgb; 7],
    pub cover_logo_zones: [Rgb; 3],
    pub base_logo: Rgb,
}

fn interpolate(c1: Rgb, c2: Rgb, factor: f32) -> Rgb {
    let f = factor.clamp(0.0, 1.0);
    [
        (c1[0] as f32 + (c2[0] as f32 - c1[0] as f32) * f).round() as u8,
        (c1[1] as f32 + (c2[1] as f32 - c1[1] as f32) * f).round() as u8,
        (c1[2] as f32 + (c2[2] as f32 - c1[2] as f32) * f).round() as u8,
    ]
}

fn gradient<const N: usize>(colors: &[Rgb]) -> [Rgb; N] {
    let default = [0x00, 0xAE, 0xC7];
    if colors.is_empty() {
        return [default; N];
    }
    if colors.len() == 1 || N <= 1 {
        return [colors[0]; N];
    }
    let mut out = [default; N];
    let segs = colors.len() - 1;
    for (i, slot) in out.iter_mut().enumerate() {
        let pos = (i as f32 / (N - 1) as f32) * (segs as f32);
        let idx = (pos as usize).min(segs - 1);
        let factor = pos - idx as f32;
        *slot = interpolate(colors[idx], colors[idx + 1], factor);
    }
    out
}

fn color_richness(c: Rgb) -> f32 {
    let max_c = c[0].max(c[1]).max(c[2]) as f32;
    let min_c = c[0].min(c[1]).min(c[2]) as f32;
    let sat = if max_c > 0.0 {
        (max_c - min_c) / max_c
    } else {
        0.0
    };
    let val = max_c / 255.0;
    sat * 0.7 + val * 0.3
}

pub fn detect_desktop_wallpaper() -> Option<String> {
    // 1. GNOME gsettings
    for key in ["picture-uri", "picture-uri-dark"] {
        if let Ok(out) = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.background", key])
            .output()
            && out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .trim_matches(|c| c == '\'' || c == '"')
                    .to_string();
                if let Some(raw) = s.strip_prefix("file://")
                    && Path::new(raw).exists() && !raw.ends_with(".xml") {
                        return Some(raw.to_string());
                    }
            }
    }

    // 2. swww (Hyprland / Sway)
    if let Ok(out) = Command::new("swww").arg("query").output()
        && out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            for line in txt.lines() {
                if let Some(pos) = line.find("image:") {
                    let cand = line[pos + 6..].trim();
                    if Path::new(cand).exists() {
                        return Some(cand.to_string());
                    }
                }
            }
        }

    // 3. hyprpaper
    if let Ok(out) = Command::new("hyprctl")
        .args(["hyprpaper", "listloaded"])
        .output()
        && out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let p = line.trim();
                if Path::new(p).exists() {
                    return Some(p.to_string());
                }
            }
        }

    // 4. pywal cache
    if let Some(home) = dirs::home_dir() {
        let wal = home.join(".cache/wal/colors.json");
        if let Ok(txt) = fs::read_to_string(&wal)
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt)
                && let Some(wp) = v.get("wallpaper").and_then(|w| w.as_str())
                    && Path::new(wp).exists() {
                        return Some(wp.to_string());
                    }
    }
    None
}

fn palette_from_pywal(target: Option<&Path>) -> Option<(String, Vec<Rgb>)> {
    let wal = dirs::home_dir()?.join(".cache/wal/colors.json");
    let txt = fs::read_to_string(&wal).ok()?;
    let v: serde_json::Value = serde_json::from_str(&txt).ok()?;
    let cached_wp = v.get("wallpaper").and_then(|w| w.as_str()).unwrap_or("");
    if let Some(req) = target
        && (cached_wp.is_empty() || Path::new(cached_wp) != req) {
            return None;
        }
    let colors_obj = v.get("colors")?.as_object()?;
    let mut palette = Vec::new();
    for i in 0..16 {
        if let Some(hx) = colors_obj
            .get(&format!("color{}", i))
            .and_then(|c| c.as_str())
            && let Ok(rgb) = parse_color(hx) {
                palette.push(rgb);
            }
    }
    if palette.is_empty() {
        None
    } else {
        Some((cached_wp.to_string(), palette))
    }
}

fn palette_from_image(path: &Path) -> Result<Vec<Rgb>, String> {
    let img = image::open(path)
        .map_err(|e| format!("Failed opening wallpaper {:?}: {}", path, e))?
        .thumbnail(96, 96)
        .to_rgb8();

    // Bucket into 5-bit color bins to extract dominant vivid hues quickly
    #[derive(Default)]
    struct ColorBin {
        count: u64,
        r_sum: u64,
        g_sum: u64,
        b_sum: u64,
    }
    let mut bins: HashMap<(u8, u8, u8), ColorBin> = HashMap::new();
    for px in img.pixels() {
        let [r, g, b] = px.0;
        let key = (r >> 3, g >> 3, b >> 3);
        let entry = bins.entry(key).or_default();
        entry.count += 1;
        entry.r_sum += r as u64;
        entry.g_sum += g as u64;
        entry.b_sum += b as u64;
    }

    let mut ranked: Vec<(u64, Rgb)> = bins
        .into_values()
        .map(|bin| {
            (
                bin.count,
                [
                    (bin.r_sum / bin.count) as u8,
                    (bin.g_sum / bin.count) as u8,
                    (bin.b_sum / bin.count) as u8,
                ],
            )
        })
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.0));

    let palette: Vec<Rgb> = ranked.into_iter().take(16).map(|(_, c)| c).collect();
    if palette.is_empty() {
        Err("Image produced empty palette".into())
    } else {
        Ok(palette)
    }
}

pub fn create_theme_from_wallpaper(explicit_path: Option<&str>) -> Result<WallpaperTheme, String> {
    let resolved: Option<PathBuf> = match explicit_path {
        Some(p) if !p.is_empty() => Some(PathBuf::from(p)),
        _ => detect_desktop_wallpaper().map(PathBuf::from),
    };

    let (wp_label, palette) = if let Some(pair) = palette_from_pywal(resolved.as_deref()) {
        pair
    } else if let Some(ref p) = resolved {
        if !p.exists() {
            return Err(format!("Wallpaper file not found: {}", p.display()));
        }
        (p.display().to_string(), palette_from_image(p)?)
    } else {
        return Err("Could not detect active desktop wallpaper; specify a path with --wallpaper <PATH>".into());
    };

    let mut accents: Vec<Rgb> = if palette.len() >= 7 {
        palette[1..7].to_vec()
    } else {
        palette.clone()
    };
    accents.sort_by(|a, b| {
        color_richness(*b)
            .partial_cmp(&color_richness(*a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let primary = *accents.first().unwrap_or(&[0x00, 0xAE, 0xC7]);
    let secondary = *accents.get(1).unwrap_or(&primary);
    let tertiary = *accents.get(2).unwrap_or(&secondary);
    let quaternary = *accents.get(3).unwrap_or(&tertiary);

    Ok(WallpaperTheme {
        wallpaper: wp_label,
        primary,
        keyboard_zones: gradient::<4>(&[primary, secondary, tertiary, quaternary]),
        lightbar_zones: gradient::<7>(&[primary, secondary, tertiary, primary]),
        cover_logo_zones: [secondary, primary, secondary],
        base_logo: primary,
    })
}
