//! User-imported custom themes with paired dark and light colorschemes.
//! Stored as `<data_dir>/themes/<id>.json`.
use super::palettes::{PALETTES, Palette};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{OnceLock, RwLock},
};

pub(crate) const SYNTAX_KEYS: [&str; 11] = [
    "keyword", "callable", "string", "type", "tag", "number", "comment", "property", "meta",
    "invalid", "heading",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ThemeVariant {
    pub palette: Palette,
    pub syntax: Option<[u32; 11]>,
    pub diff: Option<[u32; 4]>,
    pub ansi: Option<[u32; 16]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CustomTheme {
    pub id: String,
    pub name: String,
    pub dark: ThemeVariant,
    pub light: ThemeVariant,
}

impl CustomTheme {
    pub(crate) fn variant(&self, light: bool) -> &ThemeVariant {
        if light { &self.light } else { &self.dark }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DiffJson {
    add_bg: String,
    del_bg: String,
    add_fg: String,
    del_fg: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct VariantJson {
    surface: String,
    panel: String,
    #[serde(default)]
    solid: Option<String>,
    content: String,
    accent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    syntax: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    diff: Option<DiffJson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ansi: Option<Vec<String>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ThemeJson {
    #[serde(default)]
    id: String,
    name: String,
    dark: VariantJson,
    light: VariantJson,
}

static REGISTRY: OnceLock<RwLock<Vec<CustomTheme>>> = OnceLock::new();

fn registry() -> &'static RwLock<Vec<CustomTheme>> {
    REGISTRY.get_or_init(|| RwLock::new(Vec::new()))
}

pub(crate) fn themes_dir() -> PathBuf {
    crate::data_dir().join("themes")
}

/// Load all custom themes from `<data_dir>/themes`.
pub(crate) fn init(dir: &Path) {
    let loaded = load_from_dir(dir);
    if let Ok(mut guard) = registry().write() {
        *guard = loaded;
    }
}

pub(crate) fn list() -> Vec<CustomTheme> {
    registry()
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

pub(crate) fn find(id: &str) -> Option<CustomTheme> {
    registry()
        .read()
        .ok()
        .and_then(|guard| guard.iter().find(|t| t.id == id).cloned())
}

pub(crate) fn is_custom(id: &str) -> bool {
    find(id).is_some()
}

/// Import one theme object or an array of theme objects from `source` into `dir`.
pub(crate) fn import_file(source: &Path, dir: &Path) -> Result<Vec<CustomTheme>, String> {
    let metadata = std::fs::metadata(source).map_err(|e| format!("Cannot read theme file: {e}"))?;
    if metadata.len() > 2 * 1024 * 1024 {
        return Err("Theme file is larger than 2 MB.".into());
    }
    let text = std::fs::read_to_string(source)
        .map_err(|e| format!("Cannot read theme file as UTF-8: {e}"))?;
    let parsed = parse_themes_json(&text)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create themes folder: {e}"))?;

    let mut imported = Vec::with_capacity(parsed.len());
    for (theme, raw) in parsed {
        let out_path = dir.join(format!("{}.json", theme.id));
        let formatted = serde_json::to_string_pretty(&raw)
            .map_err(|e| format!("Cannot serialize theme: {e}"))?;
        std::fs::write(&out_path, formatted)
            .map_err(|e| format!("Cannot write theme file: {e}"))?;
        imported.push(theme);
    }

    let reloaded = load_from_dir(dir);
    if let Ok(mut guard) = registry().write() {
        *guard = reloaded;
    }
    Ok(imported)
}

pub(crate) fn remove(id: &str, dir: &Path) -> Result<(), String> {
    let slug = sanitize_id(id);
    if slug.is_empty() || slug != id {
        return Err("Invalid theme identifier.".into());
    }
    let path = dir.join(format!("{slug}.json"));
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("Cannot remove theme file: {e}"))?;
    }
    if let Ok(mut guard) = registry().write() {
        guard.retain(|t| t.id != slug);
    }
    Ok(())
}

fn load_from_dir(dir: &Path) -> Vec<CustomTheme> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut themes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Ok(parsed) = parse_themes_json(&text) {
            for (theme, _) in parsed {
                if !themes.iter().any(|existing: &CustomTheme| existing.id == theme.id) {
                    themes.push(theme);
                }
            }
        }
    }
    themes.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    themes
}

fn parse_themes_json(text: &str) -> Result<Vec<(CustomTheme, ThemeJson)>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("Invalid JSON: {e}"))?;
    let raw_list: Vec<ThemeJson> = match value {
        serde_json::Value::Array(_) => serde_json::from_value(value)
            .map_err(|e| format!("Invalid theme list: {e}"))?,
        serde_json::Value::Object(_) => vec![
            serde_json::from_value(value).map_err(|e| format!("Invalid theme object: {e}"))?,
        ],
        _ => return Err("Expected a JSON theme object or an array of theme objects.".into()),
    };
    if raw_list.is_empty() {
        return Err("Theme file does not contain any themes.".into());
    }
    let mut out = Vec::with_capacity(raw_list.len());
    for mut raw in raw_list {
        let name = raw.name.trim().to_owned();
        if name.is_empty() {
            return Err("Theme is missing a non-empty \"name\".".into());
        }
        let id_source = if raw.id.trim().is_empty() {
            name.as_str()
        } else {
            raw.id.as_str()
        };
        let id = sanitize_id(id_source);
        if id.is_empty() {
            return Err(format!("Theme \"{name}\" has an invalid \"id\"."));
        }
        if PALETTES.iter().any(|row| row.0 == id) {
            return Err(format!(
                "Theme id \"{id}\" conflicts with a built-in preset. Use a different \"id\"."
            ));
        }
        let dark = parse_variant(&raw.dark, false, &name)?;
        let light = parse_variant(&raw.light, true, &name)?;
        raw.id = id.clone();
        raw.name = name.clone();
        out.push((
            CustomTheme {
                id,
                name,
                dark,
                light,
            },
            raw,
        ));
    }
    Ok(out)
}

