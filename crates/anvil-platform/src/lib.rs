//! Системные интеграции. Имена приложений и политика уведомлений остаются у вызывающей стороны.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as backend;

// Linux и macOS пока используют общий ответ «не поддерживается».
#[cfg(any(not(windows), test))]
mod unsupported;
#[cfg(not(windows))]
use unsupported as backend;

/// Глобальная горячая клавиша: регистрация, смена и снятие в своём потоке ОС.
pub mod hotkey;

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
