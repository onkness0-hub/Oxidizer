//! Диагностический отчёт для issue: версия, железо, лог Ferrite, план и бэкап.
//!
//! Отчёт формируется одной чистой функцией `build_report`, а пути к профилю
//! пользователя (`C:\Users\<имя>`) заменяются на `C:\Users\<user>`.

use std::sync::LazyLock;

use regex::Regex;

use crate::config::BackupInfo;
use crate::optimizer::TuningPlan;
use crate::steam::{EngineVariant, RustInfo};
use crate::sysinfo::{Hardware, LogInsights, civil_from_days};

/// Всё, что нужно для отчёта. Ничего не читается с диска — данные уже собраны.
pub struct ReportInput<'a> {
    pub version: &'a str,
    pub generated_at: i64,
    pub rust: &'a RustInfo,
    pub hardware: &'a Hardware,
    pub log: &'a LogInsights,
    pub plan: Option<&'a TuningPlan>,
    pub backup: Option<&'a BackupInfo>,
    /// Пользовательский лимит FPS из настроек (может отличаться от того, что в плане).
    pub fps_target: Option<u32>,
}

/// Unix-секунды → `2026-12-27 12:34:56 UTC`.
pub fn format_utc(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Имя файла отчёта: `Oxidizer-report-YYYYMMDD-HHMMSS.txt` (время UTC).
pub fn report_file_name(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "Oxidizer-report-{y:04}{m:02}{d:02}-{:02}{:02}{:02}.txt",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Заменяет имя пользователя в путях вида `C:\Users\<имя>` (и `C:/Users/<имя>`)
/// на `<user>`. Остальной текст не трогает.
pub fn redact_paths(text: &str) -> String {
    static RE_USER_PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)([a-z]:[\\/]+users[\\/]+)[^\\/\s"'<>|:*?]+"#).unwrap());
    RE_USER_PATH.replace_all(text, "${1}<user>").into_owned()
}

fn format_gb(mb: u64) -> String {
    if mb == 0 {
        return "неизвестно".into();
    }
    let g = mb as f64 / 1024.0;
    let rounded = g.round();
    if rounded > 0.0 && (g - rounded).abs() / rounded <= 0.06 {
        format!("{} ГБ", rounded as u32)
    } else {
        format!("{g:.1}").replace('.', ",") + " ГБ"
    }
}

fn variant_name(v: EngineVariant) -> &'static str {
    match v {
        EngineVariant::NewEngine => "new_engine",
        EngineVariant::Legacy => "legacy",
        EngineVariant::Unknown => "unknown",
    }
}

fn yes_no(b: bool) -> &'static str {
    if b { "да" } else { "нет" }
}

fn tag_label(tag: &str) -> &str {
    match tag {
        "fps" => "FPS",
        "vram" => "VRAM",
        "latency" => "отклик",
        other => other,
    }
}

