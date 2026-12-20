//! Системные интеграции. Имена приложений и политика уведомлений остаются у вызывающей стороны.

#[cfg(feature = "credentials")]
pub mod credentials;
pub mod process;
pub mod storage;
use std::path::Path;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as backend;

// Linux и macOS пока используют общий ответ «не поддерживается» для Windows-функций.
// Открытие папок и файлов здесь — рабочая переносимая альтернатива (`xdg-open` и т.п.), не заглушка.
#[cfg(any(not(windows), test))]
mod unsupported;
#[cfg(not(windows))]
use unsupported as backend;

/// У текущего процесса есть видимое активное окно; `None` — ОС не поддерживается.
pub fn in_foreground() -> Option<bool> {
    backend::in_foreground()
}

/// Автозапуск текущего исполняемого файла с одним фиксированным флагом.
pub struct Autostart {
    name: &'static str,
    flag: &'static str,
}

impl Autostart {
    /// Имя записи и флаг задаёт приложение, а не пользовательская конфигурация.
    pub fn new(name: &'static str, flag: &'static str) -> Self {
        assert!(!name.is_empty() && !name.contains('\0'));
        assert!(!flag.is_empty() && !flag.contains(['\0', '"']) && !flag.contains(char::is_whitespace));
        Self { name, flag }
    }

    /// `None` — автозапуск на этой платформе не реализован.
    pub fn enabled(&self) -> Option<bool> {
        backend::enabled(self.name, self.flag)
    }

    /// Включить или выключить автозапуск для текущего пользователя.
    pub fn set(&self, on: bool) -> Result<(), String> {
        backend::set(self.name, self.flag, on)
    }
}

/// Имя объекта на один файл настроек: короткая устойчивая сводка от пути в нижнем регистре.
/// Префикс (имя приложения) задаёт вызывающая сторона; формат не меняется между версиями,
/// поэтому старая и новая сборки узнают друг друга. Одинаковый путь в разном регистре — одно имя.
pub fn instance_name(prefix: &str, config: &Path, what: &str) -> String {
    assert!(!prefix.is_empty() && !prefix.contains(['\0', '\\']));
    assert!(!what.is_empty() && !what.contains('\0'));
    // FNV-1a по пути в нижнем регистре: коротко и одинаково в каждом запуске.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in config.to_string_lossy().to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("Local\\{prefix}.{hash:016x}.{what}")
}

/// Чем кончилась попытка занять место единственного экземпляра на файл настроек.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceClaim {
    /// Экземпляров с этими настройками не было.
    Fresh,
    /// Прежний закрылся, пока ждали, — перезапуск (например, после обновления).
    Restarted,
    /// Такой экземпляр уже работает: ему сказано показаться, этому — выйти.
    Taken,
}

/// Занять место единственного экземпляра с именем от `config`. Если прежний закрывается
/// (перезапуск после обновления), подождать его до 5 с. На неподдерживаемых ОС всегда `Fresh`:
/// единственность там не гарантируется, как и раньше.
pub fn claim_instance(prefix: &str, config: &Path) -> InstanceClaim {
    backend::claim_instance(prefix, config)
}

/// Ждать, пока другой запуск попросит показаться; тогда звать `on_show`.
/// Вернул `false` — остановиться (например, получатель ушёл). На неподдерживаемых ОС
/// обратный вызов не зовётся и поток не запускается.
pub fn listen_show(prefix: &str, config: &Path, on_show: impl FnMut() -> bool + Send + 'static) {
    backend::listen_show(prefix, config, on_show)
}

/// Показать окно процесса `pid` поверх остальных: развернуть, если свёрнуто, и дать фокус.
/// `false` — видимого окна у процесса нет (например, программа спряталась в трей)
/// или активация на этой платформе не реализована.
pub fn activate_window(pid: u32) -> bool {
    backend::activate_window(pid)
}

/// Открыть папку в проводнике / файловом менеджере. Запускается отдельно и не ждётся.
pub fn open_folder(path: &Path) -> Result<(), String> {
    backend::open_folder(path)
}

/// Открыть файл программой по умолчанию (журнал `.log` — Блокнотом или тем, что назначено).
pub fn open_file(path: &Path) -> Result<(), String> {
    backend::open_file(path)
}

/// Терминал в папке: на Windows Windows Terminal, если он есть, иначе обычная консоль.
pub fn open_terminal(path: &Path) -> Result<(), String> {
    backend::open_terminal(path)
}

/// Открыть папку или файл в VS Code (`code` из PATH).
pub fn open_code(target: &Path, dir: &Path) -> Result<(), String> {
    backend::open_code(target, dir)
}

/// Открыть файл в VS Code на нужной строке: `code -g файл:строка:столбец`.
pub fn open_code_at(file: &Path, line: u32, col: u32, dir: &Path) -> Result<(), String> {
    backend::open_code_at(file, line, col, dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_names_follow_the_config_file() {
        let config = Path::new(r"C:\Users\me\AppData\Roaming\Anvil\anvil.toml");
        let same_other_case = Path::new(r"c:\users\me\appdata\roaming\anvil\anvil.toml");
        let other = Path::new(r"D:\dev\Anvil\target\debug\anvil.toml");
        let a = instance_name("AgitAngst.Anvil", config, "instance");
        assert_eq!(a, instance_name("AgitAngst.Anvil", same_other_case, "instance"));
        assert_ne!(a, instance_name("AgitAngst.Anvil", other, "instance"));
        assert!(a.starts_with("Local\\AgitAngst.Anvil.") && a.ends_with(".instance"));
        // Другой объект с тем же путём и другой префикс дают другие имена.
        assert_ne!(a, instance_name("AgitAngst.Anvil", config, "show"));
        assert_ne!(a, instance_name("Other.App", config, "instance"));
    }

    #[test]
    #[should_panic]
    fn empty_prefix_is_rejected() {
        let _ = instance_name("", Path::new("anvil.toml"), "instance");
    }
}
