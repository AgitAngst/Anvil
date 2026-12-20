//! Минимальная настоящая оболочка командного центра Anvil на GPUI —
//! отдельный исполняемый путь рядом с egui-версией (общие данные — только из `anvil-core`):
//! шапка, боковая панель и строка состояния из `chrome` набора, разделы —
//! `NavRows`, Пульт — `ListRow`, тема и язык переключаются на ходу.
//! Настройки и прочие экраны — заглушки: разделы «Кузница» и «Настройки»
//! пока только показывают текст.
//!
//! Разделы, их названия, тема и язык берутся из общего ядра без egui
//! (`anvil-core`: `sections`, `config::CommonSettings`, `i18n`); в типы
//! набора `anvil-gpui` они переводятся только на виджетах, рядом с рендером.
//!
//! Список Пульта строится общим источником обеих оболочек
//! (`anvil_core::deck::items_from_inputs` + `ordered_items`).
//!
//! Режимы: по умолчанию — демо (вымышленные входы и `Config` в памяти,
//! `--demo-empty` — пустой Пульт). `--config <path>` — реальный read-only режим:
//! настройки грузит общий загрузчик ядра, проекты и сведения читает общий
//! локальный источник (`anvil_core::source`: скан папок, `cargo metadata`
//! без сети, версии движков с диска). Оболочка не сохраняет настройки и ничего
//! не запускает; битый файл показывает ошибку и стартует с defaults ядра с пустыми
//! roots, явно отсутствующий — тоже с пустыми roots и без ошибки (без угадывания
//! корней по exe: опечатка в пути не должна превращаться в скан чужих каталогов).
//!
//! Только опубликованные компоненты набора `anvil-gpui`: виджеты не копируются.
//!
//! `cargo run -p anvil-gpui-shell -- [--system|--light|--dark] [--ru|--en] [--demo|--demo-empty] [--config <path>]`

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anvil_core::config::{Config, DeckSettings, Preset, ProjectSettings};
use anvil_core::deck::{
    BinInput, Group, Item, Kind, ProjectInput, chosen, items_from_inputs, key, ordered_items, profiles,
};
use anvil_core::deck_state as ds;
use anvil_core::sections::Section;
use anvil_gpui::a11y::{FocusNext, FocusPrev, KitFocus, tab_stop_handle};
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::icons::Icon;
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::rows::ListRow;
use anvil_gpui::{
    Badge, Mono, NavRowOption, NavRows, Note, SectionLabel, SidePanel, StatusBar, Title, Tone, TopBar, sizes, tr,
};
use anvil_gpui::{Lang as GpuiLang, ThemeChoice as GpuiTheme};
use gpui::prelude::*;
use gpui::{App, Context, Div, ElementId, FocusHandle, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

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
    copies: HashMap<String, Vec<ds::Copy>>,
    tracked: Vec<ds::Tracked>,
    built: HashMap<String, String>,
    targets: HashMap<PathBuf, PathBuf>,
    engines: HashMap<PathBuf, ds::EngineState>,
    godot_copies: Vec<ds::Copy>,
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
                godot_found: false,
                engine: snapshot.engines.get(&item.project).cloned().unwrap_or_default(),
                godot_copies: &godot_copies,
                crash_profile: None,
                self_exe: None,
                self_pid: 0,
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
    config_path: Option<PathBuf>,
    theme: Option<anvil_core::ThemeChoice>,
    language: Option<anvil_core::Lang>,
    demo_empty: bool,
    unknown: Vec<String>,
}

fn parse_cli(args: &[String]) -> Cli {
    let mut cli = Cli { config_path: None, theme: None, language: None, demo_empty: false, unknown: Vec::new() };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                cli.config_path = args.get(i + 1).filter(|v| !v.starts_with("--")).map(PathBuf::from);
                if cli.config_path.is_some() {
                    i += 1;
                }
            }
            s if s.starts_with("--config=") => {
                let value = &s["--config=".len()..];
                if !value.is_empty() {
                    cli.config_path = Some(PathBuf::from(value));
                }
            }
            "--light" => cli.theme = Some(anvil_core::ThemeChoice::Light),
            "--dark" => cli.theme = Some(anvil_core::ThemeChoice::Dark),
            "--system" => cli.theme = Some(anvil_core::ThemeChoice::System),
            "--ru" => cli.language = Some(anvil_core::Lang::Ru),
            "--en" => cli.language = Some(anvil_core::Lang::En),
            "--demo" => {}
            "--demo-empty" => cli.demo_empty = true,
            other => cli.unknown.push(other.to_owned()),
        }
        i += 1;
    }
    cli
}

