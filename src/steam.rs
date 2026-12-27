//! Поиск Steam и установленной Rust, разбор VDF/ACF-файлов, определение движка,
//! параметры запуска и запуск игры через Steam.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const RUST_APP_ID: &str = "252490";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineVariant {
    NewEngine,
    Legacy,
    Unknown,
}

impl Default for EngineVariant {
    fn default() -> Self {
        EngineVariant::Unknown
    }
}

/// Всё, что Oxidizer знает об установленной Rust и Steam.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RustInfo {
    pub found: bool,
    pub rust_dir: String,
    pub steam_dir: String,
    pub config_path: String,
    pub config_exists: bool,
    pub variant: EngineVariant,
    pub manifest_name: Option<String>,
    pub build_id: Option<String>,
    pub last_updated: Option<i64>,
    pub beta_key: Option<String>,
    pub launch_options: String,
    pub stale_options: Vec<String>,
    pub game_running: bool,
    pub running_processes: Vec<String>,
    pub engine_label: String,
}

// ---------------------------------------------------------------------------
// Минимальный парсер Valve VDF / ACF
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
}

impl Vdf {
    fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }

    fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Obj(entries) => entries,
            Vdf::Str(_) => &[],
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            Vdf::Obj(_) => None,
        }
    }

    fn path(&self, keys: &[&str]) -> Option<&Vdf> {
        let mut cur = self;
        for key in keys {
            cur = cur.get(key)?;
        }
        Some(cur)
    }
}

enum Tok {
    S(String),
    Open,
    Close,
}

fn tokenize(input: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() || c == '\u{feff}' {
            chars.next();
            continue;
        }
        if c == '/' {
            chars.next();
            if chars.peek() == Some(&'/') {
                for n in chars.by_ref() {
                    if n == '\n' {
                        break;
                    }
                }
            } else {
                let mut t = String::from("/");
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '{' || n == '}' || n == '"' {
                        break;
                    }
                    chars.next();
                    t.push(n);
                }
                out.push(Tok::S(t));
            }
            continue;
        }
        match c {
            '{' => {
                chars.next();
                out.push(Tok::Open);
            }
            '}' => {
                chars.next();
                out.push(Tok::Close);
            }
            '"' => {
                chars.next();
                let mut t = String::new();
                while let Some(n) = chars.next() {
                    match n {
                        '\\' => {
                            if let Some(e) = chars.next() {
                                match e {
                                    'n' => t.push('\n'),
                                    't' => t.push('\t'),
                                    '"' => t.push('"'),
                                    '\\' => t.push('\\'),
                                    other => t.push(other),
                                }
                            }
                        }
                        '"' => break,
                        other => t.push(other),
                    }
                }
                out.push(Tok::S(t));
            }
            _ => {
                let mut t = String::new();
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '{' || n == '}' || n == '"' {
                        break;
                    }
                    chars.next();
                    t.push(n);
                }
                out.push(Tok::S(t));
            }
        }
    }
    out
}

fn parse_obj(toks: &[Tok], pos: &mut usize, top: bool) -> Vdf {
    let mut entries = Vec::new();
    while *pos < toks.len() {
        match &toks[*pos] {
            Tok::Close => {
                *pos += 1;
                if !top {
                    break;
                }
            }
            Tok::Open => {
                *pos += 1;
            }
            Tok::S(key) => {
                let k = key.clone();
                *pos += 1;
                if *pos >= toks.len() {
                    break;
                }
                match &toks[*pos] {
                    Tok::Open => {
                        *pos += 1;
                        let obj = parse_obj(toks, pos, false);
                        entries.push((k, obj));
                    }
                    Tok::S(v) => {
                        let v = v.clone();
                        *pos += 1;
                        entries.push((k, Vdf::Str(v)));
                    }
                    Tok::Close => {
                        *pos += 1;
                        if !top {
                            break;
                        }
                    }
                }
            }
        }
    }
    Vdf::Obj(entries)
}

fn parse_vdf(input: &str) -> Vdf {
    let toks = tokenize(input);
    let mut pos = 0;
    parse_obj(&toks, &mut pos, true)
}

fn read_vdf(path: &Path) -> Option<Vdf> {
    // VDF от Steam обычно UTF-8, но названия игр могут быть в другой кодировке —
    // декодируем мягко, чтобы не потерять весь файл из-за одного символа.
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(parse_vdf(&text))
}

// ---------------------------------------------------------------------------
// Поиск Steam и Rust
// ---------------------------------------------------------------------------

fn registry_str(root: winreg::HKEY, path: &str, value: &str) -> Option<String> {
    use winreg::RegKey;
    let key = RegKey::predef(root).open_subkey(path).ok()?;
    key.get_value::<String, _>(value).ok()
}

