//! Автоматический подбор настроек client.cfg под железо.
//!
//! Правила:
//!  * никаких «пресетов на выбор» — итоговые значения считаются из профиля железа;
//!  * оптимизация никогда не повышает нагрузку: если у игрока уже стоит значение
//!    «дешевле» целевого, оно сохраняется;
//!  * трогаем только параметры, которые реально есть в конфиге New Engine
//!    (client.cfg / default_graphics.cfg / safemode_client.cfg).

use serde::{Deserialize, Serialize};

use crate::config::ClientConfig;
use crate::sysinfo::{Hardware, LogInsights, days_from_civil, is_integrated_gpu_name};

// ---------------------------------------------------------------------------
// Публичные структуры (сериализуются в UI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TierInfo {
    pub index: u8,
    pub name: String,
    pub tagline: String,
    pub target_fps: u32,
    pub vram_saver: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    /// "good" | "warn" | "bad"
    pub level: String,
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub key: String,
    pub label: String,
    pub from: String,
    pub to: String,
    /// "fps" | "vram" | "latency"
    pub tag: String,
    pub reason: String,
    /// Сырое значение для записи в client.cfg (в UI не передаётся).
    #[serde(skip)]
    pub raw_to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    /// "warn" | "ok" | "tip" | "bad"
    pub kind: String,
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TuningPlan {
    pub tier: TierInfo,
    pub verdict: Verdict,
    pub changes: Vec<Change>,
    pub notes: Vec<Note>,
    pub analyzed: usize,
    pub kept: usize,
}

pub struct PlanInput<'a> {
    pub hardware: &'a Hardware,
    pub log: &'a LogInsights,
    pub config: &'a ClientConfig,
    pub launch_options: &'a str,
    pub stale_options: &'a [String],
    pub now_unix: i64,
}

// ---------------------------------------------------------------------------
// Определение уровня железа
// ---------------------------------------------------------------------------

fn normalize_name(name: &str) -> String {
    let cleaned: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if "()".contains(c) { ' ' } else { c })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn first_number(token: &str) -> Option<u32> {
    let digits: String = token.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { None } else { digits.parse().ok() }
}

fn number_after(n: &str, keyword: &str) -> Option<u32> {
    let mut tokens = n.split_whitespace();
    while let Some(tok) = tokens.next() {
        if tok == keyword {
            if let Some(next) = tokens.next() {
                if let Some(num) = first_number(next) {
                    return Some(num);
                }
            }
        }
    }
    None
}

fn nvidia_tier(num: u32, ti: bool) -> i32 {
    match num {
        5000..=5999 => {
            if num >= 5070 {
                4
            } else {
                3
            }
        }
        4000..=4999 => {
            if num >= 4070 {
                4
            } else if num >= 4060 {
                3
            } else {
                2 // RTX 4050 (ноутбучная)
            }
        }
        3000..=3999 => {
            if num >= 3090 {
                4
            } else if num >= 3080 {
                4
            } else if num >= 3060 {
                3
            } else {
                2 // RTX 3050 / 3050 Ti
            }
        }
        2000..=2999 => {
            if num >= 2070 {
                3
            } else if num >= 2060 {
                2
            } else {
                1 // RTX 2050
            }
        }
        1600..=1699 => {
            if num >= 1660 {
                2
            } else {
                1
            }
        }
        1000..=1099 => {
            if num >= 1080 {
                if ti { 3 } else { 2 }
            } else if num >= 1070 {
                2
            } else if num >= 1050 {
                1
            } else {
                0
            }
        }
        600..=999 => {
            if num >= 980 {
                2
            } else if num >= 960 {
                1
            } else {
                0
            }
        }
        _ => 1,
    }
}

fn amd_tier(num: u32) -> i32 {
    match num {
        9000..=9999 => {
            if num >= 9070 {
                4
            } else if num >= 9060 {
                3
            } else {
                2
            }
        }
        7000..=7999 => {
            if num >= 7800 {
                4
            } else if num >= 7600 {
                3
            } else {
                2
            }
        }
        6000..=6999 => {
            if num >= 6900 {
                4
            } else if num >= 6700 {
                3
            } else if num >= 6600 {
                2
            } else {
                1
            }
        }
        5000..=5999 => {
            if num >= 5600 {
                2
            } else if num >= 5500 {
                1
            } else {
                0
            }
        }
        400..=599 => 1,
        _ => 1,
    }
}

/// Оценка уровня дискретной видеокарты по названию: 0 (порог) … 4 (топ).
pub fn gpu_name_score(name: &str) -> i32 {
    let n = normalize_name(name);
    if n.is_empty() || n.contains("microsoft basic") || n.contains("не определена") {
        return 0;
    }
    if is_integrated_gpu_name(name) {
        return 0;
    }
    if n.contains("intel") || n.contains("arc") {
        if n.contains("b580") || n.contains("b570") || n.contains("b770") {
            return 3;
        }
        if n.contains("a770") || n.contains("a750") {
            return 2;
        }
        return 1;
    }
    if n.contains("radeon") || n.contains("amd") {
        if let Some(num) = number_after(&n, "rx") {
            return amd_tier(num);
        }
        if n.contains("vega 56") || n.contains("vega 64") || n.contains(" vii") {
            return 2;
        }
        return 1;
    }
    if n.contains("geforce") || n.contains("nvidia") || n.contains("rtx") || n.contains("gtx") || n.contains("quadro") {
        if let Some(tok) = n
            .split_whitespace()
            .find(|t| t.starts_with("mx") && t.len() > 2 && t.as_bytes()[2].is_ascii_digit())
        {
            // "mx550" → 550, "mx350" → 350.
            let num = tok[2..].parse::<u32>().unwrap_or(0);
            return if num >= 450 { 1 } else { 0 };
        }
        let ti = n.contains(" ti") || n.contains(" super");
        if let Some(num) = number_after(&n, "rtx").or_else(|| number_after(&n, "gtx")) {
            return nvidia_tier(num, ti);
        }
        if let Some(num) = number_after(&n, "gt") {
            if num >= 1000 {
                return nvidia_tier(num, ti);
            }
            return 0;
        }
        return 1;
    }
    // Неизвестная дискретная видеокарта.
    2
}