/// Собирает текст диагностического отчёта. Все пути к профилю пользователя редактируются.
pub fn build_report(input: &ReportInput) -> String {
    let hw = input.hardware;
    let rust = input.rust;
    let log = input.log;
    let mut out = String::new();

    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };

    line("Oxidizer — диагностический отчёт".into());
    line(format!("Сформирован: {}", format_utc(input.generated_at)));
    line(format!("Версия: {}", input.version));
    line("Пути к профилю пользователя заменены на C:\\Users\\<user>.".into());
    line(String::new());

    // --- Система ---
    line("== Система ==".into());
    line(format!(
        "ОС: {}",
        if hw.os.is_empty() {
            "неизвестно"
        } else {
            &hw.os
        }
    ));
    if !hw.model.is_empty() {
        line(format!("Компьютер: {}", hw.model));
    }
    line(format!(
        "Тип: {}",
        if hw.is_laptop {
            "ноутбук"
        } else {
            "ПК"
        }
    ));
    line(format!(
        "CPU: {} ({} потоков)",
        if hw.cpu_name.is_empty() {
            "неизвестно"
        } else {
            &hw.cpu_name
        },
        hw.cpu_threads
    ));
    line(format!(
        "ОЗУ: {} ({} МиБ, свободно {})",
        format_gb(hw.ram_mb),
        hw.ram_mb,
        format_gb(hw.ram_avail_mb)
    ));
    for d in &hw.displays {
        line(format!(
            "Дисплей{}: {}×{} · {} Гц{}",
            if d.primary { " (основной)" } else { "" },
            d.width,
            d.height,
            d.refresh,
            if d.name.is_empty() {
                String::new()
            } else {
                format!(" · {}", d.name)
            }
        ));
    }
    line(String::new());

    // --- Видеокарты ---
    line("== Видеокарты ==".into());
    if hw.gpus.is_empty() {
        line("Видеокарты не определены.".into());
    }
    for g in &hw.gpus {
        line(format!(
            "{}{} — {} ({} МиБ) · {} · драйвер {}{}{}",
            if g.chosen { "* " } else { "  " },
            if g.name.is_empty() {
                "Видеокарта"
            } else {
                &g.name
            },
            format_gb(g.vram_mb),
            g.vram_mb,
            if g.kind.is_empty() {
                "тип ?"
            } else {
                &g.kind
            },
            if g.driver.is_empty() {
                "неизвестен"
            } else {
                &g.driver
            },
            if g.driver_date.is_empty() {
                String::new()
            } else {
                format!(" ({})", g.driver_date)
            },
            if g.vulkan.is_some() || g.chosen {
                format!(
                    " · Vulkan {}{}",
                    g.vulkan.as_deref().unwrap_or("—"),
                    if g.chosen {
                        " · выбрана движком"
                    } else {
                        ""
                    }
                )
            } else {
                String::new()
            }
        ));
    }
    line(String::new());

    // --- Rust ---
    line("== Rust ==".into());
    line(format!("Найдена: {}", yes_no(rust.found)));
    line(format!(
        "Движок: {} ({}, {})",
        if rust.engine_label.is_empty() {
            "не определён"
        } else {
            &rust.engine_label
        },
        variant_name(rust.variant),
        if rust.found {
            "файлы на месте"
        } else {
            "файлы не найдены"
        }
    ));
    if !rust.rust_dir.is_empty() {
        line(format!("Папка: {}", rust.rust_dir));
    }
    if !rust.config_path.is_empty() {
        line(format!(
            "client.cfg: {} ({})",
            rust.config_path,
            if rust.config_exists {
                "файл на месте"
            } else {
                "файла нет"
            }
        ));
    }
    if let Some(build) = &rust.build_id {
        line(format!(
            "Сборка: {}{}",
            build,
            rust.beta_key
                .as_deref()
                .map(|b| format!(" · ветка {b}"))
                .unwrap_or_default()
        ));
    }
    line(format!(
        "Параметры запуска: {}",
        if rust.launch_options.trim().is_empty() {
            "не заданы"
        } else {
            rust.launch_options.trim()
        }
    ));
    if !rust.stale_options.is_empty() {
        line(format!(
            "Игнорируются движком: {}",
            rust.stale_options.join(", ")
        ));
    }
    line(format!(
        "Игра запущена: {}{}",
        yes_no(rust.game_running),
        if rust.running_processes.is_empty() {
            String::new()
        } else {
            format!(" ({})", rust.running_processes.join(", "))
        }
    ));
    line(String::new());

    // --- Лог Ferrite ---
    line("== Лог Ferrite ==".into());
    if !log.found {
        line("Лог Ferrite не найден — профиль посчитан по системным данным.".into());
    } else {
        line(format!(
            "Файл: {}",
            if log.log_file.is_empty() {
                "неизвестно"
            } else {
                &log.log_file
            }
        ));
        let engine = [
            log.branch.clone(),
            log.version.clone(),
            log.changeset.as_ref().map(|c| format!("changeset {c}")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        if !engine.is_empty() {
            line(format!("Движок в логе: {engine}"));
        }
        if let Some(p) = &log.picked_gpu {
            line(format!(
                "Выбранная GPU: {} · {} · {} МиБ · Vulkan {} · драйвер {} · статус: {}",
                p.name,
                p.kind,
                p.vram_mb,
                if p.vulkan.is_empty() {
                    "—"
                } else {
                    &p.vulkan
                },
                if p.driver_info.is_empty() {
                    "—"
                } else {
                    &p.driver_info
                },
                if p.status.is_empty() {
                    "—"
                } else {
                    &p.status
                }
            ));
        }
        for p in &log.other_gpus {
            line(format!(
                "Другая GPU: {} · {} · {} МиБ · статус: {}",
                p.name, p.kind, p.vram_mb, p.status
            ));
        }
        match (log.render_width, log.render_height) {
            (Some(w), Some(h)) => line(format!(
                "Рендер: {w}×{h}{}",
                log.render_mode
                    .as_deref()
                    .map(|m| format!(" · {m}"))
                    .unwrap_or_default()
            )),
            _ => line("Рендер: не указан в логе".into()),
        }
        line(format!(
            "Выходов за бюджет VRAM: {}{}",
            log.vram_over_budget_messages,
            match (log.last_over_budget_used_mb, log.last_over_budget_total_mb) {
                (Some(u), Some(t)) => format!(" (последний: {u} из {t} МиБ)"),
                _ => String::new(),
            }
        ));
        line(format!("Всплесков GPU-времени: {}", log.gpu_work_spikes));
        line(format!(
            "Неизвестные команды: {}",
            if log.not_found_commands.is_empty() {
                "нет".to_string()
            } else {
                log.not_found_commands.join(", ")
            }
        ));
    }
    line(String::new());

    // --- План ---
    line("== План оптимизации ==".into());
    match input.plan {
        None => {
            line("План ещё не применялся — в отчёте только системная диагностика.".into());
            if let Some(t) = input.fps_target {
                line(format!("Выбранный лимит FPS: {t}"));
            }
        }
        Some(plan) => {
            let tier = &plan.tier;
            line(format!(
                "Профиль: {}/5 · {} — {}",
                tier.index + 1,
                tier.name,
                tier.tagline
            ));
            line(format!(
                "Цель FPS: {} (авто — {}{})",
                tier.target_fps,
                tier.auto_target_fps,
                tier.user_target_fps
                    .map(|t| format!(", выбрано вручную — {t}"))
                    .unwrap_or_default()
            ));
            if input.fps_target != tier.user_target_fps {
                line(format!(
                    "Лимит FPS в настройках: {}",
                    input
                        .fps_target
                        .map(|t| t.to_string())
                        .unwrap_or_else(|| "авто".to_string())
                ));
            }
            line(format!("VRAM-режим: {}", yes_no(tier.vram_saver)));
            line(format!(
                "Вердикт: [{}] {} — {}",
                plan.verdict.level, plan.verdict.title, plan.verdict.text
            ));
            line(format!(
                "Параметров проверено: {} · изменено: {} · оставлено как было: {}",
                plan.analyzed,
                plan.changes.len(),
                plan.kept
            ));
            if plan.changes.is_empty() {
                line("Изменений нет — параметры уже соответствуют профилю.".into());
            } else {
                line("Изменения:".into());
                for c in &plan.changes {
                    line(format!(
                        "  - {} ({}): {} -> {} [{}]",
                        c.key,
                        c.label,
                        c.from,
                        c.to,
                        tag_label(&c.tag)
                    ));
                }
            }
            if !plan.notes.is_empty() {
                line("Заметки:".into());
                for n in &plan.notes {
                    line(format!("  - [{}] {}: {}", n.kind, n.title, n.text));
                }
            }
        }
    }
    line(String::new());

    // --- Бэкап ---
    line("== Бэкап ==".into());
    match input.backup {
        None => line("Активного бэкапа нет.".into()),
        Some(b) => line(format!(
            "#{} · {} · профиль «{}» · изменений: {} · GPU: {}",
            b.id,
            format_utc(b.created_at),
            b.tier_name,
            b.changes_count,
            if b.gpu.is_empty() { "—" } else { &b.gpu }
        )),
    }
    line(String::new());
    line("== Конец отчёта ==".into());

    redact_paths(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_and_file_name() {
        // 2026-12-27 12:34:56 UTC
        let ts = civil_days(2026, 12, 27) * 86_400 + 12 * 3600 + 34 * 60 + 56;
        assert_eq!(format_utc(ts), "2026-12-27 12:34:56 UTC");
        assert_eq!(report_file_name(ts), "Oxidizer-report-20261227-123456.txt");
        assert_eq!(format_utc(0), "1970-01-01 00:00:00 UTC");
    }

    fn civil_days(y: i64, m: i64, d: i64) -> i64 {
        use crate::sysinfo::days_from_civil;
        days_from_civil(y, m, d)
    }

    #[test]
    fn redacts_user_paths_only() {
        let text = "Папка: C:\\Users\\Asus\\AppData\\Local\\Oxidizer\\backups\n\
                    Конфиг: C:\\Users\\Asus\\Rust\\cfg\\client.cfg\n\
                    Нижний регистр: c:\\users\\ASUS\\Desktop\\x.txt\n\
                    Прямые слэши: D:/Users/John/Documents/report.txt\n\
                    Не трогаем: C:\\Windows\\System32\\drivers\\etc\\hosts и C:\\Users\n\
                    Конец: C:\\Users\\Asus";
        let out = redact_paths(text);
        assert!(out.contains("C:\\Users\\<user>\\AppData\\Local\\Oxidizer\\backups"));
        assert!(out.contains("C:\\Users\\<user>\\Rust\\cfg\\client.cfg"));
        assert!(out.contains("c:\\users\\<user>\\Desktop\\x.txt"));
        assert!(out.contains("D:/Users/<user>/Documents/report.txt"));
        assert!(out.contains("C:\\Windows\\System32\\drivers\\etc\\hosts"));
        assert!(out.contains("C:\\Users\n"));
        assert!(out.ends_with("C:\\Users\\<user>"));
        assert!(!out.to_ascii_lowercase().contains("asus"));
        assert!(!out.contains("john"));
    }

    fn sample_input() -> (Hardware, RustInfo, LogInsights, BackupInfo) {
        use crate::sysinfo::{DisplayInfo, GpuInfo, LogGpu};

        let hw = Hardware {
            cpu_name: "12th Gen Intel(R) Core(TM) i7-12700H".into(),
            cpu_threads: 20,
            ram_mb: 16000,
            ram_avail_mb: 9000,
            gpus: vec![
                GpuInfo {
                    name: "NVIDIA GeForce RTX 3050 Laptop GPU".into(),
                    vram_mb: 3962,
                    vendor: "NVIDIA".into(),
                    kind: "discrete".into(),
                    driver: "NVIDIA 621.14".into(),
                    driver_date: "27.11.2025".into(),
                    vulkan: Some("1.4.357".into()),
                    chosen: true,
                    source: "log".into(),
                    ..GpuInfo::default()
                },
                GpuInfo {
                    name: "Intel(R) Iris(R) Xe Graphics".into(),
                    vram_mb: 8001,
                    vendor: "Intel".into(),
                    kind: "integrated".into(),
                    ..GpuInfo::default()
                },
            ],
            displays: vec![DisplayInfo {
                name: "BOE 0x0A1F".into(),
                width: 1920,
                height: 1080,
                refresh: 144,
                primary: true,
            }],
            is_laptop: true,
            model: "TUF Dash F15".into(),
            os: "Windows 11 (26200)".into(),
        };
        let rust = RustInfo {
            found: true,
            rust_dir: "C:\\Users\\Asus\\SteamLibrary\\steamapps\\common\\Rust".into(),
            steam_dir: "C:\\Program Files (x86)\\Steam".into(),
            config_path: "C:\\Users\\Asus\\SteamLibrary\\steamapps\\common\\Rust\\cfg\\client.cfg"
                .into(),
            config_exists: true,
            variant: EngineVariant::NewEngine,
            manifest_name: Some("Rust".into()),
            build_id: Some("23653266".into()),
            last_updated: None,
            beta_key: Some("new-engine".into()),
            launch_options: "+gc.buffer 2048 -high".into(),
            stale_options: vec!["-high".into()],
            game_running: false,
            running_processes: vec![],
            engine_label: "New Engine (Ferrite)".into(),
        };
        let log = LogInsights {
            found: true,
            log_file: "C:\\Users\\Asus\\SteamLibrary\\steamapps\\common\\Rust\\client.log".into(),
            branch: Some("release".into()),
            version: Some("2600.1.2".into()),
            changeset: Some("abc123".into()),
            picked_gpu: Some(LogGpu {
                name: "NVIDIA GeForce RTX 3050 Laptop GPU".into(),
                kind: "discrete".into(),
                driver_info: "NVIDIA 621.14".into(),
                vulkan: "1.4.357".into(),
                vram_mb: 3962,
                status: "meets the minimum".into(),
                picked: true,
            }),
            render_width: Some(1920),
            render_height: Some(1080),
            render_mode: Some("FullScreenWindow".into()),
            vram_over_budget_messages: 1,
            last_over_budget_used_mb: Some(3370),
            last_over_budget_total_mb: Some(3368),
            gpu_work_spikes: 2,
            not_found_commands: vec!["-high".into()],
            ..LogInsights::default()
        };
        let backup = BackupInfo {
            id: "1766838000000".into(),
            created_at: 1_766_838_000,
            config_path: "C:\\Users\\Asus\\Rust\\cfg\\client.cfg".into(),
            changes_count: 12,
            tier_name: "Сбалансированный".into(),
            gpu: "RTX 3050 Laptop".into(),
        };
        (hw, rust, log, backup)
    }

    fn sample_plan() -> TuningPlan {
        use crate::optimizer::{Change, Note, TierInfo, TuningPlan, Verdict};
        TuningPlan {
            tier: TierInfo {
                index: 2,
                name: "Сбалансированный".into(),
                tagline: "Оптимальный баланс картинки и кадров под твою видеокарту.".into(),
                target_fps: 90,
                auto_target_fps: 100,
                user_target_fps: Some(90),
                vram_saver: true,
            },
            verdict: Verdict {
                level: "good".into(),
                title: "Сбалансированный профиль применён".into(),
                text: "RTX 3050 · 3,9 ГБ VRAM. Цель — 90 FPS.".into(),
            },
            changes: vec![Change {
                key: "graphics.drawdistance".into(),
                label: "Дальность прорисовки".into(),
                from: "1500".into(),
                to: "1000".into(),
                tag: "vram".into(),
                reason: "Дальность видимости съедает больше всего VRAM.".into(),
                raw_to: "1000".into(),
            }],
            notes: vec![Note {
                kind: "warn".into(),
                title: "Движок упирался в VRAM".into(),
                text: "В прошлых сессиях движок выходил за бюджет VRAM.".into(),
            }],
            analyzed: 39,
            kept: 38,
        }
    }

    #[test]
    fn report_contains_all_sections_and_hides_username() {
        let (hw, rust, log, backup) = sample_input();
        let plan = sample_plan();
        let input = ReportInput {
            version: "1.2.0",
            generated_at: civil_days(2026, 12, 27) * 86_400 + 12 * 3600,
            rust: &rust,
            hardware: &hw,
            log: &log,
            plan: Some(&plan),
            backup: Some(&backup),
            fps_target: Some(90),
        };
        let text = build_report(&input);
        for needle in [
            "Oxidizer — диагностический отчёт",
            "Версия: 1.2.0",
            "Сформирован: 2026-12-27 12:00:00 UTC",
            "== Система ==",
            "== Видеокарты ==",
            "== Rust ==",
            "== Лог Ferrite ==",
            "== План оптимизации ==",
            "== Бэкап ==",
            "Профиль: 3/5 · Сбалансированный",
            "Цель FPS: 90 (авто — 100, выбрано вручную — 90)",
            "graphics.drawdistance (Дальность прорисовки): 1500 -> 1000 [VRAM]",
            "[warn] Движок упирался в VRAM",
            "Рендер: 1920×1080 · FullScreenWindow",
            "Выходов за бюджет VRAM: 1 (последний: 3370 из 3368 МиБ)",
            "C:\\Users\\<user>\\SteamLibrary\\steamapps\\common\\Rust",
            "#1766838000000",
            "== Конец отчёта ==",
        ] {
            assert!(
                text.contains(needle),
                "в отчёте нет строки: {needle}\n{text}"
            );
        }
        assert!(
            !text.contains("Asus"),
            "имя пользователя не отредактировано:\n{text}"
        );
    }

    #[test]
    fn report_without_plan_or_backup_says_so() {
        let (hw, rust, log, _backup) = sample_input();
        let input = ReportInput {
            version: "1.2.0",
            generated_at: 0,
            rust: &rust,
            hardware: &hw,
            log: &log,
            plan: None,
            backup: None,
            fps_target: Some(60),
        };
        let text = build_report(&input);
        assert!(text.contains("План ещё не применялся"));
        assert!(text.contains("Выбранный лимит FPS: 60"));
        assert!(text.contains("Активного бэкапа нет."));
        assert!(!text.contains("Asus"));

        let empty_log = LogInsights::default();
        let input = ReportInput {
            log: &empty_log,
            ..input
        };
        let text = build_report(&input);
        assert!(text.contains("Лог Ferrite не найден"));
    }
}
