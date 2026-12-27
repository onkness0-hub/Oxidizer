//! Проверка обновлений: запрос к GitHub Releases API и сравнение версий.
//!
//! Сеть используется только по явному нажатию «Проверить обновления»: уходит
//! один GET-запрос к `api.github.com`, никакие данные о ПК не отправляются.
//! Скачивание и установка обновления — вручную, через страницу релиза на GitHub.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// Страница релизов проекта — запасная ссылка, если проверка не удалась.
pub const RELEASES_URL: &str = "https://github.com/onkness0-hub/Oxidizer/releases";
/// Ссылки с этим префиксом разрешено открывать из интерфейса.
pub const ALLOWED_URL_PREFIX: &str = "https://github.com/onkness0-hub/Oxidizer";

const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/onkness0-hub/Oxidizer/releases/latest";
const MAX_NOTES_CHARS: usize = 4000;

/// Результат проверки обновлений для интерфейса.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub has_update: bool,
    /// Страница релиза на GitHub.
    pub url: String,
    /// Текст релиза (обрезается до `MAX_NOTES_CHARS` символов).
    pub notes: String,
    pub published_at: Option<String>,
}

/// Поля ответа GitHub Releases API, которые нужны Oxidizer.
#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
}

/// Разобранный номер версии: `major.minor.patch` и суффикс предрелиза.
#[derive(Debug, PartialEq, Eq)]
struct Version {
    nums: [u64; 3],
    pre: Option<String>,
}

/// Убирает ведущую `v` и пробелы: `"v1.2.0"` → `"1.2.0"`.
pub fn normalize_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).trim().to_string()
}

/// Разбирает `1.2.3`, `v1.2`, `1.2.3-rc.1`, `1.2.3+build` в [`Version`].
fn parse_version(raw: &str) -> Option<Version> {
    let normalized = normalize_version(raw);
    let without_build = normalized.split('+').next().unwrap_or("");
    let (core, pre) = match without_build.split_once('-') {
        Some((core, pre)) => (core, Some(pre.to_string())),
        None => (without_build, None),
    };
    let mut nums = [0u64; 3];
    let mut parts = 0usize;
    for (index, part) in core.split('.').enumerate() {
        if index >= 3 || part.is_empty() {
            return None;
        }
        nums[index] = part.parse().ok()?;
        parts += 1;
    }
    if parts == 0 {
        return None;
    }
    Some(Version { nums, pre })
}

/// `true`, если `latest` новее `current`. Некорректные версии считаются не новее.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (Some(latest), Some(current)) = (parse_version(latest), parse_version(current)) else {
        return false;
    };
    match latest.nums.cmp(&current.nums) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => matches!((&latest.pre, &current.pre), (None, Some(_))),
    }
}

/// Разбирает JSON последнего релиза GitHub и сравнивает его с `current`.
pub fn parse_release(json: &str, current: &str, fallback_url: &str) -> Result<UpdateInfo, String> {
    let release: GithubRelease = serde_json::from_str(json)
        .map_err(|_| "GitHub вернул ответ в неожиданном формате.".to_string())?;
    let latest = normalize_version(&release.tag_name);
    if parse_version(&latest).is_none() {
        return Err("В ответе GitHub не удалось разобрать номер версии.".to_string());
    }
    let mut notes = release.body.unwrap_or_default().trim().to_string();
    if notes.chars().count() > MAX_NOTES_CHARS {
        notes = notes.chars().take(MAX_NOTES_CHARS).collect::<String>() + "…";
    }
    let url = if release.html_url.starts_with(ALLOWED_URL_PREFIX) {
        release.html_url
    } else {
        fallback_url.to_string()
    };
    Ok(UpdateInfo {
        current: normalize_version(current),
        has_update: is_newer(&latest, current),
        latest,
        url,
        notes,
        published_at: release.published_at,
    })
}

