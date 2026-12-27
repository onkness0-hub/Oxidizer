//! Открытие папок в проводнике, ссылок в браузере по умолчанию и буфер обмена.

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Кладёт текст в буфер обмена Windows (CF_UNICODETEXT).
#[cfg(windows)]
pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };

    const CF_UNICODETEXT: u32 = 13;

    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = utf16.len() * std::mem::size_of::<u16>();

    unsafe {
        // Буфер обмена может быть на мгновение занят другой программой — пробуем несколько раз.
        let mut opened = false;
        for _ in 0..15 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !opened {
            return Err("Буфер обмена занят другой программой. Попробуй ещё раз.".to_string());
        }

        let result = (|| -> Result<(), String> {
            if EmptyClipboard() == 0 {
                return Err("Не удалось очистить буфер обмена".to_string());
            }
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if handle.is_null() {
                return Err("Не удалось выделить память под отчёт".to_string());
            }
            let ptr = GlobalLock(handle) as *mut u16;
            if ptr.is_null() {
                GlobalFree(handle);
                return Err("Не удалось получить доступ к памяти буфера обмена".to_string());
            }
            std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
            GlobalUnlock(handle);
            if SetClipboardData(CF_UNICODETEXT, handle as _).is_null() {
                // При успехе буфер обмена забирает память себе; при ошибке освобождаем сами.
                GlobalFree(handle);
                return Err("Не удалось записать отчёт в буфер обмена".to_string());
            }
            Ok(())
        })();

        CloseClipboard();
        result
    }
}

#[cfg(not(windows))]
pub fn set_clipboard_text(_text: &str) -> Result<(), String> {
    Err("Буфер обмена доступен только в Windows".to_string())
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
