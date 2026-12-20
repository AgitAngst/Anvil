//! Настройки Anvil: `anvil.toml` рядом с exe (портативный режим, если файл там есть)
//! или `%APPDATA%\Anvil\anvil.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::lang::{Lang, system_language};
use crate::theme::ThemeChoice;

/// Настройки, одинаковые у всех программ семьи.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommonSettings {
    pub theme: ThemeChoice,
    pub language: Lang,
    pub check_updates: bool,
    pub prerelease: bool,
    /// Версия, которую пользователь пропустил: авто-проверка её больше не предлагает.
    pub skip_version: Option<String>,
}

impl Default for CommonSettings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            language: system_language(),
            check_updates: true,
            prerelease: false,
            skip_version: None,
        }
    }
}

const FILE_NAME: &str = "anvil.toml";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Папки, в которых ищутся проекты: сама папка и её прямые подпапки с `Cargo.toml`.
    pub roots: Vec<PathBuf>,
    /// Проекты, скрытые из списка (полные пути).
    pub hidden: Vec<PathBuf>,
    /// Куда клонировать репозитории из окна «Добавить проект». Не задана — первая из папок поиска.
    pub clone_dir: Option<PathBuf>,
    /// Репозитории аккаунта (`owner/name` в нижнем регистре), о которых владельцу уже сказано: «новые» — не из этого списка.
    /// `None` — список аккаунта ещё ни разу не читали: первый ответ становится точкой отсчёта.
    pub seen_repos: Option<Vec<String>>,
    /// Как часто спрашивать origin, минут; 0 — только по кнопке.
    pub fetch_minutes: u32,
    /// Последний выбранный проект.
    pub selected: Option<PathBuf>,
    /// Сколько задач сборки cargo запускает разом (`-j`); 0 — сколько ядер.
    pub build_jobs: u32,
    /// Уведомление Windows, когда долгая задача кончилась, а окно не в фокусе.
    pub notify: bool,
    /// Уведомление Windows, когда запущенная из Anvil программа упала, а окно не впереди.
    pub notify_crash: bool,
    /// Какие проекты показывать: `rust`; на будущее — `godot`, `unity`, `git` (просто репозиторий).
    pub kinds: Vec<String>,
    /// Настройки проектов; ключ — путь к проекту.
    pub projects: BTreeMap<String, ProjectSettings>,
    /// Пульт: закреплённое, убранное, когда что запускали.
    pub deck: DeckSettings,
    /// Страж правил: проверять ли и блокировать ли выпуск.
    pub guard: GuardSettings,
    /// Сколько минут Actions в месяц у владельца (для полосы «Ресурсы и бюджет»); бесплатный тариф — 2000.
    pub actions_quota: u32,
    /// Парк серверов и ботов (`[[fleet]]`).
    pub fleet: Vec<crate::fleet::Entry>,
    /// Серверы на Linux-машинах (`[[servers]]`): без паролей и ключевых фраз — они в хранилище учётных данных.
    pub servers: Vec<crate::machine::Machine>,
    /// Показывать модули серверов с `hidden = true` (вид «Серверы» и выбор при установке).
    pub show_hidden_modules: bool,
    /// Редактор Godot (`Godot_v4.7.1-stable_win64.exe`). Не задан — ищется в `PATH`.
    pub godot: Option<PathBuf>,
    /// Быстрый запуск: сочетание, закрывать ли после запуска, искать ли в другой раскладке.
    pub quick: QuickSettings,
    /// Окно и трей.
    pub window: WindowSettings,
    /// Запуски: что писать в журналы, когда останавливать принудительно.
    pub runs: RunSettings,
    /// Версия файла настроек: по ней старые файлы один раз дополняются новым (см. [`migrate`]).
    /// В файлах 0.2 поля нет — это версия 0.
    #[serde(default)]
    pub version: u32,
    pub common: CommonSettings,
}

/// Страж правил (`guard.rs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardSettings {
    /// Проверять правила проектов.
    pub enabled: bool,
    /// Мастер выпуска не пускает дальше, пока у проекта есть нарушения.
    pub block_release: bool,
}

impl Default for GuardSettings {
    fn default() -> Self {
        Self { enabled: true, block_release: false }
    }
}

/// Быстрый запуск (§7.5): глобальное сочетание и как он себя ведёт.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuickSettings {
    /// «Ctrl+Alt+Space»; пусто — выключено.
    pub hotkey: String,
    /// Закрывать быстрый запуск после запуска.
    pub close_after: bool,
    /// Искать и в другой раскладке: «фь еу» = «am te».
    pub layout: bool,
}

