//! Автозапуск текущего пользователя, проверка активного окна, единственный экземпляр
//! на файл настроек, активация окна чужого процесса и открытие папок и файлов.

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Где Диспетчер задач и «Параметры» отмечают, что автозапуск выключен.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

fn startup_command(flag: &str) -> Option<String> {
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
    let Some(expected) = startup_command(flag) else { return false };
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
    let data = if on { Some(wide(&startup_command(flag).ok_or("current_exe")?)) } else { None };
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

/// Создать событие «покажись» сразу при занятии места. Дескриптор нарочно живёт до конца
/// процесса. Если событие уже есть (мы новый владелец после перезапуска, а объект ещё не
/// уничтожен), `CreateEventW` вернёт его же — это не ошибка.
fn create_show_event(prefix: &str, canonical: &std::path::Path) -> Result<usize, String> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::Threading::CreateEventW;
    let name = wide(&crate::instance_name(prefix, canonical, "show"));
    // SAFETY: строка оканчивается нулём; событие с автосбросом, изначально не подано.
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if event.is_null() {
        // SAFETY: только чтение кода последней ошибки.
        let error = unsafe { GetLastError() };
        return Err(format!("show event: {error}"));
    }
    Ok(event as usize)
}

/// Сигналить владельцу «покажись». Владелец мог ещё не создать событие: новый создаёт его
/// при занятии места, а прежний egui — только при старте прослушивания; ранний повторный
/// запуск потому ждёт событие до 5 с, а не теряет активацию. Не дождались или сигнал не
/// прошёл — `Err`: активация не состоялась, и притворяться нечем.
fn signal_show(prefix: &str, canonical: &std::path::Path) -> Result<(), String> {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    let name = wide(&crate::instance_name(prefix, canonical, "show"));
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut last_error;
    loop {
        // SAFETY: строка оканчивается нулём и живёт до конца вызова.
        let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
        if !event.is_null() {
            // SAFETY: дескриптор только что открыт этим потоком; закрывается ниже.
            let signalled = unsafe { SetEvent(event) };
            let error = if signalled == 0 { unsafe { GetLastError() } } else { 0 };
            // SAFETY: дескриптор из OpenEventW выше, закрывается один раз.
            unsafe { CloseHandle(event) };
            return if signalled != 0 { Ok(()) } else { Err(format!("show event signal: {error}")) };
        }
        // SAFETY: только чтение кода последней ошибки.
        last_error = unsafe { GetLastError() };
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(format!("show event: {last_error}"))
}

pub(super) fn claim_instance(prefix: &str, config: &std::path::Path) -> Result<crate::InstanceClaim, String> {
    use crate::InstanceClaim;
    use windows_sys::Win32::Foundation::{
        ERROR_ALREADY_EXISTS, GetLastError, SetLastError, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
    let canonical = super::canonical_profile_path(config);
    let mutex_name = wide(&crate::instance_name(prefix, &canonical, "instance"));
    // SAFETY: только сброс кода последней ошибки перед созданием, чтобы успех отличался
    // от «объект уже был» надёжно, а не по остатку от прошлых вызовов этого потока.
    unsafe { SetLastError(0) };
    // SAFETY: строка оканчивается нулём; дескриптор мьютекса нарочно живёт до конца процесса —
    // Windows освободит его при выходе. Создатель владеет мьютексом сразу (bInitialOwner=1).
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr()) };
    // SAFETY: только чтение кода последней ошибки, сразу после создания.
    let created_error = unsafe { GetLastError() };
    if mutex.is_null() {
        return Err(format!("instance mutex: {created_error}"));
    }
    if created_error != ERROR_ALREADY_EXISTS {
        // Свежий владелец: событие «покажись» нужно уже сейчас, иначе повторный запуск
        // в первые мгновения (до прослушивания) потеряет активацию.
        create_show_event(prefix, &canonical)?;
        return Ok(InstanceClaim::Fresh);
    }
    // Место занято: сначала разбудить владельца, потом дождаться его конца (перезапуск
    // после обновления) или честно сказать `Taken`. Владелец умер, пока ждали событие, —
    // ожидание ниже вернёт `Restarted`, а неудавшийся сигнал уже не важен.
    let signalled = signal_show(prefix, &canonical);
    // SAFETY: дескриптор из CreateMutexW выше, не закрывается.
    let result = unsafe { WaitForSingleObject(mutex, 5000) };
    match result {
        WAIT_OBJECT_0 | WAIT_ABANDONED => {
            create_show_event(prefix, &canonical)?;
            Ok(InstanceClaim::Restarted)
        }
        WAIT_TIMEOUT => {
            signalled?;
            Ok(InstanceClaim::Taken)
        }
        result => {
            // WAIT_FAILED и всё прочее — ошибка ожидания, а не `Taken`.
            // SAFETY: только чтение кода последней ошибки.
            Err(format!("instance mutex wait {result}: {}", unsafe { GetLastError() }))
        }
    }
}

