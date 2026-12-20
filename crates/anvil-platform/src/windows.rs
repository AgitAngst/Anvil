//! Автозапуск текущего пользователя и проверка активного окна.

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Где Диспетчер задач и «Параметры» отмечают, что автозапуск выключен.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

fn command(flag: &str) -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" {flag}", exe.display()))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Сырые байты значения в `HKCU`; `None` — значения нет или не прочитать.
fn read(key: &str, value: &str, kind: windows_sys::Win32::System::Registry::REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegGetValueW};
    let (key, value) = (wide(key), wide(value));
    let mut buf = vec![0u8; 2048];
    let mut size = buf.len() as u32;
    // SAFETY: буфер и его размер в байтах переданы вместе; строки оканчиваются нулём.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            kind,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (status == 0).then(|| {
        buf.truncate(size as usize);
        buf
    })
}

pub(super) fn enabled(name: &str, flag: &str) -> Option<bool> {
    Some(is_enabled(name, flag))
}

fn is_enabled(name: &str, flag: &str) -> bool {
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_BINARY, RRF_RT_REG_SZ};
    let Some(expected) = command(flag) else { return false };
    let Some(bytes) = read(RUN, name, RRF_RT_REG_SZ) else { return false };
    let words: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    if !String::from_utf16_lossy(&words).trim_end_matches('\0').eq_ignore_ascii_case(&expected) {
        return false;
    }
    // Выключили в Диспетчере задач или в «Параметрах»: значение в `Run` остаётся, а в
    // `StartupApproved` первый байт нечётный (01, 03, 07 — выключено).
    !read(APPROVED, name, RRF_RT_REG_BINARY).is_some_and(|b| b.first().is_some_and(|x| x & 1 == 1))
}

/// Включить или выключить.
pub(super) fn set(name: &str, flag: &str, on: bool) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{REG_SZ, RegDeleteValueW, RegSetValueExW};
    let value = wide(name);
    let data = if on { Some(wide(&command(flag).ok_or("current_exe")?)) } else { None };
    with_key(RUN, |key| match &data {
        // SAFETY: ключ открыт; строки оканчиваются нулём и живут до конца вызова.
        Some(data) => unsafe {
            RegSetValueExW(key, value.as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32)
        },
        // Значения и так нет — выключено.
        // SAFETY: ключ открыт; строка оканчивается нулём.
        None => match unsafe { RegDeleteValueW(key, value.as_ptr()) } {
            2 => 0,
            status => status,
        },
    })?;
    // Отметку «выключено» из Диспетчера задач — прочь: иначе включённое здесь не сработает.
    // Нет ключа или значения — и не было отметки.
    // SAFETY: ключ открыт; строка оканчивается нулём.
    let cleared = with_key(APPROVED, |key| match unsafe { RegDeleteValueW(key, value.as_ptr()) } {
        2 => 0,
        status => status,
    });
    match cleared {
        Err(e) if on && e != "registry: 2" => Err(e),
        _ => Ok(()),
    }
}

/// Открыть ключ `HKCU` на запись и сделать с ним `f` (он вернёт код ошибки Windows).
fn with_key(name: &str, f: impl FnOnce(windows_sys::Win32::System::Registry::HKEY) -> u32) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, RegCloseKey, RegOpenKeyExW};
    let name = wide(name);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: строка оканчивается нулём; ключ закрывается сразу после `f`.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, name.as_ptr(), 0, KEY_SET_VALUE, &mut key) };
    if status != 0 {
        return Err(format!("registry: {status}"));
    }
    let status = f(key);
    // SAFETY: ключ открыт выше.
    unsafe { RegCloseKey(key) };
    if status == 0 { Ok(()) } else { Err(format!("registry: {status}")) }
}

pub(super) fn system_is_russian() -> bool {
    // SAFETY: только возвращает LANGID, указателей нет.
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    super::primary_language_is_russian(id)
}

pub(super) fn local_components(timestamp: i64) -> super::LocalComponents {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = ((timestamp.max(0) as u64) + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    // SAFETY: обе функции пишут только в переданные структуры; часовой пояс — текущий (null).
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut here: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&ft, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut here) == 0
        {
            return super::LocalComponents { day: 0, month: 0, hour: 0, minute: 0 };
        }
        super::LocalComponents { day: here.wDay, month: here.wMonth, hour: here.wHour, minute: here.wMinute }
    }
}

pub(super) fn apply_child_options(cmd: &mut std::process::Command, opts: super::ChildOptions) {
    use std::os::windows::process::CommandExt;
    let flags = super::child_creation_flags(opts);
    if flags != 0 {
        cmd.creation_flags(flags);
    }
}

pub(super) fn in_foreground() -> Option<bool> {
    use windows_sys::Win32::System::Console::GetConsoleWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };
    let mut pid = 0u32;
    // SAFETY: единственный выходной указатель — на локальный pid.
    unsafe {
        let window = GetForegroundWindow();
        // Консоль и скрытое окно трея не считаются активным окном приложения.
        if window.is_null() || window == GetConsoleWindow() || IsIconic(window) != 0 || IsWindowVisible(window) == 0 {
            return Some(false);
        }
        GetWindowThreadProcessId(window, &mut pid);
    }
    Some(pid == std::process::id())
}
