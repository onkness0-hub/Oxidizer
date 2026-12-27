#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Oxidizer — автоматический оптимизатор настроек Rust (New Engine / Ferrite).
//!
//! Один клик «СТАРТ»: сканируем железо → разбираем лог движка и client.cfg →
//! подбираем параметры под конкретную видеокарту и VRAM → делаем бэкап →
//! записываем client.cfg (игра при этом закрыта). Дальше кнопка «ИГРАТЬ»
//! запускает Rust через Steam.
//!
//! Никаких инжектов, чтения памяти игры и вмешательства в EAC — только файлы
//! конфигурации и системная информация.

mod config;
mod optimizer;
mod report;
mod shell;
mod steam;
mod sysinfo;
mod update;

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, Window, WindowBuilder};
use wry::{WebContext, WebViewBuilder};

use config::{BackupInfo, ClientConfig};
use optimizer::{PlanInput, TuningPlan};
use steam::{EngineVariant, RustInfo};
use sysinfo::{Hardware, LogInsights};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const INDEX_HTML: &str = include_str!("../ui/index.html");
const STYLE_CSS: &str = include_str!("../ui/style.css");
const APP_JS: &str = include_str!("../ui/app.js");

fn ui_html() -> String {
    INDEX_HTML
        .replace("/*__STYLE__*/", STYLE_CSS)
        .replace("//__SCRIPT__", APP_JS)
}

// ---------------------------------------------------------------------------
// Данные для UI
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    version: String,
    rust: RustInfo,
    hardware: Hardware,
    log: LogInsights,
    backup: Option<BackupInfo>,
    manual_rust_path: Option<String>,
    backups_dir: String,
    /// Пользовательский лимит FPS (`None` — авто).
    fps_target: Option<u32>,
    /// Автоматический лимит FPS для этого железа и лога (для варианта «Авто» в UI).
    auto_fps: u32,
    /// Все сохранённые бэкапы, от новых к старым.
    backups: Vec<BackupInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StartOutcome {
    /// "applied" | "already_optimal"
    status: String,
    applied_at: i64,
    rust: RustInfo,
    hardware: Hardware,
    log: LogInsights,
    backup: Option<BackupInfo>,
    plan: TuningPlan,
    backups: Vec<BackupInfo>,
}

/// Контекст с экрана результата, который UI присылает для диагностического отчёта.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReportContext {
    #[serde(default)]
    plan: Option<TuningPlan>,
    #[serde(default)]
    backup: Option<BackupInfo>,
}

#[derive(Debug, Clone, Serialize)]
struct ApiError {
    code: String,
    message: String,
}

