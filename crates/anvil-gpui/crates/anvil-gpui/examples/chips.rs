//! Страница «Чипы и поля» набора `anvil-gpui`: знаки предметов, стопка,
//! чипы источника и запущенного, цепочка состояний, строка поля, подсказки
//! клавиш и поле сочетания. Тема (светлая/тёмная) и язык (RU/EN) переключаются
//! на ходу; старт — системный язык и флаги `--ru`/`--en`, `--light`/`--dark`
//! (старше системных значений), как у страницы индикаторов.
//!
//! Проверка вживую: чип «Запущено» кликается (счётчик нажатий в строке
//! состояния), кнопка «Изменить…» у поля сочетания переключает статус
//! «Свободно»/«Занято»; Tab ходит по теме, языку, чипу и кнопке поля.

use anvil_gpui::a11y::{FocusNext, FocusPrev, Semantics, button_semantics, install_tab_cycle, tab_stop_handle};
use anvil_gpui::chips::running_chip_name;
use anvil_gpui::fields::key_hints_name;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::{
    Chain, ChainNode, FieldRow, HotkeyField, Icon, ItemMark, KeyHints, Lang, MarkStack, Mono, RunningChip, SourceChip,
    ThemeChoice, sizes, system_language, tr, typography,
};
use gpui::prelude::*;
use gpui::{App, Context, Div, FocusHandle, Stateful, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

struct ChipsView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    run_clicks: u64,
    hotkey_free: bool,
    hotkey_clicks: u64,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_run: FocusHandle,
    focus_hotkey: FocusHandle,
    frames: u64,
}

impl ChipsView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        ChipsView {
            choice,
            appearance: None,
            lang,
            run_clicks: 0,
            hotkey_free: true,
            hotkey_clicks: 0,
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_run: tab_stop_handle(cx),
            focus_hotkey: tab_stop_handle(cx),
            frames: 0,
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(tr(lang, "Чипы и поля"));
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Сегмент переключателя темы/языка — как на странице индикаторов набора.
fn segment(
    semantics: Semantics,
    label: &str,
    selected: bool,
    focused: bool,
    focus: &FocusHandle,
    palette: &Palette,
) -> Stateful<Div> {
    let name = semantics.name().unwrap_or(label);
    button_semantics(div().id(semantics.id().unwrap_or("")), name, focus)
        .h(px(sizes::CONTROL_H))
        .px_3()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .border_2()
        .border_color(if focused { col(palette.accent_text) } else { gpui::transparent_black() })
        .cursor_pointer()
        .bg(col(if selected { palette.accent } else { palette.raised }))
        .text_color(if selected { col(palette.on_accent) } else { col(palette.text) })
        .font(typography::BODY.font())
        .text_size(typography::BODY.size_px())
        .child(label.to_owned())
}

/// Подпись раздела страницы.
fn section_label(text: &str, palette: &Palette) -> Div {
    div()
        .font(typography::NOTE.font())
        .text_size(typography::NOTE.size_px())
        .text_color(col(palette.weak))
        .child(text.to_owned())
}

impl Render for ChipsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.appearance.is_none() {
            self.appearance = Some(anvil_gpui::observe_system_theme(cx, window, |view| view.choice));
        }
        self.frames += 1;
        let frames = self.frames;
        // Стендовая проверка дерева: путь задаёт среда, иначе ничего не пишем.
        if let Ok(path) = std::env::var("ANVIL_GPUI_A11Y_DUMP")
            && let Some(json) = window.debug_a11y_tree_json()
        {
            let _ = std::fs::write(&path, json);
        }
        let dark = self.choice.is_dark_in_window(window);
        let palette = Palette::new(dark, Accent::VIOLET);
        let lang = self.lang;

