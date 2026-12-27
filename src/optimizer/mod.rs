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
#[cfg(test)]
use crate::sysinfo::days_from_civil;
use crate::sysinfo::{Hardware, LogInsights};

mod params;
mod tiers;
mod verdict;

#[cfg(test)]
mod tests;

pub use tiers::compute_tier;
#[cfg(test)]
pub use tiers::gpu_name_score;
pub use verdict::short_gpu_name;

use params::{DEFS, evaluate, target_for};
use tiers::target_fps_for;
use verdict::{build_notes, build_verdict, format_vram, tier_meta};

// ---------------------------------------------------------------------------
// Публичные структуры (сериализуются в UI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TierInfo {
    pub index: u8,
    pub name: String,
    pub tagline: String,
    /// Итоговый лимит FPS, который записывается в `fps.limit`.
    pub target_fps: u32,
    /// Автоматический лимит (герцовка экрана и потолок уровня) без поправки пользователя.
    pub auto_target_fps: u32,
    /// Лимит, выбранный пользователем вручную (если он ниже автоматического).
    pub user_target_fps: Option<u32>,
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
    /// Пользовательский лимит FPS (`None` — авто). Может только снизить автоматический лимит.
    pub fps_target: Option<u32>,
}

/// Автоматический лимит FPS для этого железа и лога (без поправки пользователя).
/// Нужен стартовому экрану, чтобы показать вариант «Авто».
pub fn auto_fps_target(hw: &Hardware, log: &LogInsights) -> u32 {
    let (tier, _) = compute_tier(hw, log);
    tiers::auto_target_fps(tier, hw)
}

// ---------------------------------------------------------------------------
// Главная функция
// ---------------------------------------------------------------------------

/// Строит план оптимизации: уровень, вердикт, список изменений и заметки.
///
/// Функция чистая: ничего не пишет на диск и не меняет `input.config`.
pub fn plan(input: &PlanInput) -> TuningPlan {
    let hw = input.hardware;
    let log = input.log;
    let cfg = input.config;
    let (tier, vram_saver) = compute_tier(hw, log);
    let auto_target_fps = tiers::auto_target_fps(tier, hw);
    let target_fps = target_fps_for(tier, hw, input.fps_target);
    let user_target_fps = input.fps_target.filter(|t| *t > 0 && *t < auto_target_fps);
    let (tier_name, tier_tagline) = tier_meta(tier);
    let gpu = hw
        .gpus
        .iter()
        .find(|g| g.chosen)
        .or_else(|| hw.gpus.first());
    let gpu_short = gpu
        .map(|g| short_gpu_name(&g.name))
        .unwrap_or_else(|| "Видеокарта".to_string());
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
        || log
            .picked_gpu
            .as_ref()
            .map(|p| p.kind == "integrated")
            .unwrap_or(false);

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

    let verdict = build_verdict(
        tier, &gpu_short, &vram_text, target_fps, below_min, integrated,
    );
    let notes = build_notes(input, tier, vram_saver);

    TuningPlan {
        tier: TierInfo {
            index: tier,
            name: tier_name.to_string(),
            tagline: tier_tagline.to_string(),
            target_fps,
            auto_target_fps,
            user_target_fps,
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
