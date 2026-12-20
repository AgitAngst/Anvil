//! Системные интеграции. Имена приложений и политика уведомлений остаются у вызывающей стороны.

use std::path::Path;
#[cfg(any(windows, test))]
use std::path::PathBuf;

#[cfg(feature = "credentials")]
pub mod credentials;
pub mod notification;
pub mod process;
pub mod storage;
pub mod tray;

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

/// Глобальная горячая клавиша: регистрация, смена и снятие в своём потоке ОС.
pub mod hotkey;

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

/// Канонический путь профиля для ключа экземпляра: один файл — один путь, как бы его ни написали.
/// Файл или его папка канонизируются (симлинки, соединительные точки, короткие имена 8.3,
/// относительный путь и `.`/`..` разрешаются файловой системой); файла ещё может не быть —
/// тогда канонизируется папка. Не существует и папка — лексический абсолютный путь без обращений
/// к ФС: относительный и абсолютный варианты одного запуска всё равно совпадут. Префикс
/// `\\?\` убирается, чтобы обычный абсолютный путь хэшировался так же, как прежний egui
/// (иначе старая и новая сборки не узнали бы друг друга).
#[cfg(any(windows, test))]
#[allow(dead_code)]
pub(crate) fn canonical_profile_path(config: &Path) -> PathBuf {
    if let Ok(path) = std::fs::canonicalize(config) {
        return strip_verbatim(path);
    }
    if let Some(name) = config.file_name()
        && let Some(parent) = config.parent()
        && !parent.as_os_str().is_empty()
        && let Ok(parent) = std::fs::canonicalize(parent)
    {
        return strip_verbatim(parent.join(name));
    }
    strip_verbatim(lexical_absolute_path(config))
}

/// Лексический абсолютный путь: относительный — от текущего каталога, `.` и `..` свёрнуты
/// без касания файловой системы (запасной путь, когда канонизировать нечего).
#[cfg(any(windows, test))]
#[allow(dead_code)]
fn lexical_absolute_path(config: &Path) -> PathBuf {
    let absolute = if config.is_absolute() {
        config.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(config)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component.as_os_str()),
        }
    }
    normalized
}

/// Убрать префикс расширенной длины `\\?\` (и `\\?\UNC\` → `\\`), который добавляет
/// `canonicalize` на Windows: для обычного пути строка не должна отличаться от прежней.
#[cfg(any(windows, test))]
#[allow(dead_code)]
fn strip_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix("\\\\?\\UNC\\") {
            return PathBuf::from(format!("\\\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix("\\\\?\\") {
            return PathBuf::from(rest);
        }
    }
    path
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

/// Занять место единственного экземпляра с именем от `config`. Ключ строится от
/// канонического пути (см. `canonical_profile_path`), поэтому относительный путь, алиасы
/// и другой регистр того же файла дают тот же экземпляр, а для обычного абсолютного пути
/// имя совпадает с прежним egui. Если прежний закрывается (перезапуск после обновления),
/// подождать его до 5 с. Ошибка создания объектов или ожидания — `Err`, а не молчаливый
/// `Fresh`: вызывающая сторона не должна поднимать второго владельца. На неподдерживаемых
/// ОС всегда `Ok(Fresh)`: единственность там не гарантируется, как и раньше.
pub fn claim_instance(prefix: &str, config: &Path) -> Result<InstanceClaim, String> {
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

/// Спрятать окно по его сырому обработчику (`HWND` на Windows, как `isize`):
/// окно уходит с экрана и с панели задач, процесс и его фоновая работа живут.
/// `false` — окна нет (нулевой или чужой обработчик) или платформа не поддерживает;
/// вызывающая сторона не должна считать окно спрятанным.
pub fn hide_window(hwnd: isize) -> bool {
    backend::hide_window(hwnd)
}

/// Показать окно по его сырому обработчику: свёрнутое разворачивается.
/// `false` — окна нет или платформа не поддерживает.
pub fn show_window(hwnd: isize) -> bool {
    backend::show_window(hwnd)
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

    #[test]
    fn profile_paths_unify_alias_spellings() {
        // Файла ещё нет: канонизируется папка (она существует вместе с вложенной для `..`).
        let nanos = std::time::SystemTime::now().elapsed().unwrap_or_default().as_nanos();
        let dir = std::env::temp_dir().join(format!("anvil-profile-path-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let plain = dir.join("anvil.toml");
        let dotted = dir.join(".").join("anvil.toml");
        let nested = dir.join("sub").join("..").join("anvil.toml");
        let upper = PathBuf::from(plain.to_string_lossy().to_uppercase());
        let canonical = canonical_profile_path(&plain);
        assert_eq!(canonical_profile_path(&dotted), canonical);
        assert_eq!(canonical_profile_path(&nested), canonical);
        // Регистр: путь может отличаться написанием, имя объекта — нет (хэш в нижнем регистре).
        assert_eq!(
            instance_name("AgitAngst.Anvil", &canonical_profile_path(&upper), "instance"),
            instance_name("AgitAngst.Anvil", &canonical, "instance")
        );
        // Относительное имя — тот же файл, что абсолютное от текущего каталога.
        let relative = Path::new("anvil.toml");
        let from_cwd = std::env::current_dir().unwrap().join("anvil.toml");
        assert_eq!(canonical_profile_path(relative), canonical_profile_path(&from_cwd));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn verbatim_prefix_is_stripped() {
        // Канонизация Windows добавляет `\\?\`; ключ обязан остаться прежним.
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\C:\Users\me\anvil.toml")),
            PathBuf::from(r"C:\Users\me\anvil.toml")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\UNC\server\share\anvil.toml")),
            PathBuf::from(r"\\server\share\anvil.toml")
        );
        assert_eq!(strip_verbatim(PathBuf::from(r"C:\Users\me\anvil.toml")), PathBuf::from(r"C:\Users\me\anvil.toml"));
    }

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
