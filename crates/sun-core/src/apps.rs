use base64::Engine;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct AppEntry {
    pub name: String,
    pub path: String,
    pub source: &'static str,
    pub category: &'static str,
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
}

fn scan_dir(dir: &Path, out: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_dir(&path, out);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            if let Some(p) = path.to_str() {
                out.push(p.to_string());
            }
        }
    }
}

fn collect_shortcuts() -> Vec<String> {
    let mut paths = Vec::new();
    let sources = [
        "%ProgramData%\\Microsoft\\Windows\\Start Menu\\Programs",
        "%AppData%\\Microsoft\\Windows\\Start Menu\\Programs",
    ];
    for raw in sources {
        if let Some(dir) = expand_env(raw) {
            scan_dir(Path::new(&dir), &mut paths);
        }
    }
    paths
}

fn detect_category(name: &str, path: &str) -> &'static str {
    let lower_name = name.trim().to_lowercase();
    let lower_path = path.to_lowercase();
    if lower_path.contains("\\games\\") || lower_name.contains("xbox") {
        return "Game";
    }
    match lower_name.as_str() {
        "settings" | "control panel" => "Windows Settings",
        _ => "Application",
    }
}

fn app_keywords(name: &str) -> Vec<String> {
    let lower = name.trim().to_lowercase();
    let mut keywords: Vec<String> = Vec::new();
    if lower.contains("visual studio code") {
        keywords.extend(["vsc", "code"].map(str::to_string));
    }
    if lower == "visual studio" || lower.starts_with("visual studio 20") {
        keywords.push("vs".into());
    }
    if lower.contains("microsoft edge") {
        keywords.push("browser".into());
    }
    if lower.contains("windows terminal") {
        keywords.extend(["terminal", "shell", "cmd"].map(str::to_string));
    }
    if lower.contains("file explorer") || lower == "explorer" {
        keywords.extend(["files", "folder"].map(str::to_string));
    }
    if lower.contains("task manager") {
        keywords.push("processes".into());
    }
    if lower.contains("snipping tool") {
        keywords.extend(["screenshot", "snip"].map(str::to_string));
    }
    if lower.contains("calculator") {
        keywords.push("calc".into());
    }
    if lower.contains("control panel") {
        keywords.extend(["settings", "setelan", "pengaturan"].map(str::to_string));
    }
    keywords
}

