//! Не-Windows: Windows-функции — заглушки без побочных эффектов и ложного успеха.
//! Открытие папок, файлов, терминала и VS Code — рабочая переносимая альтернатива
//! на `xdg-open` / `x-terminal-emulator` / `code`, как было в приложении до выноса.

use std::path::Path;
#[cfg(not(windows))]
use std::process::{Command, Stdio};

pub(super) fn in_foreground() -> Option<bool> {
    None
}

pub(super) fn enabled(_: &str, _: &str) -> Option<bool> {
    None
}

pub(super) fn set(_: &str, _: &str, _: bool) -> Result<(), String> {
    Err("autostart is Windows only".to_owned())
}

pub(super) fn claim_instance(_prefix: &str, _config: &Path) -> crate::InstanceClaim {
    // Единственность не поддерживается — каждый запуск считает себя первым, как раньше.
    crate::InstanceClaim::Fresh
}

pub(super) fn listen_show(_prefix: &str, _config: &Path, _on_show: impl FnMut() -> bool + Send + 'static) {
    // Слушать некого: обратный вызов никогда не зовётся.
}

pub(super) fn activate_window(_pid: u32) -> bool {
    false
}

/// Команда без ожидания ввода: по окончании не ждём, программа живёт отдельно.
/// Под Windows эти функции не нужны (там свой бэкенд) — только не-Windows и тесты заглушек.
#[cfg(not(windows))]
fn command(program: &str, dir: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(dir).stdin(Stdio::null());
    cmd
}

#[cfg(not(windows))]
fn spawn(mut cmd: Command) -> Result<(), String> {
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub(super) fn open_folder(path: &Path) -> Result<(), String> {
    spawn(command("xdg-open", path).arg(path))
}

#[cfg(not(windows))]
pub(super) fn open_file(path: &Path) -> Result<(), String> {
    let dir = path.parent().unwrap_or(path);
    spawn(command("xdg-open", dir).arg(path))
}

#[cfg(not(windows))]
pub(super) fn open_terminal(path: &Path) -> Result<(), String> {
    spawn(command("x-terminal-emulator", path))
}

#[cfg(not(windows))]
pub(super) fn open_code(target: &Path, dir: &Path) -> Result<(), String> {
    spawn(command("code", dir).arg(target))
}

#[cfg(not(windows))]
pub(super) fn open_code_at(file: &Path, line: u32, col: u32, dir: &Path) -> Result<(), String> {
    let place = format!("{}:{line}:{col}", file.display());
    spawn(command("code", dir).args(["-g"]).arg(place))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn unsupported_is_not_disabled_or_successful() {
        assert_eq!(in_foreground(), None);
        assert_eq!(enabled("Example", "--tray"), None);
        for on in [false, true] {
            assert!(set("Example", "--tray", on).is_err());
        }
    }

    #[test]
    fn unsupported_never_claims_taken_or_listens_or_activates() {
        // Один и тот же путь — тем более разные: заглушка всегда «первый запуск».
        for config in [Path::new("anvil.toml"), Path::new("other/anvil.toml")] {
            assert_eq!(claim_instance("Example.App", config), crate::InstanceClaim::Fresh);
        }
        let called = Arc::new(AtomicBool::new(false));
        let seen = called.clone();
        listen_show("Example.App", Path::new("anvil.toml"), move || {
            seen.store(true, Ordering::Relaxed);
            true
        });
        assert!(!called.load(Ordering::Relaxed));
        assert!(!activate_window(0));
        assert!(!activate_window(std::process::id()));
    }
}