impl ApiError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        ApiError {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Команды из WebView
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Cmd {
    Ready,
    Start,
    Rescan,
    Play,
    Rollback,
    CloseGame,
    Minimize,
    Maximize,
    Drag,
    Close,
    OpenBackups,
    OpenGameFolder,
    OpenUrl {
        url: String,
    },
    CheckUpdate,
    SetPath {
        path: String,
    },
    SetFpsTarget {
        target: Option<u32>,
    },
    ListBackups,
    RestoreBackup {
        id: String,
    },
    CopyReport {
        #[serde(default)]
        context: Option<ReportContext>,
    },
    SaveReport {
        #[serde(default)]
        context: Option<ReportContext>,
    },
    OpenReports,
}

enum UserEvent {
    Ipc(String),
    Reply(String),
}

fn js_call(kind: &str, payload: &impl Serialize) -> String {
    let payload = serde_json::to_string(payload).unwrap_or_else(|_| "null".to_string());
    let kind = serde_json::to_string(kind).unwrap_or_else(|_| "\"\"".to_string());
    format!("window.__oxReceive && window.__oxReceive({kind}, {payload});")
}

fn reply(proxy: &EventLoopProxy<UserEvent>, kind: &str, payload: &impl Serialize) {
    let _ = proxy.send_event(UserEvent::Reply(js_call(kind, payload)));
}

// ---------------------------------------------------------------------------
// Снимок состояния: Rust, железо, лог, бэкап
// ---------------------------------------------------------------------------

fn build_snapshot(app_data: &Path) -> Snapshot {
    let state = config::load_state(app_data);
    let mut rust = steam::find_rust(state.manual_rust_path.as_deref(), &[]);
    let log = if rust.found {
        sysinfo::parse_logs(Path::new(&rust.rust_dir))
    } else {
        LogInsights::default()
    };
    rust.recalc_stale(&log.not_found_commands);
    let running = sysinfo::rust_processes();
    rust.game_running = !running.is_empty();
    rust.running_processes = running;

    let mut hardware = sysinfo::scan_hardware_base();
    sysinfo::merge_log_into_hardware(&mut hardware, &log);

    let backup = state
        .last_backup_id
        .as_deref()
        .and_then(|id| config::read_backup_info(app_data, id));

    let auto_fps = optimizer::auto_fps_target(&hardware, &log);
    let backups = config::list_backups(app_data);

    Snapshot {
        version: VERSION.to_string(),
        rust,
        hardware,
        log,
        backup,
        manual_rust_path: state.manual_rust_path,
        backups_dir: config::backups_dir(app_data).to_string_lossy().to_string(),
        fps_target: state.fps_target,
        auto_fps,
        backups,
    }
}

// ---------------------------------------------------------------------------
// Основной сценарий: СТАРТ → скан → план → бэкап → запись client.cfg
// ---------------------------------------------------------------------------

fn run_start(app_data: &Path) -> Result<StartOutcome, ApiError> {
    let snap = build_snapshot(app_data);
    let rust = &snap.rust;

    if !rust.found {
        return Err(ApiError::new(
            "not_found",
            "Rust не найдена. Установи игру в Steam или укажи папку с Rust вручную.",
        ));
    }
    match rust.variant {
        EngineVariant::NewEngine => {}
        EngineVariant::Legacy => {
            return Err(ApiError::new(
                "legacy_engine",
                "Найден старый Unity-клиент Rust. Oxidizer оптимизирует только New Engine (Ferrite): переключись на ветку new-engine в Steam → Свойства → Бета-версии.",
            ));
        }
        EngineVariant::Unknown => {
            return Err(ApiError::new(
                "unsupported_engine",
                "Не удалось определить движок Rust в этой папке. Нужна установленная версия New Engine (файлы RustClient.exe и data/streaming/default_graphics.cfg).",
            ));
        }
    }
    if rust.game_running {
        return Err(ApiError::new(
            "game_running",
            "Rust сейчас запущен. Пока игра открыта, она держит настройки в памяти и перезапишет client.cfg при выходе.",
        ));
    }
    if !rust.config_exists {
        return Err(ApiError::new(
            "no_config",
            "В папке Rust нет cfg\\client.cfg. Запусти игру один раз, чтобы она создала конфиг, и повтори СТАРТ.",
        ));
    }

    let config_path = PathBuf::from(&rust.config_path);
    let original_bytes = fs::read(&config_path).map_err(|e| {
        ApiError::new(
            "write_failed",
            format!("Не удалось прочитать client.cfg: {e}"),
        )
    })?;
    let cfg = ClientConfig::load(&config_path).map_err(|e| ApiError::new("write_failed", e))?;
    let mut state = config::load_state(app_data);

    let plan = optimizer::plan(&PlanInput {
        hardware: &snap.hardware,
        log: &snap.log,
        config: &cfg,
        launch_options: &rust.launch_options,
        stale_options: &rust.stale_options,
        now_unix: sysinfo::now_unix(),
        fps_target: state.fps_target,
    });

    if plan.changes.is_empty() {
        let backup = state
            .last_backup_id
            .as_deref()
            .and_then(|id| config::read_backup_info(app_data, id));
        let backups = config::list_backups(app_data);
        return Ok(StartOutcome {
            status: "already_optimal".to_string(),
            applied_at: sysinfo::now_unix(),
            rust: snap.rust,
            hardware: snap.hardware,
            log: snap.log,
            backup,
            plan,
            backups,
        });
    }

    let gpu_short = snap
        .hardware
        .gpus
        .iter()
        .find(|g| g.chosen)
        .or_else(|| snap.hardware.gpus.first())
        .map(|g| optimizer::short_gpu_name(&g.name))
        .unwrap_or_else(|| "Видеокарта".to_string());

    let backup = config::create_backup(
        app_data,
        &config_path,
        &original_bytes,
        plan.changes.len(),
        &plan.tier.name,
        &gpu_short,
    )
    .map_err(|e| ApiError::new("backup_failed", e))?;

    let updated = optimizer::apply_plan(&cfg, &plan.changes);
    let rendered = updated.render();
    if let Err(e) = config::write_atomic(&config_path, rendered.as_bytes()) {
        return Err(ApiError::new(
            "write_failed",
            format!("Не удалось записать client.cfg: {e}"),
        ));
    }

    // Проверяем, что движок увидит ровно то, что мы записали.
    let check = ClientConfig::load(&config_path).map_err(|e| ApiError::new("write_failed", e))?;
    for ch in &plan.changes {
        if check.get(&ch.key) != Some(ch.raw_to.as_str()) {
            let _ = config::restore_backup(app_data, &backup.id, &config_path);
            return Err(ApiError::new(
                "write_failed",
                format!(
                    "Проверка после записи не прошла ({}). Исходный конфиг восстановлен из бэкапа.",
                    ch.key
                ),
            ));
        }
    }

    state.last_backup_id = Some(backup.id.clone());
    config::save_state(app_data, &state);
    let backups = config::list_backups(app_data);

    Ok(StartOutcome {
        status: "applied".to_string(),
        applied_at: sysinfo::now_unix(),
        rust: snap.rust,
        hardware: snap.hardware,
        log: snap.log,
        backup: Some(backup),
        plan,
        backups,
    })
}

fn run_rollback(app_data: &Path) -> Result<Value, ApiError> {
    let snap = build_snapshot(app_data);
    if !snap.rust.found {
        return Err(ApiError::new("not_found", "Rust не найдена."));
    }
    if snap.rust.game_running {
        return Err(ApiError::new(
            "game_running",
            "Rust запущен. Закрой игру, чтобы откатить client.cfg: иначе она перезапишет файл при выходе.",
        ));
    }
    let mut state = config::load_state(app_data);
    let Some(id) = state.last_backup_id.clone() else {
        return Err(ApiError::new(
            "no_backup",
            "Нет активного бэкапа для отката.",
        ));
    };
    let config_path = PathBuf::from(&snap.rust.config_path);
    config::restore_backup(app_data, &id, &config_path)
        .map_err(|e| ApiError::new("rollback_failed", e))?;
    state.last_backup_id = None;
    config::save_state(app_data, &state);
    let fresh = build_snapshot(app_data);
    Ok(json!({ "ok": true, "bootstrap": fresh }))
}

fn run_set_path(app_data: &Path, path: &str) -> Result<Snapshot, ApiError> {
    let trimmed = path.trim().trim_matches('"').to_string();
    let old = config::load_state(app_data).manual_rust_path;
    {
        let mut state = config::load_state(app_data);
        state.manual_rust_path = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.clone())
        };
        config::save_state(app_data, &state);
    }
    if trimmed.is_empty() {
        return Ok(build_snapshot(app_data));
    }
    let p = PathBuf::from(&trimmed);
    if !p.is_dir() {
        let mut state = config::load_state(app_data);
        state.manual_rust_path = old;
        config::save_state(app_data, &state);
        return Err(ApiError::new(
            "bad_path",
            format!("Папка не найдена: {trimmed}"),
        ));
    }
    let snap = build_snapshot(app_data);
    let resolved = PathBuf::from(&snap.rust.rust_dir);
    if !snap.rust.found || !(resolved == p || resolved.starts_with(&p)) {
        let mut state = config::load_state(app_data);
        state.manual_rust_path = old;
        config::save_state(app_data, &state);
        return Err(ApiError::new(
            "bad_path",
            "В этой папке не нашли Rust. Укажи папку установки игры, например D:\\steam\\steamapps\\common\\Rust",
        ));
    }
    Ok(snap)
}

