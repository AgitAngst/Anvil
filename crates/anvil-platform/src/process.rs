//! Какие программы сейчас запущены: имя exe → процессы.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
#[cfg(windows)]
use std::process::Stdio;
#[cfg(not(windows))]
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub pid: u32,
    /// Полный путь к exe, если Windows его отдала.
    pub path: Option<PathBuf>,
    /// Когда процесс запущен, секунды Unix — для «работает · 2 ч 14 мин».
    pub started: Option<i64>,
}

/// Снимок процессов. Ключ — имя exe без `.exe`, в нижнем регистре.
pub type Snapshot = HashMap<String, Vec<Running>>;

pub fn key(name: &str) -> String {
    name.trim_end_matches(".exe").to_lowercase()
}

#[cfg(windows)]
pub fn snapshot() -> Snapshot {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    let mut out = Snapshot::new();
    // SAFETY: обычный обход снимка Toolhelp; буферы и размеры заданы явно, дескрипторы закрываются.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            let pid = entry.th32ProcessID;
            let mut path = None;
            let mut started = None;
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !handle.is_null() {
                let mut buf = [0u16; 1024];
                let mut size = buf.len() as u32;
                if QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut size) != 0 {
                    path = Some(PathBuf::from(String::from_utf16_lossy(&buf[..size as usize])));
                }
                let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
                let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
                if GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) != 0 {
                    started = unix_from_filetime(created);
                }
                CloseHandle(handle);
            }
            out.entry(key(&name)).or_default().push(Running { pid, path, started });
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    out
}

/// FILETIME (сотни наносекунд с 1601 года) → секунды Unix.
#[cfg(windows)]
fn unix_from_filetime(ft: windows_sys::Win32::Foundation::FILETIME) -> Option<i64> {
    let ticks = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
    // 11 644 473 600 с между 1601-01-01 и 1970-01-01.
    let secs = (ticks / 10_000_000) as i64 - 11_644_473_600;
    (ticks != 0 && secs > 0).then_some(secs)
}