pub fn shell_apps(mut apps: Vec<AppEntry>) -> Vec<AppEntry> {
    const SHELL_TARGETS: [(&str, &str, &[&str]); 2] = [
        (
            "Settings",
            "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
            &["settings", "setelan", "pengaturan", "control panel", "preferences"],
        ),
        (
            "Control Panel",
            "shell:controlpanel",
            &["control panel", "controlpanel", "settings"],
        ),
    ];
    for (name, path, keywords) in SHELL_TARGETS {
        let present = apps.iter().any(|app| app.name.eq_ignore_ascii_case(name));
        if present {
            continue;
        }
        apps.push(AppEntry {
            name: name.into(),
            path: path.into(),
            source: "shell",
            category: detect_category(name, path),
            icon: None,
            keywords: keywords.iter().map(|word| (*word).to_string()).collect(),
        });
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

pub fn scan_installed_apps() -> Vec<AppEntry> {
    let mut apps: Vec<AppEntry> = collect_shortcuts()
        .into_iter()
        .map(|path| {
            let name = Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();
            let icon = cached_icon(&path)
                .map(|png| format!("data:image/png;base64,{}", base64_encode(&png)));
            AppEntry {
                category: detect_category(&name, &path),
                keywords: app_keywords(&name),
                name,
                path,
                source: "start-menu",
                icon,
            }
        })
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

#[derive(Debug, Clone)]
pub struct StoreAppInput {
    pub name: String,
    pub app_id: String,
    pub icon_png: Option<Vec<u8>>,
}

pub fn merge_store_apps(mut apps: Vec<AppEntry>, store: Vec<StoreAppInput>) -> Vec<AppEntry> {
    let mut existing: std::collections::HashSet<String> =
        apps.iter().map(|a| a.name.to_lowercase()).collect();

    for app in store {
        if !existing.insert(app.name.to_lowercase()) {
            continue;
        }
        let icon = app
            .icon_png
            .map(|png| format!("data:image/png;base64,{}", base64_encode(&png)));
        apps.push(AppEntry {
            category: detect_category(&app.name, &app.app_id),
            keywords: app_keywords(&app.name),
            name: app.name,
            path: app.app_id,
            source: "store",
            icon,
        });
    }

    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

pub fn build_icon_cache(extractor: fn(&str) -> Option<Vec<u8>>) -> usize {
    let dir = icon_cache_dir();
    let mut created = 0usize;
    for path in collect_shortcuts() {
        let target = dir.join(format!("{}.png", fnv64(&path)));
        if target.exists() {
            continue;
        }
        if let Some(png) = extractor(&path) {
            if png.len() > 64 && fs::write(&target, &png).is_ok() {
                created += 1;
            }
        } else {
            let _ = fs::write(&target, []);
        }
    }
    created
}

fn icon_cache_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("Sunny").join("icon-cache-v2");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn cached_icon(path: &str) -> Option<Vec<u8>> {
    let file = icon_cache_dir().join(format!("{}.png", fnv64(path)));
    let bytes = fs::read(&file).ok()?;
    if bytes.is_empty() {
        return None;
    }
    Some(bytes)
}

fn fnv64(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

fn base64_encode(data: &[u8]) -> String {
    use base64::engine::general_purpose::STANDARD;
    STANDARD.encode(data)
}

fn expand_env(raw: &str) -> Option<String> {
    if !raw.contains('%') {
        return Some(raw.to_string());
    }
    let mut result = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        result.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        let end = rest.find('%')?;
        let var = &rest[..end];
        if var.is_empty() {
            return None;
        }
        result.push_str(&std::env::var(var).ok()?);
        rest = &rest[end + 1..];
    }
    result.push_str(rest);
    if !Path::new(&result).is_dir() {
        return None;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, path: &str) -> AppEntry {
        AppEntry {
            name: name.into(),
            path: path.into(),
            source: "start-menu",
            category: "Application",
            icon: None,
            keywords: Vec::new(),
        }
    }

    #[test]
    fn shell_entries_appear_only_when_no_shortcut_exists() {
        let empty = shell_apps(Vec::new());
        let settings = empty
            .iter()
            .find(|app| app.name == "Settings")
            .expect("Settings is offered");
        assert!(
            settings.path.starts_with("shell:"),
            "launched via shell URI"
        );
        assert!(settings.keywords.iter().any(|word| word == "setelan"));

        let existing = shell_apps(vec![entry(
            "Settings",
            r"C:\Users\me\Start Menu\Settings.lnk",
        )]);
        assert_eq!(
            existing.iter().filter(|app| app.name == "Settings").count(),
            1,
            "no duplicate Settings row"
        );
        assert_eq!(
            existing
                .iter()
                .find(|app| app.name == "Settings")
                .unwrap()
                .path,
            r"C:\Users\me\Start Menu\Settings.lnk"
        );
    }

    #[test]
    fn shell_entries_are_sorted_and_unique() {
        let apps = shell_apps(vec![entry("Zebra", "z.lnk")]);
        let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_by_key(|name| name.to_lowercase());
        assert_eq!(names, sorted);
        let unique: std::collections::HashSet<&&str> = names.iter().collect();
        assert_eq!(unique.len(), names.len());
    }

    #[test]
    fn every_entry_in_the_alias_table_is_lowercase() {
        for name in [
            "Visual Studio Code",
            "Visual Studio 2022",
            "Microsoft Edge",
            "Windows Terminal",
            "File Explorer",
            "Task Manager",
            "Snipping Tool",
            "Calculator",
            "Control Panel",
        ] {
            for keyword in app_keywords(name) {
                assert_eq!(keyword, keyword.to_lowercase(), "{name}: {keyword}");
                assert!(!keyword.is_empty());
            }
        }
        assert!(app_keywords("Notepad").is_empty(), "no invented aliases");
    }

    #[test]
    fn categories_follow_folder_and_name() {
        assert_eq!(
            detect_category("Hades", r"C:\Start Menu\Programs\Games\Hades.lnk"),
            "Game"
        );
        assert_eq!(
            detect_category("Settings", r"C:\Start Menu\Programs\Settings.lnk"),
            "Windows Settings"
        );
        assert_eq!(
            detect_category("Notepad", r"C:\Start Menu\Programs\Notepad.lnk"),
            "Application"
        );
    }

    #[test]
    fn shortcut_scan_matches_lnk_case_insensitively() {
        let dir = std::env::temp_dir().join(format!("sunny-lnk-scan-{}", std::process::id()));
        let nested = dir.join("nested");
        fs::create_dir_all(&nested).expect("create temp tree");
        fs::write(dir.join("lower.lnk"), b"x").expect("write lower");
        fs::write(dir.join("upper.LNK"), b"x").expect("write upper");
        fs::write(dir.join("mixed.LnK"), b"x").expect("write mixed");
        fs::write(dir.join("notes.txt"), b"x").expect("write non-shortcut");
        fs::write(nested.join("nested.LNK"), b"x").expect("write nested");

        let mut found = Vec::new();
        scan_dir(&dir, &mut found);
        found.sort();

        let expected = ["lower.lnk", "mixed.LnK", "nested.LNK", "upper.LNK"];
        let names: Vec<String> = found
            .iter()
            .map(|p| {
                Path::new(p)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        let mut expected_sorted = expected.map(str::to_string).to_vec();
        expected_sorted.sort();
        assert_eq!(
            names, expected_sorted,
            "Windows extensions are case-insensitive"
        );

        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn store_apps_are_merged_without_duplicates() {
        let base = vec![entry("WhatsApp", r"C:\x\WhatsApp.lnk")];
        let merged = merge_store_apps(
            base,
            vec![
                StoreAppInput {
                    name: "WhatsApp".into(),
                    app_id: "5319275A.WhatsAppDesktop_cv1!App".into(),
                    icon_png: None,
                },
                StoreAppInput {
                    name: "Spotify".into(),
                    app_id: "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into(),
                    icon_png: None,
                },
            ],
        );
        assert_eq!(merged.len(), 2);
        assert!(merged
            .iter()
            .any(|a| a.name == "Spotify" && a.source == "store"));
        assert!(merged
            .iter()
            .filter(|a| a.name == "WhatsApp")
            .all(|a| a.source == "start-menu"));
    }
}