/// Итоговый уровень 0…4 с поправками на VRAM, ОЗУ, CPU и данные из лога Rust.
pub fn compute_tier(hw: &Hardware, log: &LogInsights) -> (u8, bool) {
    let gpu = hw
        .gpus
        .iter()
        .find(|g| g.chosen)
        .or_else(|| hw.gpus.first());
    let mut tier = gpu.map(|g| gpu_name_score(&g.name)).unwrap_or(0);

    if let Some(g) = gpu {
        let vram = g.vram_mb;
        if vram > 0 {
            if vram < 2560 {
                tier = 0;
            } else if vram <= 6500 {
                tier = tier.min(2);
            } else if vram <= 11500 {
                tier = tier.min(3);
            }
        }
        if g.kind == "integrated" || g.kind == "unknown" {
            tier = 0;
        }
    }
    if let Some(picked) = &log.picked_gpu {
        if picked.kind == "integrated" {
            tier = 0;
        }
        if picked.status.to_ascii_lowercase().contains("below") {
            tier = 0;
        }
    }
    // Оперативная память: New Engine любит 16 ГБ.
    // Пороги с запасом: система с 8 ГБ обычно показывает ~7,6–8,1 тыс. МБ
    // (часть памяти забирает встроенная графика), с 16 ГБ — ~15,9–16,3 тыс. МБ.
    if hw.ram_mb > 0 {
        if hw.ram_mb < 9000 {
            tier = tier.min(1);
        } else if hw.ram_mb < 15000 {
            tier = tier.min(2);
        }
    }
    // Совсем слабый CPU.
    if hw.cpu_threads > 0 {
        if hw.cpu_threads <= 2 {
            tier = tier.min(1);
        } else if hw.cpu_threads <= 4 {
            tier = tier.min(2);
        }
    }
    tier = tier.clamp(0, 4);
    let vram_mb = gpu.map(|g| g.vram_mb).unwrap_or(0);
    let vram_saver = (vram_mb > 0 && vram_mb <= 4600) || log.vram_over_budget_messages > 0;
    (tier as u8, vram_saver)
}

pub fn display_refresh(hw: &Hardware) -> Option<u32> {
    let d = hw
        .displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| hw.displays.first())?;
    if d.refresh > 0 { Some(d.refresh) } else { None }
}

fn target_fps_for(tier: u8, hw: &Hardware) -> u32 {
    let caps = [60u32, 75, 100, 120, 144];
    let cap = caps[(tier as usize).min(caps.len() - 1)];
    match display_refresh(hw) {
        Some(hz) => hz.min(cap).max(30),
        None => cap,
    }
}

// ---------------------------------------------------------------------------
// Таблица настроек
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Стоимость растёт с значением: итог = min(текущее, цель).
    Min,
    /// Как Min, но отрицательное значение (-1) = «без лимита» (максимальная нагрузка).
    MinGibs,
    /// Стоимость падает с ростом значения (LOD bias): итог = max(текущее, цель).
    LodBias,
    /// Выключатель: цель всегда False.
    SwitchFalse,
    /// Выключатель с целью из таблицы; никогда не включаем то, что уже выключено.
    SwitchBool,
    /// vsync: всегда 0 (минимальная задержка ввода).
    ForceZero,
    /// Лимитер в меню/фоне: всегда True.
    LimiterOn,
    /// Лимит кадров, 0 = без лимита: ставим цель, если сейчас 0 или больше цели.
    PositiveCap,
    /// Лимит FPS: цель = target_fps (мин. герцовка экрана и потолок уровня).
    FpsLimit,
}

