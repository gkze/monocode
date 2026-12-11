use gpui::{App, Font, FontFallbacks, SharedString};
use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

/// GPUI resolves this family to the platform system UI font.
pub(crate) const UI: &str = ".SystemUIFont";

/// GPUI matches family names literally outside macOS, so the CSS generic
/// `monospace` resolves to nothing there and text falls back to a
/// proportional sans. Mirror the web build's terminal stack instead.
const MONO_CANDIDATES: &[&str] = &[
    "JetBrainsMono NFM",
    "JetBrainsMono Nerd Font Mono",
    "JetBrainsMono NF",
    "MesloLGS NF",
    "MesloLGS Nerd Font Mono",
    "FiraCode Nerd Font Mono",
    "Hack Nerd Font Mono",
    "CaskaydiaCove Nerd Font Mono",
    "JetBrains Mono",
    "Cascadia Mono",
    "Consolas",
    "DejaVu Sans Mono",
    "Ubuntu Mono",
    "Noto Sans Mono",
    "Liberation Mono",
    "Courier New",
];

static DEFAULT_MONO: OnceLock<String> = OnceLock::new();
static CUSTOM_MONO: RwLock<Option<String>> = RwLock::new(None);
static MONO_FAMILIES: OnceLock<Vec<String>> = OnceLock::new();

fn default_mono() -> &'static str {
    DEFAULT_MONO.get().map_or(
        if cfg!(target_os = "macos") {
            "Menlo"
        } else {
            "monospace"
        },
        String::as_str,
    )
}

fn normalized_family(family: Option<&str>) -> Option<String> {
    family
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
}

/// Set or clear the user's custom monospace family (shared by code & terminal).
/// Returns `true` if the active override changed.
pub(crate) fn set_mono(family: Option<&str>) -> bool {
    let next = normalized_family(family);
    let mut current = CUSTOM_MONO.write().unwrap_or_else(|e| e.into_inner());
    if *current == next {
        return false;
    }
    *current = next;
    drop(current);
    let mut cache = TERMINAL.write().unwrap_or_else(|e| e.into_inner());
    *cache = None;
    true
}

/// The monospace family for code and the terminal.
pub(crate) fn mono() -> SharedString {
    if let Some(custom) = CUSTOM_MONO
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        return SharedString::from(custom.clone());
    }
    SharedString::from(default_mono())
}

/// The terminal's lead faces, as the web build's `--font-terminal`: a Nerd
/// Font patched JetBrains Mono keeps prompt text and icons in one face.
const TERMINAL_PRIMARY: &[&str] = &[
    "JetBrainsMono NFM",
    "JetBrainsMono Nerd Font Mono",
    "JetBrainsMono NF",
];
/// Fill the Private Use Area glyphs (powerline arrows, git and folder icons)
/// a plain monospace lacks; the system cascade never reaches them.
const TERMINAL_ICONS: &[&str] = &[
    "Symbols Nerd Font Mono",
    "Symbols Nerd Font",
    "MesloLGS NF",
    "MesloLGS Nerd Font Mono",
    "FiraCode Nerd Font Mono",
    "Hack Nerd Font Mono",
    "CaskaydiaCove Nerd Font Mono",
];

static TERMINAL: RwLock<Option<Font>> = RwLock::new(None);

/// The terminal's font: the user's custom monospace font when set, else a
/// Nerd Font when installed or the default code monospace, with any installed
/// Nerd Font as the fallback for icon glyphs.
pub(crate) fn terminal(cx: &App) -> Font {
    if let Some(cached) = TERMINAL
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        return cached.clone();
    }
    let custom = CUSTOM_MONO
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let installed = cx.text_system().all_font_names();
    let resolved = terminal_font(&installed, default_mono(), custom.as_deref());
    let mut cache = TERMINAL.write().unwrap_or_else(|e| e.into_inner());
    *cache = Some(resolved.clone());
    resolved
}

fn terminal_font(installed: &[String], mono: &str, custom: Option<&str>) -> Font {
    let has = |name: &str| installed.iter().any(|font| font == name);
    let family = match custom.and_then(|name| normalized_family(Some(name))) {
        Some(custom) => custom,
        None => TERMINAL_PRIMARY
            .iter()
            .copied()
            .find(|name| has(name))
            .unwrap_or(mono)
            .to_owned(),
    };
    let icons: Vec<String> = TERMINAL_ICONS
        .iter()
        .filter(|name| has(name) && **name != family)
        .map(|name| name.to_string())
        .collect();
    let mut font = gpui::font(family);
    font.fallbacks = (!icons.is_empty()).then(|| FontFallbacks::from_fonts(icons));
    font
}

pub(crate) fn init(cx: &App) {
    if cfg!(target_os = "macos") {
        return;
    }
    if let Some(family) = pick_mono(&cx.text_system().all_font_names(), system_mono) {
        let _ = DEFAULT_MONO.set(family);
    }
}

/// Installed system monospace font families, deduplicated and sorted.
pub(crate) fn monospace_families(cx: &App) -> &'static [String] {
    MONO_FAMILIES.get_or_init(|| discover_monospace_families(cx))
}

fn normalize_family_list(families: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut unique: BTreeMap<String, String> = BTreeMap::new();
    for raw in families {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('.') {
            continue;
        }
        unique
            .entry(trimmed.to_lowercase())
            .or_insert_with(|| trimmed.to_owned());
    }
    unique.into_values().collect()
}

