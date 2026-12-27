//! Сканирование железа (Windows), разбор логов нового движка Rust (Ferrite)
//! и работа с процессами игры.

use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Даты без внешних зависимостей
// ---------------------------------------------------------------------------

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Дни от 1970-01-01 (алгоритм Говарда Хиннанта).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Дата из дней от 1970-01-01: (год, месяц, день).
#[cfg(test)]
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Разбирает дату драйвера в формате Windows "M-D-YYYY" (иногда "YYYY-MM-DD").
pub fn parse_windows_date(raw: &str) -> Option<(i64, u32, u32)> {
    let parts: Vec<&str> = raw.trim().split(['-', '/']).collect();
    if parts.len() != 3 {
        return None;
    }
    let a: i64 = parts[0].trim().parse().ok()?;
    let b: u32 = parts[1].trim().parse().ok()?;
    let c: i64 = parts[2].trim().parse().ok()?;
    if (1900..=2200).contains(&a) {
        Some((a, b, c as u32))
    } else if (1900..=2200).contains(&c) {
        Some((c, a as u32, b))
    } else {
        None
    }
}

pub fn format_date_dmy(y: i64, m: u32, d: u32) -> String {
    format!("{d:02}.{m:02}.{y}")
}

// ---------------------------------------------------------------------------
// Структуры данных
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub vram_mb: u64,
    pub vendor: String,
    /// "discrete" | "integrated" | "unknown"
    pub kind: String,
    pub driver: String,
    pub driver_date: String,
    pub driver_date_iso: String,
    pub vulkan: Option<String>,
    /// Выбрана ли эта видеокарта движком Rust (по логу) — для игрового профиля.
    pub chosen: bool,
    /// Откуда данные: "log" (Vulkan-лог Rust) или "system".
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
    pub primary: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub cpu_name: String,
    pub cpu_threads: u32,
    pub ram_mb: u64,
    pub ram_avail_mb: u64,
    pub gpus: Vec<GpuInfo>,
    pub displays: Vec<DisplayInfo>,
    pub is_laptop: bool,
    pub model: String,
    pub os: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogGpu {
    pub name: String,
    pub kind: String,
    /// Строка водителя из лога, например "NVIDIA 621.14".
    pub driver_info: String,
    pub vulkan: String,
    pub vram_mb: u64,
    pub status: String,
    pub picked: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogInsights {
    pub found: bool,
    pub log_file: String,
    pub engine_tag: Option<String>,
    pub branch: Option<String>,
    pub version: Option<String>,
    pub changeset: Option<String>,
    pub build_date: Option<String>,
    pub picked_gpu: Option<LogGpu>,
    pub other_gpus: Vec<LogGpu>,
    pub render_width: Option<u32>,
    pub render_height: Option<u32>,
    pub render_mode: Option<String>,
    pub vram_over_budget_messages: u32,
    pub last_over_budget_used_mb: Option<u32>,
    pub last_over_budget_total_mb: Option<u32>,
    pub gpu_work_spikes: u32,
    pub not_found_commands: Vec<String>,
    pub steam_id64: Option<String>,
    pub launch_supported_commands: Vec<String>,
}

// ---------------------------------------------------------------------------
// Реестр и Win32: железо
// ---------------------------------------------------------------------------

fn reg_string(root: winreg::HKEY, path: &str, value: &str) -> Option<String> {
    use winreg::RegKey;
    let key = RegKey::predef(root).open_subkey(path).ok()?;
    key.get_value::<String, _>(value).ok()
}

fn vendor_from_name(name: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    if n.contains("nvidia")
        || n.contains("geforce")
        || n.contains("rtx")
        || n.contains("gtx")
        || n.contains("quadro")
    {
        "NVIDIA"
    } else if n.contains("amd") || n.contains("radeon") || n.contains("ati ") {
        "AMD"
    } else if n.contains("intel") {
        "Intel"
    } else {
        "Другой"
    }
}

/// Встроенная ли это графика (по названию).
pub fn is_integrated_gpu_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if n.contains("arc") {
        let discrete_arc = ["a3", "a5", "a7", "a770", "a750", "a580", "a380", "b5", "b7"]
            .iter()
            .any(|c| n.contains(c));
        if discrete_arc && !n.contains("graphics") {
            return false;
        }
        if discrete_arc
            && (n.contains("a380")
                || n.contains("a580")
                || n.contains("a750")
                || n.contains("a770")
                || n.contains("b570")
                || n.contains("b580"))
        {
            return false;
        }
        return true;
    }
    if n.contains("intel") {
        // Любой Intel без дискретной Arc — встроенная графика.
        return true;
    }
    if n.contains("radeon") {
        let discrete = n.contains("rx ")
            || n.contains("rx(tm)")
            || n.contains("rx-")
            || n.contains("vega 56")
            || n.contains("vega 64")
            || n.contains("vii");
        return !discrete;
    }
    n.contains("microsoft basic")
}