struct Def {
    key: &'static str,
    label: &'static str,
    tag: &'static str,
    kind: Kind,
    vals: [&'static str; 5],
    reason: &'static str,
}

const DEFS: &[Def] = &[
    // --- Видеопамять ---
    Def {
        key: "graphics.drawdistance",
        label: "Дальность прорисовки",
        tag: "vram",
        kind: Kind::Min,
        vals: ["600", "800", "1000", "1250", "1500"],
        reason: "Дальность видимости съедает больше всего VRAM и GPU-времени в New Engine.",
    },
    Def {
        key: "graphics.af",
        label: "Анизотропная фильтрация",
        tag: "vram",
        kind: Kind::Min,
        vals: ["1", "2", "4", "8", "8"],
        reason: "AF почти не влияет на FPS, но на 4 ГБ VRAM лучше не тратить пропускную способность впустую.",
    },
    // --- Производительность ---
    Def {
        key: "mesh.quality",
        label: "Детализация моделей",
        tag: "fps",
        kind: Kind::Min,
        vals: ["30", "45", "60", "75", "90"],
        reason: "Плотность сеток (meshlets): меньше треугольников — выше FPS.",
    },
    Def {
        key: "tree.quality",
        label: "Качество деревьев",
        tag: "fps",
        kind: Kind::Min,
        vals: ["20", "35", "50", "65", "80"],
        reason: "Лес — главная нагрузка на геометрию и перекрытия кадра.",
    },
    Def {
        key: "tree.meshes",
        label: "Дальность сеток деревьев",
        tag: "fps",
        kind: Kind::Min,
        vals: ["15", "25", "40", "50", "60"],
        reason: "Деревья вблизи рисуются полной сеткой, вдали — упрощённо.",
    },
    Def {
        key: "terrain.quality",
        label: "Качество рельефа",
        tag: "fps",
        kind: Kind::Min,
        vals: ["15", "30", "45", "60", "75"],
        reason: "Детализация ландшафта и геометрии земли.",
    },
    Def {
        key: "decor.quality",
        label: "Качество декора",
        tag: "fps",
        kind: Kind::Min,
        vals: ["10", "20", "35", "55", "75"],
        reason: "Кусты, камни и мелкие объекты.",
    },
    Def {
        key: "grass.quality",
        label: "Качество травы",
        tag: "fps",
        kind: Kind::Min,
        vals: ["10", "25", "40", "60", "80"],
        reason: "Трава создаёт много перекрытий и нагружает шейдеры.",
    },
    Def {
        key: "grass.displacement",
        label: "Колыхание травы",
        tag: "fps",
        kind: Kind::SwitchBool,
        vals: ["False", "False", "True", "True", "True"],
        reason: "Анимация травы в вершинном шейдере; на слабых GPU отключается.",
    },
    Def {
        key: "particle.quality",
        label: "Качество частиц",
        tag: "fps",
        kind: Kind::Min,
        vals: ["10", "20", "35", "50", "70"],
        reason: "Взрывы, огонь и дым.",
    },
    Def {
        key: "graphics.lodbias",
        label: "Порог LOD",
        tag: "fps",
        kind: Kind::LodBias,
        vals: ["1.6", "1.3", "1.1", "0.85", "0.7"],
        reason: "Чем выше порог, тем раньше движок берёт упрощённые модели.",
    },
    Def {
        key: "graphics.volumetric_clouds",
        label: "Объёмные облака",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0", "0", "1", "1", "2"],
        reason: "Дорогой эффект неба; на слабых GPU отключается.",
    },
    Def {
        key: "graphicssettings.shadowqualitypreset",
        label: "Качество теней",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0", "0", "0", "1", "1"],
        reason: "Тени — одна из самых дорогих частей кадра.",
    },
    Def {
        key: "graphics.shadowlights",
        label: "Динамические тени",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0", "0", "0", "1", "1"],
        reason: "Тени от фонарей, костров и фонариков.",
    },
    Def {
        key: "graphics.giquality",
        label: "Глобальное освещение",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0", "0", "0", "1", "1"],
        reason: "Global Illumination заметно нагружает GPU.",
    },
    Def {
        key: "effects.ao",
        label: "Ambient Occlusion",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Затенение в щелях и под объектами — лишний проход по пикселям.",
    },
    Def {
        key: "effects.shafts",
        label: "Лучи солнца",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Screen-space god rays.",
    },
    Def {
        key: "graphics.contactshadows",
        label: "Контактные тени",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Ещё один проход затенения.",
    },
    Def {
        key: "graphics.impostorshadows",
        label: "Тени импосторов",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Тени дальних упрощённых деревьев.",
    },
    Def {
        key: "graphicssettings.softparticles",
        label: "Мягкие частицы",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Сглаживание краёв частиц.",
    },
    Def {
        key: "reflection.planarreflections",
        label: "Плоские отражения",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Отражения в лужах и на воде — дополнительный проход рендера.",
    },
    Def {
        key: "water.reflections",
        label: "Отражения на воде",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0"; 5],
        reason: "Отражения воды не стоят потерянных кадров.",
    },
    Def {
        key: "water.quality",
        label: "Качество воды",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0", "0", "1", "1", "1"],
        reason: "Волны и шейдеры воды; при нехватке VRAM отключается.",
    },
    Def {
        key: "effects.maxgibs",
        label: "Лимит обломков",
        tag: "fps",
        kind: Kind::MinGibs,
        vals: ["32", "64", "128", "256", "512"],
        reason: "Бесконечные (-1) обломки нагружают физику и CPU.",
    },
    Def {
        key: "graphics.dof",
        label: "Глубина резкости",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Постобработка размытия фона.",
    },
    Def {
        key: "effects.bloom",
        label: "Bloom",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Свечение ярких источников.",
    },
    Def {
        key: "effects.lensdirt",
        label: "Блики объектива",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Эффект грязной линзы поверх света.",
    },
    Def {
        key: "effects.motionblur",
        label: "Размытие в движении",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Ест кадры и мешает целиться.",
    },
    Def {
        key: "effects.vignet",
        label: "Виньетка",
        tag: "fps",
        kind: Kind::SwitchFalse,
        vals: ["False"; 5],
        reason: "Затемнение краёв экрана.",
    },
    Def {
        key: "effects.antialiasing",
        label: "Сглаживание (AA)",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0"; 5],
        reason: "Классическое сглаживание дорогое; апскейлинг движка настраивается отдельно.",
    },
    Def {
        key: "graphics.parallax",
        label: "Параллакс-текстуры",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0"; 5],
        reason: "Параллакс почти не виден в бою, но стоит кадров.",
    },
    Def {
        key: "graphicssettings.pixellightcount",
        label: "Доп. источники света",
        tag: "fps",
        kind: Kind::Min,
        vals: ["0", "0", "0", "3", "3"],
        reason: "Дополнительные пиксельные источники света.",
    },
    Def {
        key: "graphicssettings.particleraycastbudget",
        label: "Бюджет лучей частиц",
        tag: "fps",
        kind: Kind::Min,
        vals: ["4", "4", "4", "64", "256"],
        reason: "Точность столкновений частиц с миром; на слабых системах снижается.",
    },
    // --- Отклик и нагрев ---
    Def {
        key: "graphics.vsync",
        label: "Вертикальная синхронизация",
        tag: "latency",
        kind: Kind::ForceZero,
        vals: ["0"; 5],
        reason: "Выключена ради минимальной задержки ввода; от перегрева спасает лимит FPS.",
    },
    Def {
        key: "fps.limit",
        label: "Лимит FPS",
        tag: "latency",
        kind: Kind::FpsLimit,
        vals: ["0"; 5],
        reason: "Ограничение по герцовке экрана: кадры не рисуются «в пустоту».",
    },
    Def {
        key: "fps.limitinbackground",
        label: "Лимит FPS в фоне",
        tag: "latency",
        kind: Kind::LimiterOn,
        vals: ["True"; 5],
        reason: "Свёрнутая игра не греет ноутбук.",
    },
    Def {
        key: "fps.backgroundlimit",
        label: "FPS в фоне",
        tag: "latency",
        kind: Kind::PositiveCap,
        vals: ["20"; 5],
        reason: "Пока Rust свёрнут, хватит 20 кадров.",
    },
    Def {
        key: "fps.limitinmenu",
        label: "Лимит FPS в меню",
        tag: "latency",
        kind: Kind::LimiterOn,
        vals: ["True"; 5],
        reason: "Меню не крутит GPU на полную.",
    },
    Def {
        key: "fps.menulimit",
        label: "FPS в меню",
        tag: "latency",
        kind: Kind::PositiveCap,
        vals: ["60"; 5],
        reason: "В меню 60 кадров достаточно.",
    },
];

// ---------------------------------------------------------------------------
// Вспомогательные функции разбора значений
// ---------------------------------------------------------------------------

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_num(v: &str) -> Option<f64> {
    v.trim().parse::<f64>().ok()
}

fn fmt_bool(b: bool) -> &'static str {
    if b { "вкл" } else { "выкл" }
}