/// Корень Steam из реестра (HKCU\Software\Valve\Steam\SteamPath), затем HKLM.
pub fn steam_root_from_registry() -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let candidates = [
        (HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath"),
        (HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamExe"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\Valve\\Steam", "InstallPath"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\Valve\\Steam", "InstallPath"),
    ];
    for (root, path, value) in candidates {
        if let Some(raw) = registry_str(root, path, value) {
            let mut p = PathBuf::from(raw.replace('/', "\\"));
            if p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase().ends_with(".exe"))
                .unwrap_or(false)
            {
                p.pop();
            }
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    None
}

/// Все библиотеки Steam: основная + перечисленные в libraryfolders.vdf.
fn steam_libraries(steam_dir: &Path) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = vec![steam_dir.to_path_buf()];
    let vdf_path = steam_dir.join("steamapps").join("libraryfolders.vdf");
    if let Some(vdf) = read_vdf(&vdf_path) {
        if let Some(folders) = vdf.get("libraryfolders") {
            for (key, value) in folders.entries() {
                // Новый формат: "0" { "path" "D:\\SteamLibrary" ... }
                if let Some(p) = value.get("path").and_then(|v| v.as_str()) {
                    let pb = PathBuf::from(p.replace("\\\\", "\\"));
                    if pb.is_dir() {
                        libs.push(pb);
                    }
                } else if let Some(p) = value.as_str() {
                    // Старый формат: "1" "D:\\SteamLibrary"
                    if key.chars().all(|c| c.is_ascii_digit()) {
                        let pb = PathBuf::from(p.replace("\\\\", "\\"));
                        if pb.is_dir() {
                            libs.push(pb);
                        }
                    }
                }
            }
        }
    }
    libs.sort();
    libs.dedup();
    libs
}

#[derive(Debug, Clone, Default)]
struct Manifest {
    installdir: String,
    name: Option<String>,
    build_id: Option<String>,
    last_updated: Option<i64>,
    beta_key: Option<String>,
}

fn read_manifest(path: &Path) -> Option<Manifest> {
    let vdf = read_vdf(path)?;
    let state = vdf.get("AppState")?;
    let installdir = state.get("installdir")?.as_str()?.to_string();
    let user_config = state.get("UserConfig");
    let beta_key = user_config
        .and_then(|c| c.get("BetaKey"))
        .or_else(|| state.get("MountedConfig").and_then(|c| c.get("BetaKey")))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    Some(Manifest {
        installdir,
        name: state.get("name").and_then(|v| v.as_str()).map(String::from),
        build_id: state.get("buildid").and_then(|v| v.as_str()).map(String::from),
        last_updated: state
            .get("LastUpdated")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok()),
        beta_key,
    })
}

/// Определяет, новый ли это движок (Rust Engine / Ferrite) или старый Unity-клиент.
pub fn detect_variant(rust_dir: &Path) -> EngineVariant {
    let new_marker = rust_dir
        .join("data")
        .join("streaming")
        .join("default_graphics.cfg")
        .exists()
        && rust_dir.join("RustClient.exe").exists();
    if new_marker {
        return EngineVariant::NewEngine;
    }
    let legacy_marker = rust_dir.join("RustClient_Data").is_dir() || rust_dir.join("Rust_Data").is_dir();
    let has_ferrite_logs = rust_dir
        .join("local")
        .join("logs")
        .is_dir();
    if has_ferrite_logs && rust_dir.join("RustClient.exe").exists() {
        return EngineVariant::NewEngine;
    }
    if legacy_marker {
        return EngineVariant::Legacy;
    }
    // Старый клиент тоже иногда имеет RustClient.exe, но без data/streaming.
    if rust_dir.join("Rust.exe").exists() && rust_dir.join("cfg").join("client.cfg").exists() {
        return EngineVariant::Legacy;
    }
    EngineVariant::Unknown
}

impl RustInfo {
    pub fn recalc_stale(&mut self, not_found_commands: &[String]) {
        self.stale_options = stale_launch_options(&self.launch_options, not_found_commands);
    }
}

