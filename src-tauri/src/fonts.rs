use std::collections::BTreeMap;
use std::sync::OnceLock;

static MONO_FAMILIES: OnceLock<Vec<String>> = OnceLock::new();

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
fn discover_monospace_families(app: &tauri::AppHandle) -> Vec<String> {
    use objc2_app_kit::{NSFont, NSFontManager, NSFontTraitMask};
    use objc2_foundation::MainThreadMarker;

    let collect = || -> Vec<String> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Vec::new();
        };
        let manager = NSFontManager::sharedFontManager(mtm);
        let Some(names) =
            manager.availableFontNamesWithTraits(NSFontTraitMask::FixedPitchFontMask)
        else {
            return Vec::new();
        };
        let mut families = Vec::with_capacity(names.len());
        for ps_name in names.iter() {
            if let Some(font) = NSFont::fontWithName_size(&ps_name, 12.0) {
                if let Some(family) = font.familyName() {
                    families.push(family.to_string());
                }
            }
        }
        normalize_family_list(families)
    };

    if MainThreadMarker::new().is_some() {
        return collect();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    if app
        .run_on_main_thread(move || {
            let _ = tx.send(collect());
        })
        .is_err()
    {
        return Vec::new();
    }
    rx.recv().unwrap_or_default()
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn discover_monospace_families(_app: &tauri::AppHandle) -> Vec<String> {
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
fn discover_monospace_families(_app: &tauri::AppHandle) -> Vec<String> {
    Vec::new()
}

#[tauri::command]
pub fn list_monospace_fonts(app: tauri::AppHandle) -> Vec<String> {
    MONO_FAMILIES
        .get_or_init(|| discover_monospace_families(&app))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::normalize_family_list;

    #[test]
    fn normalize_family_list_deduplicates_sorts_and_hides_dot_fonts() {
        let result = normalize_family_list([
            ".SFNSMono".to_string(),
            "Menlo".to_string(),
            "  Fira Code ".to_string(),
            "menlo".to_string(),
            String::new(),
            "Berkeley Mono".to_string(),
        ]);
        assert_eq!(result, vec!["Berkeley Mono", "Fira Code", "Menlo"]);
    }
}