fn parse_variant(v: &VariantJson, light: bool, theme_name: &str) -> Result<ThemeVariant, String> {
    let mode = if light { "light" } else { "dark" };
    let hex = |field: &str, value: &str| -> Result<u32, String> {
        parse_hex_color(value).ok_or_else(|| {
            format!("Theme \"{theme_name}\" ({mode}.{field}) must be a #rrggbb hex color, got \"{value}\".")
        })
    };
    let surface = hex("surface", &v.surface)?;
    let panel = hex("panel", &v.panel)?;
    let solid = match &v.solid {
        Some(s) => hex("solid", s)?,
        None => panel,
    };
    let content = hex("content", &v.content)?;
    let accent = hex("accent", &v.accent)?;

    let syntax = match &v.syntax {
        Some(map) if !map.is_empty() => {
            let defaults = crate::theme::default_syntax_palette(light);
            let mut out = defaults;
            for (ix, key) in SYNTAX_KEYS.iter().enumerate() {
                if let Some(raw) = map.get(*key) {
                    out[ix] = hex(&format!("syntax.{key}"), raw)?;
                }
            }
            Some(out)
        }
        _ => None,
    };

    let diff = match &v.diff {
        Some(d) => Some([
            hex("diff.add_bg", &d.add_bg)?,
            hex("diff.del_bg", &d.del_bg)?,
            hex("diff.add_fg", &d.add_fg)?,
            hex("diff.del_fg", &d.del_fg)?,
        ]),
        None => None,
    };

    let ansi = match &v.ansi {
        Some(list) if !list.is_empty() => {
            if list.len() != 16 {
                return Err(format!(
                    "Theme \"{theme_name}\" ({mode}.ansi) must have exactly 16 hex colors, got {}.",
                    list.len()
                ));
            }
            let mut out = [0u32; 16];
            for (ix, raw) in list.iter().enumerate() {
                out[ix] = hex(&format!("ansi[{ix}]"), raw)?;
            }
            Some(out)
        }
        _ => None,
    };

    Ok(ThemeVariant {
        palette: Palette {
            surface,
            panel,
            solid,
            content,
            accent,
        },
        syntax,
        diff,
        ansi,
    })
}