/// Ищет Rust: ручной путь → реестр Steam → библиотеки Steam → типовые папки.
pub fn find_rust(manual: Option<&str>, not_found_commands: &[String]) -> RustInfo {
    // (приоритет, папка Rust, корень Steam, манифест)
    let mut tried: Vec<(u8, PathBuf, Option<PathBuf>, Option<Manifest>)> = Vec::new();

    // 1. Ручной путь: папка Rust, steamapps\common, steamapps или корень библиотеки Steam.
    if let Some(m) = manual.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(m);
        if p.is_dir() {
            let looks_like_rust = p.join("RustClient.exe").exists()
                || p.join("Rust.exe").exists()
                || p.join("cfg").join("client.cfg").exists()
                || p.join("data").join("streaming").join("default_graphics.cfg").exists();
            let steam_from_rust = |dir: &Path| {
                dir.parent()
                    .and_then(|common| common.parent())
                    .and_then(|steamapps| steamapps.parent())
                    .map(Path::to_path_buf)
            };
            if looks_like_rust {
                let steam_dir = steam_from_rust(&p);
                tried.push((0, p, steam_dir, None));
            } else {
                // Может быть указан steamapps\common (внутри лежит Rust) или steamapps.
                let common_candidate = p.join("Rust");
                if p.file_name().map(|n| n.eq_ignore_ascii_case("common")).unwrap_or(false)
                    && common_candidate.is_dir()
                {
                    let steam_dir = p.parent().and_then(|apps| apps.parent()).map(Path::to_path_buf);
                    tried.push((0, common_candidate, steam_dir, None));
                } else if let Some(man) = read_manifest(&p.join(format!("appmanifest_{RUST_APP_ID}.acf"))) {
                    // Указана папка steamapps.
                    let apps = p.clone();
                    let rust = apps.join("common").join(&man.installdir);
                    let steam_dir = apps.parent().map(Path::to_path_buf);
                    if rust.is_dir() {
                        tried.push((0, rust, steam_dir, Some(man)));
                    }
                } else {
                    // Указан корень библиотеки Steam.
                    let lib = p;
                    let manifest = read_manifest(
                        &lib.join("steamapps").join(format!("appmanifest_{RUST_APP_ID}.acf")),
                    );
                    let rust = match &manifest {
                        Some(man) => Some(lib.join("steamapps").join("common").join(&man.installdir)),
                        None => Some(lib.join("steamapps").join("common").join("Rust")),
                    };
                    if let Some(rust) = rust {
                        if rust.is_dir() && (manifest.is_some() || rust.join("RustClient.exe").exists()) {
                            tried.push((0, rust, Some(lib), manifest));
                        }
                    }
                }
            }
        }
    }

    // 2. Steam из реестра и его библиотеки.
    if let Some(steam_dir) = steam_root_from_registry() {
        for lib in steam_libraries(&steam_dir) {
            let manifest_path = lib.join("steamapps").join(format!("appmanifest_{RUST_APP_ID}.acf"));
            if let Some(man) = read_manifest(&manifest_path) {
                let rust = lib.join("steamapps").join("common").join(&man.installdir);
                if rust.is_dir() {
                    tried.push((1, rust, Some(steam_dir.clone()), Some(man)));
                }
            }
        }
    }

    // 3. Типовые пути (на случай, если реестр пуст).
    let mut fallback_roots: Vec<PathBuf> = Vec::new();
    for letter in ['C', 'D', 'E', 'F', 'G', 'H'] {
        let root = PathBuf::from(format!("{letter}:\\"));
        if !root.is_dir() {
            continue;
        }
        fallback_roots.push(root.join("steam"));
        fallback_roots.push(root.join("Steam"));
        fallback_roots.push(root.join("SteamLibrary"));
        fallback_roots.push(root.join("Games").join("Steam"));
        if letter == 'C' {
            fallback_roots.push(PathBuf::from("C:\\Program Files (x86)\\Steam"));
            fallback_roots.push(PathBuf::from("C:\\Program Files\\Steam"));
        }
    }
    for steam_dir in fallback_roots {
        if !steam_dir.is_dir() {
            continue;
        }
        let direct = steam_dir.join("steamapps").join("common").join("Rust");
        for lib in steam_libraries(&steam_dir) {
            let manifest_path = lib.join("steamapps").join(format!("appmanifest_{RUST_APP_ID}.acf"));
            let man = read_manifest(&manifest_path);
            let rust = match &man {
                Some(m) => lib.join("steamapps").join("common").join(&m.installdir),
                None => lib.join("steamapps").join("common").join("Rust"),
            };
            if rust.is_dir() && (man.is_some() || rust == direct || rust.join("RustClient.exe").exists()) {
                tried.push((2, rust, Some(steam_dir.clone()), man));
            }
        }
    }

    // Ручной путь важнее реестра; внутри группы — манифест и New Engine.
    tried.sort_by_key(|(priority, rust, _, man)| {
        let variant_rank = match detect_variant(rust) {
            EngineVariant::NewEngine => 0,
            EngineVariant::Legacy => 1,
            EngineVariant::Unknown => 2,
        };
        (*priority, if man.is_some() { 0 } else { 1 }, variant_rank)
    });

    let Some((_, rust_dir, steam_dir, manifest)) = tried.into_iter().next() else {
        return RustInfo {
            found: false,
            engine_label: "не найдена".to_string(),
            ..RustInfo::default()
        };
    };
    let config_path = rust_dir.join("cfg").join("client.cfg");
    let variant = detect_variant(&rust_dir);
    let launch_options = steam_dir
        .as_deref()
        .map(|s| read_launch_options(s))
        .unwrap_or_default();
    let stale_options = stale_launch_options(&launch_options, not_found_commands);
    let engine_label = match variant {
        EngineVariant::NewEngine => "New Engine (Ferrite)".to_string(),
        EngineVariant::Legacy => "старый Unity-клиент".to_string(),
        EngineVariant::Unknown => "движок не определён".to_string(),
    };
    RustInfo {
        found: true,
        rust_dir: rust_dir.to_string_lossy().to_string(),
        steam_dir: steam_dir
            .as_deref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
        config_exists: config_path.exists(),
        config_path: config_path.to_string_lossy().to_string(),
        variant,
        manifest_name: manifest.as_ref().and_then(|m| m.name.clone()),
        build_id: manifest.as_ref().and_then(|m| m.build_id.clone()),
        last_updated: manifest.as_ref().and_then(|m| m.last_updated),
        beta_key: manifest.as_ref().and_then(|m| m.beta_key.clone()),
        launch_options,
        stale_options,
        game_running: false,
        running_processes: Vec::new(),
        engine_label,
    }
}