impl Default for QuickSettings {
    fn default() -> Self {
        Self { hotkey: "Ctrl+Alt+Space".to_owned(), close_after: true, layout: true }
    }
}

/// Окно и трей.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    /// Крестик прячет Anvil в трей (выход — из меню трея).
    pub close_to_tray: bool,
    /// Подсказку «Anvil в трее» уже показывали.
    pub tray_hint_shown: bool,
    /// На чём открываться: Пульт, Кузница или где был.
    pub open_on: OpenOn,
    /// Где был в прошлый раз (для «Где был»): Пульт или Кузница.
    pub last: OpenOn,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self { close_to_tray: true, tray_hint_shown: false, open_on: OpenOn::Deck, last: OpenOn::Deck }
    }
}

/// На чём открывается окно.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenOn {
    #[default]
    Deck,
    Forge,
    /// Где был в прошлый раз.
    Last,
}

/// Запуски: что писать в журналы, когда останавливать принудительно.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunSettings {
    /// Чей вывод писать в файл.
    pub output: Output,
    /// Через сколько секунд после мягкой остановки спросить про принудительную.
    pub force_after: u32,
}

impl Default for RunSettings {
    fn default() -> Self {
        Self { output: Output::Services, force_after: 5 }
    }
}

/// Чей вывод пишется в `run\…\out.log`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Output {
    /// Службы и сборки из кода (установленные программы — нет: бережём диск).
    #[default]
    Services,
    All,
    Nothing,
}

/// Что Пульт помнит о предметах. Ключ предмета — `<папка проекта в нижнем регистре>|<бинарник>`
/// или `…|engine` у проекта Godot и Unity.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeckSettings {
    /// Закреплённые — сверху своей группы, в этом порядке.
    pub pinned: Vec<String>,
    /// Убранные с Пульта (вернуть — в настройках).
    pub removed: Vec<String>,
    /// Когда предмет запускали с Пульта, секунды Unix: по этому сортируется группа.
    pub launched: BTreeMap<String, i64>,
    /// Псевдонимы закреплённых: точное совпадение в поиске стоит первым (§5.11).
    pub aliases: BTreeMap<String, String>,
    /// Выбранный профиль предмета (имя); нет — «обычный».
    pub profile: BTreeMap<String, String>,
}

/// Что Anvil помнит о проекте.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectSettings {
    /// Собирать и запускать release, а не debug.
    pub release: bool,
    /// Что запускает главная кнопка: имя бинарника или пресета.
    pub run: Option<String>,
    pub presets: Vec<Preset>,
    /// Откуда брать выпуски (`owner/name`), если не из репозитория проекта. Не задано — как в
    /// workflow выпуска проекта (`repository:`), иначе — сам репозиторий.
    pub releases: Option<String>,
    /// Значок проекта Godot или Unity на Пульте: `cube`, `gamepad`, `target`, `layers`.
    pub icon: Option<String>,
    /// Публичный или закрытый репозиторий, если владелец задал руками; иначе — по ответу GitHub.
    pub visibility: Option<Visibility>,
}

/// Видимость репозитория на GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    Public,
    Private,
}

/// Профиль запуска (в 0.2 — «пресет»): какой бинарник, откуда и с какими аргументами.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset {
    pub name: String,
    pub bin: String,
    /// Аргументы строкой, как в терминале: `--profile test`. `%VAR%` раскрывается.
    pub args: String,
    /// Откуда запускать: сборка из кода (так было в 0.2) или установленная копия.
    pub source: Source,
    /// Рабочая папка; не задана — корень проекта (из кода) или папка установки.
    pub cwd: Option<PathBuf>,
    /// Переменные окружения сверх унаследованных.
    pub env: BTreeMap<String, String>,
    /// Когда считать запущенным: `port:18731`, `window`, `5s`; пусто — сразу.
    pub ready: String,
}

/// Откуда профиль берёт exe.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// `target\release`: перед запуском `cargo build --release`.
    #[default]
    Code,
    /// `%LOCALAPPDATA%\Programs\<бинарник>\current`.
    Installed,
}

impl Preset {
    /// Порт из условия готовности `port:18731` — для чипа «lantern-server :18731».
    pub fn port(&self) -> Option<u16> {
        self.ready.strip_prefix("port:")?.trim().parse().ok()
    }
}

