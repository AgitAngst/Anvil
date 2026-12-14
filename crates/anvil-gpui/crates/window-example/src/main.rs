//! Минимальное реальное окно GPUI на наборе `anvil-gpui`: шапка, тема
//! (по умолчанию системная; светлая/тёмная — явный выбор старше) и язык
//! (RU/EN) переключаются на ходу. Палитра, локализация
//! и движение приходят из подмодулей набора (`palette`, `lang`, `motion`).

use anvil_gpui::a11y::{FocusNext, FocusPrev, Semantics, button_semantics, install_tab_cycle, tab_stop_handle};
use anvil_gpui::motion::{apply_system_motion, apply_system_motion_now};
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::{Lang, ThemeChoice, sizes, system_language, tr, typography};
use gpui::prelude::*;
use gpui::{App, Context, Div, FocusHandle, Stateful, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

struct WindowView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    focus_system: FocusHandle,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    frames: u64,
    activation: Option<gpui::Subscription>,
}

impl WindowView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        WindowView {
            choice,
            appearance: None,
            lang,
            focus_system: tab_stop_handle(cx),
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            frames: 0,
            activation: None,
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(tr(lang, "Пример окна"));
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Сегмент переключателя: выбранный залит акцентом, высота 30. Семантику
/// (роль, имя, фокус) ставит набор — своим `button_semantics`.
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

impl Render for WindowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.appearance.is_none() {
            self.appearance = Some(anvil_gpui::observe_system_theme(cx, window, |view| view.choice));
        }
        self.frames += 1;
        let frames = self.frames;
        // Системное «меньше движения» перечитывается при возврате окну фокуса — без таймера и кадров.
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    if std::env::var_os("ANVIL_GPUI_DEBUG").is_some() {
                        eprintln!("apply_system_motion_now (window activated)");
                    }
                    apply_system_motion_now(cx);
                }
            }));
        }
        // Стендовая проверка дерева: путь задаёт среда, иначе ничего не пишем.
        if let Ok(path) = std::env::var("ANVIL_GPUI_A11Y_DUMP")
            && let Some(json) = window.debug_a11y_tree_json()
        {
            let _ = std::fs::write(&path, json);
        }
        let dark = self.choice.is_dark_in_window(window);
        let palette = Palette::new(dark, Accent::default());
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
                    .child(tr(lang, "Пример окна").to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        div()
                            .text_size(typography::NOTE.size_px())
                            .text_color(col(palette.weak))
                            .child(tr(lang, "Тема").to_owned()),
                    )
                    .child(
                        segment(
                            Semantics::interactive("theme-system", tr(lang, "Система")),
                            tr(lang, "Система"),
                            self.choice == ThemeChoice::System,
                            self.focus_system.is_focused(window),
                            &self.focus_system,
                            &palette,
                        )
                        .on_click(cx.listener(|this, _event, _window, cx| {
                            this.choice = ThemeChoice::System;
                            cx.notify();
                        })),
                    )
                    .child(
                        segment(
                            Semantics::interactive("theme-light", tr(lang, "Светлая")),
                            tr(lang, "Светлая"),
                            self.choice == ThemeChoice::Light,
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
                            self.choice == ThemeChoice::Dark,
                            self.focus_dark.is_focused(window),
                            &self.focus_dark,
                            &palette,
                        )
                        .on_click(cx.listener(|this, _event, _window, cx| this.set_dark(true, cx))),
                    )
                    .child(
                        div()
                            .text_size(typography::NOTE.size_px())
                            .text_color(col(palette.weak))
                            .child(tr(lang, "Язык").to_owned()),
                    )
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

        let theme_now = if dark { tr(lang, "Тёмная") } else { tr(lang, "Светлая") };
        let content = div()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .px(px(sizes::CONTENT_PAD_X))
            .py(px(sizes::CONTENT_PAD_Y))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .bg(col(palette.bg))
            .child(
                div()
                    .font(typography::BODY.font())
                    .text_size(typography::BODY.size_px())
                    .text_color(col(palette.text))
                    .child(format!("{}: {}", tr(lang, "Сейчас"), theme_now)),
            )
            .child(
                div()
                    .font(typography::MONO.font())
                    .text_size(typography::MONO.size_px())
                    .text_color(col(palette.weak))
                    .child(format!("anvil-gpui {}", env!("CARGO_PKG_VERSION"))),
            );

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
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(lang, "Основа набора: тема и язык переключаются на ходу").to_owned()),
            )
            .child(
                div()
                    .flex_none()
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
    // Стартовые тема и язык для снимков и ручных прогонов: --light/--dark, --ru/--en.
    // Без флагов язык — системный; явный флаг всегда старше системного.
    let mut choice = ThemeChoice::System;
    let mut lang = system_language();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => choice = ThemeChoice::Light,
            "--dark" => choice = ThemeChoice::Dark,
            "--system" => choice = ThemeChoice::System,
            "--ru" => lang = Lang::Ru,
            "--en" => lang = Lang::En,
            other => eprintln!("неизвестный аргумент: {other}"),
        }
    }
    application().run(move |cx: &mut App| {
        install_tab_cycle(cx);
        apply_system_motion(cx);

        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(tr(lang, "Пример окна").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| WindowView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