// ---------------------------------------------------------------------------
// Лимит FPS, история бэкапов, диагностический отчёт
// ---------------------------------------------------------------------------

const FPS_TARGET_MIN: u32 = 30;
const FPS_TARGET_MAX: u32 = 360;

fn run_set_fps_target(app_data: &Path, target: Option<u32>) -> Result<Snapshot, ApiError> {
    if let Some(t) = target
        && !(FPS_TARGET_MIN..=FPS_TARGET_MAX).contains(&t)
    {
        return Err(ApiError::new(
            "bad_fps",
            format!("Лимит FPS должен быть от {FPS_TARGET_MIN} до {FPS_TARGET_MAX} или «Авто»."),
        ));
    }
    let mut state = config::load_state(app_data);
    state.fps_target = target;
    config::save_state(app_data, &state);
    Ok(build_snapshot(app_data))
}

/// Восстанавливает `client.cfg` из любого бэкапа по id (не только активного).
/// Требует закрытой игры; после восстановления активный бэкап для отката сбрасывается.
fn run_restore_backup(app_data: &Path, id: &str) -> Result<Value, ApiError> {
    let snap = build_snapshot(app_data);
    if !snap.rust.found {
        return Err(ApiError::new("not_found", "Rust не найдена."));
    }
    if snap.rust.game_running {
        return Err(ApiError::new(
            "game_running",
            "Rust запущена. Закрой игру, чтобы восстановить бэкап: иначе она перезапишет client.cfg при выходе.",
        ));
    }
    let Some(info) = config::read_backup_info(app_data, id) else {
        return Err(ApiError::new(
            "no_backup",
            "Бэкап не найден — возможно, он уже удалён или список устарел.",
        ));
    };
    let config_path = PathBuf::from(&snap.rust.config_path);
    if config_path.parent().map(|p| !p.is_dir()).unwrap_or(true) {
        return Err(ApiError::new(
            "rollback_failed",
            format!("Папка cfg не найдена: {}", config_path.display()),
        ));
    }
    config::restore_backup(app_data, &info.id, &config_path)
        .map_err(|e| ApiError::new("rollback_failed", e))?;
    let mut state = config::load_state(app_data);
    state.last_backup_id = None;
    config::save_state(app_data, &state);
    let fresh = build_snapshot(app_data);
    Ok(json!({ "ok": true, "bootstrap": fresh, "restored": info.id }))
}