fn parse_hex_color(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    (hex.len() == 6)
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            last_dash = false;
        } else if (lower == '-' || lower == '_' || lower.is_whitespace())
            && !last_dash
            && !out.is_empty()
        {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.truncate(64);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATPPUCCIN_JSON: &str = r##"{
      "id": "catppuccin",
      "name": "Catppuccin",
      "dark": {
        "surface": "#181825",
        "panel": "#1e1e2e",
        "solid": "#313244",
        "content": "#cdd6f4",
        "accent": "#cba6f7",
        "syntax": {
          "keyword": "#cba6f7",
          "callable": "#89b4fa",
          "string": "#a6e3a1",
          "type": "#f9e2af",
          "tag": "#f38ba8",
          "number": "#fab387",
          "comment": "#7f849c",
          "property": "#b4befe",
          "meta": "#94e2d5",
          "invalid": "#f38ba8",
          "heading": "#f5c2e7"
        },
        "diff": {
          "add_bg": "#a6e3a1",
          "del_bg": "#f38ba8",
          "add_fg": "#a6e3a1",
          "del_fg": "#f38ba8"
        },
        "ansi": [
          "#45475a", "#f38ba8", "#a6e3a1", "#f9e2af",
          "#89b4fa", "#f5c2e7", "#94e2d5", "#bac2de",
          "#585b70", "#f38ba8", "#a6e3a1", "#f9e2af",
          "#89b4fa", "#f5c2e7", "#94e2d5", "#a6adc8"
        ]
      },
      "light": {
        "surface": "#e6e9ef",
        "panel": "#eff1f5",
        "solid": "#ccd0da",
        "content": "#4c4f69",
        "accent": "#8839ef",
        "syntax": {
          "keyword": "#8839ef",
          "callable": "#1e66f5",
          "string": "#40a02b",
          "type": "#df8e1d",
          "tag": "#d20f39",
          "number": "#fe640b",
          "comment": "#8c8fa1",
          "property": "#7287fd",
          "meta": "#179299",
          "invalid": "#d20f39",
          "heading": "#ea76cb"
        }
      }
    }"##;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "monocode-{tag}-{}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn parses_catppuccin_dark_and_light_pair_and_round_trips_on_disk() {
        let dir = TempDir::new("custom-themes");
        let src = dir.path().join("catppuccin.json");
        let themes_dir = dir.path().join("themes");
        std::fs::write(&src, CATPPUCCIN_JSON).unwrap();

        let imported = import_file(&src, &themes_dir).unwrap();
        assert_eq!(imported.len(), 1);
        let theme = &imported[0];
        assert_eq!(theme.id, "catppuccin");
        assert_eq!(theme.name, "Catppuccin");
        assert_eq!(theme.dark.palette.surface, 0x181825);
        assert_eq!(theme.dark.palette.panel, 0x1e1e2e);
        assert_eq!(theme.dark.palette.solid, 0x313244);
        assert_eq!(theme.dark.palette.content, 0xcdd6f4);
        assert_eq!(theme.dark.palette.accent, 0xcba6f7);
        assert_eq!(theme.dark.ansi.unwrap()[1], 0xf38ba8);
        assert_eq!(theme.light.palette.surface, 0xe6e9ef);
        assert_eq!(theme.light.palette.panel, 0xeff1f5);
        assert_eq!(theme.light.palette.content, 0x4c4f69);
        assert_eq!(theme.light.palette.accent, 0x8839ef);
        assert!(theme.light.ansi.is_none());

        let reloaded = load_from_dir(&themes_dir);
        assert_eq!(reloaded, imported);

        remove("catppuccin", &themes_dir).unwrap();
        assert!(load_from_dir(&themes_dir).is_empty());
    }

    #[test]
    fn minimal_five_color_pair_derives_id_and_solid_default() {
        let json = r##"{
          "name": "Solarized Pair",
          "dark": {
            "surface": "#002b36",
            "panel": "#073642",
            "content": "#839496",
            "accent": "#268bd2"
          },
          "light": {
            "surface": "#eee8d5",
            "panel": "#fdf6e3",
            "content": "#657b83",
            "accent": "#268bd2"
          }
        }"##;
        let parsed = parse_themes_json(json).unwrap();
        assert_eq!(parsed[0].0.id, "solarized-pair");
        assert_eq!(parsed[0].0.dark.palette.solid, 0x073642);
        assert_eq!(parsed[0].0.light.palette.solid, 0xfdf6e3);
    }

    #[test]
    fn rejects_builtin_collision_and_bad_hex() {
        let collision = r##"{
          "id": "harbor",
          "name": "Harbor",
          "dark": { "surface": "#000000", "panel": "#000000", "content": "#ffffff", "accent": "#ffffff" },
          "light": { "surface": "#ffffff", "panel": "#ffffff", "content": "#000000", "accent": "#000000" }
        }"##;
        assert!(parse_themes_json(collision).is_err());

        let bad_hex = r##"{
          "name": "Broken",
          "dark": { "surface": "#123", "panel": "#000000", "content": "#ffffff", "accent": "#ffffff" },
          "light": { "surface": "#ffffff", "panel": "#ffffff", "content": "#000000", "accent": "#000000" }
        }"##;
        assert!(parse_themes_json(bad_hex).is_err());
    }
}