/// Ищет параметры запуска Rust (LaunchOptions) в localconfig.vdf подходящего пользователя Steam.
pub fn read_launch_options(steam_dir: &Path) -> String {
    let userdata = steam_dir.join("userdata");
    let Ok(entries) = fs::read_dir(&userdata) else {
        return String::new();
    };
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for entry in entries.flatten() {
        let path = entry.path().join("config").join("localconfig.vdf");
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let Some(vdf) = read_vdf(&path) else {
            continue;
        };
        let launch = vdf
            .path(&[
                "UserLocalConfigStore",
                "Software",
                "Valve",
                "Steam",
                "apps",
                RUST_APP_ID,
                "LaunchOptions",
            ])
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            best = Some((modified, launch));
        }
    }
    best.map(|(_, l)| l).unwrap_or_default()
}

/// Какие из пользовательских параметров запуска новый движок не распознал (по логу).
pub fn stale_launch_options(options: &str, not_found_commands: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if options.trim().is_empty() || not_found_commands.is_empty() {
        return out;
    }
    for token in options.split_whitespace() {
        let Some(rest) = token.strip_prefix('-').or_else(|| token.strip_prefix('+')) else {
            continue;
        };
        let name = rest.trim_matches('"').to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        if not_found_commands
            .iter()
            .any(|c| c.eq_ignore_ascii_case(&name))
            && !out.iter().any(|o| o.eq_ignore_ascii_case(token))
        {
            out.push(token.to_string());
        }
    }
    out
}

/// Запускает Rust через Steam (корректно работают Steam Overlay и EAC).
pub fn launch_game() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("cmd")
            .args(["/C", "start", "", "steam://rungameid/252490"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось запустить Steam: {e}"))
    }
    #[cfg(not(windows))]
    {
        Err("Запуск через Steam поддерживается только в Windows".to_string())
    }
}

/// Открывает папку в проводнике.
pub fn open_folder(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if !path.exists() {
            return Err("Папка не существует".to_string());
        }
        Command::new("explorer.exe")
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть проводник: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Проводник доступен только в Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vdf_parses_nested_objects_and_escapes() {
        let text = r#"
            "AppState"
            {
                "appid" "252490"
                "name" "Rust"
                "UserConfig"
                {
                    "BetaKey" "new-engine"
                }
            }
        "#;
        let vdf = parse_vdf(text);
        let state = vdf.get("AppState").unwrap();
        assert_eq!(state.get("appid").and_then(|v| v.as_str()), Some("252490"));
        assert_eq!(
            state.path(&["UserConfig", "BetaKey"]).and_then(|v| v.as_str()),
            Some("new-engine")
        );
    }

    #[test]
    fn vdf_handles_comments_and_bare_tokens() {
        let text = "// header\n\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Steam\"\n\t}\n}\n";
        let vdf = parse_vdf(text);
        assert_eq!(
            vdf.path(&["libraryfolders", "0", "path"]).and_then(|v| v.as_str()),
            Some("D:\\Steam")
        );
    }

    #[test]
    fn stale_options_detects_ignored_commands() {
        let not_found = vec!["high".to_string(), "rrp.enabled".to_string()];
        let stale = stale_launch_options("+gc.buffer 2048 -high -rrp.enabled 1", &not_found);
        assert_eq!(stale, vec!["-high".to_string(), "-rrp.enabled".to_string()]);
        assert!(stale_launch_options("", &not_found).is_empty());
        assert!(stale_launch_options("+gc.buffer 2048", &not_found).is_empty());
    }
}