impl Config {
    fn key(path: &Path) -> String {
        path.to_string_lossy().to_lowercase()
    }

    pub fn project(&self, path: &Path) -> ProjectSettings {
        self.projects.get(&Self::key(path)).cloned().unwrap_or_default()
    }

    pub fn project_mut(&mut self, path: &Path) -> &mut ProjectSettings {
        self.projects.entry(Self::key(path)).or_default()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            hidden: Vec::new(),
            clone_dir: None,
            seen_repos: None,
            fetch_minutes: 15,
            selected: None,
            build_jobs: 0,
            notify: true,
            notify_crash: true,
            kinds: vec!["rust".to_owned(), "godot".to_owned(), "unity".to_owned()],
            projects: BTreeMap::new(),
            deck: DeckSettings::default(),
            guard: GuardSettings::default(),
            actions_quota: 2000,
            fleet: Vec::new(),
            servers: Vec::new(),
            show_hidden_modules: false,
            godot: None,
            quick: QuickSettings::default(),
            window: WindowSettings::default(),
            runs: RunSettings::default(),
            version: VERSION,
            common: CommonSettings::default(),
        }
    }
}

pub fn path() -> PathBuf {
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        let portable = dir.join(FILE_NAME);
        if portable.exists() {
            return portable;
        }
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Anvil").join(FILE_NAME)
}

/// Текущая версия файла настроек.
pub const VERSION: u32 = 1;

/// Результат одной загрузки настроек: значения, ошибка чтения/разбора,
/// была ли миграция и можно ли писать по этому пути.
///
/// Общий безопасный путь для обеих оболочек (3.2): файл, который не удалось
/// прочитать или разобрать, никогда не помечается разрешённым для записи —
/// иначе первое же сохранение (включая закрытие в трей) затёрло бы его
/// значениями по умолчанию. Read-only режимы (явный `--config` у GPUI, демо)
/// получают `writable: false` даже при успешном чтении и ничего не пишут.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub config: Config,
    /// Текст ошибки чтения или разбора; `None` — файл прочитан (или его нет).
    pub error: Option<String>,
    /// Файл старой версии дополнен миграцией — его стоит сохранить через [`save_guarded`].
    pub migrated: bool,
    /// Запись по этому пути разрешена: успешное чтение/разбор или отсутствующий файл.
    pub writable: bool,
}

impl Loaded {
    /// Можно ли писать поверх исходного файла этой загрузки.
    pub fn can_save(&self) -> bool {
        self.writable && self.error.is_none()
    }

    fn from_text(text: &str, writable: bool) -> Self {
        let (config, error, migrated) = parse(text);
        Self { writable: writable && error.is_none(), config, error, migrated }
    }
}

/// Рабочая загрузка (egui): отсутствующий файл — первый запуск, корень
/// угадывается по месту exe и запись разрешена. Ошибка чтения (не «нет файла»:
/// права, папка вместо файла, битый UTF-8) и ошибка разбора дают значения по
/// умолчанию без угаданных корней, видимую ошибку и запрет записи.
pub fn load_working(path: &Path) -> Loaded {
    load_snapshot(path).0
}

/// Текст берётся из того же чтения, что и настройки: правка между двумя
/// чтениями не должна выдать чужой файл за исходник загруженных значений.
pub fn load_snapshot(path: &Path) -> (Loaded, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => (Loaded::from_text(&text, true), Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (
            Loaded {
                config: Config { roots: guess_root().into_iter().collect(), ..Config::default() },
                error: None,
                migrated: false,
                writable: true,
            },
            None,
        ),
        Err(e) => {
            (Loaded { config: Config::default(), error: Some(e.to_string()), migrated: false, writable: false }, None)
        }
    }
}

/// Явная read-only загрузка (GPUI `--config`): одно чтение явного файла,
/// угадывания корней нет никогда, запись запрещена всегда — в том числе для
/// отсутствующего файла (пустые roots без ошибки) и для успешно разобранного.
pub fn load_readonly(path: &Path) -> Loaded {
    match std::fs::read_to_string(path) {
        Ok(text) => Loaded::from_text(&text, false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Loaded { config: Config::default(), error: None, migrated: false, writable: false }
        }
        Err(e) => Loaded { config: Config::default(), error: Some(e.to_string()), migrated: false, writable: false },
    }
}