/// Реальный конфиг с диска: одно чтение явного файла и общий парсинг/миграция
/// ядра из уже прочитанного текста (`config::parse` — вторая половина `load`
/// без второго чтения: файл не может исчезнуть между чтениями и увести
/// в угадывание корней). Файл не пишется никогда. Явный режим сильнее общих
/// defaults (P1): отсутствующий — пустые roots без ошибки; нечитаемый/битый —
/// пустые roots плюс текст ошибки. `guess_root` здесь не используется никогда.
fn load_real_config(path: &Path) -> (Config, Option<String>) {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Config::default(), None),
        Err(e) => (Config::default(), Some(e.to_string())),
        Ok(text) => {
            let (mut config, error, _migrated) = anvil_core::config::parse(&text);
            if error.is_some() {
                config.roots.clear();
            }
            (config, error)
        }
    }
}

const SECTIONS: usize = Section::ALL.len();

struct ShellView {
    // Единственный источник настроек — `config.common` (L1 ревью): переключения
    // темы/языка правят его же, второго клона-настроек в оболочке нет.
    config: Config,
    items: Vec<Item>,
    looks: Vec<ds::Look>,
    recent: Vec<ds::Recent>,
    live: bool,
    load_error: Option<String>,
    appearance: Option<gpui::Subscription>,
    section: usize,
    selected_program: Option<usize>,
    focus_theme_light: FocusHandle,
    focus_theme_system: FocusHandle,
    focus_theme_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_sections: Vec<FocusHandle>,
    focus_programs: Vec<FocusHandle>,
    focus_recent: Vec<FocusHandle>,
}

impl ShellView {
    fn with(
        cx: &mut Context<Self>,
        config: Config,
        inputs: Vec<ProjectInput>,
        load_error: Option<String>,
        snapshot: DeckSnapshot,
    ) -> Self {
        anvil_core::i18n::set(config.common.language);
        let items = deck_items(&config, &inputs);
        let looks = deck_looks(&config, &items, &snapshot, anvil_core::i18n::now());
        // Пустой Пульт в egui «Недавно» не показывает (empty раньше recent) — так же здесь.
        let recent = if items.is_empty() { Vec::new() } else { ds::recent(&snapshot.recent_runs, &items) };
        let live = snapshot.live;
        let selected_program = if items.is_empty() { None } else { Some(0) };
        let focus_programs = items.iter().map(|_| tab_stop_handle(cx)).collect();
        let focus_recent = recent.iter().map(|_| tab_stop_handle(cx)).collect();
        ShellView {
            config,
            items,
            looks,
            recent,
            live,
            load_error,
            appearance: None,
            section: 0,
            selected_program,
            focus_theme_light: tab_stop_handle(cx),
            focus_theme_system: tab_stop_handle(cx),
            focus_theme_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_sections: (0..SECTIONS).map(|_| tab_stop_handle(cx)).collect(),
            focus_programs,
            focus_recent,
        }
    }

    /// Язык для виджетов набора и локальных строк оболочки.
    fn lang(&self) -> GpuiLang {
        lang_gpui(self.config.common.language)
    }

    fn palette(&self, window: &gpui::Window) -> Palette {
        // Акцент Anvil — фиолетовый, как в egui-версии (`app::ACCENT`).
        // Тема ядра: System следует теме окна, явный выбор всегда старше системного.
        Palette::new(theme_gpui(self.config.common.theme).is_dark_in_window(window), Accent::VIOLET)
    }

    fn set_theme(&mut self, theme: anvil_core::ThemeChoice, cx: &mut Context<Self>) {
        self.config.common.theme = theme;
        cx.notify();
    }

    fn set_lang(&mut self, lang: anvil_core::Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.config.common.language = lang;
        anvil_core::i18n::set(lang);
        anvil_gpui::set_language(cx, lang_gpui(lang));
        window.set_window_title(anvil_core::i18n::t("Anvil — оболочка GPUI"));
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }

    fn section_name(&self) -> &'static str {
        Section::ALL[self.section].title()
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

