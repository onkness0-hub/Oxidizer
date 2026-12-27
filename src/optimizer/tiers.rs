//! Оценка видеокарты и выбор уровня профиля (0…4) по железу и логу Ferrite.

use crate::sysinfo::{Hardware, LogInsights, is_integrated_gpu_name};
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
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn number_after(n: &str, keyword: &str) -> Option<u32> {
    let mut tokens = n.split_whitespace();
    while let Some(tok) = tokens.next() {
        if tok == keyword
            && let Some(next) = tokens.next()
            && let Some(num) = first_number(next)
        {
            return Some(num);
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
            if num >= 3080 {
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
    if n.contains("geforce")
        || n.contains("nvidia")
        || n.contains("rtx")
        || n.contains("gtx")
        || n.contains("quadro")
    {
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
    // Высокое разрешение рендера при скромной VRAM: кадр становится тяжелее,
    // поэтому потолок уровня ниже. Пониженное разрешение уровень не повышает.
    let vram_mb = gpu.map(|g| g.vram_mb).unwrap_or(0);
    if let Some(res) = render_resolution(hw, log)
        && let Some(cap) = resolution_tier_cap(res, vram_mb)
    {
        tier = tier.min(cap as i32);
    }
    tier = tier.clamp(0, 4);
    let vram_saver = (vram_mb > 0 && vram_mb <= 4600) || log.vram_over_budget_messages > 0;
    (tier as u8, vram_saver)
}

/// Разрешение, в котором реально рендерит движок: из свежего лога Ferrite,
/// иначе — разрешение основного дисплея.
pub(super) fn render_resolution(hw: &Hardware, log: &LogInsights) -> Option<(u32, u32)> {
    if let (Some(w), Some(h)) = (log.render_width, log.render_height)
        && w > 0
        && h > 0
    {
        return Some((w, h));
    }
    let d = hw
        .displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| hw.displays.first())?;
    if d.width > 0 && d.height > 0 {
        Some((d.width, d.height))
    } else {
        None
    }
}

/// Потолок уровня из-за разрешения рендера и объёма VRAM.
/// 4K (≥ 3840×2160) при VRAM ≤ 6,5 ГБ и 1440p+ (≥ 2560×1440) при VRAM ≤ 4,6 ГБ — не выше уровня 1.
pub(super) fn resolution_tier_cap(res: (u32, u32), vram_mb: u64) -> Option<u8> {
    if vram_mb == 0 {
        return None;
    }
    let (w, h) = res;
    if w >= 3840 && h >= 2160 && vram_mb <= 6500 {
        return Some(1);
    }
    if w >= 2560 && h >= 1440 && vram_mb <= 4600 {
        return Some(1);
    }
    None
}

/// Частота обновления основного монитора в герцах, если её удалось определить.
fn display_refresh(hw: &Hardware) -> Option<u32> {
    let d = hw
        .displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| hw.displays.first())?;
    if d.refresh > 0 { Some(d.refresh) } else { None }
}

/// Автоматический лимит FPS: меньшее из герцовки монитора и потолка уровня (не ниже 30).
pub(super) fn auto_target_fps(tier: u8, hw: &Hardware) -> u32 {
    let caps = [60u32, 75, 100, 120, 144];
    let cap = caps[(tier as usize).min(caps.len() - 1)];
    match display_refresh(hw) {
        Some(hz) => hz.min(cap).max(30),
        None => cap,
    }
}

/// Итоговый лимит FPS: автоматический, но пользователь может выбрать значение ниже.
/// Выбранный лимит выше автоматического игнорируется — оптимизатор только снижает нагрузку.
pub(super) fn target_fps_for(tier: u8, hw: &Hardware, user_target: Option<u32>) -> u32 {
    let auto = auto_target_fps(tier, hw);
    match user_target {
        Some(t) if t > 0 => auto.min(t).max(30),
        _ => auto,
    }
}
