//! Anvil на GPUI: на Windows по умолчанию общий профиль, `--demo` в памяти, `--config PATH` для просмотра,
//! `--working PATH` для работы с отдельным файлом настроек.
//! Только рабочая сессия занимает профиль и принимает повторную активацию.
//! Экран «Настройки» (`settings.rs`, задача 5.4) сохраняет через рабочую
//! сессию; запуск программ Пульта — `runtime.rs`.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod activity;
mod desktop_notify;
mod desktop_quick;
mod desktop_settings;
mod desktop_tray;
mod desktop_update;
mod engines;
mod forge_fleet;
mod forge_jobs;
mod forge_overview;
mod forge_project;
mod forge_release;
mod forge_resources;
mod forge_sources;
mod forge_special;
mod forge_store;
mod forge_work;
mod github_token;
mod live;
mod profile;
mod server_actions;
mod server_console;
mod server_install;
mod server_machines;
mod server_overview;
mod server_prompts;
mod servers;
mod working;
use profile::{Mode, Profile};
use working::Working;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use anvil_core::config::{Config, DeckSettings, Preset, ProjectSettings};
use anvil_core::deck::{BinInput, Item, Kind, ProjectInput, chosen, items_from_inputs, key, ordered_items, profiles};
use anvil_core::deck_state as ds;
use anvil_gpui::a11y::{FocusNext, FocusPrev, KitFocus, tab_stop_handle};
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::icons::Icon;
use anvil_gpui::motion::{self, Motion, apply_system_motion, apply_system_motion_now};
use anvil_gpui::palette::{Accent, Palette, system_high_contrast, system_high_contrast_now};
use anvil_gpui::rows::ListRow;
use anvil_gpui::{
    About, AppInfo, Brand, Button, Dialog, DialogState, Dot, IconButton, Menu, MenuAlign, MenuEntry, MenuItem,
    MenuScrim, MenuState, Mono, NavItem, Note, RunningChip, SectionLabel, SidePanel, StatusBar, TextInput, Title,
    Toasts, Tone, TopBar, focus_edge_item_scrolled, install_key_guard, menu_width, running_chip_name, sizes, tr,
};
use anvil_gpui::{
    ContrastChoice as GpuiContrast, Lang as GpuiLang, ThemeChoice as GpuiTheme, ThemeKind as GpuiThemeKind,
    appearance_is_dark,
};
use gpui::prelude::*;
use gpui::{
    App, Context, Div, ElementId, Entity, FocusHandle, KeyBinding, KeyDownEvent, Task, WeakEntity, Window,
    WindowBounds, WindowOptions, actions, div, px,
};
use gpui_platform::application;

// Экран настроек и его секции — отдельной реализацией `ShellView` (задача 5.4).
mod settings;
// Меню строки Пульта — отдельной реализацией `ShellView` (задача 6.2).
mod actions;

// Строки Пульта, его поиск и виртуализация — отдельной реализацией `ShellView` (задачи 6.2/6.4).
mod rows;

// Запуск, переключение, остановка и повтор предмета Пульта — там же (задача 6.3).
mod runtime;
// Страница программы — отдельной реализацией `ShellView` (задача 6.3).
mod program;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Язык ядра — в язык набора (только граница виджетов).
fn lang_gpui(lang: anvil_core::Lang) -> GpuiLang {
    match lang {
        anvil_core::Lang::Ru => GpuiLang::Ru,
        anvil_core::Lang::En => GpuiLang::En,
    }
}

fn lang_core(lang: GpuiLang) -> anvil_core::Lang {
    match lang {
        GpuiLang::Ru => anvil_core::Lang::Ru,
        GpuiLang::En => anvil_core::Lang::En,
    }
}

/// Тема ядра — в тему набора (только граница виджетов).
fn theme_gpui(theme: anvil_core::ThemeChoice) -> GpuiTheme {
    match theme {
        anvil_core::ThemeChoice::System => GpuiTheme::System,
        anvil_core::ThemeChoice::Light => GpuiTheme::Light,
        anvil_core::ThemeChoice::Dark => GpuiTheme::Dark,
    }
}

fn theme_core(theme: GpuiTheme) -> anvil_core::ThemeChoice {
    match theme {
        GpuiTheme::System => anvil_core::ThemeChoice::System,
        GpuiTheme::Light => anvil_core::ThemeChoice::Light,
        GpuiTheme::Dark => anvil_core::ThemeChoice::Dark,
    }
}

/// Итоговая тема оболочки (задача 10.2): выбор темы ядра определяет светлую или тёмную основу
/// (ручной выбор старше системной), системный флаг высокого контраста ОС —
/// контрастность; отдельного выбора контраста у оболочки нет, поэтому он
/// всегда системный ([`GpuiContrast::System`]) — как `KitSettings` по
/// умолчанию в `bootstrap.rs` набора.
fn shell_theme_kind(theme: anvil_core::ThemeChoice, window_dark: bool, system_high_contrast: bool) -> GpuiThemeKind {
    GpuiContrast::System.resolve(theme_gpui(theme).is_dark(window_dark), system_high_contrast)
}

/// Палитра итоговой темы: обычная — фиолетовый акцент Anvil, контрастная —
/// системные цвета ОС ([`Palette::high_contrast`], акцент в ней не участвует).
fn shell_palette_for_kind(kind: GpuiThemeKind) -> Palette {
    match kind {
        GpuiThemeKind::Light => Palette::new(false, Accent::VIOLET),
        GpuiThemeKind::Dark => Palette::new(true, Accent::VIOLET),
        GpuiThemeKind::HighContrastLight => Palette::high_contrast(false),
        GpuiThemeKind::HighContrastDark => Palette::high_contrast(true),
    }
}

/// Тема после возврата окну фокуса: перечитанный флаг контраста ОС (и текущий
/// внешний вид окна) против уже применённой — `Some`, только если итог
/// сменился (перерисовка и синхронизация полей нужны лишь тогда).
fn refreshed_kind(
    current: GpuiThemeKind,
    theme: anvil_core::ThemeChoice,
    window_dark: bool,
    system_high_contrast: bool,
) -> Option<GpuiThemeKind> {
    let next = shell_theme_kind(theme, window_dark, system_high_contrast);
    (next != current).then_some(next)
}

// Действия сочетаний каркаса (привязки ставит `main`, обработчики — корень вида):
// те же, что `shortcuts` в egui-оболочке (`ui/mod.rs`).
actions!(
    shell_shortcuts,
    [ShellRefresh, ShellSettings, ShellPalette, ShellToggleView, ShellModeDeck, ShellModeForge, ShellConsole]
);

/// Режим окна для сегментов шапки: Пульт — запускать, Кузница — собирать и выпускать
/// (пара `Mode` egui-оболочки; в ядре это пока не модель, каркас держит сам).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellMode {
    Deck,
    Forge,
}

/// Маршрут основной области. Выбор проекта не зависит от видимости на Пульте.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    Deck,
    ForgeProject,
    ForgeSources,
    ForgeOverview,
    ForgeWork,
    ForgeResources,
    ForgeFleet,
    ForgeServers,
    ForgeStore,
    Settings,
}

impl Route {
    /// Маршрут Кузницы: боковая панель видна именно на них.
    fn is_forge(self) -> bool {
        !matches!(self, Route::Deck | Route::Settings)
    }

    /// Режим, которому принадлежит маршрут; у «Настроек» режима нет (поверх
    /// текущего, как оверлей в egui) — сегменты шапки свой выбор не меняют.
    fn mode(self) -> Option<ShellMode> {
        match self {
            Route::Deck => Some(ShellMode::Deck),
            Route::Settings => None,
            _ => Some(ShellMode::Forge),
        }
    }

    /// Название маршрута по словарю ядра (ключ — русская строка).
    fn name(self) -> &'static str {
        match self {
            Route::Deck => anvil_core::i18n::t("Пульт"),
            Route::ForgeProject => anvil_core::i18n::t("Кузница"),
            Route::ForgeSources => anvil_core::i18n::t("Добавить проект"),
            Route::ForgeOverview => anvil_core::i18n::t("Обзор проектов"),
            Route::ForgeWork => anvil_core::i18n::t("Ход работы"),
            Route::ForgeResources => anvil_core::i18n::t("Ресурсы и бюджет"),
            Route::ForgeFleet => anvil_core::i18n::t("Парк серверов"),
            Route::ForgeServers => anvil_core::i18n::t("Серверы"),
            Route::ForgeStore => anvil_core::i18n::t("Магазин программ"),
            Route::Settings => anvil_core::i18n::t("Настройки"),
        }
    }
}

/// Смена режима сегментами шапки / `Ctrl+1`/`Ctrl+2`: на Пульт — всегда сам
/// Пульт; в Кузницу — текущий экран Кузницы, если мы уже в ней, иначе карточка
/// проекта (как `set_mode` в egui, только без выбора проекта: его держит Пульт).
fn apply_mode(current: Route, mode: ShellMode) -> Route {
    match mode {
        ShellMode::Deck => Route::Deck,
        ShellMode::Forge => {
            if current.is_forge() {
                current
            } else {
                Route::ForgeProject
            }
        }
    }
}

/// `Ctrl+0` (`toggle_view` egui): Пульт — в обзор Кузницы; карточка проекта —
/// в обзор; обзор и прочие экраны Кузницы — обратно в карточку. В «Настройках»
/// сочетание ничего не меняет: под оверлеем вид не переключают.
fn toggle_overview(current: Route) -> Route {
    match current {
        Route::Deck | Route::ForgeProject => Route::ForgeOverview,
        Route::ForgeOverview
        | Route::ForgeWork
        | Route::ForgeResources
        | Route::ForgeFleet
        | Route::ForgeServers
        | Route::ForgeSources
        | Route::ForgeStore => Route::ForgeProject,
        Route::Settings => Route::Settings,
    }
}

/// Виды Кузницы из меню «Другие виды» боковой панели egui — строками каркаса.
const FORGE_VIEWS: [(Route, &str); 7] = [
    (Route::ForgeSources, "Добавить проект…"),
    (Route::ForgeOverview, "Обзор проектов"),
    (Route::ForgeWork, "Ход работы"),
    (Route::ForgeResources, "Ресурсы и бюджет"),
    (Route::ForgeServers, "Серверы"),
    (Route::ForgeFleet, "Парк серверов"),
    (Route::ForgeStore, "Магазин программ"),
];

/// Здесь видны и библиотеки, инструменты, репозитории без бинарников.
fn forge_paths(inputs: &[ProjectInput], config: &Config) -> Vec<PathBuf> {
    inputs.iter().filter(|p| !config.hidden.iter().any(|h| same_path(h, &p.path))).map(|p| p.path.clone()).collect()
}

/// Подпись папки проекта: имя каталога, без имени — путь целиком.
fn project_label(path: &Path) -> String {
    match path.file_name() {
        Some(name) if !name.is_empty() => name.to_string_lossy().into_owned(),
        _ => path.to_string_lossy().into_owned(),
    }
}

/// Что делает строка палитры: только настоящие действия каркаса (навигация,
/// перечитать, консоль, «О программе») — запуск и сборка сюда не входят:
/// read-only оболочка их не выполняет (страницы предметов — задача 6.x).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaletteAction {
    Route(Route),
    Refresh,
    Console,
    About,
    Gallery,
}

/// Строка палитры: действие и ключ словаря ядра для подписи. Значка у строки
/// нет: `ListRow` принимает только растровый значок, векторный путь набора
/// туда не вставляется (у egui-палитры значки есть — осознанная разница кадра).
#[derive(Debug, Clone, Copy)]
struct PaletteCommand {
    action: PaletteAction,
    key: &'static str,
}

const PALETTE_COMMANDS: &[PaletteCommand] = &[
    PaletteCommand { action: PaletteAction::Route(Route::Deck), key: "Пульт" },
    PaletteCommand { action: PaletteAction::Route(Route::ForgeProject), key: "Кузница" },
    PaletteCommand { action: PaletteAction::Route(Route::ForgeSources), key: "Добавить проект…" },
    PaletteCommand { action: PaletteAction::Route(Route::ForgeOverview), key: "Обзор проектов" },
    PaletteCommand { action: PaletteAction::Route(Route::ForgeWork), key: "Ход работы" },
    PaletteCommand { action: PaletteAction::Route(Route::ForgeResources), key: "Ресурсы и бюджет" },
    PaletteCommand { action: PaletteAction::Route(Route::ForgeServers), key: "Серверы" },
    PaletteCommand { action: PaletteAction::Route(Route::ForgeFleet), key: "Парк серверов" },
    PaletteCommand { action: PaletteAction::Route(Route::ForgeStore), key: "Магазин программ" },
    PaletteCommand { action: PaletteAction::Refresh, key: "Перечитать" },
    PaletteCommand { action: PaletteAction::Console, key: "Показать консоль" },
    PaletteCommand { action: PaletteAction::Route(Route::Settings), key: "Настройки" },
    PaletteCommand { action: PaletteAction::About, key: "О программе" },
    PaletteCommand { action: PaletteAction::Gallery, key: "Демо оформления…" },
];

/// Подпись строки палитры сейчас: у консоли она зависит от состояния.
fn palette_label(command: &PaletteCommand, log_open: bool) -> String {
    if command.action == PaletteAction::Console {
        anvil_core::i18n::t(if log_open { "Скрыть консоль" } else { "Показать консоль" }).to_owned()
    } else {
        anvil_core::i18n::t(command.key).to_owned()
    }
}

/// Каждое слово запроса — подстрока подписи без различия регистра.
fn palette_matches(label: &str, query: &str) -> bool {
    let label = label.to_lowercase();
    query.split_whitespace().all(|word| label.contains(&word.to_lowercase()))
}

/// Индексы строк палитры, подходящих под запрос в этом порядке.
fn palette_visible(labels: &[String], query: &str) -> Vec<usize> {
    labels.iter().enumerate().filter(|(_, label)| palette_matches(label, query)).map(|(index, _)| index).collect()
}

/// Команды имеют постоянные индексы, программы — смещение от конца списка команд.
/// Сначала запущенные программы, закреплённые и недавние, затем остальные.
fn launcher_results(
    labels: &[String],
    query: &str,
    layout: bool,
    items: &[Item],
    looks: &[ds::Look],
    deck: &DeckSettings,
) -> Vec<usize> {
    let mut visible = palette_visible(labels, query);
    if layout && !query.trim().is_empty() {
        let alternate = anvil_core::layout::swapped(query);
        if alternate != query {
            let mut included = vec![false; labels.len()];
            for &i in &visible {
                included[i] = true;
            }
            visible.extend(palette_visible(labels, &alternate).into_iter().filter(|&i| !included[i]));
        }
    }
    let offset = PALETTE_COMMANDS.len();
    let term = query.trim().to_lowercase();
    visible.sort_by_cached_key(|&i| {
        let exact = !term.is_empty() && labels[i].to_lowercase().starts_with(&term);
        let rank = match i.checked_sub(offset).and_then(|n| items.get(n).map(|item| (n, item))) {
            Some((n, _)) if looks.get(n).is_some_and(|look| look.running.is_some()) => (0, 0),
            Some((_, item)) => {
                if let Some(pos) = deck.pinned.iter().position(|key| key == &item.key) {
                    (1, pos as i64)
                } else if let Some(last) = deck.launched.get(&item.key) {
                    (2, last.saturating_neg())
                } else {
                    (3, 0)
                }
            }
            None => (4, 0),
        };
        (!exact, rank)
    });
    // Ограничить число создаваемых строк, сохранив все команды и поиск по всему Пульту.
    let mut programs = 0;
    visible.retain(|&i| {
        if i < offset {
            return true;
        }
        programs += 1;
        programs <= 40
    });
    visible
}