    fn content(&self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let mut page = div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .px(px(sizes::CONTENT_PAD_X))
            .py(px(sizes::CONTENT_PAD_Y))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_SECTIONS))
            .bg(col(palette.bg));

        page = match self.section {
            0 => {
                page = page.child(Title::decorative(palette, anvil_core::i18n::t("Пульт")));
                if let Some(error) = &self.load_error {
                    let first_line = error.lines().next().unwrap_or(error.as_str());
                    page = page.child(Badge::decorative(
                        palette,
                        Tone::Danger,
                        format!(
                            "{}: {first_line}",
                            anvil_core::i18n::t("Не удалось прочитать настройки")
                        ),
                    ));
                }
                if self.items.is_empty() {
                    page.child(Note::decorative(
                        palette,
                        format!(
                            "{} · {}",
                            anvil_core::i18n::t("Пульт пуст"),
                            anvil_core::i18n::count(0, ["в списке", "в списке", "в списке"], ["item", "items"])
                        ),
                    ))
                    .child(Note::decorative(
                        palette,
                        anvil_core::i18n::t(
                            "Добавьте папку с проектами: Anvil найдёт программы, службы и проекты Godot и Unity",
                        ),
                    ))
                } else {
                    // Шапка-счётчики — из ядра только при живом снимке: без него
                    // «0 работает» было бы выдумкой, остаётся только размер списка.
                    let subtitle = if self.live {
                        ds::header_line(&self.looks, self.items.len())
                    } else {
                        anvil_core::i18n::count(
                            self.items.len(),
                            ["в списке", "в списке", "в списке"],
                            ["item", "items"],
                        )
                    };
                    let mut list = div().flex().flex_col().gap(px(sizes::GAP_Y));
                    for group in Group::ALL {
                        let rows: Vec<usize> =
                            (0..self.items.len()).filter(|&i| self.items[i].group == group).collect();
                        if rows.is_empty() {
                            continue;
                        }
                        list = list.child(SectionLabel::at(
                            palette,
                            ElementId::named_usize("shell-group", group as usize),
                            format!("{} · {}", anvil_core::deck::group_label(group), rows.len()),
                        ));
                        for index in rows {
                            let item = &self.items[index];
                            let look = &self.looks[index];
                            let mut secondary = self.secondary(item);
                            if !look.state.is_empty() {
                                secondary.push_str(&format!(" · {}", look.state));
                            }
                            if let Some(badge) = &look.badge {
                                secondary.push_str(&format!(" · {badge}"));
                            }
                            // Имя для диктора включает чип (B4): иначе источник виден только цветом.
                            let chip_text = match &look.chip.1 {
                                Some(mono) if !look.chip.0.is_empty() => format!("{} {mono}", look.chip.0),
                                _ => look.chip.0.clone(),
                            };
                            let spoken = if chip_text.is_empty() {
                                format!("{}, {}", item.name, secondary)
                            } else {
                                format!("{}, {}, {}", item.name, chip_text, secondary)
                            };
                            list = list.child(
                                ListRow::at(palette, ElementId::named_usize("shell-program", index), spoken)
                                .label(item.name.clone())
                                .secondary(secondary)
                                .selected(self.selected_program == Some(index))
                                .focus(self.focus_programs[index].clone())
                                .on_click(cx, move |this, _window, cx| {
                                    this.selected_program = Some(index);
                                    cx.notify();
                                }),
                            );
                        }
                    }
                    page = page.child(Note::decorative(palette, subtitle)).child(list);
                    if let Some(item) = self.selected_item() {
                        let look = self.selected_program.and_then(|i| self.looks.get(i));
                        let chip = look.map_or_else(String::new, |l| match &l.chip.1 {
                            Some(mono) if !l.chip.0.is_empty() => format!("{} {mono}", l.chip.0),
                            _ => l.chip.0.clone(),
                        });
                        let detail = format!(
                            "{} · {} · {} · {}",
                            anvil_core::deck::group_label(item.group),
                            item.bin.as_deref().unwrap_or(item.kind.label()),
                            self.chosen_profile_label(item),
                            chip
                        );
                        page = page
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(sizes::GAP_X))
                                    .child(Title::at(
                                        palette,
                                        ElementId::from("shell-selected-title"),
                                        item.name.clone(),
                                    ))
                                    .child(Badge::at(
                                        palette,
                                        ElementId::from("shell-selected-detail"),
                                        detail.clone(),
                                        Tone::Neutral,
                                    ))
                                    .child(Mono::decorative(palette, self.secondary(item))),
                            )
                            .child(Note::at(
                                palette,
                                ElementId::from("shell-selected-note"),
                                format!(
                                    "{}: {}. {} {}",
                                    anvil_core::i18n::t("Профиль"),
                                    self.chosen_profile_label(item),
                                    look.map_or_else(String::new, |l| format!("{}: {}.", l.state, l.hint)),
                                    anvil_core::i18n::t("данные только для чтения: запуск и сохранение отключены")
                                ),
                            ));
                    }
                    if !self.recent.is_empty() {
                        let mut card = div()
                            .flex()
                            .flex_col()
                            .gap(px(sizes::GAP_Y))
                            .child(SectionLabel::new(palette, "shell-recent-title", anvil_core::i18n::t("Недавно")));
                        for (n, row) in self.recent.iter().enumerate() {
                            // Строка — ListRow: GPUI AccessKit экспонирует интерактивные строки,
                            // а статичные Label-узлы (Note) в UIA-дерево не попадают (живой дамп).
                            // Полный текст (когда · кто — что) — имя для диктора (B4).
                            let spoken = format!("{} · {} — {}", row.when, row.who, row.what);
                            let mark_color = match row.mark.accent {
                                Some(accent) => accent_gpui(accent).swatch(palette.dark).text,
                                None => palette.weak,
                            };
                            let tone_word = match row.tone {
                                Some(ds::RecentTone::Success) => anvil_core::i18n::t("запущено").to_owned(),
                                Some(ds::RecentTone::Danger) => anvil_core::i18n::crashed(""),
                                None => String::new(),
                            };
                            let spoken = if tone_word.is_empty() {
                                spoken
                            } else {
                                format!("{spoken} · {tone_word}")
                            };
                            let line = div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(sizes::GAP_X))
                                .child(Mono::decorative(palette, row.when.clone()))
                                .child(icon_gpui(row.mark.icon).element(px(16.0), col(mark_color)))
                                .child(
                                    div().flex_1().min_w(px(0.0)).child(
                                        ListRow::at(palette, ElementId::named_usize("shell-recent", n), spoken)
                                            .label(format!("{} — {}", row.who, row.what))
                                            .selected(false)
                                            .focus(self.focus_recent[n].clone()),
                                    ),
                                );
                            card = card.child(line);
                        }
                        page = page.child(card);
                    }
                    page
                }
            }
            1 => page
                .child(Title::decorative(palette, self.section_name()))
                .child(Note::decorative(
                    palette,
                    anvil_core::i18n::t(
                        "Экран Кузницы пока заглушка: проекты, сборка и выпуски появятся на следующих этапах переезда.",
                    ),
                )),
            _ => page
                .child(Title::decorative(palette, self.section_name()))
                .child(Note::decorative(
                    palette,
                    anvil_core::i18n::t(
                        "Настройки пока заглушка. Тема и язык уже работают: переключатели справа в шапке окна.",
                    ),
                )),
        };
        page
    }
}

impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.appearance.is_none() {
            self.appearance =
                Some(anvil_gpui::observe_system_theme(cx, window, |view| theme_gpui(view.config.common.theme)));
        }
        let palette = self.palette(window);
        let lang = self.lang();
        let viewport_w = f32::from(window.viewport_size().width);

        let header = TopBar::new(palette, "shell-top-bar", anvil_core::i18n::t("Шапка окна"))
            .leading(Title::decorative(palette, "Anvil"))
            .center(Note::decorative(palette, self.section_name()))
            .trailing(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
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
                        .on_change(cx, |this, choice, _w, cx| this.set_theme(theme_core(choice), cx)),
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

        let side = SidePanel::new(palette, "shell-side-panel", anvil_core::i18n::t("Разделы Anvil"))
            .available_width(viewport_w)
            .content(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .child(SectionLabel::new(palette, "shell-sections-label", anvil_core::i18n::t("Разделы")))
                    .child(
                        NavRows::new(
                            palette,
                            "shell-sections",
                            Section::ALL
                                .iter()
                                .zip([Icon::Hive, Icon::Hammer, Icon::Gear])
                                .map(|(section, icon)| NavRowOption::new(section.title()).icon(icon))
                                .collect(),
                        )
                        .focus_handles(self.focus_sections.clone())
                        .on_activate(cx, |this, index, _w, cx| {
                            this.section = index;
                            cx.notify();
                        }),
                    )
                    .child(Note::decorative(
                        palette,
                        anvil_core::i18n::t(
                            "Оболочка GPUI: каркас и Пульт на данных ядра — только чтение, экраны разделов — заглушки.",
                        ),
                    )),
            );

        let body_row =
            div().flex().flex_row().flex_1().min_h(px(0.0)).w_full().child(side).child(self.content(palette, cx));

        let status_text = if self.section == 0 {
            match self.selected_item() {
                Some(item) => {
                    format!("{} · {} · {}", self.section_name(), item.name, anvil_core::deck::group_label(item.group))
                }
                None => format!("{} · {}", self.section_name(), anvil_core::i18n::t("Пульт пуст")),
            }
        } else {
            format!("{} · {}", self.section_name(), anvil_core::i18n::t("заглушка"))
        };
        let status = StatusBar::new(palette, "shell-status-bar", anvil_core::i18n::t("Строка состояния"))
            .leading(Note::decorative(palette, status_text))
            .trailing(Mono::decorative(palette, anvil_core::i18n::t("только чтение · без сохранения")))
            .available_width(viewport_w);

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(col(palette.bg))
            .font(anvil_gpui::typography::BODY.font())
            .text_size(anvil_gpui::typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .child(header)
            .child(body_row)
            .child(status)
    }
}