pub(super) fn listen_show(prefix: &str, config: &std::path::Path, mut on_show: impl FnMut() -> bool + Send + 'static) {
    use windows_sys::Win32::System::Threading::INFINITE;
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    let canonical = super::canonical_profile_path(config);
    // Событие обычно уже создано при занятии места и, возможно, уже подано ранним
    // повторным запуском: автосброс хранит сигнал до первого ожидания, поэтому первый
    // же `WaitForSingleObject` потока ниже сразу позовёт `on_show`.
    let event = match create_show_event(prefix, &canonical) {
        Ok(event) => event,
        Err(error) => {
            eprintln!("instance listen: {error}");
            return;
        }
    };
    let spawned = std::thread::Builder::new().name("instance-show".into()).spawn(move || {
        loop {
            // SAFETY: дескриптор из CreateEventW выше, не закрывается.
            let result = unsafe { WaitForSingleObject(event as _, INFINITE) };
            if result != 0 || !on_show() {
                break;
            }
        }
    });
    if let Err(error) = spawned {
        eprintln!("instance listen: thread: {error}");
    }
}

/// Показать окно процесса поверх остальных: развернуть, если свёрнуто, и дать фокус.
/// `false` — видимого окна у процесса нет (например, программа спряталась в трей).
pub(super) fn activate_window(pid: u32) -> bool {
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
        // SAFETY: `data` — указатель на `Search` из кадра `activate_window`, живой всё время обхода.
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

/// Спрятать окно по `HWND`: уходит с экрана, задача/фон не останавливаются.
/// Успех — окно после вызова действительно не видно: `ShowWindow` возвращает
/// прежнюю видимость, поэтому одного его `!= 0` мало (уже спрятанное — не отказ).
pub(super) fn hide_window(hwnd: isize) -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible, SW_HIDE, ShowWindow};
    if hwnd == 0 {
        return false;
    }
    // SAFETY: `hwnd` — обработчик от вызывающей стороны (свой HWND окна);
    // живой ли он на самом деле, проверяет `IsWindow` до любого изменения.
    unsafe {
        let hwnd = hwnd as HWND;
        IsWindow(hwnd) != 0 && {
            ShowWindow(hwnd, SW_HIDE);
            IsWindowVisible(hwnd) == 0
        }
    }
}

/// Показать окно по `HWND`; свёрнутое (iconic) сначала разворачивается.
pub(super) fn show_window(hwnd: isize) -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindow, IsWindowVisible, SW_RESTORE, SW_SHOW, ShowWindow,
    };
    if hwnd == 0 {
        return false;
    }
    // SAFETY: как в `hide_window` — `IsWindow` отсекает мёртвые обработчики.
    unsafe {
        let hwnd = hwnd as HWND;
        IsWindow(hwnd) != 0 && {
            ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
            IsWindowVisible(hwnd) != 0
        }
    }
}

