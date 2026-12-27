//! Открытие папок в проводнике и ссылок в браузере по умолчанию.

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Открывает папку в проводнике Windows.
pub fn open_folder(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if !path.exists() {
            return Err("Папка не существует".to_string());
        }
        Command::new("explorer.exe")
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Не удалось открыть проводник: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Проводник доступен только в Windows".to_string())
    }
}

/// Открывает https-ссылку в браузере, назначенном в Windows по умолчанию.
pub fn open_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Можно открывать только https-ссылки".to_string());
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let operation = wide("open");
        let target = wide(url);
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW возвращает значение больше 32 при успехе.
        if result as isize > 32 {
            Ok(())
        } else {
            Err("Не удалось открыть браузер".to_string())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("Открытие ссылок доступно только в Windows".to_string())
    }
}