/// Прочитать настройки. Совместимая обёртка над [`load_working`]: значения,
/// текст ошибки и флаг миграции. Файла нет — первый запуск (корень по exe);
/// файл не читается или испорчен — значения по умолчанию и ошибка, а запись
/// для такой загрузки запрещена (см. [`Loaded::can_save`]).
pub fn load(path: &Path) -> (Config, Option<String>, bool) {
    let loaded = load_working(path);
    (loaded.config, loaded.error, loaded.migrated)
}

/// Вторая половина [`load`]: разбор уже прочитанного текста с миграцией.
/// Нужна вызывающим, которые прочитали явный файл сами один раз: повторное
/// чтение здесь недопустимо (файл может исчезнуть между чтениями и увести
/// в ветку отсутствующего файла).
pub fn parse(text: &str) -> (Config, Option<String>, bool) {
    match toml::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
        Ok(mut config) => {
            let migrated = migrate(&mut config);
            (config, None, migrated)
        }
        Err(e) => (Config::default(), Some(e.to_string()), false),
    }
}

/// Дополнить файл старой версии. `true` — что-то поменялось.
///
/// 0 → 1 (Anvil 0.3, Пульт): проекты Godot и Unity входят в библиотеку — их виды включаются, если
/// выключены (в 0.2 по умолчанию был только `rust`).
fn migrate(config: &mut Config) -> bool {
    if config.version >= VERSION {
        return false;
    }
    for kind in ["godot", "unity"] {
        if !config.kinds.iter().any(|k| k.eq_ignore_ascii_case(kind)) {
            config.kinds.push(kind.to_owned());
        }
    }
    config.version = VERSION;
    true
}

pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    write_snapshot(path, config).map(drop)
}

fn write_snapshot(path: &Path, config: &Config) -> Result<String, String> {
    let text = toml::to_string_pretty(config).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Через временный файл: оборванная запись не портит настройки. При ошибке
    // замены оригинал цел, а временный файл убирается за собой.
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, &text).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(text)
}

/// Защищённая запись рабочей сессии: поверх исходного файла пишет только если
/// его загрузка разрешена ([`Loaded::can_save`]). При запрете или ошибке
/// записи исходные байты остаются неизменными.
pub fn save_guarded(path: &Path, config: &Config, loaded: &Loaded) -> Result<(), String> {
    save_snapshot(path, config, loaded).map(drop)
}

/// Вернуть именно записанный текст для следующей проверки внешних изменений.
pub fn save_snapshot(path: &Path, config: &Config, loaded: &Loaded) -> Result<String, String> {
    if !loaded.can_save() {
        return Err("settings file was not loaded successfully; refusing to overwrite it".to_owned());
    }
    write_snapshot(path, config)
}