fn reports_dir(app_data: &Path) -> PathBuf {
    app_data.join("reports")
}

fn build_report_text(app_data: &Path, context: Option<&ReportContext>) -> String {
    let snap = build_snapshot(app_data);
    let backup = context
        .and_then(|c| c.backup.as_ref())
        .or(snap.backup.as_ref());
    report::build_report(&report::ReportInput {
        version: VERSION,
        generated_at: sysinfo::now_unix(),
        rust: &snap.rust,
        hardware: &snap.hardware,
        log: &snap.log,
        plan: context.and_then(|c| c.plan.as_ref()),
        backup,
        fps_target: snap.fps_target,
    })
}

fn run_copy_report(app_data: &Path, context: Option<&ReportContext>) -> Result<usize, ApiError> {
    let text = build_report_text(app_data, context);
    shell::set_clipboard_text(&text).map_err(|e| ApiError::new("clipboard_failed", e))?;
    Ok(text.chars().count())
}

fn run_save_report(app_data: &Path, context: Option<&ReportContext>) -> Result<PathBuf, ApiError> {
    let text = build_report_text(app_data, context);
    let dir = reports_dir(app_data);
    fs::create_dir_all(&dir).map_err(|e| {
        ApiError::new(
            "report_failed",
            format!("Не удалось создать папку отчётов: {e}"),
        )
    })?;
    let now = sysinfo::now_unix();
    let base = report::report_file_name(now);
    let mut path = dir.join(&base);
    let mut n = 2;
    while path.exists() {
        let stem = base.trim_end_matches(".txt");
        path = dir.join(format!("{stem}-{n}.txt"));
        n += 1;
        if n > 999 {
            break;
        }
    }
    fs::write(&path, text.as_bytes())
        .map_err(|e| ApiError::new("report_failed", format!("Не удалось сохранить отчёт: {e}")))?;
    Ok(path)
}

