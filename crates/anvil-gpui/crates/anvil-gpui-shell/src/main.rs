//! Минимальная настоящая оболочка командного центра Anvil на GPUI —
//! отдельный исполняемый путь рядом с egui-версией (`crates/anvil` не тронут):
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
//! (`anvil_core::deck::items_from_inputs` + `ordered_items`): egui-оболочка
//! подаёт в него уже прочитанные находки `worker`/`registry`, а здесь —
//! только вымышленные демо-входы и демо-`Config` в памяти. Оболочка ничего
//! не читает с диска (реальный `anvil.toml` не открывается), не сохраняет и
//! ничего не запускает — только показывает. Настоящие данные придут, когда
//! живой источник проектов переедет в ядро отдельными этапами.
//!
//! Только опубликованные компоненты набора `anvil-gpui`: виджеты не копируются.
//!
//! `cargo run -p anvil-gpui-shell -- [--system|--light|--dark] [--ru|--en] [--demo|--demo-empty]`

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anvil_core::config::{CommonSettings, Config, DeckSettings, Preset, ProjectSettings};
use anvil_core::deck::{
    BinInput, Group, Item, Kind, ProjectInput, chosen, items_from_inputs, key, ordered_items, profiles,
};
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

/// Локальная пара RU/EN для строк самой оболочки (не словарь набора).
fn loc(lang: GpuiLang, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        GpuiLang::Ru => ru,
        GpuiLang::En => en,
    }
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