fn main() {
    let cli = parse_cli(&std::env::args().skip(1).collect::<Vec<_>>());
    for other in &cli.unknown {
        eprintln!("unknown argument: {other}");
    }
    // Реальный режим — только при явном `--config <path>`: конфиг грузит ядро,
    // проекты читает общий локальный источник. Без него — демо в памяти, как раньше.
    // Флаги темы/языка переопределяют файл только на эту сессию и никуда не пишутся.
    // Живой снимок — только вымышленный демо; реальный режим снимка не имеет
    // (`live = false`): процессы/установки/историю оболочка не читает и не выдумывает.
    let snapshot = if cli.config_path.is_some() { DeckSnapshot::default() } else { demo_snapshot() };
    let (mut config, inputs, load_error) = match &cli.config_path {
        Some(path) => {
            let (config, error) = load_real_config(path);
            let inputs = anvil_core::source::project_inputs(&config);
            (config, inputs, error)
        }
        None => {
            let (config, inputs) = demo_populated();
            (config, if cli.demo_empty { Vec::new() } else { inputs }, None)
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
    application().run(move |cx: &mut App| {
        KitFocus::install(cx);
        anvil_gpui::set_language(cx, lang_gpui(lang));
        apply_system_motion(cx);
        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(anvil_core::i18n::t("Anvil — оболочка GPUI").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| ShellView::with(cx, config, inputs, load_error, snapshot)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::deck::numbered;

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
        let a = parse_cli(&["--config".into(), "a.toml".into(), "--ru".into()]);
        assert_eq!(a.config_path, Some(PathBuf::from("a.toml")));
        assert_eq!(a.language, Some(anvil_core::Lang::Ru));
        let b = parse_cli(&["--config=b.toml".into(), "--demo-empty".into()]);
        assert_eq!(b.config_path, Some(PathBuf::from("b.toml")));
        assert!(b.demo_empty);
        let c = parse_cli(&["--bogus".into()]);
        assert_eq!(c.config_path, None);
        assert_eq!(c.unknown, ["--bogus"]);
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
            "Anvil — оболочка GPUI",
            "Не удалось прочитать настройки",
            "данные только для чтения: запуск и сохранение отключены",
            "запущено",
            "Экран Кузницы пока заглушка: проекты, сборка и выпуски появятся на следующих этапах переезда.",
            "Настройки пока заглушка. Тема и язык уже работают: переключатели справа в шапке окна.",
            "Шапка окна",
            "Разделы Anvil",
            "Разделы",
            "Оболочка GPUI: каркас и Пульт на данных ядра — только чтение, экраны разделов — заглушки.",
            "заглушка",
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
        for theme in [
            anvil_core::ThemeChoice::System,
            anvil_core::ThemeChoice::Light,
            anvil_core::ThemeChoice::Dark,
        ] {
            assert_eq!(theme_core(theme_gpui(theme)), theme);
        }
        // Самоназвания в выборе языка — на своём языке (гайдлайн интерфейса §8).
        assert_eq!(GpuiLang::Ru.native_name(), "Русский");
        assert_eq!(GpuiLang::En.native_name(), "English");
    }

    #[test]
    fn real_mode_without_snapshot_is_unknown_not_not_installed() {
        let (config, inputs) = demo_populated();
        let items = deck_items(&config, &inputs);
        let looks = deck_looks(&config, &items, &DeckSnapshot::default(), anvil_core::i18n::now());
        assert!(looks.iter().all(|l| l.chip.0 == "неизвестно" && l.main == ds::MainAction::Nothing));
        assert!(looks.iter().all(|l| l.state == "Состояние неизвестно"));
    }
}