fn registry_gpus() -> Vec<GpuInfo> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;

    const CLASS_KEY: &str =
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(class) = hklm.open_subkey(CLASS_KEY) else {
        return Vec::new();
    };
    let mut gpus = Vec::new();
    let mut names: Vec<String> = class.enum_keys().flatten().collect();
    names.sort();
    for sub in names {
        if !sub.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(key) = class.open_subkey(&sub) else {
            continue;
        };
        let name: String = key.get_value("DriverDesc").unwrap_or_default();
        if name.trim().is_empty() || name.to_ascii_lowercase().contains("microsoft basic") {
            continue;
        }
        if gpus.iter().any(|g: &GpuInfo| g.name == name) {
            continue;
        }
        let driver: String = key.get_value("DriverVersion").unwrap_or_default();
        let raw_date: String = key.get_value("DriverDate").unwrap_or_default();
        let parsed_date = parse_windows_date(&raw_date);
        let driver_date = parsed_date
            .map(|(y, m, d)| format_date_dmy(y, m, d))
            .unwrap_or_else(|| raw_date.clone());
        let driver_date_iso = parsed_date
            .map(|(y, m, d)| format!("{y:04}-{m:02}-{d:02}"))
            .unwrap_or_default();

        let mut vram_bytes: u64 = key
            .get_value("HardwareInformation.qwMemorySize")
            .unwrap_or(0);
        if vram_bytes == 0
            && let Ok(raw) = key.get_raw_value("HardwareInformation.MemorySize")
        {
            let bytes = raw.bytes;
            // 8 байт — это QWORD (карты с >4 ГБ), 4 байта — старый DWORD.
            if bytes.len() >= 8 {
                vram_bytes = u64::from_le_bytes(bytes[..8].try_into().unwrap_or([0; 8]));
            } else if bytes.len() >= 4 {
                vram_bytes = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u64;
            }
        }
        let vram_mb = if vram_bytes > 0 {
            (vram_bytes / (1024 * 1024)).max(1)
        } else {
            0
        };
        let integrated = is_integrated_gpu_name(&name);
        gpus.push(GpuInfo {
            vendor: vendor_from_name(&name).to_string(),
            kind: if integrated {
                "integrated".into()
            } else {
                "discrete".into()
            },
            name,
            vram_mb,
            driver,
            driver_date,
            driver_date_iso,
            vulkan: None,
            chosen: false,
            source: "system".into(),
        });
    }
    gpus
}

fn scan_displays() -> Vec<DisplayInfo> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Gdi::{
            DEVMODEW, DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW,
            EnumDisplayDevicesW, EnumDisplaySettingsW,
        };
        const ENUM_CURRENT_SETTINGS: u32 = u32::MAX;
        let mut out = Vec::new();
        for i in 0..16u32 {
            let mut dd: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            let ok = unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) };
            if ok == 0 {
                break;
            }
            if dd.StateFlags & DISPLAY_DEVICE_ACTIVE == 0 {
                continue;
            }
            let mut dm: DEVMODEW = unsafe { std::mem::zeroed() };
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            let ok = unsafe {
                EnumDisplaySettingsW(dd.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm)
            };
            if ok == 0 {
                continue;
            }
            let name = String::from_utf16_lossy(
                &dd.DeviceString[..dd
                    .DeviceString
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(dd.DeviceString.len())],
            );
            let info = DisplayInfo {
                name,
                width: dm.dmPelsWidth,
                height: dm.dmPelsHeight,
                refresh: dm.dmDisplayFrequency,
                primary: dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0,
            };
            if info.width > 0 && info.height > 0 {
                out.push(info);
            }
        }
        out.sort_by_key(|d| if d.primary { 0 } else { 1 });
        out
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn scan_ram() -> (u64, u64) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        let ok = unsafe { GlobalMemoryStatusEx(&mut mem) };
        if ok != 0 {
            return (
                mem.ullTotalPhys / (1024 * 1024),
                mem.ullAvailPhys / (1024 * 1024),
            );
        }
        (0, 0)
    }
    #[cfg(not(windows))]
    {
        (0, 0)
    }
}

