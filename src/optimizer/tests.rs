use super::*;
use crate::sysinfo::{GpuInfo, LogGpu, days_from_civil, is_integrated_gpu_name};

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
            kind: if integrated {
                "integrated".into()
            } else {
                "discrete".into()
            },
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
    let log = LogInsights {
        found: true,
        picked_gpu: Some(LogGpu {
            name: "NVIDIA GeForce RTX 3050 Laptop GPU".into(),
            kind: "discrete".into(),
            driver_info: "NVIDIA 621.14".into(),
            vulkan: "1.4.357".into(),
            vram_mb: 3962,
            status: "meets the minimum".into(),
            picked: true,
        }),
        vram_over_budget_messages: 1,
        last_over_budget_used_mb: Some(3370),
        last_over_budget_total_mb: Some(3368),
        ..LogInsights::default()
    };
    let input = PlanInput {
        hardware: &hw,
        log: &log,
        config: &cfg,
        launch_options: "+gc.buffer 2048 -high",
        stale_options: &["-high".to_string()],
        now_unix: test_now(),
        fps_target: None,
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
    for k in [
        "decor.quality",
        "grass.quality",
        "particle.quality",
        "water.quality",
        "water.reflections",
        "graphics.shadowqualitypreset",
        "graphicssettings.pixellightcount",
    ] {
        assert!(!map.contains_key(k), "{k} не должен меняться");
    }
    // tree.quality 50 == цели 50 — не меняется.
    assert!(!map.contains_key("tree.quality"));

    // Диагностика.
    assert!(p.notes.iter().any(|n| n.title.contains("VRAM")));
    assert!(
        p.notes
            .iter()
            .any(|n| n.title.contains("Устаревшие параметры"))
    );

    // Применение к конфигу даёт валидный конфиг с новыми значениями.
    let next = apply_plan(&cfg, &p.changes);
    assert_eq!(next.get("graphics.drawdistance"), Some("1000"));
    assert_eq!(next.get("graphics.vsync"), Some("0"));
    assert_eq!(next.get("fps.limit"), Some("100"));
    assert_eq!(next.get("effects.ao"), Some("False"));
    assert_eq!(next.get("effects.maxgibs"), Some("128"));
    // Повторный план на уже оптимизированном конфиге не находит изменений.
    let input2 = PlanInput {
        config: &next,
        ..input
    };
    let p2 = plan(&input2);
    assert!(
        p2.changes.is_empty(),
        "ожидалось 0 изменений, получено: {:?}",
        p2.changes.iter().map(|c| &c.key).collect::<Vec<_>>()
    );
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
        fps_target: None,
    };
    let p = plan(&input);
    assert_eq!(p.tier.index, 4);
    assert_eq!(p.tier.target_fps, 144);
    let map: std::collections::HashMap<&str, &Change> =
        p.changes.iter().map(|c| (c.key.as_str(), c)).collect();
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
    let log = LogInsights {
        found: true,
        picked_gpu: Some(LogGpu {
            name: "Intel(R) Iris(R) Xe Graphics".into(),
            kind: "integrated".into(),
            driver_info: "Intel Corporation 101.6790 101.6790".into(),
            vulkan: "1.4.311".into(),
            vram_mb: 8001,
            status: "meets the minimum".into(),
            picked: true,
        }),
        ..LogInsights::default()
    };
    let cfg = empty_cfg();
    let input = PlanInput {
        hardware: &hw,
        log: &log,
        config: &cfg,
        launch_options: "",
        stale_options: &[],
        now_unix: test_now(),
        fps_target: None,
    };
    let p = plan(&input);
    assert_eq!(p.tier.index, 0);
    assert_eq!(p.verdict.level, "bad");
    assert!(
        p.notes
            .iter()
            .any(|n| n.kind == "warn" && n.title.contains("встроенной"))
    );
    // Минимальные значения для GPU-тяжёлых параметров.
    let map: std::collections::HashMap<&str, &Change> =
        p.changes.iter().map(|c| (c.key.as_str(), c)).collect();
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
        fps_target: None,
    };
    let p = plan(&input);
    assert!(p.notes.iter().any(|n| n.title.contains("Драйвер")));
}

fn hw_with_display(
    gpu_name: &str,
    vram_mb: u64,
    ram_mb: u64,
    refresh: u32,
    width: u32,
    height: u32,
) -> Hardware {
    let mut hw = hw_with(gpu_name, vram_mb, ram_mb, refresh);
    hw.displays[0].width = width;
    hw.displays[0].height = height;
    hw
}

#[test]
fn render_resolution_caps_tier_with_small_vram() {
    let log = LogInsights::default();

    // RTX 3060 Laptop 6 ГБ: 1080p — уровень 2, 4K — не выше 1 (VRAM ≤ 6,5 ГБ),
    // а 3440×1440 (не 4K по высоте) остаётся на уровне 2.
    let hw = hw_with_display(
        "NVIDIA GeForce RTX 3060 Laptop GPU",
        6144,
        16000,
        144,
        1920,
        1080,
    );
    assert_eq!(compute_tier(&hw, &log).0, 2);
    let hw_4k = hw_with_display(
        "NVIDIA GeForce RTX 3060 Laptop GPU",
        6144,
        16000,
        144,
        3840,
        2160,
    );
    assert_eq!(compute_tier(&hw_4k, &log).0, 1);
    let hw_uw = hw_with_display(
        "NVIDIA GeForce RTX 3060 Laptop GPU",
        6144,
        16000,
        144,
        3440,
        1440,
    );
    assert_eq!(compute_tier(&hw_uw, &log).0, 2);

    // RTX 3050 Laptop 4 ГБ: 1080p — уровень 2, 1440p и 4K — уровень 1.
    let hw = hw_with_display(
        "NVIDIA GeForce RTX 3050 Laptop GPU",
        3962,
        16000,
        144,
        1920,
        1080,
    );
    assert_eq!(compute_tier(&hw, &log).0, 2);
    let hw_1440 = hw_with_display(
        "NVIDIA GeForce RTX 3050 Laptop GPU",
        3962,
        16000,
        144,
        2560,
        1440,
    );
    assert_eq!(compute_tier(&hw_1440, &log).0, 1);
    let hw_4k = hw_with_display(
        "NVIDIA GeForce RTX 3050 Laptop GPU",
        3962,
        16000,
        144,
        3840,
        2160,
    );
    assert_eq!(compute_tier(&hw_4k, &log).0, 1);

    // RTX 4090 24 ГБ: 4K не режет уровень.
    let hw = hw_with_display("NVIDIA GeForce RTX 4090", 24564, 32000, 144, 3840, 2160);
    assert_eq!(compute_tier(&hw, &log).0, 4);
}