/// Показать окно процесса поверх остальных: развернуть, если свёрнуто, и дать фокус.
/// `false` — видимого окна у процесса нет (например, программа спряталась в трей).
#[cfg(windows)]
pub fn focus_window(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
        SetForegroundWindow, ShowWindow,
    };

    struct Search {
        pid: u32,
        found: HWND,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` — указатель на `Search` из кадра `focus_window`, живой всё время обхода.
        let search = unsafe { &mut *(data as *mut Search) };
        let mut owner_pid = 0u32;
        // SAFETY: обычные запросы к окну, которое нам дал EnumWindows.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut owner_pid);
            if owner_pid == search.pid && IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() {
                search.found = hwnd;
                return 0;
            }
        }
        1
    }

    let mut search = Search { pid, found: std::ptr::null_mut() };
    // SAFETY: колбэк получает указатель на `search`, который живёт до конца вызова.
    unsafe {
        EnumWindows(Some(visit), &mut search as *mut Search as LPARAM);
        if search.found.is_null() {
            return false;
        }
        if IsIconic(search.found) != 0 {
            ShowWindow(search.found, SW_RESTORE);
        }
        SetForegroundWindow(search.found) != 0
    }
}

#[cfg(not(windows))]
pub fn focus_window(_pid: u32) -> bool {
    false
}

/// Вне Windows Anvil пока не следит за процессами.
#[cfg(not(windows))]
pub fn snapshot() -> Snapshot {
    Snapshot::new()
}

/// Жив ли процесс.
pub fn alive(pid: u32) -> bool {
    !wait_exit(pid, std::time::Duration::ZERO)
}

/// Дождаться, пока процесс завершится. `true` — завершился (или его уже нет).
#[cfg(windows)]
pub fn wait_exit(pid: u32, timeout: std::time::Duration) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: дескриптор открывается только на ожидание и закрывается.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return missing_process(std::io::Error::last_os_error());
        }
        let result = WaitForSingleObject(handle, timeout.as_millis().min(u32::MAX as u128) as u32);
        CloseHandle(handle);
        result == windows_sys::Win32::Foundation::WAIT_OBJECT_0
    }
}

#[cfg(windows)]
fn missing_process(error: std::io::Error) -> bool {
    // Отказ доступа не означает, что процесс завершился.
    error.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_INVALID_PARAMETER as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn denied_handle_does_not_confirm_exit() {
        assert!(!missing_process(std::io::Error::from_raw_os_error(5)));
        assert!(missing_process(std::io::Error::from_raw_os_error(87)));
        assert!(!wait_exit(std::process::id(), std::time::Duration::ZERO));
        assert!(!same_process(std::process::id(), 0));
    }

    #[test]
    fn refuse_process_group_zero() {
        assert!(force_stop(0).is_err());
    }
}

#[cfg(not(windows))]
pub fn wait_exit(pid: u32, timeout: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    let path = std::path::PathBuf::from(format!("/proc/{pid}"));
    while path.exists() {
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    true
}

#[cfg(windows)]
pub fn prepare_launch(cmd: &mut Command, tracked: bool, hidden: bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Вывод уходит в файл (служба, сборка из кода) — окна консоли не нужно, а своя консоль есть:
    // туда придёт Ctrl+Break. Оконной программе флаг не мешает. Без метки — как в 0.2:
    // консольная программа получает окно.
    let flags = match (tracked, hidden) {
        (true, true) => CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP,
        (true, false) => CREATE_NEW_PROCESS_GROUP,
        (false, _) => CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP,
    };
    cmd.creation_flags(flags);
}

#[cfg(not(windows))]
pub fn prepare_launch(_: &mut Command, _: bool, _: bool) {}

/// Жив ли процесс `pid`, запущенный в `started` (секунды Unix, ±3 с). PID после выхода программы
/// может достаться другому процессу — его трогать нельзя.
#[cfg(windows)]
pub fn same_process(pid: u32, started: i64) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: дескриптор открывается на чтение сведений и ожидание и закрывается.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // Вышедший процесс ещё открывается, пока кто-то держит его дескриптор, — живой ли, спросить отдельно.
        let alive = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        let same = alive && GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) != 0 && {
            let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
            let secs = (ticks / 10_000_000) as i64 - 11_644_473_600;
            (secs - started).abs() <= 3
        };
        CloseHandle(handle);
        same
    }
}

#[cfg(not(windows))]
pub fn same_process(pid: u32, _started: i64) -> bool {
    alive(pid)
}

#[cfg(windows)]
pub fn wait_same(pid: u32, started: i64, mut every_10s: impl FnMut()) -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        WaitForSingleObject,
    };
    // SAFETY: дескриптор открывается на ожидание и чтение сведений и закрывается в конце.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let same = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) != 0 && {
            let ticks = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
            let secs = (ticks / 10_000_000) as i64 - 11_644_473_600;
            (secs - started).abs() <= 3
        };
        let code = if same {
            every_10s();
            while WaitForSingleObject(handle, 10_000) == WAIT_TIMEOUT {
                every_10s();
            }
            let mut code = 0u32;
            (GetExitCodeProcess(handle, &mut code) != 0).then_some(code)
        } else {
            None
        };
        CloseHandle(handle);
        code
    }
}

#[cfg(not(windows))]
pub fn wait_same(pid: u32, _started: i64, mut every_10s: impl FnMut()) -> Option<u32> {
    while !wait_exit(pid, Duration::from_secs(10)) {
        every_10s();
    }
    None
}

/// Мягко остановить: окну — «закройся» (как крестиком), консольной службе — Ctrl+Break.
/// Ctrl+Break посылает маленький помощник (`anvil --ctrl-break <pid>`): чтобы дотянуться до чужой
/// консоли, к ней надо присоединиться, а у отладочного Anvil своя консоль.
pub fn soft_stop(pid: u32, service: bool) {
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        if service && let Ok(me) = std::env::current_exe() {
            let _ = Command::new(me)
                .args(["--ctrl-break", &pid.to_string()])
                .creation_flags(DETACHED_PROCESS)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            return;
        }
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = service;
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
}

/// Остановить принудительно — вместе с дочерними процессами.
pub fn force_stop(pid: u32) -> Result<(), String> {
    if pid == 0 {
        return Err("invalid process id".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() || !alive(pid) {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
        }
    }
    #[cfg(not(windows))]
    {
        let status = Command::new("kill").args(["-9", &pid.to_string()]).status().map_err(|e| e.to_string())?;
        if status.success() { Ok(()) } else { Err(format!("kill: {status}")) }
    }
}

/// Помощник: послать Ctrl+Break группе процессов `pid` (служба запущена своей группой). Зовётся
/// из `main` при `--ctrl-break <pid>`; своей консоли у помощника нет.
#[cfg(windows)]
pub fn ctrl_break(pid: u32) -> bool {
    use windows_sys::Win32::System::Console::{
        AttachConsole, CTRL_BREAK_EVENT, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler,
    };
    // SAFETY: помощник только присоединяется к чужой консоли, глушит сигнал для себя и посылает его.
    unsafe {
        FreeConsole();
        if AttachConsole(pid) == 0 {
            return false;
        }
        SetConsoleCtrlHandler(None, 1);
        let ok = GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) != 0;
        FreeConsole();
        ok
    }
}