#[cfg(target_os = "macos")]
fn discover_monospace_families(_cx: &App) -> Vec<String> {
    use objc2_app_kit::{NSFont, NSFontManager, NSFontTraitMask};
    use objc2_foundation::MainThreadMarker;

    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let manager = NSFontManager::sharedFontManager(mtm);
    let Some(names) = manager.availableFontNamesWithTraits(NSFontTraitMask::FixedPitchFontMask)
    else {
        return Vec::new();
    };
    let mut families = Vec::with_capacity(names.len());
    for ps_name in names.iter() {
        if let Some(font) = NSFont::fontWithName_size(&ps_name, 12.0)
            && let Some(family) = font.familyName()
        {
            families.push(family.to_string());
        }
    }
    normalize_family_list(families)
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn discover_monospace_families(_cx: &App) -> Vec<String> {
    let Ok(output) = std::process::Command::new("fc-list")
        .args(["-f", "%{spacing}\t%{family[0]}\n"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let families = stdout.lines().filter_map(|line| {
        let (spacing, family) = line.split_once('\t')?;
        let spacing: u32 = spacing.trim().parse().ok()?;
        // Fontconfig: FC_MONO = 100, FC_DUAL = 110 (used by many Nerd Fonts).
        (spacing == 100 || spacing == 110).then(|| family.to_owned())
    });
    normalize_family_list(families)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "freebsd")))]
fn discover_monospace_families(cx: &App) -> Vec<String> {
    let text_system = cx.text_system();
    let size = gpui::px(14.);
    let families = text_system
        .all_font_names()
        .into_iter()
        .filter(|name| {
            if name.starts_with('.') {
                return false;
            }
            let id = text_system.resolve_font(&gpui::font(name.clone()));
            let Ok(i_adv) = text_system.advance(id, size, 'i') else {
                return false;
            };
            let Ok(w_adv) = text_system.advance(id, size, 'W') else {
                return false;
            };
            (i_adv.width - w_adv.width).abs() < gpui::px(0.5)
        });
    normalize_family_list(families)
}

fn pick_mono(installed: &[String], system: impl FnOnce() -> Option<String>) -> Option<String> {
    let has = |name: &str| installed.iter().any(|font| font == name);
    MONO_CANDIDATES
        .iter()
        .find(|name| has(name))
        .map(|name| name.to_string())
        .or_else(|| system().filter(|name| has(name)))
}

/// What fontconfig maps the `monospace` alias to, as WebKitGTK does.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn system_mono() -> Option<String> {
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", "monospace"])
        .output()
        .ok()?;
    let name = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && !name.is_empty()).then_some(name)
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
fn system_mono() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::{normalize_family_list, pick_mono, set_mono, mono, terminal_font};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn prefers_the_web_stack_order() {
        let installed = names(&["Ubuntu", "DejaVu Sans Mono", "JetBrainsMono Nerd Font Mono"]);
        assert_eq!(
            pick_mono(&installed, || None).as_deref(),
            Some("JetBrainsMono Nerd Font Mono")
        );
    }

    #[test]
    fn falls_back_to_the_installed_system_alias() {
        let installed = names(&["Ubuntu", "Iosevka"]);
        assert_eq!(
            pick_mono(&installed, || Some("Iosevka".into())).as_deref(),
            Some("Iosevka")
        );
        assert_eq!(pick_mono(&installed, || Some("Missing".into())), None);
    }

    #[test]
    fn terminal_leads_with_a_nerd_font_and_falls_back_for_icons() {
        let installed = names(&["Menlo", "JetBrainsMono NFM", "Symbols Nerd Font Mono"]);
        let font = terminal_font(&installed, "Menlo", None);
        assert_eq!(font.family.as_ref(), "JetBrainsMono NFM");
        assert_eq!(
            font.fallbacks.unwrap().fallback_list(),
            ["Symbols Nerd Font Mono"]
        );

        let installed = names(&["Menlo", "MesloLGS NF", "Hack Nerd Font Mono"]);
        let font = terminal_font(&installed, "Menlo", None);
        assert_eq!(font.family.as_ref(), "Menlo");
        assert_eq!(
            font.fallbacks.unwrap().fallback_list(),
            ["MesloLGS NF", "Hack Nerd Font Mono"]
        );

        let font = terminal_font(&names(&["Menlo"]), "Menlo", None);
        assert_eq!(font.family.as_ref(), "Menlo");
        assert!(font.fallbacks.is_none());
    }

    #[test]
    fn custom_mono_overrides_terminal_lead_while_preserving_icon_fallbacks() {
        let installed = names(&[
            "Menlo",
            "Iosevka",
            "JetBrainsMono NFM",
            "Symbols Nerd Font Mono",
        ]);
        let font = terminal_font(&installed, "Menlo", Some("Iosevka"));
        assert_eq!(font.family.as_ref(), "Iosevka");
        assert_eq!(
            font.fallbacks.unwrap().fallback_list(),
            ["Symbols Nerd Font Mono"]
        );
    }

    #[test]
    fn set_mono_updates_and_resets_runtime_family() {
        let _ = set_mono(None);
        let default = mono();
        assert!(set_mono(Some("  Iosevka  ")));
        assert_eq!(mono().as_ref(), "Iosevka");
        assert!(!set_mono(Some("Iosevka")));
        assert!(set_mono(Some("   ")));
        assert_eq!(mono(), default);
    }

    #[test]
    fn normalize_family_list_deduplicates_sorts_and_hides_dot_fonts() {
        let result = normalize_family_list(names(&[
            ".SFNSMono",
            "Menlo",
            "  Fira Code ",
            "menlo",
            "",
            "Berkeley Mono",
        ]));
        assert_eq!(result, vec!["Berkeley Mono", "Fira Code", "Menlo"]);
    }
}