fn scan_battery() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        let ok = unsafe { GetSystemPowerStatus(&mut status) };
        if ok == 0 {
            return false;
        }
        // 128 = нет батареи, 255 = неизвестно.
        status.BatteryFlag != 128 && status.BatteryFlag != 255
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn system_model() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let path = "SYSTEM\\CurrentControlSet\\Control\\SystemInformation";
    let manufacturer =
        reg_string(HKEY_LOCAL_MACHINE, path, "SystemManufacturer").unwrap_or_default();
    let product = reg_string(HKEY_LOCAL_MACHINE, path, "SystemProductName").unwrap_or_default();
    let m = manufacturer.trim();
    let p = product.trim();
    if p.is_empty()
        || p.eq_ignore_ascii_case("System Product Name")
        || p.eq_ignore_ascii_case("To be filled by O.E.M.")
    {
        return String::new();
    }
    let m_clean = if m.eq_ignore_ascii_case("System manufacturer") {
        ""
    } else {
        m
    };
    if m_clean.is_empty() {
        p.to_string()
    } else {
        format!("{m_clean} {p}")
    }
}

/// Папка установки Windows из реестра (для определения версии ОС).
fn windows_version() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let path = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let product = reg_string(HKEY_LOCAL_MACHINE, path, "ProductName").unwrap_or_default();
    let build = reg_string(HKEY_LOCAL_MACHINE, path, "CurrentBuildNumber").unwrap_or_default();
    let display = reg_string(HKEY_LOCAL_MACHINE, path, "DisplayVersion").unwrap_or_default();
    if product.is_empty() {
        return "Windows".to_string();
    }
    // В реестре Windows 11 часто всё ещё называется Windows 10.
    let product = if build.parse::<u32>().map(|b| b >= 22000).unwrap_or(false)
        && product.contains("Windows 10")
    {
        product.replace("Windows 10", "Windows 11")
    } else {
        product
    };
    if display.is_empty() {
        product
    } else {
        format!("{product} {display} ({build})")
    }
}

/// Сканирует железо без учёта логов Rust.
pub fn scan_hardware_base() -> Hardware {
    let cpu_name = reg_string(
        winreg::enums::HKEY_LOCAL_MACHINE,
        "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
        "ProcessorNameString",
    )
    .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
    .unwrap_or_else(|| "Неизвестный процессор".to_string());
    let cpu_threads = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(0);
    let (ram_mb, ram_avail_mb) = scan_ram();
    let mut gpus = registry_gpus();
    let displays = scan_displays();
    let battery = scan_battery();
    let model = system_model();
    let model_lower = model.to_ascii_lowercase();
    let is_laptop = battery
        || model_lower.contains("laptop")
        || model_lower.contains("notebook")
        || model_lower.contains("legion")
        || model_lower.contains("rog ")
        || model_lower.contains("tuf ")
        || gpus
            .iter()
            .any(|g| g.name.to_ascii_lowercase().contains("laptop"));
    if gpus.is_empty() {
        gpus.push(GpuInfo {
            name: "Видеокарта не определена".to_string(),
            vendor: "Другой".to_string(),
            kind: "unknown".to_string(),
            source: "system".to_string(),
            ..GpuInfo::default()
        });
    }
    Hardware {
        cpu_name,
        cpu_threads,
        ram_mb,
        ram_avail_mb,
        gpus,
        displays,
        is_laptop,
        model,
        os: windows_version(),
    }
}