/// Меню шапки в режиме чтения: настройки, сведения и отдельное окно витрины.
fn gear_entries() -> Vec<MenuEntry> {
    vec![
        MenuEntry::item(MenuItem::new(anvil_core::i18n::t("Настройки")).icon(Icon::Gear).shortcut("Ctrl+,")),
        MenuEntry::item(MenuItem::new(anvil_core::i18n::t("О программе")).icon(Icon::Info)),
        MenuEntry::item(MenuItem::new(anvil_core::i18n::t("Демо оформления…"))),
    ]
}

/// Слот слабой ссылки на вид и общий текст поля палитры: обработчик поля
/// (`on_change`) живёт в сущности поля — текст он кладёт в общий холдер,
/// а вид будит через слот (приём из примера диалогов набора).
type WeakSlot = Rc<RefCell<Option<WeakEntity<ShellView>>>>;
type SharedText = Rc<RefCell<String>>;

fn notify_parent(slot: &WeakSlot, cx: &mut App) {
    if let Some(weak) = slot.borrow().as_ref() {
        let _ = weak.update(cx, |_this, cx| cx.notify());
    }
}

/// Одна ли папка для скрытых проектов: как `registry::same_dir` в egui
/// (регистр, `\`/`/`, хвостовой `/`) — только для демо-фильтра ниже.
fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    norm(a) == norm(b)
}

/// Предметы Пульта: скрытые проекты вырезаны (как `App::visible` в egui;
/// реальный источник ядра уже сделал это — повторно безвредно),
/// дальше — общий источник ядра и порядок по `DeckSettings` конфига.
fn deck_items(config: &Config, inputs: &[ProjectInput]) -> Vec<Item> {
    let visible: Vec<&ProjectInput> =
        inputs.iter().filter(|p| !config.hidden.iter().any(|h| same_path(h, &p.path))).collect();
    ordered_items(&items_from_inputs(visible), &config.deck)
}

/// Значок ядра → значок набора (только граница виджетов, B2: знак «Недавно»).
fn icon_gpui(icon: anvil_core::marks::Icon) -> Icon {
    use anvil_core::marks::Icon as I;
    match icon {
        I::ArrowDown => Icon::ArrowDown,
        I::ArrowLeft => Icon::ArrowLeft,
        I::ArrowRight => Icon::ArrowRight,
        I::ArrowUp => Icon::ArrowUp,
        I::Bot => Icon::Bot,
        I::Branch => Icon::Branch,
        I::Broadcast => Icon::Broadcast,
        I::Chat => Icon::Chat,
        I::Check => Icon::Check,
        I::ChevronUp => Icon::ChevronUp,
        I::Clock => Icon::Clock,
        I::Close => Icon::Close,
        I::Code => Icon::Code,
        I::Copy => Icon::Copy,
        I::Cube => Icon::Cube,
        I::Dice => Icon::Dice,
        I::Download => Icon::Download,
        I::Expand => Icon::Expand,
        I::External => Icon::External,
        I::File => Icon::File,
        I::Film => Icon::Film,
        I::Folder => Icon::Folder,
        I::Gamepad => Icon::Gamepad,
        I::Gear => Icon::Gear,
        I::Hammer => Icon::Hammer,
        I::Hive => Icon::Hive,
        I::Image => Icon::Image,
        I::Info => Icon::Info,
        I::Keyboard => Icon::Keyboard,
        I::Layers => Icon::Layers,
        I::Lock => Icon::Lock,
        I::Minus => Icon::Minus,
        I::Moon => Icon::Moon,
        I::More => Icon::More,
        I::Monitor => Icon::Monitor,
        I::Package => Icon::Package,
        I::Pause => Icon::Pause,
        I::Pencil => Icon::Pencil,
        I::Pin => Icon::Pin,
        I::Play => Icon::Play,
        I::Plus => Icon::Plus,
        I::Redo => Icon::Redo,
        I::Refresh => Icon::Refresh,
        I::Rocket => Icon::Rocket,
        I::Save => Icon::Save,
        I::Search => Icon::Search,
        I::Server => Icon::Server,
        I::Speaker => Icon::Speaker,
        I::SpeakerMuted => Icon::SpeakerMuted,
        I::Stop => Icon::Stop,
        I::Sun => Icon::Sun,
        I::Target => Icon::Target,
        I::Terminal => Icon::Terminal,
        I::Tiles => Icon::Tiles,
        I::Trash => Icon::Trash,
        I::Undo => Icon::Undo,
        I::Warning => Icon::Warning,
        I::Window => Icon::Window,
    }
}

/// Акцент ядра → акцент набора (граница виджетов).
fn accent_gpui(accent: anvil_core::marks::AccentKind) -> Accent {
    match accent {
        anvil_core::marks::AccentKind::Violet => Accent::VIOLET,
        anvil_core::marks::AccentKind::Amber => Accent::AMBER,
        anvil_core::marks::AccentKind::Teal => Accent::TEAL,
        anvil_core::marks::AccentKind::Rose => Accent::ROSE,
        anvil_core::marks::AccentKind::Blue => Accent::BLUE,
        anvil_core::marks::AccentKind::Plum => Accent::PLUM,
    }
}

fn bin(name: &str, gui: bool) -> BinInput {
    BinInput { name: name.into(), gui, role_hint: None, name_hint: None, hidden: false }
}

fn rust_input(path: &str, bins: Vec<BinInput>) -> ProjectInput {
    ProjectInput {
        path: PathBuf::from(path),
        kind: Kind::Rust,
        bins: Some(bins),
        engine_version: None,
        no_git: false,
        icon_name: None,
    }
}

/// Вымышленные входы и настройки демо: закреплённое, убранное, недавние запуски
/// и профиль заданы в памяти, чтобы порядок и выбор профиля были настоящими.
fn demo_populated() -> (Config, Vec<ProjectInput>) {
    let lantern = r"E:\demo\lantern";
    let mirage = r"E:\demo\mirage";
    let config = Config {
        deck: DeckSettings {
            pinned: vec![key(Path::new(mirage), "mirage")],
            removed: vec![key(Path::new(lantern), "lantern-bot")],
            launched: BTreeMap::from([
                (key(Path::new(lantern), "lantern-desktop"), 200),
                (key(Path::new(mirage), "mirage"), 100),
            ]),
            aliases: BTreeMap::new(),
            profile: BTreeMap::from([(key(Path::new(lantern), "lantern-desktop"), "test".to_owned())]),
        },
        projects: BTreeMap::from([(
            lantern.to_lowercase(),
            ProjectSettings {
                presets: vec![
                    Preset {
                        name: "test".into(),
                        bin: "lantern-desktop".into(),
                        args: "--profile test".into(),
                        ready: "port:18731".into(),
                        ..Preset::default()
                    },
                    // Дубликат имени: profiles() оставит первый — как в egui.
                    Preset {
                        name: "test".into(),
                        bin: "lantern-desktop".into(),
                        args: "--other".into(),
                        ..Preset::default()
                    },
                ],
                ..ProjectSettings::default()
            },
        )]),
        ..Config::default()
    };

    let inputs = vec![
        rust_input(
            lantern,
            vec![
                bin("lantern-desktop", true),
                bin("lantern-server", false),
                bin("lantern-bot", false),
                BinInput { hidden: true, ..bin("lantern-admin", true) },
                bin("uniffi-bindgen", false),
            ],
        ),
        rust_input(mirage, vec![bin("mirage", true)]),
        ProjectInput {
            path: PathBuf::from(r"E:\demo\iqube"),
            kind: Kind::Godot,
            bins: None,
            engine_version: Some(Some("4.7".into())),
            no_git: true,
            icon_name: None,
        },
        ProjectInput {
            path: PathBuf::from(r"E:\demo\sandbox"),
            kind: Kind::Unity,
            bins: None,
            engine_version: Some(None),
            no_git: true,
            icon_name: Some("target".into()),
        },
    ];
    (config, inputs)
}

/// Снимок для вида строк и «Недавно»: процессы/установки/история одним входом ядра.
/// Реальный режим (`--config`) снимка не имеет (`live = false`): оболочка ничего из
/// живого не читает, поэтому ядро честно показывает «неизвестно», а не «не установлено».
#[derive(Clone, Default)]
struct DeckSnapshot {
    live: bool,
    installed: HashMap<String, ds::InstalledState>,
    /// Все установленные версии бинарника, свежие первыми (страница предмета, задача 6.3).
    #[allow(dead_code)]
    versions: HashMap<String, Vec<(String, i64)>>,
    copies: HashMap<String, Vec<ds::Copy>>,
    tracked: Vec<ds::Tracked>,
    built: HashMap<String, String>,
    targets: HashMap<PathBuf, PathBuf>,
    engines: HashMap<PathBuf, ds::EngineState>,
    godot_copies: Vec<ds::Copy>,
    /// Редактор Godot найден (путь из настроек или PATH) — предложение «Открыть в Godot».
    godot_found: bool,
    /// Профиль невиденного падения по ключу предмета (бейдж «упал»).
    crash_profiles: HashMap<String, String>,
    /// Собственный exe и PID оболочки — строка самого Anvil («это окно»).
    self_exe: Option<PathBuf>,
    self_pid: u32,
    recent_runs: Vec<ds::RecentRun>,
}

/// Вымышленный живой снимок демо (T10/T11 на вымышленных данных): установленная
/// lantern-desktop, но запущена своя копия из кода (чужую первую в снимке ядро
/// отодвигает); у mirage время запуска неизвестно; убранный lantern-bot живёт
/// только в «Недавно» именем из запуска.
fn demo_snapshot() -> DeckSnapshot {
    let now = anvil_core::i18n::now();
    let lantern = PathBuf::from(r"E:\demo\lantern");
    let mirage = PathBuf::from(r"E:\demo\mirage");
    let iqube = PathBuf::from(r"E:\demo\iqube");
    let sandbox = PathBuf::from(r"E:\demo\sandbox");
    let bot_key = key(&lantern, "lantern-bot");
    DeckSnapshot {
        live: true,
        installed: HashMap::from([
            (
                "lantern-desktop".into(),
                ds::InstalledState {
                    current: Some("0.2.0".into()),
                    root: PathBuf::from(r"E:\Programs\lantern-desktop"),
                },
            ),
            (
                "mirage".into(),
                ds::InstalledState { current: Some("1.0.0".into()), root: PathBuf::from(r"E:\Programs\mirage") },
            ),
        ]),
        versions: HashMap::from([
            ("lantern-desktop".into(), vec![("0.2.0".to_owned(), now - 86_400)]),
            ("mirage".into(), vec![("1.0.0".to_owned(), now - 172_800)]),
        ]),
        copies: HashMap::from([
            (
                "lantern-desktop".into(),
                vec![
                    ds::Copy {
                        pid: 111,
                        path: Some(PathBuf::from(r"E:\elsewhere\lantern-desktop.exe")),
                        started: Some(now - 7200),
                    },
                    ds::Copy {
                        pid: 222,
                        path: Some(lantern.join(r"target\release\lantern-desktop.exe")),
                        started: Some(now - 3600),
                    },
                ],
            ),
            (
                "mirage".into(),
                vec![ds::Copy {
                    pid: 333,
                    path: Some(PathBuf::from(r"E:\Programs\mirage\current\mirage.exe")),
                    started: None,
                }],
            ),
        ]),
        tracked: vec![ds::Tracked {
            pid: 222,
            profile: "test".into(),
            source: "сборка deadbeef".into(),
            from_code: true,
            running: true,
        }],
        built: HashMap::from([("lantern-desktop".into(), "deadbeef".into())]),
        targets: HashMap::from([(lantern.clone(), lantern.join("target"))]),
        engines: HashMap::from([
            (
                iqube.clone(),
                ds::EngineState {
                    present: true,
                    export: Some(iqube.join("iqube.exe")),
                    exported_at: Some(now - 86_400),
                    version: "4.7".into(),
                    open: false,
                    editor: false,
                },
            ),
            (sandbox.clone(), ds::EngineState { present: true, version: String::new(), ..ds::EngineState::default() }),
        ]),
        godot_copies: Vec::new(),
        godot_found: false,
        crash_profiles: HashMap::new(),
        self_exe: None,
        self_pid: 0,
        recent_runs: vec![
            ds::RecentRun {
                key: key(&lantern, "lantern-desktop"),
                name: "Lantern".into(),
                profile: "test".into(),
                source: "сборка deadbeef".into(),
                started: now - 3600,
                ended: None,
                code_text: None,
                end: ds::RecentEnd::Running,
            },
            ds::RecentRun {
                key: bot_key,
                name: "Lantern Bot".into(),
                profile: String::new(),
                source: "установлена 0.2.0".into(),
                started: now - 20_000,
                ended: Some(now - 10_000),
                code_text: Some("0".into()),
                end: ds::RecentEnd::Closed,
            },
            ds::RecentRun {
                key: key(&mirage, "mirage"),
                name: "Mirage".into(),
                profile: String::new(),
                source: "установлена 1.0.0".into(),
                started: now - 50_000,
                ended: Some(now - 40_000),
                code_text: Some("101 (паника Rust)".into()),
                end: ds::RecentEnd::Crashed,
            },
            ds::RecentRun {
                key: key(&lantern, "lantern-server"),
                name: "lantern-server".into(),
                profile: String::new(),
                source: "сборка deadbeef".into(),
                started: now - 90_000,
                ended: Some(now - 80_000),
                code_text: None,
                end: ds::RecentEnd::Stopped,
            },
        ],
    }
}