        let header = div()
            .h(px(sizes::TOP_BAR_H))
            .w_full()
            .px(px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(col(palette.surface))
            .border_b_1()
            .border_color(col(palette.border))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .font(typography::SCREEN_TITLE.font())
                    .text_size(typography::SCREEN_TITLE.size_px())
                    .text_color(col(palette.text))
                    .child(tr(lang, "Чипы и поля").to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(section_label(tr(lang, "Тема"), &palette))
                    .child(
                        segment(
                            Semantics::interactive("theme-light", tr(lang, "Светлая")),
                            tr(lang, "Светлая"),
                            !dark,
                            self.focus_light.is_focused(window),
                            &self.focus_light,
                            &palette,
                        )
                        .on_click(cx.listener(|this, _event, _window, cx| this.set_dark(false, cx))),
                    )
                    .child(
                        segment(
                            Semantics::interactive("theme-dark", tr(lang, "Тёмная")),
                            tr(lang, "Тёмная"),
                            dark,
                            self.focus_dark.is_focused(window),
                            &self.focus_dark,
                            &palette,
                        )
                        .on_click(cx.listener(|this, _event, _window, cx| this.set_dark(true, cx))),
                    )
                    .child(section_label(tr(lang, "Язык"), &palette))
                    .child(
                        segment(
                            Semantics::interactive("lang-ru", "RU"),
                            "RU",
                            lang == Lang::Ru,
                            self.focus_ru.is_focused(window),
                            &self.focus_ru,
                            &palette,
                        )
                        .on_click(cx.listener(|this, _event, window, cx| this.set_lang(Lang::Ru, window, cx))),
                    )
                    .child(
                        segment(
                            Semantics::interactive("lang-en", "EN"),
                            "EN",
                            lang == Lang::En,
                            self.focus_en.is_focused(window),
                            &self.focus_en,
                            &palette,
                        )
                        .on_click(cx.listener(|this, _event, window, cx| this.set_lang(Lang::En, window, cx))),
                    ),
            );

        let marks_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(section_label(tr(lang, "Знаки предметов"), &palette))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    // 16 / 28 / 40 / 56 — размеры знака из STYLE.md §9a.
                    .child(ItemMark::new(palette, "mark-16", "Anvil", Some(Accent::VIOLET), Icon::Hive, 16.0))
                    .child(ItemMark::decorative(palette, Some(Accent::VIOLET), Icon::Hive, 28.0))
                    .child(ItemMark::decorative(palette, Some(Accent::TEAL), Icon::Tiles, 40.0))
                    .child(ItemMark::decorative(palette, None, Icon::Gamepad, 56.0))
                    // Янтарный знак: в светлой теме с тёмной кромкой 1 px.
                    .child(ItemMark::decorative(palette, Some(Accent::AMBER), Icon::Package, 28.0)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(MarkStack::decorative(
                        palette,
                        &[(Some(Accent::VIOLET), Icon::Hive), (Some(Accent::TEAL), Icon::Tiles), (None, Icon::Cube)],
                        palette.bg,
                    ))
                    .child(
                        div()
                            .font(typography::BODY.font())
                            .text_size(typography::BODY.size_px())
                            .text_color(col(palette.text))
                            .child(tr(lang, "Цепочка").to_owned()),
                    )
                    .child(
                        Chain::new(
                            palette,
                            "svc-chain",
                            tr(lang, "2 из 4 работают"),
                            &[ChainNode::Running, ChainNode::Starting, ChainNode::Stopped, ChainNode::Crashed],
                        )
                        .text(tr(lang, "2 из 4 работают")),
                    ),
            );

        let chips_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(section_label(tr(lang, "Чипы и поля"), &palette))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        SourceChip::at(
                            palette,
                            gpui::ElementId::from("src-installed"),
                            format!("{} 0.4.0", tr(lang, "установлена")),
                            tr(lang, "установлена"),
                        )
                        .mono("0.4.0"),
                    )
                    .child(
                        SourceChip::at(
                            palette,
                            gpui::ElementId::from("src-build"),
                            format!("{} 2353af9", tr(lang, "сборка")),
                            tr(lang, "сборка"),
                        )
                        .mono("2353af9"),
                    )
                    .child(SourceChip::new(
                        palette,
                        "src-none",
                        tr(lang, "не установлена"),
                        tr(lang, "не установлена"),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        RunningChip::at(
                            palette,
                            gpui::ElementId::from("run-chip"),
                            running_chip_name("Lantern", "2:14"),
                            Some(Accent::VIOLET),
                            Icon::Hive,
                            "Lantern",
                        )
                        .tail("2:14")
                        .focus(self.focus_run.clone())
                        .on_click(cx, |this, _window, cx| {
                            this.run_clicks += 1;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .font(typography::MONO.font())
                            .text_size(typography::MONO.size_px())
                            .text_color(col(palette.weak))
                            .child(format!("{}: {}", tr(lang, "Всего нажатий"), self.run_clicks)),
                    ),
            );

        let fields_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(section_label(tr(lang, "Поле сочетания"), &palette))
            .child(FieldRow::new(palette, "branch-row", tr(lang, "Ветка")).child(Mono::decorative(palette, "main")))
            .child(FieldRow::new(palette, "ready-row", tr(lang, "Готов, когда")).child(Mono::decorative(palette, "CI")))
            .child({
                let groups: &[(&[&str], &str)] =
                    &[(&["Enter"], tr(lang, "запустить")), (&["Ctrl", "Enter"], tr(lang, "из кода"))];
                KeyHints::at(palette, gpui::ElementId::from("key-hints"), key_hints_name(lang, groups), groups)
            })
            .child({
                let (free, status_word) = if self.hotkey_free {
                    (true, tr(lang, "Свободно"))
                } else {
                    (false, tr(lang, "Занято"))
                };
                HotkeyField::at(
                    palette,
                    gpui::ElementId::from("hotkey-change"),
                    format!("{} Control + Alt + T", tr(lang, "Изменить…")),
                    &["Ctrl", "Alt", "T"],
                )
                .change(tr(lang, "Изменить…"))
                .focus(self.focus_hotkey.clone())
                .on_click(cx, |this, _window, cx| {
                    this.hotkey_clicks += 1;
                    this.hotkey_free = !this.hotkey_free;
                    cx.notify();
                })
                .status(free, format!("{status_word} — Ctrl+Alt+T"))
            });

        let content = div()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .px(px(sizes::CONTENT_PAD_X))
            .py(px(sizes::CONTENT_PAD_Y))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_SECTIONS))
            .bg(col(palette.bg))
            .child(marks_section)
            .child(chips_section)
            .child(fields_section);