/// Команда без мелькающего окна консоли и ожидания ввода: запускается отдельно и не ждётся.
fn command(program: &str, dir: &std::path::Path) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = std::process::Command::new(program);
    cmd.current_dir(dir).stdin(std::process::Stdio::null());
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn spawn(cmd: &mut std::process::Command) -> Result<(), String> {
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub(super) fn open_folder(path: &std::path::Path) -> Result<(), String> {
    spawn(command("explorer.exe", path).arg(path))
}

pub(super) fn open_file(path: &std::path::Path) -> Result<(), String> {
    let dir = path.parent().unwrap_or(path);
    // Проводник открывает файл назначенной программой; через cmd `&` или `%` в пути ломали бы команду.
    spawn(command("explorer.exe", dir).arg(path))
}

pub(super) fn open_terminal(path: &std::path::Path) -> Result<(), String> {
    if command("wt.exe", path).arg("-d").arg(path).spawn().is_ok() {
        return Ok(());
    }
    // `start` открывает консоли собственное окно, а сам cmd окна не показывает.
    spawn(command("cmd.exe", path).args(["/C", "start", "", "cmd.exe"]))
}

pub(super) fn open_code(target: &std::path::Path, dir: &std::path::Path) -> Result<(), String> {
    // На Windows `code` — это code.cmd, поэтому через cmd.
    spawn(command("cmd.exe", dir).arg("/C").arg("code").arg(target))
}

pub(super) fn open_code_at(file: &std::path::Path, line: u32, col: u32, dir: &std::path::Path) -> Result<(), String> {
    let place = format!("{}:{line}:{col}", file.display());
    spawn(command("cmd.exe", dir).args(["/C", "code", "-g"]).arg(place))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InstanceClaim;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    #[test]
    fn zero_and_dead_window_handles_are_refused() {
        // Нулевой обработчик — отказ без Win32-вызова; случайный указатель — отказ
        // после `IsWindow`, окно процесса тест не трогает.
        assert!(!hide_window(0));
        assert!(!show_window(0));
        assert!(!hide_window(1));
        assert!(!show_window(1));
    }

    const HOLDER_CONFIG: &str = "ANVIL_PLATFORM_TEST_HOLDER_CONFIG";
    const HOLDER_READY: &str = "ANVIL_PLATFORM_TEST_HOLDER_READY";
    const HOLDER_RELEASE: &str = "ANVIL_PLATFORM_TEST_HOLDER_RELEASE";
    const PREFIX: &str = "AnvilPlatformTest";

    fn wait_for_file(path: &Path, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if path.exists() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        path.exists()
    }

    fn wait_child(child: &mut std::process::Child, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
                _ => return false,
            }
        }
    }

    /// Два настоящих процесса: второй с тем же путём настроек получает `Taken`,
    /// с другим путём — `Fresh`. Этот же тест в дочернем процессе (метки в окружении)
    /// занимает место и ждёт освобождения, поэтому фильтр по имени запускает только его.
    #[test]
    fn two_processes_same_and_different_config_paths() {
        if let Ok(config) = std::env::var(HOLDER_CONFIG) {
            assert_eq!(claim_instance(PREFIX, Path::new(&config)), Ok(InstanceClaim::Fresh));
            let ready = PathBuf::from(std::env::var(HOLDER_READY).unwrap());
            std::fs::write(&ready, "").unwrap();
            let release = PathBuf::from(std::env::var(HOLDER_RELEASE).unwrap());
            let _ = wait_for_file(&release, Duration::from_secs(120));
            return;
        }

        let nanos = std::time::SystemTime::now().elapsed().unwrap_or_default().as_nanos();
        let unique = format!("anvil-platform-test-{}-{nanos}", std::process::id());
        let dir = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&dir).unwrap();
        let same = dir.join("anvil.toml");
        let other = dir.join("other.toml");
        let ready = dir.join("ready");
        let release = dir.join("release");

        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--nocapture", "--test-threads=1", "two_processes"])
            .env(HOLDER_CONFIG, &same)
            .env(HOLDER_READY, &ready)
            .env(HOLDER_RELEASE, &release)
            .spawn()
            .unwrap();

        let holder_ready = wait_for_file(&ready, Duration::from_secs(30));
        let holder_alive = matches!(child.try_wait(), Ok(None));
        let same_claim = holder_ready.then(|| claim_instance(PREFIX, &same));
        let other_claim = holder_ready.then(|| claim_instance(PREFIX, &other));

        let _ = std::fs::write(&release, "");
        let holder_exited = wait_child(&mut child, Duration::from_secs(30));
        if !holder_exited {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&dir);

        assert!(holder_ready, "holder process did not claim the instance");
        assert!(holder_alive, "holder process exited before the claims");
        assert_eq!(same_claim, Some(Ok(InstanceClaim::Taken)));
        assert_eq!(other_claim, Some(Ok(InstanceClaim::Fresh)));
        assert!(holder_exited, "holder process did not exit on release");
    }
}
