//! Один Anvil на один `anvil.toml`: крестик прячет окно в трей, и повторный запуск (ярлык, «Пуск»)
//! не должен поднимать второй Anvil со вторым значком и занятым сочетанием — он показывает первый и
//! выходит. После обновления новая версия ждёт, пока прежняя закроется.
//!
//! Имена объектов — по пути к `anvil.toml`: переносной Anvil и установленный друг другу не мешают.
//! Системную часть (мьютекс и событие «покажись») выполняет `anvil-platform`; здесь — префикс
//! приложения и мост в канал трея.

use std::path::Path;
#[cfg(windows)]
use std::sync::mpsc::Sender;

const PREFIX: &str = "AgitAngst.Anvil";

/// Имя для объектов Windows: одно на файл настроек. Формат задаёт `anvil-platform` и не меняется.
/// Живой путь к имени строит платформа; обёртка нужна тесту формата и префикса приложения.
#[allow(dead_code)]
fn name(config: &Path, what: &str) -> String {
    anvil_platform::instance_name(PREFIX, config, what)
}

/// Чем кончилась попытка занять место.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// Anvil с этими настройками не работал.
    Fresh,
    /// Прежний закрылся, пока ждали, — перезапуск (после обновления).
    #[cfg_attr(not(windows), allow(dead_code))]
    Restarted,
    /// Anvil с этими настройками уже работает: ему сказано показаться, этому — выйти.
    #[cfg_attr(not(windows), allow(dead_code))]
    Taken,
}

impl From<anvil_platform::InstanceClaim> for Claim {
    fn from(claim: anvil_platform::InstanceClaim) -> Self {
        match claim {
            anvil_platform::InstanceClaim::Fresh => Claim::Fresh,
            anvil_platform::InstanceClaim::Restarted => Claim::Restarted,
            anvil_platform::InstanceClaim::Taken => Claim::Taken,
        }
    }
}

/// Занять место. Если прежний закрывается (перезапуск после обновления), подождать его до 5 с.
pub fn claim(config: &Path) -> Claim {
    anvil_platform::claim_instance(PREFIX, config).into()
}

/// Ждать, пока второй запуск попросит показаться; тогда — `Show` в канал трея и разбудить окно.
#[cfg(windows)]
pub fn listen(config: &Path, tx: Sender<crate::tray::Request>, wake: crate::wake::Wake) {
    anvil_platform::listen_show(PREFIX, config, move || {
        let shown = tx.send(crate::tray::Request::Show).is_ok();
        if shown {
            wake();
        }
        shown
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_config_file() {
        let a = name(Path::new(r"C:\Users\me\AppData\Roaming\Anvil\anvil.toml"), "instance");
        let b = name(Path::new(r"c:\users\me\appdata\roaming\anvil\anvil.toml"), "instance");
        let c = name(Path::new(r"D:\dev\Anvil\target\debug\anvil.toml"), "instance");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.starts_with("Local\\AgitAngst.Anvil.") && a.ends_with(".instance"));
    }
}
