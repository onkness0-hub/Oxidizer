//! Таблица из 39 параметров `client.cfg` и правила расчёта их итоговых значений.
//!
//! `Kind` описывает, в какую сторону оптимизатор двигает значение: только в сторону
//! меньшей нагрузки. `DEFS` — единственный источник правды о том, какие ключи
//! Oxidizer имеет право менять.
// ---------------------------------------------------------------------------
// Таблица настроек
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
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

pub(super) struct Def {
    pub(super) key: &'static str,
    pub(super) label: &'static str,
    pub(super) tag: &'static str,
    pub(super) kind: Kind,
    vals: [&'static str; 5],
    pub(super) reason: &'static str,
}

/// Все параметры, которые Oxidizer умеет настраивать. Порядок задаёт порядок
/// строк в отчёте и в списке изменений на экране результата.
pub(super) const DEFS: &[Def] = &[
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

/// Результат расчёта одного параметра: что записать в файл и как показать это игроку.
pub(super) struct Eval {
    pub(super) raw: String,
    pub(super) old_display: String,
    pub(super) new_display: String,
    pub(super) changed: bool,
}

fn display_bool_value(b: bool) -> String {
    fmt_bool(b).to_string()
}

/// Считает итоговое значение одного параметра.
pub(super) fn evaluate(kind: Kind, target_raw: &str, cur: Option<&str>) -> Eval {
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
                old_display: cur_b
                    .map(display_bool_value)
                    .unwrap_or_else(|| MISSING.to_string()),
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
                raw: if final_b {
                    "True".into()
                } else {
                    "False".into()
                },
                old_display: cur_b
                    .map(display_bool_value)
                    .unwrap_or_else(|| MISSING.to_string()),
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
                old_display: cur_b
                    .map(display_bool_value)
                    .unwrap_or_else(|| MISSING.to_string()),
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
                    old_display: if cn <= 0.0 {
                        "без лимита".to_string()
                    } else {
                        fmt_num(cn)
                    },
                    new_display: fmt_num(target_num),
                    changed: true,
                },
                None => Eval {
                    raw: target_raw.to_string(),
                    old_display: cur
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| MISSING.to_string()),
                    new_display: fmt_num(target_num),
                    changed: true,
                },
            }
        }
    }
}

/// Целевое «сырое» значение параметра для уровня и режима экономии VRAM.
pub(super) fn target_for(def: &Def, tier: u8, vram_saver: bool, target_fps: u32) -> String {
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