#[test]
fn log_render_resolution_wins_and_low_resolution_never_raises_tier() {
    // Дисплей 1080p, но движок рендерит в 4K — считаем по логу.
    let hw = hw_with_display(
        "NVIDIA GeForce RTX 3060 Laptop GPU",
        6144,
        16000,
        144,
        1920,
        1080,
    );
    let log_4k = LogInsights {
        found: true,
        render_width: Some(3840),
        render_height: Some(2160),
        render_mode: Some("FullScreenWindow".into()),
        ..LogInsights::default()
    };
    assert_eq!(compute_tier(&hw, &log_4k).0, 1);

    // Дисплей 4K, но в логе рендер 1080p — 4K-поправка не применяется.
    let hw_4k = hw_with_display(
        "NVIDIA GeForce RTX 3060 Laptop GPU",
        6144,
        16000,
        144,
        3840,
        2160,
    );
    let log_1080 = LogInsights {
        found: true,
        render_width: Some(1920),
        render_height: Some(1080),
        ..LogInsights::default()
    };
    assert_eq!(compute_tier(&hw_4k, &log_1080).0, 2);

    // Низкое разрешение (720p) не поднимает уровень слабой карте.
    let hw_low = hw_with_display("NVIDIA GeForce GTX 1650", 4096, 16000, 60, 1280, 720);
    assert_eq!(compute_tier(&hw_low, &LogInsights::default()).0, 1);

    // Высокое разрешение даёт диагностическую заметку.
    let cfg = empty_cfg();
    let input = PlanInput {
        hardware: &hw_4k,
        log: &log_4k,
        config: &cfg,
        launch_options: "",
        stale_options: &[],
        now_unix: test_now(),
        fps_target: None,
    };
    let p = plan(&input);
    assert_eq!(p.tier.index, 1);
    assert!(
        p.notes
            .iter()
            .any(|n| n.title.contains("Высокое разрешение рендера"))
    );
}

#[test]
fn fps_target_only_lowers_auto_limit() {
    let hw = hw_with("NVIDIA GeForce RTX 3050 Laptop GPU", 3962, 16000, 144);
    let log = LogInsights::default();
    assert_eq!(tiers::auto_target_fps(2, &hw), 100);
    assert_eq!(auto_fps_target(&hw, &log), 100);
    assert_eq!(tiers::target_fps_for(2, &hw, None), 100);
    assert_eq!(tiers::target_fps_for(2, &hw, Some(60)), 60);
    assert_eq!(tiers::target_fps_for(2, &hw, Some(75)), 75);
    assert_eq!(tiers::target_fps_for(2, &hw, Some(240)), 100);
    assert_eq!(tiers::target_fps_for(2, &hw, Some(0)), 100);

    let cfg = empty_cfg();
    let base = PlanInput {
        hardware: &hw,
        log: &log,
        config: &cfg,
        launch_options: "",
        stale_options: &[],
        now_unix: test_now(),
        fps_target: None,
    };

    // Авто — прежнее поведение.
    let auto = plan(&base);
    assert_eq!(auto.tier.target_fps, 100);
    assert_eq!(auto.tier.auto_target_fps, 100);
    assert_eq!(auto.tier.user_target_fps, None);

    // Ручной лимит ниже авто — снижает цель и fps.limit.
    let manual = plan(&PlanInput {
        fps_target: Some(60),
        ..base
    });
    assert_eq!(manual.tier.target_fps, 60);
    assert_eq!(manual.tier.auto_target_fps, 100);
    assert_eq!(manual.tier.user_target_fps, Some(60));
    let fps = manual
        .changes
        .iter()
        .find(|c| c.key == "fps.limit")
        .unwrap();
    assert_eq!(fps.to, "60");
    assert!(
        manual
            .notes
            .iter()
            .any(|n| n.title.contains("Лимит FPS снижен вручную"))
    );

    // Ручной лимит выше авто игнорируется — нагрузка не повышается.
    let higher = plan(&PlanInput {
        fps_target: Some(144),
        ..base
    });
    assert_eq!(higher.tier.target_fps, 100);
    assert_eq!(higher.tier.user_target_fps, None);
    // В пустом конфиге ключ fps.limit добавляется, но со значением авто (100), а не 144.
    let higher_limit = higher
        .changes
        .iter()
        .find(|c| c.key == "fps.limit")
        .map(|c| c.to.as_str());
    assert_eq!(higher_limit, Some("100"));
    assert!(
        !higher
            .notes
            .iter()
            .any(|n| n.title.contains("Лимит FPS снижен вручную"))
    );
}
