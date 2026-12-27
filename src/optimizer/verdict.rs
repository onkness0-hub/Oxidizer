//! Человекочитаемые вердикты и заметки к плану: что применено и почему.

use super::tiers::{auto_target_fps, render_resolution, resolution_tier_cap};
use super::{Note, PlanInput, Verdict};
use crate::sysinfo::days_from_civil;
// ---------------------------------------------------------------------------
// Названия и вердикты
// ---------------------------------------------------------------------------

pub fn short_gpu_name(name: &str) -> String {
    let mut s = name.to_string();
    for pat in [
        "NVIDIA ",
        "AMD ",
        "Intel(R) ",
        "Intel ",
        "(R)",
        "(TM)",
        "(tm)",
        "GeForce ",
        "Radeon ",
        "Corporation ",
    ] {
        s = s.replace(pat, " ");
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn format_vram(vram_mb: u64) -> String {
    let gb = vram_mb as f64 / 1024.0;
    let rounded = gb.round();
    if rounded > 0.0 && (gb - rounded).abs() / rounded <= 0.06 {
        format!("{}", rounded as u32)
    } else {
        format!("{gb:.1}").replace('.', ",")
    }
}

pub(super) fn tier_meta(tier: u8) -> (&'static str, &'static str) {
    match tier {
        0 => (
            "Минимальный",
            "Порог New Engine: только самое необходимое, каждый кадр на счету.",
        ),
        1 => (
            "Лёгкий",
            "Низкие настройки ради стабильного FPS на входных видеокартах.",
        ),
        2 => (
            "Сбалансированный",
            "Оптимальный баланс картинки и кадров под твою видеокарту.",
        ),
        3 => (
            "Высокий",
            "Быстро и красиво: запаса VRAM хватает на детализацию.",
        ),
        _ => (
            "Максимальный",
            "Железо тянет New Engine с запасом — режем только лишнее.",
        ),
    }
}

pub(super) fn build_verdict(
    tier: u8,
    gpu_short: &str,
    vram_text: &str,
    target_fps: u32,
    below_min: bool,
    integrated: bool,
) -> Verdict {
    if tier == 0 {
        if below_min {
            return Verdict {
                level: "bad".into(),
                title: "Ниже минимума New Engine".into(),
                text: format!(
                    "Новый движок Rust требует Vulkan и дискретную видеокарту — {gpu_short} не дотягивает до минимума. Настройки выставлены на самые лёгкие, но стабильную игру даст только апгрейд GPU."
                ),
            };
        }
        if integrated {
            return Verdict {
                level: "bad".into(),
                title: "Встроенная графика — не для New Engine".into(),
                text: format!(
                    "{gpu_short} — встроенная видеокарта. Новый движок Rust целиком опирается на GPU, поэтому чудес не будет: настройки ужаты до предела, но 60 FPS не гарантированы. Если в ноутбуке есть дискретная видеокарта — переключи Rust на неё."
                ),
            };
        }
        return Verdict {
            level: "warn".into(),
            title: "На пределе возможностей".into(),
            text: format!(
                "{gpu_short} — это порог New Engine. Настройки выставлены на минимальные; стабильные 60 FPS не гарантированы, но всё, что можно было выжать из конфига, выжато."
            ),
        };
    }
    match tier {
        1 => Verdict {
            level: "warn".into(),
            title: "Лёгкий профиль применён".into(),
            text: format!(
                "{gpu_short} · {vram_text}. New Engine упирается в GPU, поэтому режем самое дорогое: тени, геометрию, эффекты и дальность. Цель — {target_fps} FPS."
            ),
        },
        2 => Verdict {
            level: "good".into(),
            title: "Сбалансированный профиль применён".into(),
            text: format!(
                "{gpu_short} · {vram_text}. Движок GPU-driven, так что главный удар пришёлся по теням, геометрии и эффектам, а запас VRAM — под контроль. Цель — {target_fps} FPS."
            ),
        },
        3 => Verdict {
            level: "good".into(),
            title: "Высокий профиль применён".into(),
            text: format!(
                "{gpu_short} · {vram_text}. Железо тянет New Engine уверенно: срезали только лишние эффекты вроде размытия, отражений и перегруза теней. Цель — {target_fps} FPS."
            ),
        },
        _ => Verdict {
            level: "good".into(),
            title: "Максимальный профиль применён".into(),
            text: format!(
                "{gpu_short} · {vram_text}. Оставили высокую детализацию и убрали только то, что вредит отклику и стабильности кадров. Цель — {target_fps} FPS."
            ),
        },
    }
}

pub(super) fn build_notes(input: &PlanInput, tier: u8, vram_saver: bool) -> Vec<Note> {
    let hw = input.hardware;
    let log = input.log;
    let mut notes: Vec<Note> = Vec::new();
    let gpu = hw
        .gpus
        .iter()
        .find(|g| g.chosen)
        .or_else(|| hw.gpus.first());
    let gpu_short = gpu
        .map(|g| short_gpu_name(&g.name))
        .unwrap_or_else(|| "Видеокарта".to_string());

    // 1. Превышение бюджета VRAM в прошлых сессиях.
    if log.vram_over_budget_messages > 0 {
        let used = log.last_over_budget_used_mb.unwrap_or(0);
        let total = log.last_over_budget_total_mb.unwrap_or(0);
        let detail = if total > 0 {
            format!(
                "В прошлых сессиях движок выходил за бюджет VRAM (например, {used} из {total} МиБ)."
            )
        } else {
            "В прошлых сессиях движок выходил за бюджет видеопамяти.".to_string()
        };
        notes.push(Note {
            kind: "warn".into(),
            title: "Движок упирался в VRAM".into(),
            text: format!(
                "{detail} Настройки снижают давление на память — на твоей видеокарте это главный источник просадок и фризов."
            ),
        });
    } else if vram_saver && gpu.map(|g| g.vram_mb > 0).unwrap_or(false) {
        notes.push(Note {
            kind: "tip".into(),
            title: "4 ГБ VRAM — узкое место New Engine".into(),
            text: "Настройки ужаты по памяти: дальность прорисовки, облака, вода и фильтрация снижены, чтобы не уходить в своп VRAM.".into(),
        });
    }

    // 1b. Высокое разрешение рендера при скромной VRAM.
    let vram_mb = gpu.map(|g| g.vram_mb).unwrap_or(0);
    if tier > 0
        && let Some((w, h)) = render_resolution(hw, log)
        && resolution_tier_cap((w, h), vram_mb).is_some()
    {
        let from_log = log.render_width.is_some() && log.render_height.is_some();
        notes.push(Note {
            kind: "tip".into(),
            title: "Высокое разрешение рендера".into(),
            text: format!(
                "Рендер идёт в {w}×{h}{} — при {} ГБ VRAM каждый кадр тяжелее, поэтому уровень профиля ограничен лёгким. Если снизить разрешение в настройках Rust, можно вернуться к более высокому профилю и нажать СТАРТ заново.",
                if from_log {
                    " (по логу Ferrite)"
                } else {
                    " (разрешение основного дисплея)"
                },
                format_vram(vram_mb)
            ),
        });
    }

    // 1c. Пользователь сам снизил лимит FPS.
    let auto_fps = auto_target_fps(tier, hw);
    if let Some(t) = input.fps_target
        && t > 0
        && t < auto_fps
    {
        notes.push(Note {
            kind: "ok".into(),
            title: "Лимит FPS снижен вручную".into(),
            text: format!(
                "Выбран лимит {t} FPS вместо автоматических {auto_fps}: кадры выше этого предела не рисуются — меньше нагрузка на GPU и нагрев. Вернуть «Авто» можно на стартовом экране."
            ),
        });
    }

    // 2. Какая видеокарта реально работает в Rust.
    if let Some(picked) = &log.picked_gpu {
        if picked.kind == "integrated" {
            notes.push(Note {
                kind: "warn".into(),
                title: "Rust запустился на встроенной графике".into(),
                text: format!(
                    "В логе движок выбрал {}, а не дискретную видеокарту. Проверь «Параметры графики» Windows для RustClient.exe или принудительно выбери дискретную GPU в панели NVIDIA/AMD."
                , picked.name),
            });
        } else {
            notes.push(Note {
                kind: "ok".into(),
                title: "Играет дискретная видеокарта".into(),
                text: format!(
                    "По логу Rust (Vulkan {}) движок выбрал {} — {}. Встройка в ноутбуке для игры не используется.",
                    picked.vulkan, picked.name, if picked.kind == "discrete" { "дискретная" } else { "основная" }
                ),
            });
        }
        if picked.status.to_ascii_lowercase().contains("below") {
            notes.push(Note {
                kind: "bad".into(),
                title: "Видеокарта ниже минимума движка".into(),
                text: format!("Лог Rust сообщает: «{}». Настройки выставлены на минимальные, но стабильность не гарантируется.", picked.status),
            });
        }
    }

    // 3. Свежесть драйвера.
    if let Some(g) = gpu
        && !g.driver_date_iso.is_empty()
        && let Some((y, m, d)) = parse_iso_date(&g.driver_date_iso)
    {
        let now_days = input.now_unix.div_euclid(86_400);
        let age = now_days - days_from_civil(y, m as i64, d as i64);
        if age > 540 {
            let months = age / 30;
            notes.push(Note {
                kind: "warn".into(),
                title: "Драйвер видеокарты старый".into(),
                text: format!(
                    "Драйвер {} от {} — это примерно {months} мес. назад. New Engine работает через Vulkan: свежий драйвер может дать заметный прирост FPS и убрать вылеты.",
                    if g.driver.is_empty() { "видеокарты" } else { &g.driver },
                    g.driver_date
                ),
            });
        }
    }

    // 4. Устаревшие параметры запуска Steam.
    if !input.stale_options.is_empty() {
        notes.push(Note {
            kind: "tip".into(),
            title: "Устаревшие параметры запуска".into(),
            text: format!(
                "New Engine не понимает {} — движок пишет в логе «Command not found» и просто игнорирует {}. {} можно убрать в Steam → Свойства Rust → Параметры запуска.{}",
                input.stale_options.join(", "),
                if input.stale_options.len() > 1 { "их" } else { "его" },
                if input.stale_options.len() > 1 { "Их" } else { "Его" },
                if input.launch_options.trim().is_empty() { String::new() } else { format!(" Сейчас там: {}.", input.launch_options.trim()) }
            ),
        });
    }

    // 5. Логов ещё нет.
    if !log.found {
        notes.push(Note {
            kind: "tip".into(),
            title: "Логов New Engine пока нет".into(),
            text: format!(
                "Железо определено по системе ({}). После первого запуска Rust Oxidizer увидит реальный Vulkan-выбор движка и давление на VRAM, и сможет учесть это при следующем СТАРТЕ.",
                gpu_short
            ),
        });
    } else if log.gpu_work_spikes > 0 {
        notes.push(Note {
            kind: "tip".into(),
            title: "В логе есть всплески GPU-времени".into(),
            text: format!(
                "Движок {} {} отмечал кадры с аномально долгой GPU-работой (часто это alt-tab или компиляция шейдеров). Если фризы повторяются в бою — начни с повторного СТАРТ после обновления драйвера.",
                log.gpu_work_spikes,
                plural_ru(log.gpu_work_spikes, "раз", "раза", "раз")
            ),
        });
    }

    // 6. Ноутбук: дискретная карта выбрана, но система гибридная.
    if hw.is_laptop
        && hw.gpus.len() > 1
        && tier > 0
        && let Some(picked) = &log.picked_gpu
        && picked.kind == "discrete"
    {
        notes.push(Note {
            kind: "tip".into(),
            title: "Гибридная графика ноутбука".into(),
            text: "Rust уже запускается с дискретной видеокарты — это правильный выбор. Для стабильного FPS держи ноутбук подключённым к сети и включи режим производительности.".into(),
        });
    }

    notes
}

fn plural_ru(n: u32, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    let n100 = n % 100;
    let n10 = n % 10;
    if (11..=19).contains(&n100) {
        many
    } else if n10 == 1 {
        one
    } else if (2..=4).contains(&n10) {
        few
    } else {
        many
    }
}

fn parse_iso_date(s: &str) -> Option<(i64, u32, u32)> {
    let mut parts = s.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    Some((y, m, d))
}