fn handle_worker(cmd: Cmd, app_data: PathBuf, proxy: EventLoopProxy<UserEvent>) {
    match cmd {
        Cmd::Ready | Cmd::Rescan => {
            let snap = build_snapshot(&app_data);
            reply(&proxy, "bootstrap", &snap);
        }
        Cmd::Start => match run_start(&app_data) {
            Ok(outcome) => reply(&proxy, "start", &json!({ "ok": true, "outcome": outcome })),
            Err(err) => reply(&proxy, "start", &json!({ "ok": false, "error": err })),
        },
        Cmd::Play => match steam::launch_game() {
            Ok(()) => reply(&proxy, "play", &json!({ "ok": true })),
            Err(e) => reply(
                &proxy,
                "play",
                &json!({ "ok": false, "error": ApiError::new("launch_failed", e) }),
            ),
        },
        Cmd::Rollback => match run_rollback(&app_data) {
            Ok(v) => reply(&proxy, "rollback", &v),
            Err(err) => reply(&proxy, "rollback", &json!({ "ok": false, "error": err })),
        },
        Cmd::CloseGame => match sysinfo::close_rust_graceful() {
            Ok(()) => reply(&proxy, "close_game", &json!({ "ok": true })),
            Err(e) => reply(
                &proxy,
                "close_game",
                &json!({ "ok": false, "error": ApiError::new("close_failed", e) }),
            ),
        },
        Cmd::SetPath { path } => match run_set_path(&app_data, &path) {
            Ok(snap) => reply(
                &proxy,
                "set_path",
                &json!({ "ok": true, "bootstrap": snap }),
            ),
            Err(err) => reply(&proxy, "set_path", &json!({ "ok": false, "error": err })),
        },
        Cmd::OpenBackups => {
            let _ = shell::open_folder(&config::backups_dir(&app_data));
        }
        Cmd::OpenGameFolder => {
            let snap = build_snapshot(&app_data);
            if snap.rust.found {
                let _ = shell::open_folder(Path::new(&snap.rust.rust_dir));
            }
        }
        Cmd::OpenUrl { url } => {
            let result = if url.starts_with(update::ALLOWED_URL_PREFIX) {
                shell::open_url(&url)
            } else {
                Err("Ссылка не относится к репозиторию Oxidizer.".to_string())
            };
            match result {
                Ok(()) => reply(&proxy, "open_url", &json!({ "ok": true })),
                Err(e) => reply(
                    &proxy,
                    "open_url",
                    &json!({ "ok": false, "error": ApiError::new("open_failed", e) }),
                ),
            }
        }
        Cmd::SetFpsTarget { target } => match run_set_fps_target(&app_data, target) {
            Ok(snap) => reply(
                &proxy,
                "set_fps_target",
                &json!({ "ok": true, "bootstrap": snap }),
            ),
            Err(err) => reply(
                &proxy,
                "set_fps_target",
                &json!({ "ok": false, "error": err }),
            ),
        },
        Cmd::ListBackups => {
            let backups = config::list_backups(&app_data);
            reply(
                &proxy,
                "backups",
                &json!({ "ok": true, "backups": backups }),
            );
        }
        Cmd::RestoreBackup { id } => match run_restore_backup(&app_data, &id) {
            Ok(v) => reply(&proxy, "restore_backup", &v),
            Err(err) => reply(
                &proxy,
                "restore_backup",
                &json!({ "ok": false, "error": err }),
            ),
        },
        Cmd::CopyReport { context } => match run_copy_report(&app_data, context.as_ref()) {
            Ok(chars) => reply(
                &proxy,
                "report",
                &json!({ "ok": true, "action": "copy", "chars": chars }),
            ),
            Err(err) => reply(
                &proxy,
                "report",
                &json!({ "ok": false, "action": "copy", "error": err }),
            ),
        },
        Cmd::SaveReport { context } => match run_save_report(&app_data, context.as_ref()) {
            Ok(path) => reply(
                &proxy,
                "report",
                &json!({ "ok": true, "action": "save", "path": path.to_string_lossy() }),
            ),
            Err(err) => reply(
                &proxy,
                "report",
                &json!({ "ok": false, "action": "save", "error": err }),
            ),
        },
        Cmd::OpenReports => {
            let dir = reports_dir(&app_data);
            let _ = fs::create_dir_all(&dir);
            let _ = shell::open_folder(&dir);
        }
        Cmd::CheckUpdate => match update::check_latest() {
            Ok(info) => reply(&proxy, "update", &json!({ "ok": true, "update": info })),
            Err(e) => reply(
                &proxy,
                "update",
                &json!({ "ok": false, "error": ApiError::new("update_failed", e) }),
            ),
        },
        Cmd::Minimize | Cmd::Maximize | Cmd::Drag | Cmd::Close => {}
    }
}

// ---------------------------------------------------------------------------
// Окно и иконка
// ---------------------------------------------------------------------------

fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("Oxidizer");
    let _ = fs::create_dir_all(dir.join("backups"));
    dir
}

/// Рисуем иконку приложения программно: тёмный скруглённый квадрат с оранжевым кольцом.
fn app_icon() -> Option<Icon> {
    const S: usize = 64;
    let mut rgba = vec![0u8; S * S * 4];
    let half = S as f32 / 2.0;
    for y in 0..S {
        for x in 0..S {
            let px = (x as f32 + 0.5 - half) / half;
            let py = (y as f32 + 0.5 - half) / half;
            // Скруглённый квадрат (superellipse).
            let sq = (px.abs().powf(5.0) + py.abs().powf(5.0)).powf(0.2);
            if sq > 0.94 {
                continue;
            }
            let r = (px * px + py * py).sqrt();
            let (mut cr, mut cg, mut cb) = (14u8, 17u8, 22u8);
            // Оранжевое кольцо.
            if (0.50..=0.68).contains(&r) {
                let t = ((py + 0.7) / 1.4).clamp(0.0, 1.0);
                cr = (255.0 - 20.0 * t) as u8;
                cg = (116.0 + 70.0 * t) as u8;
                cb = (26.0 + 40.0 * t) as u8;
            } else if r < 0.24 {
                // Ядро «реактора».
                cr = 255;
                cg = 150;
                cb = 54;
            } else if (0.34..0.39).contains(&r) && px.abs() < 0.3 && py.abs() < 0.3 {
                cr = 60;
                cg = 70;
                cb = 82;
            }
            let i = (y * S + x) * 4;
            rgba[i] = cr;
            rgba[i + 1] = cg;
            rgba[i + 2] = cb;
            rgba[i + 3] = 255;
        }
    }
    Icon::from_rgba(rgba, S as u32, S as u32).ok()
}

