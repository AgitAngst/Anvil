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

/// У текущего процесса есть видимое активное окно; `None` — ОС не поддерживается.
pub fn in_foreground() -> Option<bool> {
    backend::in_foreground()
}

/// День, месяц, часы и минуты в местном времени. На неподдерживаемой ОС — запасной путь по UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalComponents {
    pub day: u16,
    pub month: u16,
    pub hour: u16,
    pub minute: u16,
}

/// Системный язык интерфейса — русский. На Windows — по `GetUserDefaultUILanguage`,
/// на прочих ОС — по `LC_ALL`/`LC_MESSAGES`/`LANG` (первый непустой).
pub fn system_is_russian() -> bool {
    backend::system_is_russian()
}

/// Местное время момента `timestamp` (секунды Unix).
pub fn local_components(timestamp: i64) -> LocalComponents {
    backend::local_components(timestamp)
}

/// Настройка дочернего процесса вызывающей стороны. На Windows — флаги создания;
/// на прочих ОС флагов нет, настройка ничего не меняет.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChildOptions {
    /// Без мелькающего окна консоли (`CREATE_NO_WINDOW`).
    pub hide_window: bool,
    /// Отдельная группа процессов (`CREATE_NEW_PROCESS_GROUP`).
    pub new_process_group: bool,
    /// Отсоединённый процесс (`DETACHED_PROCESS`).
    pub detached: bool,
}

impl ChildOptions {
    /// Тихая команда без окна консоли — обычный случай для служебных запусков.
    pub const fn hidden() -> Self {
        Self { hide_window: true, new_process_group: false, detached: false }
    }
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(not(windows))]
const CREATE_NO_WINDOW: u32 = 0;
#[cfg(not(windows))]
const CREATE_NEW_PROCESS_GROUP: u32 = 0;
#[cfg(not(windows))]
const DETACHED_PROCESS: u32 = 0;

/// Биты флагов создания процесса для `opts` (на Windows; вне её — ноль).
pub fn child_creation_flags(opts: ChildOptions) -> u32 {
    let mut flags = 0;
    if opts.hide_window {
        flags |= CREATE_NO_WINDOW;
    }
    if opts.new_process_group {
        flags |= CREATE_NEW_PROCESS_GROUP;
    }
    if opts.detached {
        flags |= DETACHED_PROCESS;
    }
    flags
}

/// Применить `opts` к команде. На Windows ставит флаги создания, иначе ничего не делает.
pub fn apply_child_options(cmd: &mut std::process::Command, opts: ChildOptions) {
    backend::apply_child_options(cmd, opts);
}

/// Младшие 10 бит LANGID — основной язык; 0x19 — русский.
#[cfg(any(windows, test))]
pub(crate) fn primary_language_is_russian(id: u16) -> bool {
    id & 0x3FF == 0x19
}

/// Тег locale по-русски: `ru`, `ru_RU.UTF-8` и т. п.
#[cfg(any(not(windows), test))]
pub(crate) fn language_tag_is_russian(tag: &str) -> bool {
    tag.starts_with("ru")
}

/// Русский? По первому непустому значению из списка приоритетных переменных среды.
#[cfg(any(not(windows), test))]
pub(crate) fn choose_russian<'a>(values: impl IntoIterator<Item = Option<&'a str>>) -> bool {
    values.into_iter().flatten().find(|v| !v.is_empty()).is_some_and(language_tag_is_russian)
}

/// Компоненты по UTC: переносимый запасной путь без ОС (алгоритм Говарда Хиннанта).
#[cfg(any(not(windows), test))]
pub(crate) fn utc_components(timestamp: i64) -> LocalComponents {
    let secs = timestamp.max(0);
    let days = secs / 86_400;
    let (h, m) = ((secs % 86_400) / 3600, (secs % 3600) / 60);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    LocalComponents { day: d as u16, month: month as u16, hour: h as u16, minute: m as u16 }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langid_primary_language() {
        assert!(primary_language_is_russian(0x0419)); // ru_RU
        assert!(primary_language_is_russian(0x0819)); // другой под-язык того же языка
        assert!(primary_language_is_russian(0x0019));
        assert!(!primary_language_is_russian(0x0409)); // en_US
        assert!(!primary_language_is_russian(0x0009));
        assert!(!primary_language_is_russian(0));
    }

    #[test]
    fn locale_tags() {
        assert!(language_tag_is_russian("ru"));
        assert!(language_tag_is_russian("ru_RU.UTF-8"));
        assert!(!language_tag_is_russian("en_US"));
        assert!(!language_tag_is_russian("r"));
        assert!(!language_tag_is_russian(""));
        // Первый непустой в приоритете решает; пустые и отсутствующие пропускаются.
        assert!(choose_russian([None, Some(""), Some("ru_RU.UTF-8")]));
        assert!(!choose_russian([Some("en_US"), Some("ru_RU")]));
        assert!(!choose_russian([None, Some("")]));
    }

    #[test]
    fn utc_components_fixed() {
        let at = |ts| utc_components(ts);
        assert_eq!(at(0), LocalComponents { day: 1, month: 1, hour: 0, minute: 0 });
        assert_eq!(at(-5), at(0)); // до эпохи — как ноль, без паники
        assert_eq!(at(86_400), LocalComponents { day: 2, month: 1, hour: 0, minute: 0 });
        // 2024-02-29 00:00 UTC (високосный день) и 2023-11-14 22:13 UTC.
        assert_eq!(at(1_709_164_800), LocalComponents { day: 29, month: 2, hour: 0, minute: 0 });
        assert_eq!(at(1_700_000_000), LocalComponents { day: 14, month: 11, hour: 22, minute: 13 });
        let c = at(1_700_000_000 % 86_400);
        assert_eq!((c.hour, c.minute), (22, 13));
    }

    #[test]
    fn child_flags_per_platform() {
        assert_eq!(child_creation_flags(ChildOptions::default()), 0);
        #[cfg(windows)]
        {
            assert_eq!(child_creation_flags(ChildOptions::hidden()), 0x0800_0000);
            assert_eq!(
                child_creation_flags(ChildOptions { hide_window: true, new_process_group: true, detached: true }),
                0x0800_0000 | 0x200 | 0x8
            );
            assert_eq!(child_creation_flags(ChildOptions { new_process_group: true, ..Default::default() }), 0x200);
        }
        #[cfg(not(windows))]
        {
            // Флагов создания у std::process вне Windows нет — любая настройка даёт ноль.
            let all = ChildOptions { hide_window: true, new_process_group: true, detached: true };
            assert_eq!(child_creation_flags(all), 0);
            assert_eq!(child_creation_flags(ChildOptions::hidden()), 0);
        }
    }
}