/// Вливает данные из лога Rust (реальная Vulkan-видеокарта, VRAM, драйвер) в профиль железа
/// и выбирает «игровую» видеокарту.
pub fn merge_log_into_hardware(hw: &mut Hardware, log: &LogInsights) {
    for g in hw.gpus.iter_mut() {
        g.chosen = false;
    }
    if let Some(picked) = &log.picked_gpu {
        let mut matched = false;
        for g in hw.gpus.iter_mut() {
            if g.name.eq_ignore_ascii_case(&picked.name)
                || g.name.contains(&picked.name)
                || picked.name.contains(&g.name)
            {
                g.vram_mb = if picked.vram_mb > 0 {
                    picked.vram_mb
                } else {
                    g.vram_mb
                };
                g.vulkan = Some(picked.vulkan.clone());
                g.kind = picked.kind.clone();
                g.driver = picked.driver_info.clone();
                g.source = "log".to_string();
                g.chosen = true;
                matched = true;
                break;
            }
        }
        if !matched {
            hw.gpus.insert(
                0,
                GpuInfo {
                    name: picked.name.clone(),
                    vram_mb: picked.vram_mb,
                    vendor: vendor_from_name(&picked.name).to_string(),
                    kind: picked.kind.clone(),
                    driver: picked.driver_info.clone(),
                    driver_date: String::new(),
                    driver_date_iso: String::new(),
                    vulkan: Some(picked.vulkan.clone()),
                    chosen: true,
                    source: "log".to_string(),
                },
            );
        }
    }
    for other in &log.other_gpus {
        if hw
            .gpus
            .iter()
            .any(|g| g.name.eq_ignore_ascii_case(&other.name))
        {
            continue;
        }
        hw.gpus.push(GpuInfo {
            name: other.name.clone(),
            vram_mb: other.vram_mb,
            vendor: vendor_from_name(&other.name).to_string(),
            kind: other.kind.clone(),
            driver: other.driver_info.clone(),
            driver_date: String::new(),
            driver_date_iso: String::new(),
            vulkan: Some(other.vulkan.clone()),
            chosen: false,
            source: "log".to_string(),
        });
    }
    // Если лог ничего не дал — выбираем дискретную видеокарту, иначе первую.
    if !hw.gpus.iter().any(|g| g.chosen) {
        let idx = hw
            .gpus
            .iter()
            .position(|g| g.kind == "discrete")
            .or_else(|| hw.gpus.iter().position(|g| g.kind != "integrated"))
            .unwrap_or(0);
        if let Some(g) = hw.gpus.get_mut(idx) {
            g.chosen = true;
        }
    }
}

// ---------------------------------------------------------------------------
// Разбор логов Ferrite (новый движок Rust)
// ---------------------------------------------------------------------------

fn parse_gpu_line(line: &str, picked: bool) -> Option<LogGpu> {
    let mut s = line.trim();
    if picked {
        s = s.strip_prefix("[picked]")?.trim();
    }
    let kind_pos = s
        .find("(discrete,")
        .map(|p| (p, "discrete"))
        .or_else(|| s.find("(integrated,").map(|p| (p, "integrated")))?;
    let name = s[..kind_pos.0].trim().to_string();
    if name.is_empty() {
        return None;
    }
    let after = &s[kind_pos.0 + 1..];
    let close = after.find("), ")?;
    let inside = &after[..close];
    let mut parts = inside.splitn(3, ", ");
    let _kind = parts.next()?;
    let driver_info = parts.next()?.trim().to_string();
    let vk = parts.next()?.trim();
    let vulkan = vk.strip_prefix("Vulkan ").unwrap_or(vk).trim().to_string();
    let rest = &after[close + 3..];
    let mib_pos = rest.find(" MiB:")?;
    let vram_mb = rest[..mib_pos].trim().parse::<u64>().ok()?;
    let status = rest[mib_pos + 5..].trim().to_string();
    Some(LogGpu {
        name,
        kind: kind_pos.1.to_string(),
        driver_info,
        vulkan,
        vram_mb,
        status,
        picked,
    })
}