/// Вид каждой строки по снимку — общее ядро (`deck_state`), как у egui.
fn deck_looks(config: &Config, items: &[Item], snapshot: &DeckSnapshot, now: i64) -> Vec<ds::Look> {
    items
        .iter()
        .map(|item| {
            let bin = item.bin.as_deref().unwrap_or_default();
            let presets = config.project(&item.project).presets;
            let godot_copies: Vec<ds::Copy> = snapshot
                .engines
                .get(&item.project)
                .and_then(|e| e.export.as_deref())
                .and_then(|exe| exe.file_stem())
                .map(|stem| {
                    let stem = stem.to_string_lossy().to_lowercase();
                    snapshot
                        .godot_copies
                        .iter()
                        .filter(|c| {
                            c.path
                                .as_deref()
                                .and_then(|p| p.file_stem())
                                .is_some_and(|s| s.to_string_lossy().to_lowercase() == stem)
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            ds::look(&ds::LookInput {
                item,
                presets: &presets,
                chosen_name: config.deck.profile.get(&item.key).map(String::as_str),
                installed: snapshot.installed.get(bin),
                install_root: snapshot
                    .installed
                    .get(bin)
                    .map_or_else(|| PathBuf::from("Programs").join(bin), |i| i.root.clone()),
                target_dir: snapshot.targets.get(&item.project).cloned(),
                built_label: snapshot.built.get(bin).cloned(),
                copies: snapshot.copies.get(bin).map_or(&[], Vec::as_slice),
                tracked: &snapshot.tracked,
                release_version: None,
                godot_found: snapshot.godot_found,
                engine: snapshot.engines.get(&item.project).cloned().unwrap_or_default(),
                godot_copies: &godot_copies,
                crash_profile: snapshot.crash_profiles.get(&item.key).cloned(),
                self_exe: snapshot.self_exe.clone(),
                self_pid: snapshot.self_pid,
                self_version: env!("CARGO_PKG_VERSION").to_owned(),
                now,
                live: snapshot.live,
            })
        })
        .collect()
}

/// Разбор аргументов оболочки (чистый, для тестов): путь реального конфига,
/// переопределения темы/языка на сессию и демо-флаги.
struct Cli {
    tray: bool,
    mode: Mode,
    theme: Option<anvil_core::ThemeChoice>,
    language: Option<anvil_core::Lang>,
}

fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let mut cli = Cli { mode: Mode::parse(args)?, tray: false, theme: None, language: None };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--working" | "--config" => {
                args.next();
            }
            "--demo" | "--demo-empty" => {}
            "--tray" if !cli.tray && matches!(cli.mode, Mode::Working(_)) => cli.tray = true,
            "--tray" => return Err("--tray requires a working profile and cannot be repeated".into()),
            s if s.starts_with("--config=") || s.starts_with("--working=") => {}
            "--light" => cli.theme = Some(anvil_core::ThemeChoice::Light),
            "--dark" => cli.theme = Some(anvil_core::ThemeChoice::Dark),
            "--system" => cli.theme = Some(anvil_core::ThemeChoice::System),
            "--ru" => cli.language = Some(anvil_core::Lang::Ru),
            "--en" => cli.language = Some(anvil_core::Lang::En),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(cli)
}

/// Реальный конфиг с диска — общий read-only путь ядра (`load_readonly`, 3.2):
/// одно чтение явного файла, парсинг/миграция в ядре, угадывания корней нет
/// никогда, запись запрещена всегда (миграция только в памяти). Файл не пишется.
/// Явный режим сильнее общих defaults (P1): отсутствующий — пустые roots без
/// ошибки; нечитаемый/битый — пустые roots плюс текст ошибки.
fn load_real_config(path: &Path) -> (Config, Option<String>) {
    let loaded = anvil_core::config::load_readonly(path);
    (loaded.config, loaded.error)
}

struct ShellView {
    desktop_tray: desktop_tray::State,
    desktop_quick: desktop_quick::State,
    desktop_notify: desktop_notify::State,
    desktop_settings: desktop_settings::State,
    desktop_update: desktop_update::State,
    // Единственный источник настроек — `config.common` (L1 ревью): переключения
    // темы/языка правят его же, второго клона-настроек в оболочке нет.
    config: Config,
    config_path: Option<PathBuf>,
    working: Option<Working>,
    activity: Option<activity::Activity>,
    program_key: Option<String>,
    sync_appearance: bool,
    refresh_task: Option<Task<()>>,
    inputs: Vec<ProjectInput>,
    snapshot: DeckSnapshot,
    items: Vec<Item>,
    looks: Vec<ds::Look>,
    recent: Vec<ds::Recent>,
    live: bool,
    load_error: Option<String>,
    /// Когда «Состояние прочитано»: старт и каждое перечитывание (`F5`/кнопка).
    refreshed_at: i64,
    appearance: Option<gpui::Subscription>,
    activation: Option<gpui::Subscription>,
    /// Итоговая тема (выбор темы × системный контраст), уже применённая к
    /// полям ввода: возврат фокуса перечитывает контраст ОС и сравнивает
    /// с ней ([`refreshed_kind`]), рендер — при смене системной темы.
    applied_kind: GpuiThemeKind,
    route: Route,
    mode: ShellMode,
    selected_program: Option<usize>,
    forge_selection: Option<PathBuf>,
    forge_overview: forge_overview::State,
    forge_resources: forge_resources::State,
    forge_work: forge_work::State,
    forge_sources: forge_sources::State,
    forge_project: forge_project::State,
    forge_jobs: forge_jobs::State,
    forge_release: forge_release::State,
    forge_store: forge_store::State,
    forge_fleet: forge_fleet::State,
    servers: anvil_core::servers::State,
    server_ui: servers::Ui,
    server_tab: usize,
    server_actions: server_actions::State,
    server_console: server_console::State,
    server_install: server_install::State,
    server_machines: server_machines::State,
    server_overview: server_overview::State,
    server_prompts: server_prompts::State,
    forge_special: forge_special::State,
    log_open: bool,
    toasts: Toasts,
    /// Единственная ручка таймера тостов: замена отменяет предыдущий.
    toast_task: Option<Task<()>>,
    // Меню ⚙: состояние, ручки пунктов (не остановки Tab — см. `menu` набора).
    gear_menu: MenuState,
    focus_menu_items: Vec<FocusHandle>,
    focus_menu_container: FocusHandle,
    // Меню строки Пульта (`actions.rs`, задача 6.2): одно состояние на все
    // (виртуализированные) строки; цель — ключ предмета, не индекс: порядок
    // строк может пересчитаться, пока меню открыто. Ручки кнопок «…» — по
    // числу предметов (Tab), ручки пунктов меню кэшируются по ключу пункта.
    row_menu: MenuState,
    row_menu_for: Rc<RefCell<Option<String>>>,
    focus_row_actions: Vec<FocusHandle>,
    row_menu_container: FocusHandle,
    row_menu_item_focus: HashMap<String, FocusHandle>,
    // Диалоги каркаса: «О программе» и палитра. Подписки перехватчиков клавиш
    // живут в виде, пока диалоги могут открываться (ловушка Tab и Esc — набор).
    show_about: bool,
    about_state: DialogState,
    _guard_about: gpui::Subscription,
    focus_about_close: FocusHandle,
    show_palette: bool,
    palette_state: DialogState,
    _guard_palette: gpui::Subscription,
    palette_field: Entity<TextInput>,
    palette_text: SharedText,
    /// Запрос, виденный в последнем рендере: сменился — выбор строк с нуля.
    palette_query: String,
    /// Выбранная строка палитры: позиция в видимом списке.
    palette_sel: usize,
    palette_scroll: gpui::ScrollHandle,
    // Пульт (`rows.rs`, задачи 6.2/6.4): поле поиска списка, общий текст запроса,
    // запрос, виденный в последнем рендере Пульта, скролл `uniform_list` и
    // ручки фокуса поиска и контейнера списка (строки — `focus_programs`).
    deck_search_field: Entity<TextInput>,
    deck_search_text: SharedText,
    deck_query_seen: String,
    deck_scroll: gpui::UniformListScrollHandle,
    focus_deck_search: FocusHandle,
    focus_deck_list: FocusHandle,
    focus_palette_close: FocusHandle,
    focus_palette_input: FocusHandle,
    focus_palette_rows: Vec<FocusHandle>,
    focus_mode_deck: FocusHandle,
    focus_mode_forge: FocusHandle,
    focus_launcher: FocusHandle,
    focus_refresh: FocusHandle,
    focus_gear: FocusHandle,
    focus_theme_light: FocusHandle,
    focus_theme_system: FocusHandle,
    focus_theme_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_sidebar_projects: Vec<FocusHandle>,
    focus_sidebar_views: Vec<FocusHandle>,
    focus_programs: Vec<FocusHandle>,
    focus_recent: Vec<FocusHandle>,
    focus_chips: Vec<FocusHandle>,
    focus_console: FocusHandle,
    // Экран настроек (`settings.rs`): вкладка и ручки постоянных элементов.
    // Ручки и поля строк списков (корни, скрытые, убранное, закреплённое,
    // профили) создаются лениво при первом показе и кэшируются в картах:
    // их число задаёт конфиг, а не каркас.
    settings_tab: usize,
    focus_settings_tabs: Vec<FocusHandle>,
    focus_set_theme: Vec<FocusHandle>,
    focus_set_lang: Vec<FocusHandle>,
    focus_check_updates: FocusHandle,
    focus_prerelease: FocusHandle,
    focus_close_after: FocusHandle,
    focus_layout: FocusHandle,
    focus_open_on: Vec<FocusHandle>,
    focus_close_tray: FocusHandle,
    focus_autostart: FocusHandle,
    focus_notify_crash: FocusHandle,
    focus_notify: FocusHandle,
    focus_output: Vec<FocusHandle>,
    focus_force_after: Vec<FocusHandle>,
    focus_hotkey_change: FocusHandle,
    focus_runs_open: FocusHandle,
    focus_godot_choose: FocusHandle,
    focus_godot_path: FocusHandle,
    focus_kinds: Vec<FocusHandle>,
    focus_fetch: Vec<FocusHandle>,
    focus_build_jobs: Vec<FocusHandle>,
    focus_guard_enabled: FocusHandle,
    focus_guard_block: FocusHandle,
    focus_add_root: FocusHandle,
    /// Поле своего токена GitHub: создаётся лениво при первом показе секции
    /// «Кузница» (`settings.rs`), чтобы `disabled` совпадал с `can_edit()` на
    /// этот момент; текст держит общий холдер (`settings_token_text`).
    settings_token_field: Option<Entity<TextInput>>,
    /// Текущий текст поля токена: пишет `on_change` поля, читают «Сохранить»
    /// и доступность кнопок при рендере. Значение — только в памяти экрана.
    settings_token_text: Rc<RefCell<String>>,
    /// Есть ли свой токен в хранилище ОС; `None` — ещё не читали. Обновляется
    /// после сохранения/удаления; сам секрет сюда не попадает.
    settings_token_own: Option<bool>,
    settings_token_help: bool,
    settings_godot_help: bool,
    settings_autostart_help: bool,
    /// Автозапуск (`settings.rs`, 11.1): кэш состояния из реестра; `None` —
    /// ещё не читали, читается один раз при первом показе секции «Запуск»,
    /// а не каждый кадр. Обновляется только после успешной записи.
    settings_autostart: Option<bool>,
    settings_dyn_focus: HashMap<String, FocusHandle>,
    settings_alias_fields: HashMap<String, Entity<TextInput>>,
    /// Текущий текст полей псевдонимов по ключу предмета: `on_change` полей
    /// пишет сюда (приём поля палитры), экран применяет в конфиг при уходе
    /// с вкладки/экрана, а не на каждую букву (как `flush` в egui).
    settings_alias_texts: Rc<RefCell<HashMap<String, String>>>,
    // Запуск предметов (`runtime.rs`, задача 6.3): список и историю запусков
    // наполняет приём событий `runs`, здесь они только читаются и помечаются
    // (`stopping`/`seen`); гард T15 держит окно между запуском и снимком.
    runs: Vec<anvil_core::runs::Run>,
    history: anvil_core::launch::History,
    launch_guard: anvil_core::launch::LaunchGuard,
    /// Фоновые задачи запуска/остановки по ключу (`build:<ключ>`, `stop:<pid>`):
    /// ручка в карте держит задачу живой до завершения.
    runtime_tasks: HashMap<String, Task<()>>,
    /// Ждёт второй фазы остановки (принудительной): PID и время запуска из
    /// истории — для проверки `force_allowed` перед `force_stop`.
    runtime_force: Option<(u32, Option<i64>)>,
    // Страница программы (`program.rs`, задача 6.3): подтверждение остановки
    // (имя, PID, служба — для текста диалога; сам остановку делает оболочка
    // по индексу предмета), фильтр журнала «только ошибки» и снимок установки
    // одного предмета (`anvil_core::installs::scan`, ключ — ключ предмета):
    // скан диска на каждый кадр не зовётся, пересчитывается при смене предмета.
    program_stop: Option<(String, u32, bool)>,
    program_stop_state: DialogState,
    _guard_program_stop: gpui::Subscription,
    program_log_errors: bool,
    program_dyn_focus: HashMap<String, FocusHandle>,
    // Редактор профилей запуска (`program.rs`, задача 6.2): диалог страницы
    // программы, рабочая копия списка профилей проекта.
    program_presets: program::PresetsState,
}

impl ShellView {
    fn with(
        cx: &mut Context<Self>,
        config: Config,
        inputs: Vec<ProjectInput>,
        load_error: Option<String>,
        snapshot: DeckSnapshot,
        weak_slot: WeakSlot,
    ) -> Self {
        anvil_core::i18n::set(config.common.language);
        let (servers, server_ui) = Self::server_init(cx);
        let items = deck_items(&config, &inputs);
        let looks = deck_looks(&config, &items, &snapshot, anvil_core::i18n::now());
        // Пустой Пульт в egui «Недавно» не показывает (empty раньше recent) — так же здесь.
        let recent = if items.is_empty() { Vec::new() } else { ds::recent(&snapshot.recent_runs, &items) };
        let live = snapshot.live;
        let selected_program = if items.is_empty() { None } else { Some(0) };
        let focus_programs = items.iter().map(|_| tab_stop_handle(cx)).collect();
        let focus_row_actions = items.iter().map(|_| tab_stop_handle(cx)).collect();
        let focus_chips = items.iter().map(|_| tab_stop_handle(cx)).collect();
        let focus_recent = recent.iter().map(|_| tab_stop_handle(cx)).collect();
        let sidebar_project_count = forge_paths(&inputs, &config).len();
        // Поле палитры — настоящая сущность ввода набора, создаётся один раз:
        // текст уходит в общий холдер, вид будит `on_change` через слабый слот.
        // `on_submit` полю не вешают: Enter ведёт палитра (корень вида).
        let applied_kind = shell_theme_kind(
            config.common.theme,
            theme_gpui(config.common.theme).is_dark_in(cx),
            system_high_contrast(),
        );
        let palette0 = shell_palette_for_kind(applied_kind);
        let palette_text: SharedText = Rc::new(RefCell::new(String::new()));
        let focus_palette_input = tab_stop_handle(cx);
        let palette_field = {
            let shared = Rc::clone(&palette_text);
            let slot = Rc::clone(&weak_slot);
            cx.new(|_cx| {
                TextInput::new(palette0, anvil_core::i18n::t("Найти или запустить…"), focus_palette_input.clone())
                    .element_id(ElementId::from("shell-palette-input"))
                    .placeholder(anvil_core::i18n::t("Найти или запустить…"))
                    .on_change(move |value, _window, cx| {
                        *shared.borrow_mut() = value.to_owned();
                        notify_parent(&slot, cx);
                    })
            })
        };
        // Поле поиска Пульта (`rows.rs`) — та же схема холдера текста и слабого
        // слота, что у палитры: запрос читает экран Пульта при рендере.
        let deck_search_text: SharedText = Rc::new(RefCell::new(String::new()));
        let focus_deck_search = tab_stop_handle(cx);
        let deck_search_field = {
            let shared = Rc::clone(&deck_search_text);
            let slot = Rc::clone(&weak_slot);
            cx.new(|_cx| {
                TextInput::search(
                    palette0,
                    anvil_core::i18n::t("Поиск программ"),
                    anvil_core::i18n::t("Поиск программ"),
                    anvil_core::i18n::t("Очистить поиск"),
                    focus_deck_search.clone(),
                )
                .element_id(ElementId::from("shell-deck-search"))
                .on_change(move |value, _window, cx| {
                    *shared.borrow_mut() = value.to_owned();
                    notify_parent(&slot, cx);
                })
            })
        };
        // Поле токена GitHub создаётся лениво в `settings.rs` при первом
        // показе секции «Кузница»: здесь рабочего профиля ещё нет, поэтому
        // `can_edit()` будущего поля в момент создания не известен.
        // Перехватчики клавиш диалогов: по одному на состояние, подписки — в виде.
        let about_state = DialogState::new();
        let guard_about = install_key_guard(about_state.clone(), cx);
        let palette_state = DialogState::new();
        let guard_palette = install_key_guard(palette_state.clone(), cx);
        let program_stop_state = DialogState::new();
        let guard_program_stop = install_key_guard(program_stop_state.clone(), cx);
        let focus_gear = tab_stop_handle(cx);
        let mut gear_menu = MenuState::new();
        gear_menu.bind_trigger_focus(focus_gear.clone());
        // Ошибка чтения конфига — тостом сразу (баннер на Пульте её дублирует
        // намеренно: старт может быть не на Пульте после будущих маршрутов).
        let startup_error = load_error.as_ref().map(|error| {
            let first_line = error.lines().next().unwrap_or(error.as_str());
            format!("{}: {first_line}", anvil_core::i18n::t("Настройки не прочитаны"))
        });
        let mut view = ShellView {
            config,
            inputs,
            config_path: None,
            working: None,
            activity: None,
            program_key: None,
            sync_appearance: false,
            refresh_task: None,
            snapshot,
            items,
            looks,
            recent,
            live,
            load_error,
            refreshed_at: anvil_core::i18n::now(),
            appearance: None,
            activation: None,
            applied_kind,
            route: Route::Deck,
            mode: ShellMode::Deck,
            selected_program,
            forge_selection: None,
            forge_overview: Default::default(),
            forge_resources: Default::default(),
            forge_work: Default::default(),
            forge_sources: Default::default(),
            forge_project: Default::default(),
            forge_jobs: Default::default(),
            forge_release: Default::default(),
            forge_store: Default::default(),
            forge_fleet: Default::default(),
            desktop_tray: Default::default(),
            desktop_quick: Default::default(),
            desktop_notify: Default::default(),
            desktop_settings: Default::default(),
            desktop_update: Default::default(),
            servers,
            server_ui,
            server_tab: 0,
            server_actions: Default::default(),
            server_console: Default::default(),
            server_install: Default::default(),
            server_machines: Default::default(),
            server_overview: Default::default(),
            server_prompts: Default::default(),
            forge_special: Default::default(),
            log_open: false,
            toasts: Toasts::new(),
            toast_task: None,
            gear_menu,
            focus_menu_items: (0..gear_entries().len()).map(|_| cx.focus_handle()).collect(),
            focus_menu_container: cx.focus_handle(),
            row_menu: MenuState::new(),
            row_menu_for: Rc::new(RefCell::new(None)),
            focus_row_actions,
            row_menu_container: cx.focus_handle(),
            row_menu_item_focus: HashMap::new(),
            show_about: false,
            about_state,
            _guard_about: guard_about,
            focus_about_close: tab_stop_handle(cx),
            show_palette: false,
            palette_state,
            _guard_palette: guard_palette,
            palette_field,
            palette_text,
            palette_query: String::new(),
            palette_sel: 0,
            palette_scroll: gpui::ScrollHandle::new(),
            deck_search_field,
            deck_search_text,
            deck_query_seen: String::new(),
            deck_scroll: gpui::UniformListScrollHandle::new(),
            focus_deck_search,
            focus_deck_list: cx.focus_handle(),
            focus_palette_close: tab_stop_handle(cx),
            focus_palette_input,
            focus_palette_rows: PALETTE_COMMANDS.iter().map(|_| tab_stop_handle(cx)).collect(),
            focus_mode_deck: tab_stop_handle(cx),
            focus_mode_forge: tab_stop_handle(cx),
            focus_launcher: tab_stop_handle(cx),
            focus_refresh: tab_stop_handle(cx),
            focus_gear,
            focus_theme_light: tab_stop_handle(cx),
            focus_theme_system: tab_stop_handle(cx),
            focus_theme_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_sidebar_projects: (0..sidebar_project_count).map(|_| tab_stop_handle(cx)).collect(),
            focus_sidebar_views: FORGE_VIEWS.iter().map(|_| tab_stop_handle(cx)).collect(),
            focus_programs,
            focus_recent,
            focus_chips,
            focus_console: tab_stop_handle(cx),
            settings_tab: 0,
            focus_settings_tabs: (0..5).map(|_| tab_stop_handle(cx)).collect(),
            focus_set_theme: (0..3).map(|_| tab_stop_handle(cx)).collect(),
            focus_set_lang: (0..2).map(|_| tab_stop_handle(cx)).collect(),
            focus_check_updates: tab_stop_handle(cx),
            focus_prerelease: tab_stop_handle(cx),
            focus_close_after: tab_stop_handle(cx),
            focus_layout: tab_stop_handle(cx),
            focus_open_on: (0..3).map(|_| tab_stop_handle(cx)).collect(),
            focus_close_tray: tab_stop_handle(cx),
            focus_autostart: tab_stop_handle(cx),
            focus_notify_crash: tab_stop_handle(cx),
            focus_notify: tab_stop_handle(cx),
            focus_output: (0..3).map(|_| tab_stop_handle(cx)).collect(),
            focus_force_after: (0..3).map(|_| tab_stop_handle(cx)).collect(),
            focus_hotkey_change: tab_stop_handle(cx),
            focus_runs_open: tab_stop_handle(cx),
            focus_godot_choose: tab_stop_handle(cx),
            focus_godot_path: tab_stop_handle(cx),
            focus_kinds: (0..4).map(|_| tab_stop_handle(cx)).collect(),
            focus_fetch: (0..4).map(|_| tab_stop_handle(cx)).collect(),
            focus_build_jobs: (0..4).map(|_| tab_stop_handle(cx)).collect(),
            focus_guard_enabled: tab_stop_handle(cx),
            focus_guard_block: tab_stop_handle(cx),
            focus_add_root: tab_stop_handle(cx),
            settings_token_field: None,
            settings_token_text: Rc::new(RefCell::new(String::new())),
            settings_token_own: None,
            settings_token_help: false,
            settings_godot_help: false,
            settings_autostart_help: false,
            settings_autostart: None,
            settings_dyn_focus: HashMap::new(),
            settings_alias_fields: HashMap::new(),
            settings_alias_texts: Rc::new(RefCell::new(HashMap::new())),
            runs: Vec::new(),
            history: anvil_core::launch::History::new(),
            launch_guard: anvil_core::launch::LaunchGuard::new(),
            runtime_tasks: HashMap::new(),
            runtime_force: None,
            program_stop: None,
            program_stop_state,
            _guard_program_stop: guard_program_stop,
            program_log_errors: false,
            program_dyn_focus: HashMap::new(),
            program_presets: Default::default(),
        };
        if let Some(text) = startup_error {
            view.toasts.push(text, Tone::Warning);
        }
        view.arm_toasts(cx);
        view
    }

    /// Язык для виджетов набора и локальных строк оболочки.
    fn lang(&self) -> GpuiLang {
        lang_gpui(self.config.common.language)
    }

    fn palette(&self, window: &gpui::Window) -> Palette {
        // Акцент Anvil — фиолетовый, как в egui-версии (`app::ACCENT`), в обычной теме.
        // Тема ядра задаёт основу (System следует теме окна, явный выбор всегда
        // старше системного), системный высокий контраст ОС — контрастность
        // (своей настройки контраста у оболочки нет: выбор всегда системный).
        shell_palette_for_kind(shell_theme_kind(
            self.config.common.theme,
            appearance_is_dark(window.appearance()),
            system_high_contrast(),
        ))
    }

    /// Текущую палитру окна — всем сущностям ввода, которые держат свою копию
    /// (поля палитры, поиска Пульта и экрана настроек, поля списков): смена
    /// темы, системного контраста или внешнего вида иначе до них не доходит.
    fn push_palette(&self, window: &Window, cx: &mut Context<Self>) {
        let palette = self.palette(window);
        self.palette_field.update(cx, |field, cx| field.set_palette(palette, cx));
        self.deck_search_field.update(cx, |field, cx| field.set_palette(palette, cx));
        if let Some(field) = &self.settings_token_field {
            field.update(cx, |field, cx| field.set_palette(palette, cx));
        }
        for field in self
            .settings_alias_fields
            .values()
            .chain(self.forge_sources.fields.values())
            .chain(self.forge_fleet.form_fields.values())
            .chain(self.forge_store.search_field.iter())
            .chain(self.forge_release.custom_field.iter())
            .chain(self.forge_release.notes_fields.iter())
            .chain(self.program_presets.fields.values())
        {
            field.update(cx, |field, cx| field.set_palette(palette, cx));
        }
    }

    /// Окно получило фокус (как `KitRoot` в `bootstrap.rs` набора): системное
    /// «меньше движения» перечитать сейчас — ручное переопределение набора
    /// старше системного флага и действует внутри; флаг контраста ОС тоже
    /// перечитать без троттлинга и, если итоговая тема сменилась, применить
    /// палитру к полям и перерисоваться. Ручная тема при этом не затирается:
    /// она задаёт основу контрастной темы ([`shell_theme_kind`]).
    fn refresh_on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_active() {
            return;
        }
        apply_system_motion_now(cx);
        let kind = refreshed_kind(
            self.applied_kind,
            self.config.common.theme,
            appearance_is_dark(window.appearance()),
            system_high_contrast_now(),
        );
        if let Some(kind) = kind {
            self.applied_kind = kind;
            self.push_palette(window, cx);
            cx.notify();
        }
    }

    fn set_theme(&mut self, theme: anvil_core::ThemeChoice, window: &mut Window, cx: &mut Context<Self>) {
        self.config.common.theme = theme;
        if self.can_edit() {
            self.working.as_mut().unwrap().theme_override = None;
            self.save_settings(cx);
        }
        // Поля ввода — сущности со своей палитрой: тот же цвет, что у окна.
        self.applied_kind =
            shell_theme_kind(self.config.common.theme, appearance_is_dark(window.appearance()), system_high_contrast());
        self.push_palette(window, cx);
        cx.notify();
    }

    fn set_lang(&mut self, lang: anvil_core::Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.config.common.language = lang;
        if self.can_edit() {
            self.working.as_mut().unwrap().language_override = None;
            self.save_settings(cx);
        }
        self.apply_language(window, cx);
    }

    fn apply_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = self.config.common.language;
        anvil_core::i18n::set(lang);
        anvil_gpui::set_language(cx, lang_gpui(lang));
        window.set_window_title("Anvil");
        let hint = anvil_core::i18n::t("Найти или запустить…");
        self.palette_field.update(cx, |field, cx| field.set_localization(hint, hint, cx));
        let deck_hint = anvil_core::i18n::t("Поиск программ");
        self.deck_search_field.update(cx, |field, cx| field.set_localization(deck_hint, deck_hint, cx));
        // Поля экрана настроек: имя и подсказка на новом языке.
        let token_name = anvil_core::i18n::t("Токен GitHub");
        let token_hint = anvil_core::i18n::t("Токен: github_pat_…");
        if let Some(field) = &self.settings_token_field {
            field.update(cx, |field, cx| field.set_localization(token_name, token_hint, cx));
        }
        let alias_hint = anvil_core::i18n::t("псевдоним");
        use anvil_core::i18n::t;
        for (field, name, hint) in [
            (self.forge_store.search_field.as_ref(), t("Найти программу"), t("Найти программу")),
            (
                self.forge_sources.fields.get("address"),
                t("Адрес репозитория"),
                t("владелец/репозиторий или адрес на GitHub"),
            ),
            (self.forge_sources.fields.get("filter"), t("Найти репозиторий"), t("Найти репозиторий")),
            (self.forge_release.custom_field.as_ref(), t("Своя версия"), "1.2.3"),
        ] {
            if let Some(field) = field {
                field.update(cx, |field, cx| {
                    field.set_localization(name, hint, cx);
                    field.set_clear_name(t("Очистить поиск"), cx);
                });
            }
        }
        for field in &self.forge_release.notes_fields {
            field.update(cx, |field, cx| field.set_localization(t("Строка заметок"), "", cx));
        }
        for field in self.settings_alias_fields.values() {
            field.update(cx, |field, cx| field.set_localization(alias_hint, alias_hint, cx));
        }
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }

    /// Открыт ли модальный диалог каркаса: фоновые сочетания при этом молчат
    /// (перехватчик клавиш диалога фону и так не даёт хода — проверка в
    /// обработчиках второй рубеж, как в примере диалогов набора).
    fn any_dialog_open(&self) -> bool {
        self.about_state.is_open()
            || self.palette_state.is_open()
            || self.program_stop_state.is_open()
            || self.program_presets.dialog.is_open()
            || self.forge_resources.dlg.is_open()
            || self.forge_fleet.ask_state.is_open()
            || self.forge_fleet.form_state.is_open()
            || self.server_machines_open()
            || self.server_install_open()
            || self.server_prompts_open()
            || self.server_actions_open()
            || self.server_console_open()
    }

    /// Перейти на маршрут: режим сегментов шапки следует маршруту, кроме
    /// «Настроек» — они поверх текущего режима и его не меняют.
    fn goto(&mut self, route: Route, cx: &mut Context<Self>) {
        // Уход с экрана настроек сначала записывает псевдонимы, набранные
        // без отдельной фиксации (как закрытие диалога в egui, `flush`).
        if self.route == Route::Settings && route != Route::Settings {
            self.discard_token_input();
            self.desktop_settings_cancel_capture(cx);
            self.settings_flush_aliases(cx);
        }
        self.program_key = None;
        self.route = route;
        if let Some(mode) = route.mode() {
            self.mode = mode;
        }
        cx.notify();
    }

    /// Сменить режим сегментами шапки или `Ctrl+1`/`Ctrl+2`.
    fn goto_mode(&mut self, mode: ShellMode, cx: &mut Context<Self>) {
        let route = apply_mode(self.route, mode);
        self.goto(route, cx);
    }

    /// Один отменяемый таймер по ближайшей границе стопки тостов: предыдущая
    /// ручка заменяется, новая ставится только при непустой границе (без
    /// тостов постоянных кадров нет). Приём из примера обратной связи набора.
    fn arm_toasts(&mut self, cx: &mut Context<Self>) {
        self.toast_task = None;
        if let Some(delay) = self.toasts.next_transition_in(Instant::now()) {
            self.toast_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |this, cx| {
                    this.toasts.tick(Instant::now());
                    // Кадр на каждой границе: в начале ухода тост ещё жив, но
                    // фаза уже Leaving — без кадра анимация ухода не стартует.
                    cx.notify();
                    this.arm_toasts(cx);
                });
            }));
        }
    }

    fn push_toast(&mut self, text: String, tone: Tone, cx: &mut Context<Self>) {
        self.toasts.push(text, tone);
        self.arm_toasts(cx);
    }

    /// В режиме чтения заново получить данные вне потока окна. Пока идёт
    /// запрос, второй F5 не запускает ещё один обход тех же каталогов.
    fn refresh_all(&mut self, cx: &mut Context<Self>) {
        if self.servers.any_busy() || self.servers.prompt.is_some() || self.servers.reopen.is_some() {
            self.push_toast(anvil_core::i18n::t("Подождите: на машине идёт работа.").into(), Tone::Warning, cx);
            return;
        }
        if self.working.is_some() {
            self.reload_working(cx);
            return;
        }
        let Some(path) = self.config_path.clone() else {
            self.refresh_deck(cx);
            return;
        };
        if self.refresh_task.is_some() {
            return;
        }
        let read = cx.background_executor().spawn(async move {
            let (config, error) = load_real_config(&path);
            let inputs = anvil_core::source::project_inputs(&config);
            (config, inputs, error)
        });
        self.refresh_task = Some(cx.spawn(async move |this, cx| {
            let (mut config, inputs, error) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.refresh_task = None;
                this.load_error = error;
                if let Some(error) = &this.load_error {
                    this.push_toast(
                        format!("{}: {error}", anvil_core::i18n::t("Не удалось прочитать настройки")),
                        Tone::Danger,
                        cx,
                    );
                    return;
                }
                config.common.language = this.config.common.language;
                config.common.theme = this.config.common.theme;
                this.config = config;
                this.inputs = inputs;
                this.server_load();
                this.refresh_deck(cx);
            });
        }));
    }

    fn refresh_deck(&mut self, cx: &mut Context<Self>) {
        let now = anvil_core::i18n::now();
        let selected = self.selected_item().map(|item| item.key.clone());
        self.items = deck_items(&self.config, &self.inputs);
        self.selected_program = selected.and_then(|key| self.items.iter().position(|item| item.key == key));
        self.refresh_live(cx);
        self.focus_programs.resize_with(self.items.len(), || tab_stop_handle(cx));
        self.focus_row_actions.resize_with(self.items.len(), || tab_stop_handle(cx));
        self.focus_chips.resize_with(self.items.len(), || tab_stop_handle(cx));
        let paths = forge_paths(&self.inputs, &self.config);
        if self.forge_selection.as_ref().is_some_and(|path| !paths.contains(path)) {
            self.forge_selection = None;
        }
        self.focus_sidebar_projects.resize_with(paths.len(), || tab_stop_handle(cx));
        self.looks = deck_looks(&self.config, &self.items, &self.snapshot, now);
        self.recent =
            if self.items.is_empty() { Vec::new() } else { ds::recent(&self.snapshot.recent_runs, &self.items) };
        self.focus_recent.resize_with(self.recent.len(), || tab_stop_handle(cx));
        if self.selected_program.is_none_or(|index| index >= self.items.len()) {
            self.selected_program = if self.items.is_empty() { None } else { Some(0) };
        }
        self.refreshed_at = now;
        self.push_toast(
            format!("{} {}", anvil_core::i18n::t("Состояние прочитано"), anvil_core::i18n::ago(now)),
            Tone::Success,
            cx,
        );
        cx.notify();
    }

    /// Завершить уход меню ⚙ по таймеру ступени `LEAVE` (при уменьшенном
    /// движении — сразу); поколение состояния отсекает протухший таймер.
    /// Приём из примера меню набора.
    fn schedule_gear_finish(&mut self, cx: &mut Context<Self>) {
        if Motion::reduced(cx) {
            self.gear_menu.finish_close();
            return;
        }
        let generation = self.gear_menu.generation();
        let delay = motion::duration(motion::LEAVE);
        let view = cx.entity().downgrade();
        let app = cx.to_async();
        app.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            let _ = view.update(cx, |this, cx| {
                if this.gear_menu.generation() == generation {
                    this.gear_menu.finish_close();
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Щелчок/Enter по шестерёнке: открыть меню и поставить фокус на первый
    /// пункт; повторно — уйти в уход.
    fn toggle_gear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.gear_menu.is_open() {
            self.gear_menu.begin_close();
            self.schedule_gear_finish(cx);
        } else {
            self.gear_menu.set_open(true);
            let entries = gear_entries();
            focus_edge_item_scrolled(
                &entries,
                &self.focus_menu_items,
                Some(&self.gear_menu.scroll_handle()),
                true,
                window,
                cx,
            );
            self.schedule_gear_finish(cx);
        }
        cx.notify();
    }

    /// Активация пункта меню ⚙: уйти, вернуть фокус шестерёнке, сделать дело.
    /// Фокус возвращается до открытия диалога — «О программе» запомнит именно
    /// шестерёнку местом возврата.
    fn activate_gear(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.gear_menu.begin_close();
        self.gear_menu.return_focus(window, cx);
        self.schedule_gear_finish(cx);
        match index {
            0 => self.goto(Route::Settings, cx),
            1 => self.open_about(window, cx),
            2 => self.open_gallery(cx),
            _ => cx.notify(),
        }
    }

    /// Закрытие меню по Escape/Tab изнутри: фокус триггеру компонент уже вернул.
    fn close_gear(&mut self, cx: &mut Context<Self>) {
        self.gear_menu.begin_close();
        self.schedule_gear_finish(cx);
        cx.notify();
    }

    /// Щелчок мимо меню: уход и фокус шестерёнке.
    fn dismiss_gear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.gear_menu.begin_close();
        self.gear_menu.return_focus(window, cx);
        self.schedule_gear_finish(cx);
        cx.notify();
    }

    /// Витрина получает копию настроек окна.
    fn open_gallery(&self, cx: &mut Context<Self>) {
        let settings = gpui_kit_gallery::GallerySettings {
            theme: theme_gpui(self.config.common.theme),
            lang: self.lang(),
            ..Default::default()
        };
        gpui_kit_gallery::open_gallery(cx, settings).detach_and_log_err(cx);
    }

    fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.about_state.open(window, cx);
        self.show_about = true;
        cx.notify();
    }

    fn close_about(&mut self, cx: &mut Context<Self>) {
        self.show_about = false;
        cx.notify();
    }

    /// Открыть палитру со свежим запросом: текст поля чистится задачей вне
    /// обновления вида (`on_change` будит вид — синхронная чистка в обновлении
    /// аренда того же вида паникует; приём из примера диалогов набора).
    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_state.open(window, cx);
        self.palette_scroll.scroll_to_item(0);
        self.palette_sel = 0;
        self.palette_text.borrow_mut().clear();
        let field = self.palette_field.clone();
        let handle = window.window_handle();
        cx.spawn(async move |_this, cx| {
            let _ = cx.update_window(handle, |_root, window, app| {
                field.update(app, |field, cx| field.set_value("", window, cx));
            });
        })
        .detach();
        self.show_palette = true;
        cx.notify();
    }

    /// Закрыть палитру программно (активация строки, `Ctrl+K` повторно):
    /// состояние завершает уход и возвращает фокус инициатору.
    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_state.complete(window, cx);
        self.show_palette = false;
        cx.notify();
    }

    /// Закрытие палитры изнутри диалога (Esc, крестик, щелчок мимо): уход и
    /// возврат фокуса ведёт состояние диалога, вид только снимает показ.
    fn cancel_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_palette = false;
        self.desktop_quick_finish(false, window, cx);
        cx.notify();
    }

    /// Подписи строк палитры сейчас (у консоли — по состоянию).
    fn palette_labels(&self) -> Vec<String> {
        PALETTE_COMMANDS
            .iter()
            .map(|command| palette_label(command, self.log_open))
            .chain(self.items.iter().map(|item| {
                let mut name = item.name.clone();
                if !item.caption.is_empty() && item.caption != name {
                    name.push_str(&format!(" · {}", item.caption));
                }
                if let Some(alias) =
                    self.config.deck.aliases.get(&item.key).filter(|a| !a.is_empty() && **a != item.name)
                {
                    name.push_str(&format!(" · {alias}"));
                }
                name
            }))
            .collect()
    }

    /// Видимые строки палитры по текущему запросу поля.
    fn palette_visible_now(&self) -> Vec<usize> {
        let query = self.palette_text.borrow().clone();
        launcher_results(
            &self.palette_labels(),
            &query,
            self.config.quick.layout,
            &self.items,
            &self.looks,
            &self.config.deck,
        )
    }

    /// Выполнить действие строки палитры (палитра к этому моменту закрыта).
    fn run_palette_action(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            PaletteAction::Route(route) => self.goto(route, cx),
            PaletteAction::Refresh => self.refresh_all(cx),
            PaletteAction::Console => {
                self.log_open = !self.log_open;
                cx.notify();
            }
            PaletteAction::About => self.open_about(window, cx),
            PaletteAction::Gallery => self.open_gallery(cx),
        }
    }

    /// Активировать выбранную строку палитры: сначала закрыть её (фокус —
    /// инициатору), потом делать дело уже поверх основного окна.
    fn activate_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.palette_visible_now();
        let Some(&index) = visible.get(self.palette_sel.min(visible.len().saturating_sub(1))) else {
            return;
        };
        self.activate_result(index, window, cx);
    }

    fn activate_result(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        if let Some(command) = PALETTE_COMMANDS.get(index) {
            self.desktop_quick_keep();
            self.run_palette_action(command.action, window, cx);
        } else {
            let item = index - PALETTE_COMMANDS.len();
            if self.opens_program_page(item) {
                self.desktop_quick_keep();
            }
            self.item_primary(item, false, false, cx);
            self.desktop_quick_finish(true, window, cx);
        }
    }

    fn opens_program_page(&self, item: usize) -> bool {
        use ds::MainAction::{Install, Journal, Nothing};
        !self.live
            || !self.can_edit()
            || self.looks.get(item).is_none_or(|look| look.this || matches!(look.main, Install | Journal | Nothing))
    }

    /// Клавиши палитры поверх поля: стрелки двигают выбор, Enter активирует.
    /// Поле на ↑/↓/Enter не отвечает и распространение не останавливает —
    /// события доходят сюда пузырями от сфокусированного поля.
    fn palette_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette_state.is_open() {
            return;
        }
        let visible_len = self.palette_visible_now().len();
        match event.keystroke.key.as_str() {
            "down" | "arrowdown" => {
                cx.stop_propagation();
                if visible_len > 0 {
                    self.palette_sel = (self.palette_sel + 1) % visible_len;
                    self.palette_scroll.scroll_to_item(self.palette_sel);
                }
                cx.notify();
            }
            "up" | "arrowup" => {
                cx.stop_propagation();
                if visible_len > 0 {
                    self.palette_sel = (self.palette_sel + visible_len - 1) % visible_len;
                    self.palette_scroll.scroll_to_item(self.palette_sel);
                }
                cx.notify();
            }
            "enter" => {
                // Enter вне поля (например, на крестике) — не палитре: кнопка
                // под фокусом активирует себя сама, как обычно.
                let in_field = window.focused(cx).as_ref() == Some(&self.focus_palette_input);
                if in_field {
                    cx.stop_propagation();
                    self.activate_palette(window, cx);
                }
            }
            _ => {}
        }
    }

    // ─── Сочетания каркаса (`shortcuts` egui): при открытом диалоге молчат,
    // кроме самой палитры — повторный `Ctrl+K` её закрывает, как в egui. ───

    fn on_refresh(&mut self, _: &ShellRefresh, _window: &mut Window, cx: &mut Context<Self>) {
        if self.any_dialog_open() {
            return;
        }
        self.refresh_all(cx);
    }

    fn on_settings_key(&mut self, _: &ShellSettings, _window: &mut Window, cx: &mut Context<Self>) {
        if self.any_dialog_open() {
            return;
        }
        self.goto(Route::Settings, cx);
    }

    fn on_palette_key(&mut self, _: &ShellPalette, window: &mut Window, cx: &mut Context<Self>) {
        if self.any_dialog_open() && !self.palette_state.is_open() {
            return;
        }
        if self.palette_state.is_open() {
            self.close_palette(window, cx);
            self.desktop_quick_finish(false, window, cx);
        } else {
            self.open_palette(window, cx);
        }
    }

    fn on_toggle_view(&mut self, _: &ShellToggleView, _window: &mut Window, cx: &mut Context<Self>) {
        if self.any_dialog_open() {
            return;
        }
        let route = toggle_overview(self.route);
        self.goto(route, cx);
    }

    fn on_mode_deck(&mut self, _: &ShellModeDeck, _window: &mut Window, cx: &mut Context<Self>) {
        if self.any_dialog_open() {
            return;
        }
        self.goto_mode(ShellMode::Deck, cx);
    }

    fn on_mode_forge(&mut self, _: &ShellModeForge, _window: &mut Window, cx: &mut Context<Self>) {
        if self.any_dialog_open() {
            return;
        }
        self.goto_mode(ShellMode::Forge, cx);
    }

    fn on_console_key(&mut self, _: &ShellConsole, _window: &mut Window, cx: &mut Context<Self>) {
        if self.any_dialog_open() {
            return;
        }
        self.log_open = !self.log_open;
        cx.notify();
    }

    fn selected_item(&self) -> Option<&Item> {
        self.selected_program.and_then(|i| self.items.get(i))
    }

    /// Подпись строки: подпись предмета, у службы — бинарник (у неё caption пуст).
    fn secondary(&self, item: &Item) -> String {
        let mut text = if item.caption.is_empty() {
            item.bin.clone().unwrap_or_else(|| item.kind.label().to_owned())
        } else {
            item.caption.clone()
        };
        if item.no_git {
            text.push_str(&format!(" · {}", anvil_core::i18n::t("без git")));
        }
        text
    }

    /// Выбранный профиль демо-предмета: пресеты и выбор — из демо-`Config` ядра.
    /// Установленных копий в демо нет (`installed = false`), к диску не ходим.
    fn chosen_profile_label(&self, item: &Item) -> String {
        let presets = self.config.project(&item.project).presets;
        let list = profiles(item, &presets, false);
        chosen(&list, self.config.deck.profile.get(&item.key).map(String::as_str)).label()
    }

    /// База основной области: поля и фон по гайдлайну, дальше — заголовок экрана.
    fn page_base(palette: Palette) -> Div {
        div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .px(px(sizes::CONTENT_PAD_X))
            .py(px(sizes::CONTENT_PAD_Y))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_SECTIONS))
            .bg(col(palette.bg))
    }

    fn forge_project_path(&self) -> Option<PathBuf> {
        self.forge_selection
            .clone()
            .or_else(|| self.selected_item().map(|i| i.project.clone()))
            .or_else(|| forge_paths(&self.inputs, &self.config).into_iter().next())
    }

    fn demo_mode(&self) -> bool {
        self.working.is_none() && self.config_path.is_none()
    }

    fn open_forge_project(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !forge_paths(&self.inputs, &self.config).contains(&path) {
            return;
        }
        self.forge_selection = Some(path);
        self.goto(Route::ForgeProject, cx);
    }

    fn content(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.route == Route::Deck
            && let Some(key) = &self.program_key
        {
            if let Some(index) = self.items.iter().position(|item| &item.key == key) {
                return self.program_content(index, palette, cx);
            }
            self.program_key = None;
        }
        match self.route {
            Route::Deck => self.deck_content(palette, window, cx),
            Route::ForgeProject => self.forge_project(palette, window, cx),
            Route::ForgeSources => self.forge_sources(palette, window, cx),
            Route::ForgeOverview => self.forge_overview(palette, window, cx),
            Route::ForgeWork => self.forge_work(palette, window, cx),
            Route::ForgeResources => self.forge_resources(palette, window, cx),
            Route::ForgeFleet => self.forge_fleet(palette, window, cx),
            Route::ForgeStore => self.forge_store(palette, window, cx),
            Route::ForgeServers => self.server_page(palette, window, cx),
            Route::Settings => self.settings_content(palette, window, cx),
        }
    }
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.can_edit() && !self.desktop_tray.started {
            self.desktop_tray_init(window, cx);
            self.desktop_quick_init(window, cx);
            self.desktop_notify_init(window, cx);
            self.desktop_update_init(window, cx);
        }
        if std::mem::take(&mut self.sync_appearance) {
            self.apply_language(window, cx);
            self.applied_kind = shell_theme_kind(
                self.config.common.theme,
                appearance_is_dark(window.appearance()),
                system_high_contrast(),
            );
            self.push_palette(window, cx);
        }
        if self.appearance.is_none() {
            self.appearance =
                Some(anvil_gpui::observe_system_theme(cx, window, |view| theme_gpui(view.config.common.theme)));
        }
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                this.refresh_on_activation(window, cx);
            }));
        }
        // Системная тема/контраст могли смениться без фокуса (тема — при
        // выбранной System, контраст — перечитывается с троттлингом набора):
        // поля ввода держат свою палитру, синхронизировать при смене итога.
        let kind_now =
            shell_theme_kind(self.config.common.theme, appearance_is_dark(window.appearance()), system_high_contrast());
        if kind_now != self.applied_kind {
            self.applied_kind = kind_now;
            self.push_palette(window, cx);
        }
        let palette = self.palette(window);
        let lang = self.lang();
        let viewport_w = f32::from(window.viewport_size().width);

        // Шапка как в egui (`top_bar`): бренд, сегменты режима, поле палитры;
        // справа — перечитать, меню ⚙, тема и язык. Поле палитры широкое
        // (в egui 340): здесь оно гибкое и уступает место при сужении окна.
        let mode_name = anvil_core::i18n::t("Пульт / Кузница");
        let launcher_hint = anvil_core::i18n::t("Найти или запустить…");
        let gear_trigger = div().on_children_prepainted(self.gear_menu.capture()).child(
            IconButton::new(palette, "shell-gear", Icon::Gear, anvil_core::i18n::t("Меню"))
                .tooltip(anvil_core::i18n::t("Меню"))
                .focus(self.focus_gear.clone())
                .on_click(cx, |this, window, cx| this.toggle_gear(window, cx)),
        );
        let header = TopBar::new(palette, "shell-top-bar", anvil_core::i18n::t("Шапка окна"))
            .leading(Brand::new(palette, Icon::Hive, "Anvil"))
            .center(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        Segmented::new(
                            palette,
                            "shell-mode",
                            mode_name,
                            vec![
                                SegmentedOption::new(ShellMode::Deck, anvil_core::i18n::t("Пульт")).icon(Icon::Play),
                                SegmentedOption::new(ShellMode::Forge, anvil_core::i18n::t("Кузница"))
                                    .icon(Icon::Hammer),
                            ],
                            self.mode,
                        )
                        .focus_handles(vec![self.focus_mode_deck.clone(), self.focus_mode_forge.clone()])
                        .on_change(cx, |this, mode, _w, cx| this.goto_mode(mode, cx)),
                    )
                    .child(
                        div().flex_1().min_w(px(0.0)).child(
                            Button::secondary(palette, "shell-palette-launcher", launcher_hint)
                                .label(launcher_hint)
                                .focus(self.focus_launcher.clone())
                                .on_click(cx, |this, window, cx| this.open_palette(window, cx)),
                        ),
                    ),
            )
            .trailing(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        IconButton::new(
                            palette,
                            "shell-refresh",
                            Icon::Refresh,
                            anvil_core::i18n::t("Перечитать всё · F5"),
                        )
                        .tooltip(anvil_core::i18n::t("Перечитать всё · F5"))
                        .focus(self.focus_refresh.clone())
                        .on_click(cx, |this, _w, cx| this.refresh_all(cx)),
                    )
                    .child(gear_trigger)
                    .child(
                        Segmented::new(
                            palette,
                            "shell-theme",
                            tr(lang, "Тема"),
                            vec![
                                SegmentedOption::new(GpuiTheme::System, tr(lang, "Система")),
                                SegmentedOption::new(GpuiTheme::Light, tr(lang, "Светлая")),
                                SegmentedOption::new(GpuiTheme::Dark, tr(lang, "Тёмная")),
                            ],
                            theme_gpui(self.config.common.theme),
                        )
                        .focus_handles(vec![
                            self.focus_theme_system.clone(),
                            self.focus_theme_light.clone(),
                            self.focus_theme_dark.clone(),
                        ])
                        .on_change(cx, |this, choice, w, cx| this.set_theme(theme_core(choice), w, cx)),
                    )
                    .child(
                        Segmented::new(
                            palette,
                            "shell-lang",
                            tr(lang, "Язык"),
                            vec![
                                SegmentedOption::new(GpuiLang::Ru, GpuiLang::Ru.native_name()),
                                SegmentedOption::new(GpuiLang::En, GpuiLang::En.native_name()),
                            ],
                            lang,
                        )
                        .focus_handles(vec![self.focus_ru.clone(), self.focus_en.clone()])
                        .on_change(cx, |this, l, w, cx| this.set_lang(lang_core(l), w, cx)),
                    ),
            )
            .available_width(viewport_w);

        // Боковая панель — только в Кузнице (режим, не маршрут: «Настройки»
        // поверх Кузницы панель не прячут). Проекты — те же папки, что на
        // Пульте, виды — из «Другие виды» egui-сайдбара.
        let mut body_row = div().flex().flex_row().flex_1().min_h(px(0.0)).w_full();
        if self.mode == ShellMode::Forge {
            let projects = forge_paths(&self.inputs, &self.config);
            let current_project = self.forge_project_path();
            let mut side_content = div().flex().flex_col().gap(px(sizes::GAP_Y)).child(SectionLabel::new(
                palette,
                "shell-projects-label",
                anvil_core::i18n::t("Проекты"),
            ));
            for (n, path) in projects.iter().enumerate() {
                let label = project_label(path);
                let selected = self.route == Route::ForgeProject && current_project.as_ref() == Some(path);
                let path = path.clone();
                side_content = side_content.child(
                    NavItem::at(
                        palette,
                        ElementId::named_usize("shell-sidebar-project", n),
                        label.clone(),
                        Tone::Neutral,
                    )
                    .label(label)
                    .selected(selected)
                    .focus(self.focus_sidebar_projects[n].clone())
                    .on_click(cx, move |this, _w, cx| {
                        this.open_forge_project(path.clone(), cx);
                    }),
                );
            }
            side_content =
                side_content.child(SectionLabel::new(palette, "shell-views-label", anvil_core::i18n::t("Другие виды")));
            for (n, &(route, key)) in FORGE_VIEWS.iter().enumerate() {
                let label = anvil_core::i18n::t(key);
                side_content = side_content.child(
                    ListRow::at(palette, ElementId::named_usize("shell-forge-view", n), label)
                        .height(sizes::NAV_ROW_H)
                        .selected(self.route == route)
                        .focus(self.focus_sidebar_views[n].clone())
                        .on_click(cx, move |this, _w, cx| this.goto(route, cx)),
                );
            }
            let side = SidePanel::new(palette, "shell-side-panel", anvil_core::i18n::t("Разделы Anvil"))
                .available_width(viewport_w)
                .content(side_content);
            body_row = body_row.child(side);
        }
        body_row = body_row.child(
            div()
                .id("shell-content")
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(self.content(palette, window, cx)),
        );

        // Панель консоли каркаса: заданий у read-only оболочки нет — пустое
        // состояние тем же текстом, что журнал egui без заданий (задачи — 3.4).
        let console_panel = if self.log_open {
            div()
                .flex_none()
                .w_full()
                .px(px(sizes::CONTENT_PAD_X))
                .py(px(sizes::CONTENT_PAD_Y))
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .bg(col(palette.surface))
                .border_t_1()
                .border_color(col(palette.border))
                .child(SectionLabel::new(palette, "shell-console-label", anvil_core::i18n::t("Журнал")))
                .child(Note::decorative(palette, anvil_core::i18n::t("Здесь появятся сборки, тесты и запуски.")))
        } else {
            div()
        };

        // Строка состояния как в egui: слева точка и «Состояние прочитано …»,
        // справа — кнопка консоли, чипы запущенного одним рядом с меткой
        // «Запущено» (щелчок выбирает предмет и открывает Пульт; страница
        // предмета — задача 6.3). Read-only подпись прежнего каркаса — там же.
        let read_text =
            format!("{} {}", anvil_core::i18n::t("Состояние прочитано"), anvil_core::i18n::ago(self.refreshed_at));
        let console_name = anvil_core::i18n::t(if self.log_open {
            "Скрыть консоль · Ctrl+L"
        } else {
            "Показать консоль · Ctrl+L"
        });
        let mut console_button = if self.log_open {
            Button::secondary(palette, "shell-console", console_name).label(anvil_core::i18n::t("Консоль"))
        } else {
            Button::ghost(palette, "shell-console", console_name).label(anvil_core::i18n::t("Консоль"))
        };
        console_button = console_button.focus(self.focus_console.clone()).on_click(cx, |this, _w, cx| {
            this.log_open = !this.log_open;
            cx.notify();
        });
        let mut trailing =
            div().flex_none().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(console_button);
        let chips = ds::running_chips(&self.items, &self.looks, anvil_core::i18n::now());
        if !chips.is_empty() {
            trailing = trailing.child(div().w(px(1.0)).h(px(20.0)).flex_none().bg(col(palette.border)));
            for (mark, name, tail, key) in &chips {
                let index = self.items.iter().position(|item| &item.key == key).unwrap_or(usize::MAX);
                let spoken = running_chip_name(name, tail);
                let key = key.clone();
                let mut chip = RunningChip::at(
                    palette,
                    ElementId::named_usize("shell-running-chip", index),
                    spoken,
                    mark.accent.map(accent_gpui),
                    icon_gpui(mark.icon),
                    name.clone(),
                )
                .tail(tail.clone());
                if let Some(handle) = self.focus_chips.get(index) {
                    chip = chip.focus(handle.clone());
                }
                trailing = trailing.child(chip.on_click(cx, move |this, _w, cx| {
                    if let Some(i) = this.items.iter().position(|item| item.key == key) {
                        this.open_program(i, cx);
                    }
                }));
            }
            trailing =
                trailing.child(SectionLabel::new(palette, "shell-running-label", anvil_core::i18n::t("Запущено")));
        }
        let status_mode = if self.can_edit() {
            anvil_core::i18n::t("Рабочий профиль")
        } else if self.working.is_some() {
            anvil_core::i18n::t("Запись заблокирована · F5")
        } else {
            anvil_core::i18n::t("только чтение · без сохранения")
        };
        trailing = trailing.child(Mono::decorative(palette, status_mode));
        let status = StatusBar::new(palette, "shell-status-bar", anvil_core::i18n::t("Строка состояния"))
            .leading(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(Dot::decorative(palette, Tone::Success))
                    .child(Note::at(palette, ElementId::from("shell-status-read"), read_text)),
            )
            .trailing(trailing)
            .available_width(viewport_w);

        // Запрос палитры, виденный полем: сменился — выбор строк с нуля,
        // как сравнение `state.query` в egui-палитре.
        let query_now = self.palette_text.borrow().clone();
        if query_now != self.palette_query {
            self.palette_query = query_now;
            self.palette_sel = 0;
            self.palette_scroll.scroll_to_item(0);
        }

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(col(palette.bg))
            .font(anvil_gpui::typography::BODY.font())
            .text_size(anvil_gpui::typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .on_action(cx.listener(Self::on_refresh))
            .on_action(cx.listener(Self::on_settings_key))
            .on_action(cx.listener(Self::on_palette_key))
            .on_action(cx.listener(Self::on_toggle_view))
            .on_action(cx.listener(Self::on_mode_deck))
            .on_action(cx.listener(Self::on_mode_forge))
            .on_action(cx.listener(Self::on_console_key))
            .on_key_down(cx.listener(Self::palette_key))
            .child(header)
            .child(body_row)
            .child(console_panel)
            .child(status);

        // Тосты — слоем до диалогов: стопка не перекрывает модальные окна.
        root = root.child(self.toasts.layer(palette, lang));
        root = self.stop_overlay(root, palette, cx);
        root = self.program_presets_overlay(root, palette, cx);
        root = self.fleet_overlay(root, palette, cx);
        root = self.resources_overlay(root, palette, cx);
        root = self.server_overlays(root, palette, window, cx);

        // Меню ⚙: подложка только пока меню открыто (иначе перехватывала бы
        // щелчки), панель — пока видимо, включая уход.
        if self.gear_menu.is_open() {
            root = root.child(
                MenuScrim::new("shell-gear-scrim").on_dismiss(cx, |this, window, cx| this.dismiss_gear(window, cx)),
            );
        }
        if self.gear_menu.is_visible() {
            let entries = gear_entries();
            root = root.child(
                Menu::new(palette, "shell-gear-menu", anvil_core::i18n::t("Меню"), entries.clone())
                    .open(self.gear_menu.is_open())
                    .closing(self.gear_menu.is_closing())
                    .generation(self.gear_menu.generation())
                    .anchor_bounds(self.gear_menu.anchor())
                    .align(MenuAlign::End)
                    .width(menu_width(window, 240.0, &entries))
                    .scroll_handle(self.gear_menu.scroll_handle())
                    .focus_handles(self.focus_menu_items.clone())
                    .container_focus(self.focus_menu_container.clone())
                    .trigger_focus(self.focus_gear.clone())
                    .on_activate(cx, |this, index, window, cx| this.activate_gear(index, window, cx))
                    .on_close(cx, |this, _window, cx| this.close_gear(cx)),
            );
        }

        // Меню строки Пульта (задача 6.2, `actions.rs`): слой у кнопки «…»
        // строки; закрыто — пустой элемент без hitbox.
        root = root.child(self.row_menu_overlay(palette, window, cx));

        // Палитра `Ctrl+K`: поле + подходящие строки; Esc/крестик/щелчок мимо
        // закрывает диалог набора, стрелки и Enter ведёт корень (см. `palette_key`).
        if self.show_palette || self.palette_state.is_open() {
            let labels = self.palette_labels();
            let visible = launcher_results(
                &labels,
                &self.palette_query,
                self.config.quick.layout,
                &self.items,
                &self.looks,
                &self.config.deck,
            );
            self.focus_palette_rows.resize_with(visible.len(), || tab_stop_handle(cx));
            if !visible.is_empty() {
                self.palette_sel = self.palette_sel.min(visible.len() - 1);
            }
            let mut body = div()
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .w_full()
                .child(div().w_full().child(self.palette_field.clone()));
            if visible.is_empty() {
                body = body.child(Note::decorative(palette, anvil_core::i18n::t("Ничего не нашлось.")));
            } else {
                let mut results = div()
                    .id("shell-palette-results")
                    .w_full()
                    .max_h(px((f32::from(window.viewport_size().height) - 220.).max(120.)))
                    .overflow_y_scroll()
                    .track_scroll(&self.palette_scroll);
                for (position, &index) in visible.iter().enumerate() {
                    let program = index
                        .checked_sub(PALETTE_COMMANDS.len())
                        .and_then(|n| self.items.get(n))
                        .map(|item| item.key.clone());
                    results = results.child(
                        ListRow::at(palette, ElementId::named_usize("shell-palette-row", index), labels[index].clone())
                            .selected(position == self.palette_sel)
                            .focus(self.focus_palette_rows[position].clone())
                            .on_click(cx, move |this, window, cx| {
                                if let Some(key) = &program {
                                    let Some(n) = this.items.iter().position(|item| &item.key == key) else {
                                        return;
                                    };
                                    this.activate_result(PALETTE_COMMANDS.len() + n, window, cx);
                                } else {
                                    this.activate_result(index, window, cx);
                                }
                            }),
                    );
                }
                body = body.child(results);
            }
            root = root.child(
                Dialog::new(palette, lang, "shell-palette", anvil_core::i18n::t("Найти или запустить…"), 560.0)
                    .state(self.palette_state.clone())
                    .focus_close(self.focus_palette_close.clone())
                    .focus_cycle([self.focus_palette_input.clone()])
                    .initial_focus(self.focus_palette_input.clone())
                    .child(body)
                    .on_close(cx, |this, window, cx| this.cancel_palette(window, cx)),
            );
        }

        // «О программе» — последним слоем, как в egui-порядке `draw`. Кнопки
        // «Проверить обновления» намеренно нет: настоящего вызова в read-only
        // оболочке нет (подключение — с обновлением, задача 9.4), а кнопка
        // без вызова была бы имитацией рабочей операции.
        if self.show_about || self.about_state.is_open() {
            root = root.child(
                About::new(
                    palette,
                    lang,
                    AppInfo {
                        name: "Anvil",
                        icon: Icon::Hive,
                        version: env!("ANVIL_APP_VERSION"),
                        tagline: anvil_core::i18n::t("Пульт и кузница моих программ"),
                        // У пакета оболочки своего `repository` нет: без ключа
                        // в манифесте `env!("CARGO_PKG_REPOSITORY")` не собирается,
                        // поэтому ссылки нет, пока манифест её не получит.
                        repository: "",
                    },
                )
                .state(self.about_state.clone())
                .focus_close(self.focus_about_close.clone())
                .on_close(cx, |this, _window, cx| this.close_about(cx)),
            );
        }

        root
    }
}