/// Предметы демо: скрытые проекты вырезаны (как `App::visible` в egui),
/// дальше — общий источник ядра и порядок по `DeckSettings` демо-конфига.
fn demo_items(config: &Config, inputs: &[ProjectInput]) -> Vec<Item> {
    let visible: Vec<&ProjectInput> =
        inputs.iter().filter(|p| !config.hidden.iter().any(|h| same_path(h, &p.path))).collect();
    ordered_items(&items_from_inputs(visible), &config.deck)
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

const SECTIONS: usize = Section::ALL.len();

struct ShellView {
    config: Config,
    settings: CommonSettings,
    items: Vec<Item>,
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
}

impl ShellView {
    fn with(cx: &mut Context<Self>, config: Config, inputs: Vec<ProjectInput>) -> Self {
        anvil_core::i18n::set(config.common.language);
        let items = demo_items(&config, &inputs);
        let selected_program = if items.is_empty() { None } else { Some(0) };
        let focus_programs = items.iter().map(|_| tab_stop_handle(cx)).collect();
        ShellView {
            settings: config.common.clone(),
            config,
            items,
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
        }
    }

    /// Язык для виджетов набора и локальных строк оболочки.
    fn lang(&self) -> GpuiLang {
        lang_gpui(self.settings.language)
    }

    fn palette(&self, window: &gpui::Window) -> Palette {
        // Акцент Anvil — фиолетовый, как в egui-версии (`app::ACCENT`).
        // Тема ядра: System следует теме окна, явный выбор всегда старше системного.
        Palette::new(theme_gpui(self.settings.theme).is_dark_in_window(window), Accent::VIOLET)
    }

    fn set_theme(&mut self, theme: anvil_core::ThemeChoice, cx: &mut Context<Self>) {
        self.settings.theme = theme;
        cx.notify();
    }

    fn set_lang(&mut self, lang: anvil_core::Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.language = lang;
        anvil_core::i18n::set(lang);
        window.set_window_title(loc(lang_gpui(lang), "Anvil — оболочка GPUI", "Anvil — GPUI shell"));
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
        let lang = self.lang();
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
                    let subtitle = anvil_core::i18n::count(
                        self.items.len(),
                        ["в списке", "в списке", "в списке"],
                        ["item", "items"],
                    );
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
                            list = list.child(
                                ListRow::at(
                                    palette,
                                    ElementId::named_usize("shell-program", index),
                                    format!("{}, {}", item.name, self.secondary(item)),
                                )
                                .label(item.name.clone())
                                .secondary(self.secondary(item))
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
                        let detail = format!(
                            "{} · {} · {}",
                            anvil_core::deck::group_label(item.group),
                            item.bin.as_deref().unwrap_or(item.kind.label()),
                            self.chosen_profile_label(item)
                        );
                        page = page
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(sizes::GAP_X))
                                    .child(Title::decorative(palette, item.name.clone()))
                                    .child(Badge::decorative(palette, Tone::Neutral, detail.clone()))
                                    .child(Mono::decorative(palette, self.secondary(item))),
                            )
                            .child(Note::decorative(
                                palette,
                                format!(
                                    "{}: {}. {}",
                                    loc(lang, "Профиль", "Profile"),
                                    self.chosen_profile_label(item),
                                    loc(
                                        lang,
                                        "демо-данные только для чтения: запуск и сохранение отключены",
                                        "read-only demo data: launching and saving are off"
                                    )
                                ),
                            ));
                    }
                    page
                }
            }
            1 => page
                .child(Title::decorative(palette, self.section_name()))
                .child(Note::decorative(
                    palette,
                    loc(
                        lang,
                        "Экран Кузницы пока заглушка: проекты, сборка и выпуски появятся на следующих этапах переезда.",
                        "The Forge screen is a stub for now: projects, builds and releases arrive in later migration steps.",
                    ),
                )),
            _ => page
                .child(Title::decorative(palette, self.section_name()))
                .child(Note::decorative(
                    palette,
                    loc(
                        lang,
                        "Настройки пока заглушка. Тема и язык уже работают: переключатели справа в шапке окна.",
                        "Settings are a stub for now. Theme and language already work: the switches at the right of the header.",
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
                Some(anvil_gpui::observe_system_theme(cx, window, |view| theme_gpui(view.settings.theme)));
        }
        let palette = self.palette(window);
        let lang = self.lang();
        let viewport_w = f32::from(window.viewport_size().width);

        let header = TopBar::new(palette, "shell-top-bar", loc(lang, "Шапка окна", "Window header"))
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
                            theme_gpui(self.settings.theme),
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
                            vec![SegmentedOption::new(GpuiLang::Ru, "RU"), SegmentedOption::new(GpuiLang::En, "EN")],
                            lang,
                        )
                        .focus_handles(vec![self.focus_ru.clone(), self.focus_en.clone()])
                        .on_change(cx, |this, l, w, cx| this.set_lang(lang_core(l), w, cx)),
                    ),
            )
            .available_width(viewport_w);

        let side = SidePanel::new(palette, "shell-side-panel", loc(lang, "Разделы Anvil", "Anvil sections"))
            .available_width(viewport_w)
            .content(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .child(SectionLabel::new(palette, "shell-sections-label", loc(lang, "Разделы", "Sections")))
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
                        loc(
                            lang,
                            "Оболочка GPUI: каркас и Пульт на демо-данных ядра — только чтение, экраны разделов — заглушки.",
                            "GPUI shell: the frame and the Deck on core demo data — read-only, section screens are stubs.",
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
            format!("{} · {}", self.section_name(), loc(lang, "заглушка", "stub"))
        };
        let status = StatusBar::new(palette, "shell-status-bar", loc(lang, "Строка состояния", "Status bar"))
            .leading(Note::decorative(palette, status_text))
            .trailing(Mono::decorative(palette, loc(lang, "демо-данные · только чтение", "demo data · read-only")))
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
    // Демо-конфиг в памяти: темы/языка по умолчанию — как в системе (`CommonSettings::default()`),
    // флаги их только переопределяют. Реальный `anvil.toml` оболочка не читает и не пишет.
    let (mut config, inputs) = demo_populated();
    let mut empty = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => config.common.theme = anvil_core::ThemeChoice::Light,
            "--dark" => config.common.theme = anvil_core::ThemeChoice::Dark,
            "--system" => config.common.theme = anvil_core::ThemeChoice::System,
            "--ru" => config.common.language = anvil_core::Lang::Ru,
            "--en" => config.common.language = anvil_core::Lang::En,
            "--demo" => {}
            "--demo-empty" => empty = true,
            other => eprintln!("unknown argument: {other}"),
        }
    }
    let inputs = if empty { Vec::new() } else { inputs };
    anvil_core::i18n::set(config.common.language);
    let lang = config.common.language;
    application().run(move |cx: &mut App| {
        KitFocus::install(cx);
        apply_system_motion(cx);
        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(loc(lang_gpui(lang), "Anvil — оболочка GPUI", "Anvil — GPUI shell").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| ShellView::with(cx, config, inputs)),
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
        let items = demo_items(&config, &inputs);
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
        assert!(demo_items(&empty_config, &[]).is_empty());
        assert!(demo_items(&Config::default(), &[]).is_empty());
    }

    #[test]
    fn hidden_project_yields_no_items_t4_data_level() {
        // T4 на уровне данных: папка в hidden с другим регистром/разделителем — предметов нет,
        // пин по ней не переносится в numbered. Строки настроек «не на Пульте» — отдельный экран.
        let (config, inputs) = demo_populated();
        let config = Config { hidden: vec![PathBuf::from("e:/DEMO/Lantern/")], ..config };
        let items = demo_items(&config, &inputs);
        assert!(items.iter().all(|i| !i.project.ends_with("lantern")));
        assert!(numbered(&items, &config.deck).iter().all(|i| i.name != "Lantern"));
        assert!(!items.is_empty(), "остальные проекты на месте");
    }

    #[test]
    fn chosen_profile_comes_from_demo_config_t9() {
        let (config, inputs) = demo_populated();
        let items = demo_items(&config, &inputs);
        let lantern = items.iter().find(|i| i.bin.as_deref() == Some("lantern-desktop")).unwrap();
        let presets = config.project(&lantern.project).presets;
        let list = profiles(lantern, &presets, false);
        assert_eq!(list.len(), 2, "встроенный + первый test, дубликат отброшен");
        let picked = chosen(&list, config.deck.profile.get(&lantern.key).map(String::as_str));
        assert_eq!(picked.args, "--profile test");
        assert_eq!(picked.port, Some(18731));
    }
}