/// Разбирает содержимое лога клиента Ferrite.
pub fn parse_log_text(text: &str) -> LogInsights {
    static RE_RENDER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(\d{3,5})x(\d{3,5}) (FullScreenWindow|Windowed|ExclusiveFullScreen|FullScreen)",
        )
        .unwrap()
    });
    static RE_OVER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"memory heap \d+ is used past its budget, (\d+) MiB of (\d+) MiB").unwrap()
    });
    static RE_NOT_FOUND: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"Command '([^']+)' not found").unwrap());
    static RE_GPU_SPIKE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"device frame \d+'s GPU work took").unwrap());
    static RE_BRANCH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^Branch: (.+)$").unwrap());
    static RE_VERSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^Engine Version: (.+)$").unwrap());
    static RE_CHANGESET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^Changeset: (.+)$").unwrap());
    static RE_BUILD_DATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^Build Date: (.+)$").unwrap());
    static RE_STEAMID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^SteamID: (\d+)").unwrap());

    let mut info = LogInsights {
        found: true,
        engine_tag: if text.contains("ferrite-client") {
            Some("ferrite-client".to_string())
        } else {
            None
        },
        ..LogInsights::default()
    };
    info.branch = RE_BRANCH.captures(text).map(|c| c[1].trim().to_string());
    info.version = RE_VERSION.captures(text).map(|c| c[1].trim().to_string());
    info.changeset = RE_CHANGESET.captures(text).map(|c| c[1].trim().to_string());
    info.build_date = RE_BUILD_DATE
        .captures(text)
        .map(|c| c[1].trim().to_string());
    info.steam_id64 = RE_STEAMID.captures(text).map(|c| c[1].trim().to_string());

    let mut seen_not_found: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.contains("[picked]")
            && let Some(g) = parse_gpu_line(line, true)
        {
            info.picked_gpu = Some(g);
            continue;
        }
        if (line.contains("(discrete,") || line.contains("(integrated,"))
            && let Some(g) = parse_gpu_line(line, false)
            && !info.other_gpus.iter().any(|o| o.name == g.name)
        {
            info.other_gpus.push(g);
        }
        for cap in RE_OVER.captures_iter(line) {
            info.vram_over_budget_messages += 1;
            info.last_over_budget_used_mb = cap[1].parse().ok();
            info.last_over_budget_total_mb = cap[2].parse().ok();
        }
        for cap in RE_NOT_FOUND.captures_iter(line) {
            let cmd = cap[1].trim().to_ascii_lowercase();
            if !cmd.is_empty() && !seen_not_found.contains(&cmd) {
                seen_not_found.push(cmd);
            }
        }
        if RE_GPU_SPIKE.is_match(line) {
            info.gpu_work_spikes += 1;
        }
        if info.render_width.is_none()
            && let Some(cap) = RE_RENDER.captures(line)
        {
            info.render_width = cap[1].parse().ok();
            info.render_height = cap[2].parse().ok();
            info.render_mode = Some(cap[3].to_string());
        }
    }
    // other_gpus исключает выбранную карту
    if let Some(p) = &info.picked_gpu {
        info.other_gpus.retain(|g| g.name != p.name);
    }
    info.not_found_commands = seen_not_found;
    info
}

/// Находит самый свежий лог клиента в `<rust>/local/logs` и разбирает его.
pub fn parse_logs(rust_dir: &Path) -> LogInsights {
    let logs_dir = rust_dir.join("local").join("logs");
    let Ok(entries) = fs::read_dir(&logs_dir) else {
        return LogInsights::default();
    };
    let mut best: Option<(SystemTime, std::path::PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !name.starts_with("client-") || !name.ends_with(".log") || name.ends_with(".stderr.log")
        {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            best = Some((modified, path));
        }
    }
    let Some((_, path)) = best else {
        return LogInsights::default();
    };
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(_) => return LogInsights::default(),
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut info = parse_log_text(&text);
    info.log_file = path.to_string_lossy().to_string();
    info
}

// ---------------------------------------------------------------------------
// Процессы игры
// ---------------------------------------------------------------------------

fn list_rust_pids() -> Vec<(u32, String)> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        let mut out = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return out;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    let lower = name.to_ascii_lowercase();
                    if lower == "rustclient.exe" || lower == "rust.exe" {
                        out.push((entry.th32ProcessID, name));
                    }
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        out
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Запущена ли Rust (RustClient.exe / Rust.exe).
pub fn rust_processes() -> Vec<String> {
    let mut names: Vec<String> = list_rust_pids().into_iter().map(|(_, n)| n).collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(windows)]
fn post_close_to_pids(pids: &[u32]) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, TRUE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
    };
    use windows_sys::core::BOOL;
    struct Ctx<'a> {
        pids: &'a [u32],
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &*(lparam as *const Ctx);
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if ctx.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            TRUE
        }
    }
    let ctx = Ctx { pids };
    unsafe {
        EnumWindows(Some(callback), &ctx as *const Ctx as LPARAM);
    }
}