fn main() {
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--ctrl-break") {
        let ok = std::env::args()
            .nth(2)
            .and_then(|arg| arg.parse::<u32>().ok())
            .filter(|pid| *pid > 0)
            .is_some_and(anvil_platform::process::ctrl_break);
        std::process::exit(i32::from(!ok));
    }
    let cli = parse_cli(&std::env::args().skip(1).collect::<Vec<_>>()).unwrap_or_else(|err| {
        eprintln!("{err}");
        std::process::exit(2);
    });
    let mut working = None;
    let mut config_path = None;
    let snapshot = if matches!(cli.mode, Mode::Demo | Mode::Empty) { demo_snapshot() } else { DeckSnapshot::default() };
    let (mut config, inputs, load_error) = match &cli.mode {
        Mode::Working(path) => {
            let events = match working::Events::claim(path) {
                Ok(Some(events)) => events,
                Ok(None) => return,
                Err(error) => {
                    eprintln!("profile: {error}");
                    std::process::exit(1);
                }
            };
            let profile = Profile::load(path.clone());
            if profile.can_edit() {
                anvil_update::cleanup();
            }
            let config = profile.config().clone();
            let error = profile.error().map(str::to_owned);
            working = Some((profile, events));
            // Обход проектов начнётся после открытия окна, без блокировки активации.
            (config, Vec::new(), error)
        }
        Mode::ReadOnly(path) => {
            config_path = Some(path.clone());
            let (config, error) = load_real_config(path);
            let inputs = anvil_core::source::project_inputs(&config);
            (config, inputs, error)
        }
        Mode::Demo | Mode::Empty => {
            let (config, inputs) = demo_populated();
            (config, if cli.mode == Mode::Empty { Vec::new() } else { inputs }, None)
        }
    };
    if let Some(theme) = cli.theme {
        config.common.theme = theme;
    }
    if let Some(language) = cli.language {
        config.common.language = language;
    }
    anvil_core::i18n::set(config.common.language);
    let lang = config.common.language;
    let start_hidden =
        cli.tray && working.as_ref().is_some_and(|(profile, events)| profile.can_edit() && events.fresh());
    let failed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let startup_failed = failed.clone();
    application().run(move |cx: &mut App| {
        KitFocus::install(cx);
        anvil_gpui::set_language(cx, lang_gpui(lang));
        // Сочетания каркаса — те же, что `shortcuts` у egui: F5, Ctrl+,, Ctrl+K,
        // Ctrl+0, Ctrl+1/2, Ctrl+L. KeyBinding::new требует явный модификатор.
        cx.bind_keys([
            KeyBinding::new("f5", ShellRefresh, None),
            KeyBinding::new("ctrl-,", ShellSettings, None),
            KeyBinding::new("ctrl-k", ShellPalette, None),
            KeyBinding::new("ctrl-0", ShellToggleView, None),
            KeyBinding::new("ctrl-1", ShellModeDeck, None),
            KeyBinding::new("ctrl-2", ShellModeForge, None),
            KeyBinding::new("ctrl-l", ShellConsole, None),
        ]);
        apply_system_motion(cx);
        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        let open = move |cx: &mut App| {
            cx.open_window(
                WindowOptions {
                    show: !start_hidden,
                    focus: !start_hidden,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some("Anvil".into()),
                        appears_transparent: false,
                        traffic_light_position: None,
                    }),
                    window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                    ..Default::default()
                },
                move |window, cx| {
                    let id = window.window_handle().window_id();
                    cx.on_window_closed(move |cx, closed| {
                        if closed == id {
                            cx.quit();
                        }
                    })
                    .detach();
                    let weak_slot: WeakSlot = Rc::new(RefCell::new(None));
                    let entity = cx.new(|cx| {
                        let mut view = ShellView::with(cx, config, inputs, load_error, snapshot, Rc::clone(&weak_slot));
                        view.config_path = config_path;
                        if let Some((profile, events)) = working {
                            view.attach_working(profile, events, &cli, window, cx);
                        }
                        view.server_load();
                        window.focus(&view.focus_launcher, cx);
                        if view.can_edit() {
                            view.desktop_tray_init(window, cx);
                            view.desktop_quick_init(window, cx);
                            view.desktop_notify_init(window, cx);
                            view.desktop_update_init(window, cx);
                            if start_hidden && !view.desktop_hide(window, cx) {
                                view.desktop_show(window, cx);
                            }
                        }
                        view
                    });
                    *weak_slot.borrow_mut() = Some(entity.downgrade());
                    entity
                },
            )
        };
        let opening = if cfg!(debug_assertions) && std::env::var_os("ANVIL_TEST_WINDOW_FAILURE").is_some() {
            Task::ready(Err(std::io::Error::other("simulated window creation failure").into()))
        } else {
            open(cx)
        };
        cx.spawn(async move |cx| match opening.await {
            Ok(_) if !start_hidden => cx.update(|cx| cx.activate(true)),
            Ok(_) => {}
            Err(error) => {
                eprintln!("Failed to open Anvil window: {error}");
                startup_failed.store(true, std::sync::atomic::Ordering::Release);
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    if failed.load(std::sync::atomic::Ordering::Acquire) {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::deck::numbered;

    #[test]
    fn launcher_searches_the_whole_deck_and_respects_keyboard_layout() {
        let (config, inputs) = demo_populated();
        let items = deck_items(&config, &inputs);
        let offset = PALETTE_COMMANDS.len();
        let mut labels = vec![String::new(); offset];
        labels.extend(items.iter().map(|item| item.name.clone()));
        let find = |query: &str, layout: bool| launcher_results(&labels, query, layout, &items, &[], &config.deck);
        assert_eq!(find("", true)[0], offset);
        assert_eq!(find("дфтеукт", true), vec![offset + 1, offset + 2]);
        assert!(find("дфтеукт", false).is_empty());
    }

    #[test]
    fn demo_populated_matches_core_semantics() {
        let (config, inputs) = demo_populated();
        let items = deck_items(&config, &inputs);
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        // Порядок: закреплённая Mirage — первая среди программ, потом Lantern (launched),
        // служба, игры. Убранный бот, скрытый и инструментальный бинари отсутствуют (T1,H2,H3).
        assert_eq!(names, ["Mirage", "Lantern", "lantern-server", "Iqube", "Sandbox"]);
        assert!(items.iter().all(|i| i.bin.as_deref() != Some("lantern-bot")));
        assert!(items.iter().all(|i| i.bin.as_deref() != Some("lantern-admin")));
        assert!(items.iter().all(|i| i.bin.as_deref() != Some("uniffi-bindgen")));
        assert_eq!(items[3].caption, "Godot 4.7");
        assert_eq!(items[4].caption, "Unity");
        assert_eq!(numbered(&items, &config.deck).len(), 1);
        assert_eq!(numbered(&items, &config.deck)[0].name, "Mirage");
    }

    #[test]
    fn demo_empty_has_no_items() {
        let (config, _inputs) = demo_populated();
        let empty_config = Config { deck: DeckSettings::default(), ..config };
        assert!(deck_items(&empty_config, &[]).is_empty());
        assert!(deck_items(&Config::default(), &[]).is_empty());
    }

    #[test]
    fn hidden_project_yields_no_items_t4_data_level() {
        // T4 на уровне данных: папка в hidden с другим регистром/разделителем — предметов нет,
        // пин по ней не переносится в numbered. Строки настроек «не на Пульте» — отдельный экран.
        let (config, inputs) = demo_populated();
        let config = Config { hidden: vec![PathBuf::from("e:/DEMO/Lantern/")], ..config };
        let items = deck_items(&config, &inputs);
        assert!(items.iter().all(|i| !i.project.ends_with("lantern")));
        assert!(numbered(&items, &config.deck).iter().all(|i| i.name != "Lantern"));
        assert!(!items.is_empty(), "остальные проекты на месте");
    }

    #[test]
    fn cli_parses_config_path_both_forms() {
        let a = parse_cli(&["--config".into(), "a.toml".into(), "--ru".into()]).unwrap();
        assert_eq!(a.mode, Mode::ReadOnly("a.toml".into()));
        assert_eq!(a.language, Some(anvil_core::Lang::Ru));
        let b = parse_cli(&["--config=b.toml".into()]).unwrap();
        assert_eq!(b.mode, Mode::ReadOnly("b.toml".into()));
        assert!(parse_cli(&["--bogus".into()]).is_err());
        assert!(parse_cli(&["--working=a.toml".into(), "--tray".into()]).unwrap().tray);
        #[cfg(windows)]
        {
            let tray = parse_cli(&["--tray".into()]).unwrap();
            assert!(tray.tray);
            assert_eq!(tray.mode, Mode::Working(anvil_core::config::path()));
        }
        for mode in ["--demo", "--demo-empty", "--config=a.toml", "--tray"] {
            assert!(parse_cli(&[mode.into(), "--tray".into()]).is_err());
        }
        assert!(parse_cli(&["--working=b.toml".into(), "--demo-empty".into()]).is_err());
    }

    fn write_file(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn real_config_file_drives_deck_order_and_hidden() {
        // Вымышленные каталоги на диске: две игры, имена папок — обратный алфавит.
        let root = std::env::temp_dir().join(format!("anvil-shell-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_file(&root.join("zeta").join("project.godot"), "config/features=PackedStringArray(\"4.7\")\n");
        write_file(&root.join("alpha").join("project.godot"), "config/features=PackedStringArray(\"4.2\")\n");
        let root_toml = root.to_string_lossy().replace('\\', "/");
        let cfg = root.join("cfg.toml");
        let names = |config: &Config| -> Vec<String> {
            deck_items(config, &anvil_core::source::project_inputs(config)).iter().map(|i| i.name.clone()).collect()
        };
        // A: без пинов — по имени (Alpha раньше Zeta, хотя скан идёт zeta→alpha по путям наоборот нельзя:
        // сортировка Пульта по имени); B: пин Zeta меняет порядок; C: hidden прячет Alpha.
        write_file(&cfg, &format!("roots = ['{root_toml}']\n"));
        let (config_a, err) = load_real_config(&cfg);
        assert!(err.is_none());
        assert_eq!(names(&config_a), ["Alpha", "Zeta"]);

        let inputs = anvil_core::source::project_inputs(&config_a);
        let zeta = inputs.iter().find(|i| i.path.ends_with("zeta")).unwrap();
        let zeta_key = anvil_core::deck::key(&zeta.path, "engine");
        write_file(&cfg, &format!("roots = ['{root_toml}']\n[deck]\npinned = ['{zeta_key}']\n"));
        let (config_b, _) = load_real_config(&cfg);
        assert_eq!(names(&config_b), ["Zeta", "Alpha"], "пин в файле меняет порядок");

        let hidden = format!("{}/{}/", root_toml, "alpha");
        write_file(&cfg, &format!("roots = ['{root_toml}']\nhidden = ['{hidden}']\n[deck]\npinned = ['{zeta_key}']\n"));
        let (config_c, _) = load_real_config(&cfg);
        assert_eq!(names(&config_c), ["Zeta"], "hidden в файле меняет состав");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn broken_and_missing_config_load_without_touching_files() {
        let dir = std::env::temp_dir().join(format!("anvil-shell-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let broken = dir.join("broken.toml");
        std::fs::write(&broken, "roots = [oops\n").unwrap();
        let before = std::fs::read(&broken).unwrap();
        let (config, error) = load_real_config(&broken);
        assert!(error.is_some());
        assert!(config.roots.is_empty(), "при ошибке корней нет и угадывания нет");
        assert_eq!(std::fs::read(&broken).unwrap(), before, "файл не тронут");
        let missing = dir.join("absent.toml");
        let (config, error) = load_real_config(&missing);
        assert!(error.is_none());
        assert!(!missing.exists(), "загрузка не создаёт файл");
        assert!(config.roots.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn explicit_missing_config_never_scans_trap_project() {
        // P1-регрессия: рядом с отсутствующим конфигом лежит вымышленный проект-ловушка.
        // Явный отсутствующий путь обязан дать пустые roots и пустой Пульт: ни скан
        // родителя конфига, ни угаданный корень по exe (как в egui-дефолте) здесь недопустимы.
        let dir = std::env::temp_dir().join(format!("anvil-shell-trap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_file(&dir.join("trapproj").join("project.godot"), "config/features=PackedStringArray(\"4.7\")\n");
        let missing = dir.join("missing.toml");
        let (config, error) = load_real_config(&missing);
        assert!(error.is_none(), "отсутствие — не ошибка");
        assert!(config.roots.is_empty(), "roots пусты: угадывания/скана соседей нет");
        let inputs = anvil_core::source::project_inputs(&config);
        assert!(inputs.is_empty(), "источник ничего не просканировал");
        assert!(deck_items(&config, &inputs).is_empty(), "Пульт пуст, ловушка не видна");
        assert!(!missing.exists());
        // Битый файл с той же ловушкой рядом: ошибка видна, корней тоже нет.
        let broken = dir.join("broken.toml");
        std::fs::write(&broken, "roots = [oops\n").unwrap();
        let (config, error) = load_real_config(&broken);
        assert!(error.is_some());
        assert!(config.roots.is_empty());
        assert!(anvil_core::source::project_inputs(&config).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn chosen_profile_comes_from_demo_config_t9() {
        let (config, inputs) = demo_populated();
        let items = deck_items(&config, &inputs);
        let lantern = items.iter().find(|i| i.bin.as_deref() == Some("lantern-desktop")).unwrap();
        let presets = config.project(&lantern.project).presets;
        let list = profiles(lantern, &presets, false);
        assert_eq!(list.len(), 2, "встроенный + первый test, дубликат отброшен");
        let picked = chosen(&list, config.deck.profile.get(&lantern.key).map(String::as_str));
        assert_eq!(picked.args, "--profile test");
        assert_eq!(picked.port, Some(18731));
    }

    #[test]
    fn demo_snapshot_drives_core_look_and_recent_t10_t11() {
        let (config, inputs) = demo_populated();
        let items = deck_items(&config, &inputs);
        let snapshot = demo_snapshot();
        let now = anvil_core::i18n::now();
        let looks = deck_looks(&config, &items, &snapshot, now);
        let lantern = looks.iter().zip(&items).find(|(_, i)| i.bin.as_deref() == Some("lantern-desktop")).unwrap().0;
        // T10-A: своя копия из кода (222) бьёт чужую (111) и установленную builtin.
        assert_eq!(lantern.chip, ("сборка".into(), Some("deadbeef".into())));
        assert_eq!(lantern.main, ds::MainAction::Focus(222));
        assert!(lantern.own);
        assert!(lantern.state.starts_with("работает"), "{}", lantern.state);
        let mirage = looks.iter().zip(&items).find(|(_, i)| i.bin.as_deref() == Some("mirage")).unwrap().0;
        assert_eq!(mirage.chip.0, "установлена");
        assert_eq!(mirage.state, "работает", "время старта неизвестно — без длительности");
        // T11: убранный бот — в «Недавно» нейтральным знаком и именем из запуска.
        let recent = ds::recent(&snapshot.recent_runs, &items);
        assert_eq!(recent.len(), 4);
        assert_eq!(recent[0].who, "Lantern · test");
        assert_eq!(recent[0].tone, Some(ds::RecentTone::Success));
        let bot = recent.iter().find(|r| r.who == "Lantern Bot").expect("сирота в недавних");
        assert_eq!(bot.mark, anvil_core::marks::family::neutral(anvil_core::marks::Icon::Window));
        assert_eq!(bot.tone, None);
    }

    #[test]
    fn shell_strings_live_in_core_dictionary() {
        // Строки оболочки переводятся словарём ядра (en.tsv), локального перевода нет:
        // каждый русский ключ оболочки обязан иметь английский в ядре. Глобальный язык
        // ядра здесь не трогаем (тесты идут параллельно) — проверяем сам словарь.
        let tsv = include_str!("../../../../anvil-core/lang/en.tsv");
        let english: std::collections::HashSet<&str> = tsv
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
            .map(|(ru, _)| ru)
            .collect();
        for key in [
            "Не удалось прочитать настройки",
            "данные только для чтения: запуск и сохранение отключены",
            "запущено",
            "Машины",
            "Шапка окна",
            "Разделы Anvil",
            "Пульт / Кузница",
            "Строка состояния",
            "только чтение · без сохранения",
            "Пульт",
            "Пульт пуст",
            "Недавно",
            "без git",
            "Добавьте папку с проектами: Anvil найдёт программы, службы и проекты Godot и Unity",
        ] {
            assert!(english.contains(key), "строка оболочки без английского в ядре: {key}");
        }
    }

    #[test]
    fn lang_and_theme_roundtrip_between_core_and_kit() {
        // Граница ядро ↔ набор обратима: тема System и оба языка не теряются по дороге.
        for lang in [anvil_core::Lang::Ru, anvil_core::Lang::En] {
            assert_eq!(lang_core(lang_gpui(lang)), lang);
        }
        for lang in [GpuiLang::Ru, GpuiLang::En] {
            assert_eq!(lang_gpui(lang_core(lang)), lang);
        }
        for theme in [anvil_core::ThemeChoice::System, anvil_core::ThemeChoice::Light, anvil_core::ThemeChoice::Dark] {
            assert_eq!(theme_core(theme_gpui(theme)), theme);
        }
        // Самоназвания в выборе языка — на своём языке (гайдлайн интерфейса §8).
        assert_eq!(GpuiLang::Ru.native_name(), "Русский");
        assert_eq!(GpuiLang::En.native_name(), "English");
    }

    #[test]
    fn system_contrast_follows_system_flag_with_manual_theme_lightness() {
        use GpuiThemeKind as Kind;
        use anvil_core::ThemeChoice as CoreTheme;
        // Системная тема: светлоте — окна, контраст — флага ОС, все четыре итога.
        assert_eq!(shell_theme_kind(CoreTheme::System, false, false), Kind::Light);
        assert_eq!(shell_theme_kind(CoreTheme::System, true, false), Kind::Dark);
        assert_eq!(shell_theme_kind(CoreTheme::System, false, true), Kind::HighContrastLight);
        assert_eq!(shell_theme_kind(CoreTheme::System, true, true), Kind::HighContrastDark);
        // Ручной выбор старше системной темы при любом контрасте:
        // смена темы ОС итог не двигает, флаг контраста ОС — двигает (светлота ручная).
        for window_dark in [false, true] {
            assert_eq!(shell_theme_kind(CoreTheme::Light, window_dark, false), Kind::Light);
            assert_eq!(shell_theme_kind(CoreTheme::Light, window_dark, true), Kind::HighContrastLight);
            assert_eq!(shell_theme_kind(CoreTheme::Dark, window_dark, false), Kind::Dark);
            assert_eq!(shell_theme_kind(CoreTheme::Dark, window_dark, true), Kind::HighContrastDark);
        }
    }

    #[test]
    fn palette_for_kind_is_violet_normal_or_system_contrast() {
        use GpuiThemeKind as Kind;
        for (kind, dark) in [(Kind::Light, false), (Kind::Dark, true)] {
            let palette = shell_palette_for_kind(kind);
            let normal = Palette::new(dark, Accent::VIOLET);
            assert_eq!(palette.dark, dark, "{kind:?}");
            assert_eq!(palette.bg, normal.bg, "обычная тема — палитра набора: {kind:?}");
            assert_eq!(palette.accent, normal.accent, "акцент Anvil в обычной теме: {kind:?}");
        }
        for (kind, dark) in [(Kind::HighContrastLight, false), (Kind::HighContrastDark, true)] {
            let palette = shell_palette_for_kind(kind);
            assert_eq!(palette.dark, dark, "{kind:?}");
            assert_eq!(palette.bg, Palette::high_contrast(dark).bg, "контраст — системные цвета: {kind:?}");
            assert_eq!(palette.accent, Palette::high_contrast(dark).accent, "{kind:?}");
        }
    }

    #[test]
    fn activation_refreshes_only_when_resolved_kind_changes() {
        use GpuiThemeKind as Kind;
        use anvil_core::ThemeChoice as CoreTheme;
        // Контраст ОС включили, пока окно было без фокуса: возврат фокуса
        // приносит контрастный итог с той же (в т.ч. ручной) светлостью.
        assert_eq!(
            refreshed_kind(Kind::Light, CoreTheme::Light, true, true),
            Some(Kind::HighContrastLight),
            "ручная светлая + системный контраст"
        );
        assert_eq!(refreshed_kind(Kind::Dark, CoreTheme::Dark, false, true), Some(Kind::HighContrastDark));
        assert_eq!(refreshed_kind(Kind::Dark, CoreTheme::System, true, true), Some(Kind::HighContrastDark));
        // Контраст ОС выключили обратно.
        assert_eq!(refreshed_kind(Kind::HighContrastDark, CoreTheme::Dark, true, false), Some(Kind::Dark));
        assert_eq!(refreshed_kind(Kind::HighContrastLight, CoreTheme::System, false, false), Some(Kind::Light));
        // Ничего не сменилось — лишней перерисовки нет.
        assert_eq!(refreshed_kind(Kind::Dark, CoreTheme::Dark, false, false), None);
        assert_eq!(refreshed_kind(Kind::HighContrastLight, CoreTheme::Light, false, true), None);
        // Ручная тема: смена системной светлоте без фокуса итог не двигает.
        assert_eq!(refreshed_kind(Kind::Light, CoreTheme::Light, true, false), None);
        assert_eq!(refreshed_kind(Kind::HighContrastDark, CoreTheme::Dark, false, true), None);
        // Системная тема: смена светлоте ОС итог двигает и без смены контраста.
        assert_eq!(refreshed_kind(Kind::Light, CoreTheme::System, true, false), Some(Kind::Dark));
    }

    #[test]
    fn real_mode_without_snapshot_is_unknown_not_not_installed() {
        let (config, inputs) = demo_populated();
        let items = deck_items(&config, &inputs);
        let looks = deck_looks(&config, &items, &DeckSnapshot::default(), anvil_core::i18n::now());
        assert!(looks.iter().all(|l| l.chip.0 == "неизвестно" && l.main == ds::MainAction::Nothing));
        assert!(looks.iter().all(|l| l.state == "Состояние неизвестно"));
    }

    #[test]
    fn route_mode_mapping() {
        assert_eq!(Route::Deck.mode(), Some(ShellMode::Deck));
        for route in [
            Route::ForgeProject,
            Route::ForgeOverview,
            Route::ForgeWork,
            Route::ForgeResources,
            Route::ForgeFleet,
            Route::ForgeServers,
            Route::ForgeStore,
        ] {
            assert_eq!(route.mode(), Some(ShellMode::Forge), "{route:?}");
            assert!(route.is_forge(), "{route:?}");
        }
        // «Настройки» — поверх режима: своего не имеют и панель не прячут.
        assert_eq!(Route::Settings.mode(), None);
        assert!(!Route::Settings.is_forge());
        assert!(!Route::Deck.is_forge());
    }

    #[test]
    fn apply_mode_keeps_current_forge_view() {
        // Ctrl+1 — всегда Пульт; Ctrl+2 из Пульта — карточка проекта,
        // уже из Кузницы — текущий экран Кузницы (как `set_mode` egui).
        assert_eq!(apply_mode(Route::ForgeWork, ShellMode::Deck), Route::Deck);
        assert_eq!(apply_mode(Route::Deck, ShellMode::Forge), Route::ForgeProject);
        assert_eq!(apply_mode(Route::Settings, ShellMode::Forge), Route::ForgeProject);
        assert_eq!(apply_mode(Route::ForgeWork, ShellMode::Forge), Route::ForgeWork);
        assert_eq!(apply_mode(Route::ForgeOverview, ShellMode::Forge), Route::ForgeOverview);
        assert_eq!(apply_mode(Route::Deck, ShellMode::Deck), Route::Deck);
    }

    #[test]
    fn toggle_overview_matches_egui_toggle_view() {
        assert_eq!(toggle_overview(Route::Deck), Route::ForgeOverview);
        assert_eq!(toggle_overview(Route::ForgeProject), Route::ForgeOverview);
        for route in [
            Route::ForgeOverview,
            Route::ForgeWork,
            Route::ForgeResources,
            Route::ForgeFleet,
            Route::ForgeServers,
            Route::ForgeStore,
        ] {
            assert_eq!(toggle_overview(route), Route::ForgeProject, "{route:?}");
        }
        assert_eq!(toggle_overview(Route::Settings), Route::Settings);
    }

    #[test]
    fn route_names_come_from_core_dictionary() {
        assert_eq!(Route::Deck.name(), "Пульт");
        assert_eq!(Route::ForgeProject.name(), "Кузница");
        assert_eq!(Route::ForgeOverview.name(), "Обзор проектов");
        assert_eq!(Route::Settings.name(), "Настройки");
        assert_eq!(Route::ForgeStore.name(), "Магазин программ");
    }

    #[test]
    fn palette_visible_filters_by_words_without_case() {
        let labels: Vec<String> =
            ["Пульт", "Кузница", "Обзор проектов", "Ход работы", "Настройки"].iter().map(|s| s.to_string()).collect();
        assert_eq!(palette_visible(&labels, ""), [0, 1, 2, 3, 4], "пустой запрос — все строки");
        assert_eq!(palette_visible(&labels, "куз"), [1]);
        assert_eq!(palette_visible(&labels, "ОБЗОР"), [2], "регистр не важен");
        assert_eq!(palette_visible(&labels, "обзор проектов"), [2], "каждое слово запроса");
        assert!(palette_visible(&labels, "обзор работы").is_empty(), "слова из разных строк не склеиваются");
        assert!(palette_visible(&labels, "неттакого").is_empty());
    }

    #[test]
    fn palette_console_label_follows_state() {
        let console = PALETTE_COMMANDS.iter().find(|c| c.action == PaletteAction::Console).unwrap();
        assert_eq!(palette_label(console, false), "Показать консоль");
        assert_eq!(palette_label(console, true), "Скрыть консоль");
        let about = PALETTE_COMMANDS.iter().find(|c| c.action == PaletteAction::About).unwrap();
        assert_eq!(palette_label(about, false), "О программе");
        assert_eq!(palette_label(about, true), "О программе", "состояние консоли прочие строки не меняет");
    }

    #[test]
    fn gear_menu_has_only_real_read_only_items() {
        let entries = gear_entries();
        assert_eq!(entries.len(), 3);
        let labels: Vec<String> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) => Some(item.label_text().to_string()),
                MenuEntry::Separator => None,
            })
            .collect();
        assert_eq!(labels, ["Настройки", "О программе", "Демо оформления…"]);
    }

    #[test]
    fn forge_keeps_libraries_and_respects_hidden_projects() {
        let mut config = Config::default();
        let inputs = [rust_input("E:/demo/library", vec![]), rust_input("E:/demo/hidden", vec![])];
        config.hidden.push("e:/DEMO/hidden".into());
        assert!(deck_items(&config, &inputs).is_empty());
        assert_eq!(forge_paths(&inputs, &config), [inputs[0].path.clone()]);
        assert_eq!(project_label(Path::new("E:\\")), "E:\\", "без имени каталога — путь целиком");
    }
}