        let status = div()
            .h(px(sizes::STATUS_BAR_H))
            .w_full()
            .px(px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(col(palette.surface))
            .border_t_1()
            .border_color(col(palette.border))
            .child(
                div()
                    .font(typography::MONO.font())
                    .text_size(typography::MONO.size_px())
                    .text_color(col(palette.weak))
                    .child(format!("{}: {}", tr(lang, "Всего нажатий"), self.run_clicks + self.hotkey_clicks)),
            )
            .child(
                div()
                    .font(typography::MONO.font())
                    .text_size(typography::MONO.size_px())
                    .text_color(col(palette.weak))
                    .child(format!("{frames}")),
            );

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(col(palette.bg))
            .font(typography::BODY.font())
            .text_size(typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .child(header)
            .child(content)
            .child(status)
    }
}

fn main() {
    let mut choice = ThemeChoice::System;
    let mut lang = system_language();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => choice = ThemeChoice::Light,
            "--dark" => choice = ThemeChoice::Dark,
            "--system" => choice = ThemeChoice::System,
            "--ru" => lang = Lang::Ru,
            "--en" => lang = Lang::En,
            other => eprintln!("unknown argument: {other}"),
        }
    }
    application().run(move |cx: &mut App| {
        install_tab_cycle(cx);
        anvil_gpui::motion::apply_system_motion(cx);

        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(tr(lang, "Чипы и поля").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| ChipsView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