/// Аккуратно закрывает Rust: сначала WM_CLOSE окнам игры, затем (если не вышла) завершает процессы.
/// Возвращает Err, если игру не удалось закрыть.
pub fn close_rust_graceful() -> Result<(), String> {
    let initial: Vec<(u32, String)> = list_rust_pids()
        .into_iter()
        .filter(|(_, n)| n.eq_ignore_ascii_case("rustclient.exe"))
        .collect();
    if initial.is_empty() && list_rust_pids().is_empty() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        let pids: Vec<u32> = initial.iter().map(|(p, _)| *p).collect();
        post_close_to_pids(&pids);
        // Ждём до 12 секунд: игра должна успеть сохранить настройки и выйти.
        for _ in 0..48 {
            if list_rust_pids().is_empty() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        // Не вышла — завершаем принудительно.
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };
        for (pid, _) in list_rust_pids() {
            unsafe {
                let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if !handle.is_null() {
                    TerminateProcess(handle, 1);
                    CloseHandle(handle);
                }
            }
        }
        for _ in 0..20 {
            if list_rust_pids().is_empty() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err("Не удалось закрыть Rust. Закрой игру вручную и попробуй снова.".to_string())
    }
    #[cfg(not(windows))]
    {
        Err("Закрытие игры поддерживается только в Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ferrite_log_fragments() {
        let sample = r#"
ferrite-client: Vulkan lists 2 GPUs, picked NVIDIA GeForce RTX 3050 Laptop GPU
  [picked] NVIDIA GeForce RTX 3050 Laptop GPU (discrete, NVIDIA 621.14, Vulkan 1.4.357), 3962 MiB: meets the minimum
  Intel(R) Iris(R) Xe Graphics (integrated, Intel Corporation 101.6790 101.6790, Vulkan 1.4.311), 8001 MiB: meets the minimum
ferrite-client (ship build on NativeAOT, pid 23092): 32 Hz fixed tick, 100 fps target, renderer window, audio sdl, 1920x1080 FullScreenWindow as the game last set it
21:55:24.952 Command Line: "D:\RustClient.exe" "-logfile" "output_log.txt" "-high"
21:55:24.954 Command 'high' not found
21:55:24.954 Command 'minidump_path' not found
Branch: release
Engine Version: 17454-361ab2704
Changeset: 133377-36b195
Build Date: 12/23/2026 21:40:55
SteamID: 76561198689231103
ferrite-gpu: memory heap 0 is used past its budget, 3370 MiB of 3368 MiB (the driver's numbers)
ferrite-gpu: memory heap 0 is used past its budget, 3500 MiB of 3368 MiB (the driver's numbers)
"#;
        let info = parse_log_text(sample);
        assert!(info.found);
        assert_eq!(info.engine_tag.as_deref(), Some("ferrite-client"));
        assert_eq!(info.branch.as_deref(), Some("release"));
        assert_eq!(info.changeset.as_deref(), Some("133377-36b195"));
        assert_eq!(info.steam_id64.as_deref(), Some("76561198689231103"));
        let picked = info.picked_gpu.unwrap();
        assert_eq!(picked.name, "NVIDIA GeForce RTX 3050 Laptop GPU");
        assert_eq!(picked.kind, "discrete");
        assert_eq!(picked.vulkan, "1.4.357");
        assert_eq!(picked.vram_mb, 3962);
        assert!(picked.status.contains("meets the minimum"));
        assert_eq!(info.other_gpus.len(), 1);
        assert_eq!(info.other_gpus[0].name, "Intel(R) Iris(R) Xe Graphics");
        assert_eq!(info.other_gpus[0].kind, "integrated");
        assert_eq!(info.render_width, Some(1920));
        assert_eq!(info.render_height, Some(1080));
        assert_eq!(info.render_mode.as_deref(), Some("FullScreenWindow"));
        assert_eq!(info.vram_over_budget_messages, 2);
        assert_eq!(info.last_over_budget_used_mb, Some(3500));
        assert_eq!(info.last_over_budget_total_mb, Some(3368));
        assert!(info.not_found_commands.contains(&"high".to_string()));
        assert!(
            info.not_found_commands
                .contains(&"minidump_path".to_string())
        );
    }

    #[test]
    fn date_roundtrip() {
        let days = days_from_civil(2026, 12, 26);
        assert_eq!(civil_from_days(days), (2026, 12, 26));
        assert_eq!(parse_windows_date("6-21-2024"), Some((2024, 6, 21)));
        assert_eq!(parse_windows_date("2024-06-21"), Some((2024, 6, 21)));
        assert_eq!(format_date_dmy(2024, 6, 21), "21.06.2024");
    }

    #[test]
    fn detects_integrated_gpus() {
        assert!(is_integrated_gpu_name("Intel(R) Iris(R) Xe Graphics"));
        assert!(is_integrated_gpu_name("AMD Radeon(TM) Graphics"));
        assert!(is_integrated_gpu_name("Intel(R) UHD Graphics 630"));
        assert!(!is_integrated_gpu_name(
            "NVIDIA GeForce RTX 3050 Laptop GPU"
        ));
        assert!(!is_integrated_gpu_name("AMD Radeon RX 7600 XT"));
        assert!(!is_integrated_gpu_name("Intel(R) Arc(TM) A770 Graphics"));
    }
}
