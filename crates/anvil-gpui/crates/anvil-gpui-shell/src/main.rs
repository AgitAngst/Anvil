//! Минимальная настоящая оболочка командного центра Anvil на GPUI —
//! отдельный исполняемый путь рядом с egui-версией (`crates/anvil` не тронут):
//! шапка, боковая панель и строка состояния из `chrome` набора, разделы —
//! `NavRows`, программы — `ListRow`, тема и язык переключаются на ходу.
//! Настройки и прочие экраны — заглушки: разделы «Кузница» и «Настройки»
//! пока только показывают текст.
//!
//! Разделы, их названия, тема и язык берутся из общего ядра без egui
//! (`anvil-core`: `sections`, `config::CommonSettings`, `i18n`); в типы
//! набора `anvil-gpui` они переводятся только на виджетах, рядом с рендером.
//! Список программ пока вымышлен: `deck::items`/`registry`/`worker` ещё не
//! переехали в ядро (отдельными этапами), а не дублируются здесь.
//!
//! Только опубликованные компоненты набора `anvil-gpui`: виджеты не копируются.
//!
//! `cargo run -p anvil-gpui-shell -- [--system|--light|--dark] [--ru|--en]`

use anvil_core::config::CommonSettings;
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

/// Вымышленная программа списка: настоящие данные придут из модулей
/// `crates/anvil`, когда их можно будет подключить (см. шапку файла).
struct Program {
    name: &'static str,
    version: &'static str,
    state_ru: &'static str,
    state_en: &'static str,
    tone: Tone,
}

const PROGRAMS: &[Program] = &[
    Program {
        name: "Lantern", version: "0.3.0", state_ru: "Работает", state_en: "Running", tone: Tone::Success
    },
    Program {
        name: "Mirage", version: "1.2.1", state_ru: "Остановлена", state_en: "Stopped", tone: Tone::Neutral
    },
    Program {
        name: "PixelForge",
        version: "0.9.4",
        state_ru: "Есть обновление",
        state_en: "Update available",
        tone: Tone::Warning,
    },
    Program {
        name: "Echo Bot",
        version: "2.0.0",
        state_ru: "Сборка упала",
        state_en: "Build failed",
        tone: Tone::Danger,
    },
    Program {
        name: "Northwind",
        version: "0.1.0",
        state_ru: "Не собиралась",
        state_en: "Never built",
        tone: Tone::Neutral,
    },
];

const SECTIONS: usize = Section::ALL.len();

struct ShellView {
    settings: CommonSettings,
    appearance: Option<gpui::Subscription>,
    section: usize,
    selected_program: usize,
    focus_theme_light: FocusHandle,
    focus_theme_system: FocusHandle,
    focus_theme_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_sections: Vec<FocusHandle>,
    focus_programs: Vec<FocusHandle>,
}

impl ShellView {
    fn with(cx: &mut Context<Self>, settings: CommonSettings) -> Self {
        anvil_core::i18n::set(settings.language);
        ShellView {
            settings,
            appearance: None,
            section: 0,
            selected_program: 0,
            focus_theme_light: tab_stop_handle(cx),
            focus_theme_system: tab_stop_handle(cx),
            focus_theme_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_sections: (0..SECTIONS).map(|_| tab_stop_handle(cx)).collect(),
            focus_programs: PROGRAMS.iter().map(|_| tab_stop_handle(cx)).collect(),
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

    fn program_state<'a>(&self, program: &'a Program) -> &'a str {
        match self.settings.language {
            anvil_core::Lang::Ru => program.state_ru,
            anvil_core::Lang::En => program.state_en,
        }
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
                let selected = &PROGRAMS[self.selected_program];
                let mut list = div().flex().flex_col().gap(px(sizes::GAP_Y));
                for (index, program) in PROGRAMS.iter().enumerate() {
                    let state = self.program_state(program);
                    list = list.child(
                        ListRow::at(
                            palette,
                            ElementId::named_usize("shell-program", index),
                            format!("{}, {}", program.name, state),
                        )
                        .label(program.name)
                        .secondary(format!("v{} · {}", program.version, state))
                        .selected(index == self.selected_program)
                        .focus(self.focus_programs[index].clone())
                        .on_click(cx, move |this, _window, cx| {
                            this.selected_program = index;
                            cx.notify();
                        }),
                    );
                }
                page.child(Title::decorative(palette, loc(lang, "Программы", "Programs")))
                    .child(list)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .child(Title::decorative(palette, selected.name))
                            .child(Badge::decorative(palette, selected.tone, self.program_state(selected)))
                            .child(Mono::decorative(palette, format!("v{}", selected.version))),
                    )
                    .child(Note::decorative(
                        palette,
                        format!(
                            "{}: {} · {}",
                            loc(lang, "Состояние", "State"),
                            self.program_state(selected),
                            loc(lang, "данные вымышлены, следующий этап подключит модули Anvil", "fictional data — the next step wires up the Anvil modules")
                        ),
                    ))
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
                            "Оболочка GPUI: каркас и список программ — настоящие, экраны разделов — заглушки.",
                            "GPUI shell: the frame and the program list are real, the section screens are stubs.",
                        ),
                    )),
            );

        let body_row =
            div().flex().flex_row().flex_1().min_h(px(0.0)).w_full().child(side).child(self.content(palette, cx));

        let status_text = if self.section == 0 {
            let program = &PROGRAMS[self.selected_program];
            format!(
                "{} · {} · {}: {}",
                self.section_name(),
                program.name,
                loc(lang, "Состояние", "State"),
                self.program_state(program)
            )
        } else {
            format!("{} · {}", self.section_name(), loc(lang, "заглушка", "stub"))
        };
        let status = StatusBar::new(palette, "shell-status-bar", loc(lang, "Строка состояния", "Status bar"))
            .leading(Note::decorative(palette, status_text))
            .trailing(Mono::decorative(palette, loc(lang, "вымышленные данные", "fictional data")))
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
    // По умолчанию — как в системе и системный язык: их даёт `CommonSettings::default()`.
    let mut settings = CommonSettings::default();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => settings.theme = anvil_core::ThemeChoice::Light,
            "--dark" => settings.theme = anvil_core::ThemeChoice::Dark,
            "--system" => settings.theme = anvil_core::ThemeChoice::System,
            "--ru" => settings.language = anvil_core::Lang::Ru,
            "--en" => settings.language = anvil_core::Lang::En,
            other => eprintln!("unknown argument: {other}"),
        }
    }
    anvil_core::i18n::set(settings.language);
    let lang = settings.language;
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
            move |_window, cx| cx.new(|cx| ShellView::with(cx, settings)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