/// Если exe лежит внутри репозитория Anvil (`…\Anvil\target\release`), проекты — рядом с ним.
fn guess_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|dir| dir.join("crates").join("anvil").join("Cargo.toml").exists())?
        .parent()
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut config = Config {
            roots: vec![PathBuf::from(r"D:\work\projects")],
            hidden: vec![PathBuf::from(r"D:\work\projects\old")],
            fetch_minutes: 5,
            selected: Some(PathBuf::from(r"P:\lantern")),
            build_jobs: 4,
            ..Config::default()
        };
        let lantern = config.project_mut(Path::new(r"P:\lantern"));
        lantern.release = true;
        lantern.presets.push(Preset {
            name: "Тест".into(),
            bin: "lantern-desktop".into(),
            args: "--profile t".into(),
            ..Preset::default()
        });
        assert_eq!(config.project(Path::new(r"P:\Lantern")).presets.len(), 1);
        let text = toml::to_string_pretty(&config).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), config);
    }

    #[test]
    fn old_files_get_godot_and_unity_once() {
        let mut old: Config = toml::from_str(
            "roots = ['C:/src']
kinds = ['rust']",
        )
        .unwrap();
        assert_eq!(old.version, 0);
        assert!(migrate(&mut old));
        assert_eq!(old.kinds, ["rust", "godot", "unity"]);
        assert_eq!(old.version, VERSION);
        // Второй раз ничего не меняется, и пользователь может снова выключить виды.
        old.kinds.truncate(1);
        assert!(!migrate(&mut old));
        assert_eq!(old.kinds, ["rust"]);
        let fresh: Config = toml::from_str(&toml::to_string_pretty(&Config::default()).unwrap()).unwrap();
        assert_eq!(fresh.version, VERSION);
    }

    #[test]
    fn old_presets_become_profiles_from_code() {
        let text = "[projects.'d:\\x']\npresets = [{ name = 'test', bin = 'lantern-server', args = '--addr 1', ready = 'port:18731' }]";
        let config: Config = toml::from_str(text).unwrap();
        let preset = &config.project(Path::new(r"D:\x")).presets[0];
        assert_eq!(preset.source, Source::Code);
        assert_eq!(preset.port(), Some(18731));
    }

    #[test]
    fn visibility_and_clone_dir_round_trip() {
        let mut config = Config { clone_dir: Some(PathBuf::from(r"E:\src")), ..Config::default() };
        config.project_mut(Path::new(r"E:\src\x")).visibility = Some(Visibility::Private);
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("visibility = \"private\""));
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back, config);
        assert_eq!(back.project(Path::new(r"E:\SRC\X")).visibility, Some(Visibility::Private));
        assert_eq!(Config::default().project(Path::new("x")).visibility, None);
    }

    #[test]
    fn servers_round_trip_without_secrets() {
        use crate::machine::{Login, Machine, Seen};
        let machine = Machine {
            id: "m1".into(),
            name: "Demo".into(),
            host: "203.0.113.7".into(),
            login: Login::Key(PathBuf::from("demo.key")),
            fingerprint: "SHA256:abc".into(),
            modules: vec![Seen { module: "relay".into(), running: Some(true), ports: vec![8740], ..Seen::default() }],
            ..Machine::default()
        };
        let config = Config { servers: vec![machine], show_hidden_modules: true, ..Config::default() };
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("[[servers]]") && text.contains("show_hidden_modules = true"), "{text}");
        assert!(!text.to_lowercase().contains("passphrase") && !text.contains("secret"), "{text}");
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), config);
        // Старые файлы без серверов читаются, скрытые модули по умолчанию выключены.
        let old: Config = toml::from_str("roots = ['C:/src']").unwrap();
        assert!(old.servers.is_empty() && !old.show_hidden_modules);
    }

    #[test]
    fn broken_toml_loads_default_and_file_unchanged_t13() {
        // T13 (L1): битый TOML — default + ошибка, файл не тронут (сохранения здесь нет и быть не должно).
        let dir = std::env::temp_dir().join(format!("anvil-config-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("anvil.toml");
        let broken = "roots = [oops\n[deck\n";
        std::fs::write(&path, broken).unwrap();
        let (config, error, _) = load(&path);
        assert!(error.is_some());
        assert_eq!(config, Config::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ghost_and_duplicate_deck_entries_round_trip_t14() {
        // T14 (L5): сиротские пин/launched/alias/profile и дубли векторов переживают круг целиком.
        let ghost = r"e:\demo\ghost|ghost-desktop";
        let mut config = Config::default();
        config.deck.pinned = vec![ghost.into(), ghost.into()];
        config.deck.removed = vec!["e:\\demo\\ghost|old".into(), "e:\\demo\\ghost|old".into()];
        config.deck.launched.insert(ghost.into(), 7);
        config.deck.aliases.insert(ghost.into(), "Призрак".into());
        config.deck.profile.insert(ghost.into(), "test".into());
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back, config);
        assert_eq!(back.deck.pinned.len(), 2);
        assert_eq!(back.deck.removed.len(), 2);
    }

    #[test]
    fn parse_is_load_second_half_without_rereading() {
        // Один проход текста: валидный — с миграцией, битый — default+ошибка, roots пусты.
        let (config, error, migrated) = parse("roots = ['C:/src']\nkinds = ['rust']\n");
        assert!(error.is_none() && migrated);
        assert_eq!(config.roots, vec![PathBuf::from("C:/src")]);
        assert_eq!(config.kinds, ["rust", "godot", "unity"]);
        let (config, error, _) = parse("roots = [oops\n");
        assert!(error.is_some());
        assert!(config.roots.is_empty());
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anvil-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn working_file_round_trip_preserves_duplicates_and_ghosts() {
        // 3.2: обратное открытие файла — дубли векторов и сиротские записи Пульта целы.
        let dir = temp_dir("round-trip");
        let path = dir.join("anvil.toml");
        let loaded = load_working(&path);
        assert!(loaded.can_save() && loaded.error.is_none());
        let ghost = r"e:\demo\ghost|ghost-desktop";
        let mut config = loaded.config.clone();
        config.roots = vec![PathBuf::from("C:/src")];
        config.deck.pinned = vec![ghost.into(), ghost.into()];
        config.deck.launched.insert(ghost.into(), 7);
        config.project_mut(Path::new(r"E:\src\x")).presets.push(Preset {
            name: "t".into(),
            bin: "x".into(),
            ..Preset::default()
        });
        save_guarded(&path, &config, &loaded).unwrap();
        let back = load_working(&path);
        assert!(back.error.is_none() && !back.migrated && back.can_save());
        assert_eq!(back.config, config);
        assert_eq!(back.config.deck.pinned.len(), 2);
        assert_eq!(load_readonly(&path).config, config);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn broken_and_duplicate_key_files_block_guarded_save() {
        // 3.2: повреждённый файл и дубли ключей TOML — ошибка видна, байты целы, запись запрещена.
        let dir = temp_dir("guarded-broken");
        for (name, text) in [("broken.toml", "roots = [oops\n"), ("dup.toml", "roots = []\nroots = []\n")] {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            let loaded = load_working(&path);
            assert!(loaded.error.is_some() && !loaded.can_save(), "{name}");
            assert!(loaded.config.roots.is_empty(), "{name}: угаданных корней при ошибке нет");
            assert!(save_guarded(&path, &loaded.config, &loaded).is_err(), "{name}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{name}: байты не тронуты");
            let (config, error, migrated) = load(&path);
            assert!(error.is_some() && !migrated && config.roots.is_empty(), "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unreadable_path_blocks_guarded_save() {
        // 3.2: ошибка чтения — не «файла нет»: угадывания нет, запись запрещена, содержимое цело.
        let dir = temp_dir("unreadable");
        let path = dir.join("anvil.toml");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("sentinel.txt"), "keep").unwrap();
        let loaded = load_working(&path);
        assert!(loaded.error.is_some() && !loaded.can_save());
        assert!(loaded.config.roots.is_empty());
        assert!(save_guarded(&path, &loaded.config, &loaded).is_err());
        assert_eq!(std::fs::read_to_string(path.join("sentinel.txt")).unwrap(), "keep");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_file_working_writable_readonly_never_writes() {
        // 3.2: отсутствующий файл в рабочем пути — первый запуск и запись разрешена;
        // в read-only пути — пустые roots без ошибки и файл не создаётся никогда.
        let dir = temp_dir("missing");
        let working = dir.join("work.toml");
        let loaded = load_working(&working);
        assert!(loaded.can_save() && loaded.error.is_none());
        save_guarded(&working, &loaded.config, &loaded).unwrap();
        assert!(working.exists());

        let readonly = dir.join("absent.toml");
        let loaded = load_readonly(&readonly);
        assert!(loaded.error.is_none() && !loaded.can_save() && loaded.config.roots.is_empty());
        assert!(save_guarded(&readonly, &loaded.config, &loaded).is_err());
        assert!(!readonly.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn migrated_file_saves_once_and_reopens_current() {
        // 3.2: миграция рабочего файла — один раз; после записи файл уже текущей версии.
        let dir = temp_dir("migrated");
        let path = dir.join("anvil.toml");
        std::fs::write(&path, "roots = ['C:/src']\nkinds = ['rust']\n").unwrap();
        let loaded = load_working(&path);
        assert!(loaded.migrated && loaded.can_save() && loaded.error.is_none());
        save_guarded(&path, &loaded.config, &loaded).unwrap();
        let back = load_working(&path);
        assert!(!back.migrated && back.error.is_none());
        assert_eq!(back.config.version, VERSION);
        assert_eq!(back.config.kinds, ["rust", "godot", "unity"]);
        assert_eq!(back.config.roots, vec![PathBuf::from("C:/src")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replace_error_keeps_original_and_cleans_tmp() {
        // 3.2: замена не удалась (цель — непустая папка) — оригинал цел, временный файл убран.
        let dir = temp_dir("replace-error");
        let path = dir.join("anvil.toml");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("sentinel.txt"), "keep").unwrap();
        let loaded = Loaded { config: Config::default(), error: None, migrated: false, writable: true };
        assert!(loaded.can_save());
        assert!(save_guarded(&path, &loaded.config, &loaded).is_err());
        assert_eq!(std::fs::read_to_string(path.join("sentinel.txt")).unwrap(), "keep");
        assert!(!path.with_extension("toml.tmp").exists(), "временный файл убран");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_fields_take_defaults() {
        let config: Config = toml::from_str("roots = ['C:/src']").unwrap();
        assert_eq!(config.fetch_minutes, 15);
        assert!(config.common.check_updates);
    }
}