fn initial_window_size(event_loop: &tao::event_loop::EventLoop<UserEvent>) -> PhysicalSize<u32> {
    const MAX_W: f64 = 1140.0;
    const MAX_H: f64 = 780.0;
    const MIN_W: f64 = 960.0;
    const MIN_H: f64 = 660.0;
    let Some(monitor) = event_loop
        .primary_monitor()
        .or_else(|| event_loop.available_monitors().next())
    else {
        return PhysicalSize::new(1140, 780);
    };
    let scale = monitor.scale_factor();
    let screen = monitor.size();
    if screen.width == 0 || screen.height == 0 {
        return PhysicalSize::new(1140, 780);
    }
    let width = (screen.width as f64 * 0.9)
        .min(MAX_W * scale)
        .max(MIN_W * scale);
    let height = (screen.height as f64 * 0.9)
        .min(MAX_H * scale)
        .max(MIN_H * scale);
    PhysicalSize::new(
        width.min(screen.width as f64).round() as u32,
        height.min(screen.height as f64).round() as u32,
    )
}

fn center_window(window: &Window) {
    let Some(monitor) = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
    else {
        return;
    };
    let outer = window.outer_size();
    let screen = monitor.size();
    let origin = monitor.position();
    if outer.width >= screen.width || outer.height >= screen.height {
        return;
    }
    let x = origin.x + (screen.width - outer.width) as i32 / 2;
    let y = origin.y + (screen.height - outer.height) as i32 / 2;
    window.set_outer_position(PhysicalPosition::new(x, y));
}

// ---------------------------------------------------------------------------
// Точка входа
// ---------------------------------------------------------------------------

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let app_data = app_data_dir();

    let initial_size = initial_window_size(&event_loop);
    let icon = app_icon();
    let mut window_builder = WindowBuilder::new()
        .with_title("Oxidizer")
        .with_decorations(false)
        .with_inner_size(initial_size)
        .with_min_inner_size(LogicalSize::new(960.0, 660.0));
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowBuilderExtWindows;
        window_builder = window_builder
            .with_undecorated_shadow(true)
            .with_window_classname("Oxidizer");
        if let Some(icon) = icon.clone() {
            window_builder = window_builder.with_taskbar_icon(Some(icon));
        }
    }
    if let Some(icon) = icon {
        window_builder = window_builder.with_window_icon(Some(icon));
    }
    let window = window_builder.build(&event_loop)?;
    center_window(&window);

    let webview_dir = app_data.join("WebView2");
    let _ = fs::create_dir_all(&webview_dir);
    let mut context = WebContext::new(Some(webview_dir));

    let proxy_ipc = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(ui_html())
        .with_background_color((11, 13, 16, 255))
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let _ = proxy_ipc.send_event(UserEvent::Ipc(req.body().clone()));
        });
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder
            .with_default_context_menus(false)
            .with_browser_accelerator_keys(false)
    };
    let webview = builder.build(&window)?;

    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::Reply(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::Ipc(body)) => {
                if let Ok(cmd) = serde_json::from_str::<Cmd>(&body) {
                    match cmd {
                        Cmd::Minimize => {
                            window.set_minimized(true);
                        }
                        Cmd::Maximize => {
                            window.set_maximized(!window.is_maximized());
                        }
                        Cmd::Drag => {
                            let _ = window.drag_window();
                        }
                        Cmd::Close => {
                            *control_flow = ControlFlow::Exit;
                        }
                        other => {
                            let app_data = app_data.clone();
                            let proxy = proxy.clone();
                            std::thread::spawn(move || handle_worker(other, app_data, proxy));
                        }
                    }
                }
            }
            _ => {}
        }
        // Контекст WebView2 должен жить, пока живо окно.
        let _ = &context;
    })
}
