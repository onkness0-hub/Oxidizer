//! Чтение и запись `cfg/client.cfg` Rust с сохранением форматирования,
//! резервные копии и состояние приложения.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// client.cfg
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Entry {
    key: Option<String>,
    value: String,
    quote: bool,
    raw: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ClientConfig {
    entries: Vec<Entry>,
    line_ending: String,
    trailing_newline: bool,
}

impl ClientConfig {
    pub fn parse(text: &str) -> Self {
        let line_ending = if text.contains("\r\n") {
            "\r\n".to_string()
        } else {
            "\n".to_string()
        };
        let trailing_newline = text.ends_with('\n');
        let mut entries = Vec::new();
        for raw_line in text.split('\n') {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                entries.push(Entry {
                    key: None,
                    value: String::new(),
                    quote: false,
                    raw: Some(line.to_string()),
                });
                continue;
            }
            let mut parts = trimmed.splitn(2, char::is_whitespace);
            let key = parts.next().unwrap_or("").to_string();
            let rest = parts.next().unwrap_or("").trim();
            let (value, quote) = if rest.len() >= 2 && rest.starts_with('"') && rest.ends_with('"')
            {
                (rest[1..rest.len() - 1].to_string(), true)
            } else {
                (rest.to_string(), false)
            };
            entries.push(Entry {
                key: Some(key),
                value,
                quote,
                raw: None,
            });
        }
        ClientConfig {
            entries,
            line_ending,
            trailing_newline,
        }
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes =
            fs::read(path).map_err(|e| format!("Не удалось прочитать {}: {e}", path.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(ClientConfig::parse(&text))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| {
                e.key
                    .as_deref()
                    .map(|k| k.eq_ignore_ascii_case(key))
                    .unwrap_or(false)
            })
            .map(|e| e.value.as_str())
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.iter().filter(|e| e.key.is_some()).count()
    }

    /// Устанавливает значение ключа. Если ключа не было — добавляет в конец (в кавычках).
    pub fn set(&mut self, key: &str, value: &str) {
        if let Some(entry) = self.entries.iter_mut().find(|e| {
            e.key
                .as_deref()
                .map(|k| k.eq_ignore_ascii_case(key))
                .unwrap_or(false)
        }) {
            entry.value = value.to_string();
            entry.raw = None;
            // Если значение с пробелами — гарантируем кавычки.
            if value.contains(char::is_whitespace) {
                entry.quote = true;
            }
            return;
        }
        // Вставляем перед последней пустой строкой (хвостовой перевод строки).
        while self
            .entries
            .last()
            .map(|e| e.raw.as_deref() == Some(""))
            .unwrap_or(false)
        {
            self.entries.pop();
        }
        self.entries.push(Entry {
            key: Some(key.to_string()),
            value: value.to_string(),
            quote: true,
            raw: None,
        });
        if self.trailing_newline {
            self.entries.push(Entry {
                key: None,
                value: String::new(),
                quote: false,
                raw: Some(String::new()),
            });
        }
    }

    pub fn render(&self) -> String {
        let mut lines: Vec<String> = Vec::with_capacity(self.entries.len());
        for e in &self.entries {
            if let Some(raw) = &e.raw {
                lines.push(raw.clone());
            } else if let Some(key) = &e.key {
                if e.quote {
                    lines.push(format!("{key} \"{}\"", e.value));
                } else {
                    lines.push(format!("{key} {}", e.value));
                }
            }
        }
        let mut out = lines.join(&self.line_ending);
        if self.trailing_newline && !out.ends_with('\n') {
            out.push_str(&self.line_ending);
        }
        out
    }
}

/// Атомарная запись файла: временный файл рядом + переименование с заменой.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "У файла нет родительской папки".to_string())?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "client.cfg".to_string());
    let tmp = parent.join(format!(".{file_name}.oxidizer-tmp-{}", std::process::id()));
    fs::write(&tmp, bytes)
        .map_err(|e| format!("Не удалось записать временный файл {}: {e}", tmp.display()))?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Не удалось заменить {}: {e}", path.display()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Бэкапы
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub created_at: i64,
    pub config_path: String,
    pub changes_count: usize,
    pub tier_name: String,
    pub gpu: String,
}

pub fn backups_dir(app_data: &Path) -> PathBuf {
    app_data.join("backups")
}

fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Создаёт резервную копию client.cfg в `%LOCALAPPDATA%\Oxidizer\backups\<id>\`.
pub fn create_backup(
    app_data: &Path,
    config_path: &Path,
    original_bytes: &[u8],
    changes_count: usize,
    tier_name: &str,
    gpu: &str,
) -> Result<BackupInfo, String> {
    let root = backups_dir(app_data);
    let mut id_num = unix_millis();
    // На всякий случай избегаем совпадения id.
    while root.join(id_num.to_string()).exists() {
        id_num += 1;
    }
    let id = id_num.to_string();
    let dir = root.join(&id);
    fs::create_dir_all(&dir).map_err(|e| format!("Не удалось создать папку бэкапа: {e}"))?;
    fs::write(dir.join("client.cfg"), original_bytes)
        .map_err(|e| format!("Не удалось сохранить бэкап: {e}"))?;
    let info = BackupInfo {
        id: id.clone(),
        created_at: (id_num / 1000) as i64,
        config_path: config_path.to_string_lossy().to_string(),
        changes_count,
        tier_name: tier_name.to_string(),
        gpu: gpu.to_string(),
    };
    let meta = serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?;
    fs::write(dir.join("meta.json"), meta)
        .map_err(|e| format!("Не удалось сохранить описание бэкапа: {e}"))?;
    prune_backups(&root, 12);
    Ok(info)
}

fn prune_backups(root: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut ids: Vec<(u128, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let n: u128 = name.parse().ok()?;
            if e.path().is_dir() {
                Some((n, e.path()))
            } else {
                None
            }
        })
        .collect();
    ids.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, path) in ids.into_iter().skip(keep) {
        let _ = fs::remove_dir_all(path);
    }
}

/// Допустимый id бэкапа: только цифры (unix-миллисекунды).
/// Защищает от выхода из папки бэкапов через путь вида `..\state`.
pub fn is_valid_backup_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && id.bytes().all(|b| b.is_ascii_digit())
}

/// Читает описание бэкапа по id.
pub fn read_backup_info(app_data: &Path, id: &str) -> Option<BackupInfo> {
    if !is_valid_backup_id(id) {
        return None;
    }
    let path = backups_dir(app_data).join(id).join("meta.json");
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Список всех сохранённых бэкапов, от новых к старым.
pub fn list_backups(app_data: &Path) -> Vec<BackupInfo> {
    let Ok(entries) = fs::read_dir(backups_dir(app_data)) else {
        return Vec::new();
    };
    let mut items: Vec<BackupInfo> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().to_string();
            read_backup_info(app_data, &id)
        })
        .collect();
    items.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.id.len().cmp(&a.id.len()))
            .then_with(|| b.id.cmp(&a.id))
    });
    items
}

/// Восстанавливает client.cfg из бэкапа.
pub fn restore_backup(app_data: &Path, id: &str, config_path: &Path) -> Result<(), String> {
    if !is_valid_backup_id(id) {
        return Err("Некорректный идентификатор бэкапа".to_string());
    }
    let backup_file = backups_dir(app_data).join(id).join("client.cfg");
    let bytes = fs::read(&backup_file).map_err(|e| format!("Не удалось прочитать бэкап: {e}"))?;
    write_atomic(config_path, &bytes)
}

// ---------------------------------------------------------------------------
// Состояние приложения
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    #[serde(default = "default_schema")]
    pub schema: u32,
    #[serde(default)]
    pub manual_rust_path: Option<String>,
    #[serde(default)]
    pub last_backup_id: Option<String>,
    /// Пользовательский лимит FPS; `None` — автоматический (герцовка экрана и потолок уровня).
    #[serde(default)]
    pub fps_target: Option<u32>,
}

fn default_schema() -> u32 {
    1
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            schema: 1,
            manual_rust_path: None,
            last_backup_id: None,
            fps_target: None,
        }
    }
}

pub fn load_state(app_data: &Path) -> AppState {
    let path = app_data.join("state.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => AppState::default(),
    }
}

pub fn save_state(app_data: &Path, state: &AppState) {
    let path = app_data.join("state.json");
    if let Ok(bytes) = serde_json::to_vec_pretty(state) {
        let _ = write_atomic(&path, &bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "accessibility.foo \"0\"\ngraphics.drawdistance \"1500\"\neffects.ao \"False\"\n# comment\nfps.limit \"0\"\n";

    #[test]
    fn parses_and_preserves_formatting() {
        let mut cfg = ClientConfig::parse(SAMPLE);
        assert_eq!(cfg.get("graphics.drawdistance"), Some("1500"));
        assert_eq!(cfg.get("EFFECTS.AO"), Some("False"));
        assert_eq!(cfg.len(), 4);
        cfg.set("graphics.drawdistance", "1000");
        cfg.set("effects.ao", "False");
        cfg.set("new.key", "42");
        let out = cfg.render();
        assert!(out.contains("graphics.drawdistance \"1000\"\n"));
        assert!(out.contains("# comment\n"));
        assert!(out.contains("new.key \"42\"\n"));
        // Повторный парс идемпотентен.
        let again = ClientConfig::parse(&out);
        assert_eq!(again.get("graphics.drawdistance"), Some("1000"));
        assert_eq!(again.get("new.key"), Some("42"));
        assert_eq!(again.len(), 5);
    }

    #[test]
    fn keeps_crlf_and_trailing_newline() {
        let text = "a \"1\"\r\nb \"2\"\r\n";
        let mut cfg = ClientConfig::parse(text);
        cfg.set("a", "3");
        cfg.set("c", "4");
        let out = cfg.render();
        assert_eq!(out, "a \"3\"\r\nb \"2\"\r\nc \"4\"\r\n");
    }

    #[test]
    fn backup_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("oxidizer-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let cfg_path = tmp.join("client.cfg");
        fs::create_dir_all(&tmp).unwrap();
        fs::write(&cfg_path, b"a \"1\"\n").unwrap();
        let info =
            create_backup(&tmp.join("data"), &cfg_path, b"a \"1\"\n", 1, "Тест", "GPU").unwrap();
        fs::write(&cfg_path, b"a \"2\"\n").unwrap();
        restore_backup(&tmp.join("data"), &info.id, &cfg_path).unwrap();
        assert_eq!(fs::read_to_string(&cfg_path).unwrap(), "a \"1\"\n");
        let read = read_backup_info(&tmp.join("data"), &info.id).unwrap();
        assert_eq!(read.changes_count, 1);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn backup_ids_are_validated() {
        assert!(is_valid_backup_id("1735300000000"));
        assert!(!is_valid_backup_id(""));
        assert!(!is_valid_backup_id("../state"));
        assert!(!is_valid_backup_id("12/34"));
        assert!(!is_valid_backup_id("12\\34"));
        assert!(!is_valid_backup_id("abc"));
        assert!(!is_valid_backup_id(&"9".repeat(25)));
    }

    #[test]
    fn lists_backups_newest_first_and_ignores_garbage() {
        let tmp = std::env::temp_dir().join(format!("oxidizer-list-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        let root = backups_dir(&data);
        let write = |id: &str, created_at: i64| {
            let dir = root.join(id);
            fs::create_dir_all(&dir).unwrap();
            let info = BackupInfo {
                id: id.to_string(),
                created_at,
                config_path: "C:\\Rust\\cfg\\client.cfg".to_string(),
                changes_count: 3,
                tier_name: "Тест".to_string(),
                gpu: "GPU".to_string(),
            };
            fs::write(dir.join("meta.json"), serde_json::to_vec(&info).unwrap()).unwrap();
            fs::write(dir.join("client.cfg"), b"a \"1\"\n").unwrap();
        };
        write("100", 1000);
        write("200", 3000);
        write("300", 2000);
        fs::create_dir_all(root.join("not-a-backup")).unwrap();
        fs::create_dir_all(root.join("400")).unwrap(); // без meta.json
        let list = list_backups(&data);
        let ids: Vec<&str> = list.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, vec!["200", "300", "100"]);
        assert!(read_backup_info(&data, "../data").is_none());
        assert!(restore_backup(&data, "../data", &tmp.join("client.cfg")).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn state_without_fps_target_loads_with_defaults() {
        let state: AppState = serde_json::from_str(r#"{"schema":1}"#).unwrap();
        assert_eq!(state.fps_target, None);
        assert_eq!(state.last_backup_id, None);
        let state: AppState = serde_json::from_str(r#"{"schema":1,"fpsTarget":90}"#).unwrap();
        assert_eq!(state.fps_target, Some(90));
    }
}
