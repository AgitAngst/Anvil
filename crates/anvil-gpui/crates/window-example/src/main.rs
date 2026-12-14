//! Минимальное реальное окно GPUI на наборе `anvil-gpui` — потребитель только
//! набора: прямых зависимостей от `gpui`/`gpui_platform` у этого крейта нет,
//! типы и платформу он берёт реэкспортом `anvil_gpui::gpui`, а запуск окна —
//! `anvil_gpui::run` (приложение, окно, цикл Tab, системное движение и тема
//! из `KitSettings` — целиком набор, см. `docs/bootstrap.md`).
//!
//! Шапка, тема (по умолчанию системная; светлая/тёмная — явный выбор старше)
//! и язык (RU/EN) переключаются на ходу; настройки живут в глобальном
//! состоянии приложения (`KitSettings::of`/`update`).

use anvil_gpui::a11y::{Semantics, button_semantics, tab_stop_handle};
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{Context, Div, FocusHandle, Stateful, Window, div, px};
use anvil_gpui::palette::Palette;
use anvil_gpui::{KitSettings, Lang, ThemeChoice, run, sizes, system_language, tr, typography};

fn col(color: anvil_gpui::gpui::Rgba) -> anvil_gpui::gpui::Hsla {
    color.into()
}

struct WindowView {
    focus_system: FocusHandle,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    frames: u64,
}

impl WindowView {
    fn with(cx: &mut Context<Self>) -> Self {
        WindowView {
            focus_system: tab_stop_handle(cx),
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            frames: 0,
        }
    }

    fn set_theme(theme: ThemeChoice, cx: &mut Context<Self>) {
        KitSettings::update(cx, |settings| settings.theme = theme);
        cx.notify();
    }

    fn set_lang(lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        KitSettings::update(cx, |settings| settings.language = lang);
        window.set_window_title(tr(lang, "Пример окна"));
        cx.notify();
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
        .border_color(if focused { col(palette.accent_text) } else { anvil_gpui::gpui::transparent_black() })
        .cursor_pointer()
        .bg(col(if selected { palette.accent } else { palette.raised }))
        .text_color(if selected { col(palette.on_accent) } else { col(palette.text) })
        .font(typography::BODY.font())
        .text_size(typography::BODY.size_px())
        .child(label.to_owned())
}

impl Render for WindowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        let frames = self.frames;
        // Стендовая проверка дерева: путь задаёт среда, иначе ничего не пишем.
        if let Ok(path) = std::env::var("ANVIL_GPUI_A11Y_DUMP")
            && let Some(json) = window.debug_a11y_tree_json()
        {
            let _ = std::fs::write(&path, json);
        }
        let settings = KitSettings::of(cx);
        let dark = settings.is_dark_in_window(window);
        let palette = settings.palette(window);
        let lang = settings.language;
        let choice = settings.theme;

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
                            choice == ThemeChoice::System,
                            self.focus_system.is_focused(window),
                            &self.focus_system,
                            &palette,
                        )
                        .on_click(
                            cx.listener(|_this, _event, _window, cx| WindowView::set_theme(ThemeChoice::System, cx)),
                        ),
                    )
                    .child(
                        segment(
                            Semantics::interactive("theme-light", tr(lang, "Светлая")),
                            tr(lang, "Светлая"),
                            choice == ThemeChoice::Light,
                            self.focus_light.is_focused(window),
                            &self.focus_light,
                            &palette,
                        )
                        .on_click(
                            cx.listener(|_this, _event, _window, cx| WindowView::set_theme(ThemeChoice::Light, cx)),
                        ),
                    )
                    .child(
                        segment(
                            Semantics::interactive("theme-dark", tr(lang, "Тёмная")),
                            tr(lang, "Тёмная"),
                            choice == ThemeChoice::Dark,
                            self.focus_dark.is_focused(window),
                            &self.focus_dark,
                            &palette,
                        )
                        .on_click(
                            cx.listener(|_this, _event, _window, cx| WindowView::set_theme(ThemeChoice::Dark, cx)),
                        ),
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
                        .on_click(cx.listener(|_this, _event, window, cx| WindowView::set_lang(Lang::Ru, window, cx))),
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
                        .on_click(cx.listener(|_this, _event, window, cx| WindowView::set_lang(Lang::En, window, cx))),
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
            .child(header)
            .child(content)
            .child(status)
    }
}

fn main() {
    // Стартовые тема и язык для снимков и ручных прогонов: --light/--dark, --ru/--en.
    // Без флагов — системные (KitSettings::default); явный флаг всегда старше системного.
    let mut settings = KitSettings { language: system_language(), ..KitSettings::default() };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => settings.theme = ThemeChoice::Light,
            "--dark" => settings.theme = ThemeChoice::Dark,
            "--system" => settings.theme = ThemeChoice::System,
            "--ru" => settings.language = Lang::Ru,
            "--en" => settings.language = Lang::En,
            other => eprintln!("неизвестный аргумент: {other}"),
        }
    }
    let title = tr(settings.language, "Пример окна");
    run(title, settings, |_settings, _window, cx| cx.new(WindowView::with));
}