fn fmt_num(v: f64) -> String {
    if (v.fract()).abs() < 1e-9 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

const MISSING: &str = "не задано";

struct Eval {
    raw: String,
    old_display: String,
    new_display: String,
    changed: bool,
}

fn display_bool_value(b: bool) -> String {
    fmt_bool(b).to_string()
}

/// Считает итоговое значение одного параметра.
fn evaluate(kind: Kind, target_raw: &str, cur: Option<&str>) -> Eval {
    match kind {
        Kind::Min => {
            let target_num = parse_num(target_raw).unwrap_or(0.0);
            match cur {
                None => Eval {
                    raw: target_raw.to_string(),
                    old_display: MISSING.to_string(),
                    new_display: fmt_num(target_num),
                    changed: true,
                },
                Some(c) => match parse_num(c) {
                    Some(cn) if cn <= target_num => Eval {
                        raw: c.to_string(),
                        old_display: fmt_num(cn),
                        new_display: fmt_num(cn),
                        changed: false,
                    },
                    Some(cn) => Eval {
                        raw: target_raw.to_string(),
                        old_display: fmt_num(cn),
                        new_display: fmt_num(target_num),
                        changed: true,
                    },
                    None => Eval {
                        raw: target_raw.to_string(),
                        old_display: c.to_string(),
                        new_display: fmt_num(target_num),
                        changed: true,
                    },
                },
            }
        }
        Kind::MinGibs => {
            let target_num = parse_num(target_raw).unwrap_or(0.0);
            match cur {
                None => Eval {
                    raw: target_raw.to_string(),
                    old_display: MISSING.to_string(),
                    new_display: fmt_num(target_num),
                    changed: true,
                },
                Some(c) => match parse_num(c) {
                    Some(cn) if cn < 0.0 => Eval {
                        raw: target_raw.to_string(),
                        old_display: "без лимита".to_string(),
                        new_display: fmt_num(target_num),
                        changed: true,
                    },
                    Some(cn) if cn <= target_num => Eval {
                        raw: c.to_string(),
                        old_display: fmt_num(cn),
                        new_display: fmt_num(cn),
                        changed: false,
                    },
                    Some(cn) => Eval {
                        raw: target_raw.to_string(),
                        old_display: fmt_num(cn),
                        new_display: fmt_num(target_num),
                        changed: true,
                    },
                    None => Eval {
                        raw: target_raw.to_string(),
                        old_display: c.to_string(),
                        new_display: fmt_num(target_num),
                        changed: true,
                    },
                },
            }
        }
        Kind::LodBias => {
            let target_num = parse_num(target_raw).unwrap_or(0.0);
            match cur {
                None => Eval {
                    raw: target_raw.to_string(),
                    old_display: MISSING.to_string(),
                    new_display: fmt_num(target_num),
                    changed: true,
                },
                Some(c) => match parse_num(c) {
                    Some(cn) if cn >= target_num => Eval {
                        raw: c.to_string(),
                        old_display: fmt_num(cn),
                        new_display: fmt_num(cn),
                        changed: false,
                    },
                    Some(cn) => Eval {
                        raw: target_raw.to_string(),
                        old_display: fmt_num(cn),
                        new_display: fmt_num(target_num),
                        changed: true,
                    },
                    None => Eval {
                        raw: target_raw.to_string(),
                        old_display: c.to_string(),
                        new_display: fmt_num(target_num),
                        changed: true,
                    },
                },
            }
        }
        Kind::SwitchFalse => {
            let cur_b = cur.and_then(parse_bool);
            let changed = cur_b != Some(false);
            Eval {
                raw: "False".to_string(),
                old_display: cur_b.map(display_bool_value).unwrap_or_else(|| MISSING.to_string()),
                new_display: fmt_bool(false).to_string(),
                changed,
            }
        }
        Kind::SwitchBool => {
            let want = parse_bool(target_raw).unwrap_or(false);
            let cur_b = cur.and_then(parse_bool);
            // Никогда не включаем то, что уже выключено; отсутствующий ключ получает цель.
            let final_b = want && cur_b.unwrap_or(want);
            let changed = cur_b != Some(final_b);
            Eval {
                raw: if final_b { "True".into() } else { "False".into() },
                old_display: cur_b.map(display_bool_value).unwrap_or_else(|| MISSING.to_string()),
                new_display: fmt_bool(final_b).to_string(),
                changed,
            }
        }
        Kind::ForceZero | Kind::LimiterOn => {
            let want = kind == Kind::LimiterOn;
            let cur_b = cur.and_then(parse_bool);
            let changed = cur_b != Some(want);
            Eval {
                raw: if want { "True".into() } else { "0".into() },
                old_display: cur_b.map(display_bool_value).unwrap_or_else(|| MISSING.to_string()),
                new_display: fmt_bool(want).to_string(),
                changed,
            }
        }
        Kind::PositiveCap | Kind::FpsLimit => {
            let target_num = parse_num(target_raw).unwrap_or(0.0);
            match cur.and_then(parse_num) {
                Some(cn) if cn > 0.0 && cn <= target_num => Eval {
                    raw: cur.unwrap_or("").to_string(),
                    old_display: fmt_num(cn),
                    new_display: fmt_num(cn),
                    changed: false,
                },
                Some(cn) => Eval {
                    raw: target_raw.to_string(),
                    old_display: if cn <= 0.0 { "без лимита".to_string() } else { fmt_num(cn) },
                    new_display: fmt_num(target_num),
                    changed: true,
                },
                None => Eval {
                    raw: target_raw.to_string(),
                    old_display: cur.map(|c| c.to_string()).unwrap_or_else(|| MISSING.to_string()),
                    new_display: fmt_num(target_num),
                    changed: true,
                },
            }
        }
    }
}

fn target_for(def: &Def, tier: u8, vram_saver: bool, target_fps: u32) -> String {
    if def.kind == Kind::FpsLimit {
        return target_fps.to_string();
    }
    let mut idx = tier.min(4) as usize;
    // При дефиците VRAM облака и вода ужимаются до уровня «лёгкого» профиля.
    if vram_saver && matches!(def.key, "graphics.volumetric_clouds" | "water.quality") {
        idx = idx.min(1);
    }
    def.vals[idx].to_string()
}

// ---------------------------------------------------------------------------
// Названия и вердикты
// ---------------------------------------------------------------------------

pub fn short_gpu_name(name: &str) -> String {
    let mut s = name.to_string();
    for pat in [
        "NVIDIA ", "AMD ", "Intel(R) ", "Intel ", "(R)", "(TM)", "(tm)", "GeForce ", "Radeon ", "Corporation ",
    ] {
        s = s.replace(pat, " ");
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_vram(vram_mb: u64) -> String {
    let gb = vram_mb as f64 / 1024.0;
    let rounded = gb.round();
    if rounded > 0.0 && (gb - rounded).abs() / rounded <= 0.06 {
        format!("{}", rounded as u32)
    } else {
        format!("{gb:.1}").replace('.', ",")
    }
}

fn tier_meta(tier: u8) -> (&'static str, &'static str) {
    match tier {
        0 => ("Минимальный", "Порог New Engine: только самое необходимое, каждый кадр на счету."),
        1 => ("Лёгкий", "Низкие настройки ради стабильного FPS на входных видеокартах."),
        2 => ("Сбалансированный", "Оптимальный баланс картинки и кадров под твою видеокарту."),
        3 => ("Высокий", "Быстро и красиво: запаса VRAM хватает на детализацию."),
        _ => ("Максимальный", "Железо тянет New Engine с запасом — режем только лишнее."),
    }
}

fn build_verdict(tier: u8, gpu_short: &str, vram_text: &str, target_fps: u32, below_min: bool, integrated: bool) -> Verdict {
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

fn build_notes(input: &PlanInput, tier: u8, vram_saver: bool) -> Vec<Note> {
    let hw = input.hardware;
    let log = input.log;
    let mut notes: Vec<Note> = Vec::new();
    let gpu = hw.gpus.iter().find(|g| g.chosen).or_else(|| hw.gpus.first());
    let gpu_short = gpu.map(|g| short_gpu_name(&g.name)).unwrap_or_else(|| "Видеокарта".to_string());

    // 1. Превышение бюджета VRAM в прошлых сессиях.
    if log.vram_over_budget_messages > 0 {
        let used = log.last_over_budget_used_mb.unwrap_or(0);
        let total = log.last_over_budget_total_mb.unwrap_or(0);
        let detail = if total > 0 {
            format!("В прошлых сессиях движок выходил за бюджет VRAM (например, {used} из {total} МиБ).")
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
    if let Some(g) = gpu {
        if !g.driver_date_iso.is_empty() {
            if let Some((y, m, d)) = parse_iso_date(&g.driver_date_iso) {
                let now_days = input.now_unix.div_euclid(86_400);
                let age = now_days - days_from_civil(y as i64, m as i64, d as i64);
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
    if hw.is_laptop && hw.gpus.len() > 1 && tier > 0 {
        if let Some(picked) = &log.picked_gpu {
            if picked.kind == "discrete" {
                notes.push(Note {
                    kind: "tip".into(),
                    title: "Гибридная графика ноутбука".into(),
                    text: "Rust уже запускается с дискретной видеокарты — это правильный выбор. Для стабильного FPS держи ноутбук подключённым к сети и включи режим производительности.".into(),
                });
            }
        }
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

// ---------------------------------------------------------------------------
// Главная функция
// ---------------------------------------------------------------------------

pub fn plan(input: &PlanInput) -> TuningPlan {
    let hw = input.hardware;
    let log = input.log;
    let cfg = input.config;
    let (tier, vram_saver) = compute_tier(hw, log);
    let target_fps = target_fps_for(tier, hw);
    let (tier_name, tier_tagline) = tier_meta(tier);
    let gpu = hw.gpus.iter().find(|g| g.chosen).or_else(|| hw.gpus.first());
    let gpu_short = gpu.map(|g| short_gpu_name(&g.name)).unwrap_or_else(|| "Видеокарта".to_string());
    let vram_text = match gpu.map(|g| g.vram_mb).unwrap_or(0) {
        0 => "объём VRAM неизвестен".to_string(),
        v => format!("{} ГБ VRAM", format_vram(v)),
    };
    let below_min = log
        .picked_gpu
        .as_ref()
        .map(|p| p.status.to_ascii_lowercase().contains("below"))
        .unwrap_or(false);
    let integrated = gpu.map(|g| g.kind == "integrated").unwrap_or(true)
        || log.picked_gpu.as_ref().map(|p| p.kind == "integrated").unwrap_or(false);

    let mut changes: Vec<Change> = Vec::new();
    let mut kept = 0usize;
    for def in DEFS {
        let target = target_for(def, tier, vram_saver, target_fps);
        let cur = cfg.get(def.key);
        let eval = evaluate(def.kind, &target, cur);
        if eval.changed {
            changes.push(Change {
                key: def.key.to_string(),
                label: def.label.to_string(),
                from: eval.old_display,
                to: eval.new_display,
                tag: def.tag.to_string(),
                reason: def.reason.to_string(),
                raw_to: eval.raw,
            });
        } else {
            kept += 1;
        }
    }

    let verdict = build_verdict(tier, &gpu_short, &vram_text, target_fps, below_min, integrated);
    let notes = build_notes(input, tier, vram_saver);

    TuningPlan {
        tier: TierInfo {
            index: tier,
            name: tier_name.to_string(),
            tagline: tier_tagline.to_string(),
            target_fps,
            vram_saver,
        },
        verdict,
        changes,
        notes,
        analyzed: DEFS.len(),
        kept,
    }
}

/// Применяет план к конфигу (мутирует копию) и возвращает её.
pub fn apply_plan(cfg: &ClientConfig, changes: &[Change]) -> ClientConfig {
    let mut out = cfg.clone();
    for ch in changes {
        out.set(&ch.key, &ch.raw_to);
    }
    out
}

/// Заведомо поздняя дата для тестов (2027-01-01).
#[cfg(test)]
fn test_now() -> i64 {
    days_from_civil(2027, 1, 1) * 86_400
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sysinfo::{GpuInfo, LogGpu};

    fn hw_with(gpu_name: &str, vram_mb: u64, ram_mb: u64, refresh: u32) -> Hardware {
        let integrated = is_integrated_gpu_name(gpu_name);
        Hardware {
            cpu_name: "Test CPU".into(),
            cpu_threads: 16,
            ram_mb,
            ram_avail_mb: ram_mb,
            gpus: vec![GpuInfo {
                name: gpu_name.into(),
                vram_mb,
                vendor: "Test".into(),
                kind: if integrated { "integrated".into() } else { "discrete".into() },
                chosen: true,
                ..GpuInfo::default()
            }],
            displays: vec![crate::sysinfo::DisplayInfo {
                name: "Test Display".into(),
                width: 1920,
                height: 1080,
                refresh,
                primary: true,
            }],
            is_laptop: false,
            model: String::new(),
            os: "Windows".into(),
        }
    }

    fn empty_cfg() -> ClientConfig {
        ClientConfig::parse("")
    }

    #[test]
    fn gpu_scoring_matches_expected_tiers() {
        assert_eq!(gpu_name_score("NVIDIA GeForce RTX 4090"), 4);
        assert_eq!(gpu_name_score("NVIDIA GeForce RTX 4070"), 4);
        assert_eq!(gpu_name_score("NVIDIA GeForce RTX 4060"), 3);
        assert_eq!(gpu_name_score("NVIDIA GeForce RTX 3050 Laptop GPU"), 2);
        assert_eq!(gpu_name_score("NVIDIA GeForce GTX 1650"), 1);
        assert_eq!(gpu_name_score("NVIDIA GeForce GT 1030"), 0);
        assert_eq!(gpu_name_score("NVIDIA GeForce MX350"), 0);
        assert_eq!(gpu_name_score("NVIDIA GeForce MX550"), 1);
        assert_eq!(gpu_name_score("Intel(R) Iris(R) Xe Graphics"), 0);
        assert_eq!(gpu_name_score("AMD Radeon(TM) Graphics"), 0);
        assert_eq!(gpu_name_score("AMD Radeon RX 7600 XT"), 3);
        assert_eq!(gpu_name_score("AMD Radeon RX 6600"), 2);
        assert_eq!(gpu_name_score("AMD Radeon RX 580"), 1);
        assert_eq!(gpu_name_score("Intel(R) Arc(TM) A770 Graphics"), 2);
        assert_eq!(gpu_name_score("Intel(R) Arc(TM) Graphics"), 0);
    }

    #[test]
    fn vram_and_ram_cap_the_tier() {
        // RTX 3050 Laptop 4GB, 16GB RAM, 144 Гц → уровень 2, режим экономии VRAM.
        let hw = hw_with("NVIDIA GeForce RTX 3050 Laptop GPU", 3962, 16000, 144);
        let log = LogInsights::default();
        let (tier, saver) = compute_tier(&hw, &log);
        assert_eq!(tier, 2);
        assert!(saver);

        // RTX 4070 Laptop 8GB → уровень 3.
        let hw = hw_with("NVIDIA GeForce RTX 4070 Laptop GPU", 8188, 16000, 165);
        assert_eq!(compute_tier(&hw, &log).0, 3);

        // RTX 3060 Laptop 6GB → ограничение по VRAM до 2.
        let hw = hw_with("NVIDIA GeForce RTX 3060 Laptop GPU", 6144, 16000, 144);
        assert_eq!(compute_tier(&hw, &log).0, 2);

        // 8 ГБ ОЗУ режут уровень до 1.
        let hw = hw_with("NVIDIA GeForce RTX 4070", 12288, 8000, 144);
        assert_eq!(compute_tier(&hw, &log).0, 1);

        // Встроенная графика → 0.
        let hw = hw_with("Intel(R) Iris(R) Xe Graphics", 8001, 16000, 60);
        assert_eq!(compute_tier(&hw, &log).0, 0);
    }

    #[test]
    fn rtx3050_plan_lowers_heavy_settings_and_never_raises_load() {
        // Конфиг, похожий на реальный client.cfg пользователя (только значимые ключи).
        let cfg = ClientConfig::parse(
            "graphics.drawdistance \"1500\"\n\
             graphics.af \"8\"\n\
             mesh.quality \"90\"\n\
             tree.quality \"50\"\n\
             tree.meshes \"50\"\n\
             terrain.quality \"50\"\n\
             decor.quality \"0\"\n\
             grass.quality \"0\"\n\
             grass.displacement \"True\"\n\
             particle.quality \"0\"\n\
             graphics.lodbias \"1.01\"\n\
             graphics.volumetric_clouds \"1\"\n\
             graphicssettings.shadowqualitypreset \"0\"\n\
             graphics.shadowlights \"1\"\n\
             graphics.giquality \"1\"\n\
             effects.ao \"False\"\n\
             effects.maxgibs \"-1\"\n\
             water.quality \"0\"\n\
             water.reflections \"0\"\n\
             graphics.vsync \"1\"\n\
             fps.limit \"0\"\n\
             fps.limitinbackground \"True\"\n\
             fps.limitinmenu \"True\"\n\
             fps.backgroundlimit \"20\"\n\
             fps.menulimit \"60\"\n\
             graphicssettings.pixellightcount \"0\"\n\
             graphicssettings.particleraycastbudget \"4\"\n",
        );
        let hw = hw_with("NVIDIA GeForce RTX 3050 Laptop GPU", 3962, 16000, 144);
        let mut log = LogInsights::default();
        log.found = true;
        log.picked_gpu = Some(LogGpu {
            name: "NVIDIA GeForce RTX 3050 Laptop GPU".into(),
            kind: "discrete".into(),
            driver_info: "NVIDIA 621.14".into(),
            vulkan: "1.4.357".into(),
            vram_mb: 3962,
            status: "meets the minimum".into(),
            picked: true,
        });
        log.vram_over_budget_messages = 1;
        log.last_over_budget_used_mb = Some(3370);
        log.last_over_budget_total_mb = Some(3368);
        let input = PlanInput {
            hardware: &hw,
            log: &log,
            config: &cfg,
            launch_options: "+gc.buffer 2048 -high",
            stale_options: &["-high".to_string()],
            now_unix: test_now(),
        };
        let p = plan(&input);
        assert_eq!(p.tier.index, 2);
        assert_eq!(p.tier.target_fps, 100);
        assert!(p.tier.vram_saver);
        let map: std::collections::HashMap<&str, &Change> =
            p.changes.iter().map(|c| (c.key.as_str(), c)).collect();

        // Тяжёлые параметры снижены.
        assert_eq!(map["graphics.drawdistance"].to, "1000");
        assert_eq!(map["graphics.drawdistance"].raw_to, "1000");
        assert_eq!(map["graphics.af"].to, "4");
        assert_eq!(map["mesh.quality"].to, "60");
        assert_eq!(map["tree.meshes"].to, "40");
        assert_eq!(map["terrain.quality"].to, "45");
        assert_eq!(map["graphics.lodbias"].to, "1.1");
        assert_eq!(map["graphics.shadowlights"].to, "0");
        assert_eq!(map["graphics.giquality"].to, "0");
        assert_eq!(map["effects.maxgibs"].from, "без лимита");
        assert_eq!(map["effects.maxgibs"].to, "128");
        assert_eq!(map["graphics.vsync"].from, "вкл");
        assert_eq!(map["graphics.vsync"].to, "выкл");
        assert_eq!(map["fps.limit"].to, "100");
        // Облака и вода при дефиците VRAM ужимаются до лёгкого профиля: 1 → 0.
        assert_eq!(map["graphics.volumetric_clouds"].to, "0");

        // Ничего не повышаем: decor/grass/particles/water уже 0 — не тронуты.
        for k in ["decor.quality", "grass.quality", "particle.quality", "water.quality", "water.reflections", "graphics.shadowqualitypreset", "graphicssettings.pixellightcount"] {
            assert!(!map.contains_key(k), "{k} не должен меняться");
        }
        // tree.quality 50 == цели 50 — не меняется.
        assert!(!map.contains_key("tree.quality"));

        // Диагностика.
        assert!(p.notes.iter().any(|n| n.title.contains("VRAM")));
        assert!(p.notes.iter().any(|n| n.title.contains("Устаревшие параметры")));

        // Применение к конфигу даёт валидный конфиг с новыми значениями.
        let next = apply_plan(&cfg, &p.changes);
        assert_eq!(next.get("graphics.drawdistance"), Some("1000"));
        assert_eq!(next.get("graphics.vsync"), Some("0"));
        assert_eq!(next.get("fps.limit"), Some("100"));
        assert_eq!(next.get("effects.ao"), Some("False"));
        assert_eq!(next.get("effects.maxgibs"), Some("128"));
        // Повторный план на уже оптимизированном конфиге не находит изменений.
        let input2 = PlanInput { config: &next, ..input };
        let p2 = plan(&input2);
        assert!(p2.changes.is_empty(), "ожидалось 0 изменений, получено: {:?}", p2.changes.iter().map(|c| &c.key).collect::<Vec<_>>());
        assert_eq!(p2.kept, p2.analyzed);
    }

    #[test]
    fn already_low_settings_are_respected() {
        let cfg = ClientConfig::parse(
            "graphics.drawdistance \"500\"\ngrass.quality \"15\"\ngraphics.lodbias \"2.0\"\nfps.limit \"60\"\nfps.menulimit \"30\"\neffects.maxgibs \"10\"\n",
        );
        let hw = hw_with("NVIDIA GeForce RTX 4090", 24564, 32000, 240);
        let log = LogInsights::default();
        let input = PlanInput {
            hardware: &hw,
            log: &log,
            config: &cfg,
            launch_options: "",
            stale_options: &[],
            now_unix: test_now(),
        };
        let p = plan(&input);
        assert_eq!(p.tier.index, 4);
        assert_eq!(p.tier.target_fps, 144);
        let map: std::collections::HashMap<&str, &Change> = p.changes.iter().map(|c| (c.key.as_str(), c)).collect();
        assert!(!map.contains_key("graphics.drawdistance"));
        assert!(!map.contains_key("grass.quality"));
        assert!(!map.contains_key("graphics.lodbias"));
        assert!(!map.contains_key("fps.limit"));
        assert!(!map.contains_key("fps.menulimit"));
        assert!(!map.contains_key("effects.maxgibs"));
        // А вот vsync/фон/лимиты — приводятся к правильным значениям.
        assert_eq!(map["graphics.vsync"].to, "выкл");
        assert_eq!(map["fps.backgroundlimit"].to, "20");
    }

    #[test]
    fn integrated_gpu_gets_honest_bad_verdict() {
        let hw = hw_with("Intel(R) Iris(R) Xe Graphics", 8001, 16000, 60);
        let mut log = LogInsights::default();
        log.found = true;
        log.picked_gpu = Some(LogGpu {
            name: "Intel(R) Iris(R) Xe Graphics".into(),
            kind: "integrated".into(),
            driver_info: "Intel Corporation 101.6790 101.6790".into(),
            vulkan: "1.4.311".into(),
            vram_mb: 8001,
            status: "meets the minimum".into(),
            picked: true,
        });
        let cfg = empty_cfg();
        let input = PlanInput {
            hardware: &hw,
            log: &log,
            config: &cfg,
            launch_options: "",
            stale_options: &[],
            now_unix: test_now(),
        };
        let p = plan(&input);
        assert_eq!(p.tier.index, 0);
        assert_eq!(p.verdict.level, "bad");
        assert!(p.notes.iter().any(|n| n.kind == "warn" && n.title.contains("встроенной")));
        // Минимальные значения для GPU-тяжёлых параметров.
        let map: std::collections::HashMap<&str, &Change> = p.changes.iter().map(|c| (c.key.as_str(), c)).collect();
        assert_eq!(map["graphics.drawdistance"].to, "600");
        assert_eq!(map["mesh.quality"].to, "30");
        assert_eq!(map["effects.maxgibs"].to, "32");
    }

    #[test]
    fn stale_driver_produces_warning() {
        let mut hw = hw_with("NVIDIA GeForce RTX 3060", 12288, 16000, 144);
        hw.gpus[0].driver = "560.94".into();
        hw.gpus[0].driver_date = "15.08.2024".into();
        hw.gpus[0].driver_date_iso = "2024-08-15".into();
        let log = LogInsights::default();
        let cfg = empty_cfg();
        let input = PlanInput {
            hardware: &hw,
            log: &log,
            config: &cfg,
            launch_options: "",
            stale_options: &[],
            now_unix: days_from_civil(2027, 1, 1) * 86_400,
        };
        let p = plan(&input);
        assert!(p.notes.iter().any(|n| n.title.contains("Драйвер")));
    }
}