/// Проверяет последний опубликованный релиз на GitHub.
pub fn check_latest() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION");
    #[cfg(windows)]
    {
        match http::get(API_HOST, API_PATH) {
            Ok(body) => parse_release(&body, current, RELEASES_URL),
            Err(http::HttpError::Status(404)) => {
                Err("На GitHub пока нет опубликованных релизов. Загляни на страницу релизов позже.".to_string())
            }
            Err(http::HttpError::Status(403)) => {
                Err("GitHub временно ограничил запросы. Попробуй позже или открой страницу релизов.".to_string())
            }
            Err(http::HttpError::Status(code)) => {
                Err(format!("GitHub ответил ошибкой {code}. Попробуй позже."))
            }
            Err(http::HttpError::Network) => {
                Err("Не удалось связаться с GitHub. Проверь подключение к интернету и попробуй ещё раз.".to_string())
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (API_HOST, API_PATH);
        Err("Проверка обновлений доступна только в Windows.".to_string())
    }
}

/// Минимальный HTTPS-клиент поверх WinHTTP (без сторонних крейтов).
#[cfg(windows)]
mod http {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    };

    const MAX_BODY_BYTES: usize = 256 * 1024;
    const HTTPS_PORT: u16 = 443;
    const HEADERS: &str = "Accept: application/vnd.github+json\r\n\
                           User-Agent: Oxidizer\r\n\
                           X-GitHub-Api-Version: 2022-11-28\r\n";

    #[derive(Debug)]
    pub enum HttpError {
        /// Сервер ответил кодом, отличным от 200.
        Status(u32),
        /// Ошибка соединения, TLS, таймаут или неожиданный ответ.
        Network,
    }

    /// Владелец WinHTTP-дескриптора: закрывает его при выходе из области видимости.
    struct Handle(*mut c_void);

    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Выполняет GET-запрос по HTTPS и возвращает тело ответа как UTF-8.
    pub fn get(host: &str, path: &str) -> Result<String, HttpError> {
        let agent = wide("Oxidizer");
        let session = Handle(unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        });
        if session.0.is_null() {
            return Err(HttpError::Network);
        }
        // Таймауты в миллисекундах: DNS, соединение, отправка, чтение.
        unsafe { WinHttpSetTimeouts(session.0, 4_000, 5_000, 5_000, 8_000) };

        let host_w = wide(host);
        let connect = Handle(unsafe { WinHttpConnect(session.0, host_w.as_ptr(), HTTPS_PORT, 0) });
        if connect.0.is_null() {
            return Err(HttpError::Network);
        }

        let verb = wide("GET");
        let object = wide(path);
        let request = Handle(unsafe {
            WinHttpOpenRequest(
                connect.0,
                verb.as_ptr(),
                object.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        });
        if request.0.is_null() {
            return Err(HttpError::Network);
        }

        let headers = wide(HEADERS);
        // dwHeadersLength = u32::MAX (-1) означает строку, завершённую нулём.
        let sent = unsafe {
            WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, ptr::null(), 0, 0, 0)
        };
        if sent == 0 {
            return Err(HttpError::Network);
        }
        let received = unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) };
        if received == 0 {
            return Err(HttpError::Network);
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let status_ok = unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                (&mut status as *mut u32).cast(),
                &mut status_len,
                ptr::null_mut(),
            )
        };
        if status_ok == 0 {
            return Err(HttpError::Network);
        }
        if status != 200 {
            return Err(HttpError::Status(status));
        }

        let mut body: Vec<u8> = Vec::new();
        loop {
            let mut available: u32 = 0;
            if unsafe { WinHttpQueryDataAvailable(request.0, &mut available) } == 0 {
                return Err(HttpError::Network);
            }
            if available == 0 {
                break;
            }
            let mut chunk = vec![0u8; available as usize];
            let mut read: u32 = 0;
            if unsafe {
                WinHttpReadData(request.0, chunk.as_mut_ptr().cast(), available, &mut read)
            } == 0
            {
                return Err(HttpError::Network);
            }
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > MAX_BODY_BYTES {
                return Err(HttpError::Network);
            }
        }
        String::from_utf8(body).map_err(|_| HttpError::Network)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_normalization_strips_v_prefix() {
        assert_eq!(normalize_version("v1.2.0"), "1.2.0");
        assert_eq!(normalize_version(" V2.0 "), "2.0");
        assert_eq!(
            parse_version("1.2"),
            Some(Version {
                nums: [1, 2, 0],
                pre: None
            })
        );
        assert_eq!(
            parse_version("1.2.3+build.7"),
            Some(Version {
                nums: [1, 2, 3],
                pre: None
            })
        );
        assert_eq!(
            parse_version("1.2.3-rc.1").and_then(|v| v.pre),
            Some("rc.1".to_string())
        );
        assert_eq!(parse_version("not-a-version"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn newer_version_comparison_handles_prereleases_and_invalid_input() {
        assert!(is_newer("v1.2.0", "1.1.0"));
        assert!(is_newer("1.1.1", "1.1.0"));
        assert!(!is_newer("v1.1.0", "1.1.0"));
        assert!(!is_newer("v1.0.9", "1.1.0"));
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("v2.0", "1.9.9"));
        // Финальный релиз новее предрелиза с тем же номером.
        assert!(is_newer("1.1.0", "1.1.0-rc.1"));
        assert!(!is_newer("1.1.0-rc.1", "1.1.0"));
        assert!(!is_newer("latest", "1.1.0"));
        assert!(!is_newer("1.2.0", "broken"));
    }

    #[test]
    fn parses_github_release_and_detects_update() {
        let json = r#"{
            "tag_name": "v1.2.0",
            "html_url": "https://github.com/onkness0-hub/Oxidizer/releases/tag/v1.2.0",
            "body": "  Что нового:\n- проверка обновлений\n- мелкие исправления  ",
            "published_at": "2027-01-15T12:00:00Z"
        }"#;
        let info = parse_release(json, "1.1.0", RELEASES_URL).unwrap();
        assert_eq!(info.current, "1.1.0");
        assert_eq!(info.latest, "1.2.0");
        assert!(info.has_update);
        assert_eq!(
            info.url,
            "https://github.com/onkness0-hub/Oxidizer/releases/tag/v1.2.0"
        );
        assert_eq!(
            info.notes,
            "Что нового:\n- проверка обновлений\n- мелкие исправления"
        );
        assert_eq!(info.published_at.as_deref(), Some("2027-01-15T12:00:00Z"));
    }

    #[test]
    fn same_version_means_no_update() {
        let json = r#"{"tag_name": "v1.1.0", "html_url": "https://github.com/onkness0-hub/Oxidizer/releases/tag/v1.1.0"}"#;
        let info = parse_release(json, "1.1.0", RELEASES_URL).unwrap();
        assert!(!info.has_update);
        assert_eq!(info.notes, "");
        assert_eq!(info.published_at, None);
        assert_eq!(
            info.url,
            "https://github.com/onkness0-hub/Oxidizer/releases/tag/v1.1.0"
        );
    }

    #[test]
    fn foreign_release_url_falls_back_and_long_notes_are_trimmed() {
        let body = "а".repeat(MAX_NOTES_CHARS + 50);
        let json = format!(
            r#"{{"tag_name": "v2.0.0", "html_url": "javascript:alert(1)", "body": "{body}"}}"#
        );
        let info = parse_release(&json, "1.1.0", RELEASES_URL).unwrap();
        assert_eq!(info.url, RELEASES_URL);
        assert!(info.notes.ends_with('…'));
        assert_eq!(info.notes.chars().count(), MAX_NOTES_CHARS + 1);
    }

    #[test]
    fn malformed_or_invalid_release_json_is_rejected() {
        assert!(parse_release("not json", "1.1.0", RELEASES_URL).is_err());
        assert!(parse_release(r#"{"message": "Not Found"}"#, "1.1.0", RELEASES_URL).is_err());
        let bad_tag = r#"{"tag_name": "nightly", "html_url": "https://github.com/onkness0-hub/Oxidizer/releases"}"#;
        assert!(parse_release(bad_tag, "1.1.0", RELEASES_URL).is_err());
    }
}
