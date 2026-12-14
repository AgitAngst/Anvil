//! Живой пример тем набора `anvil-gpui` поверх bootstrap (`run`, `KitSettings`):
//! тема (система/светлая/тёмная), контраст (система/обычный/высокий контраст в
//! системном, светлом и тёмном исполнении), акцент (6 пресетов и свой пурпурный
//! `MAGENTA`), ручное «меньше движения» (`motion::set_reduced`) и подмена палитры
//! (`set_palette_override`) — всё переключается на ходу, настройки живут в
//! глобальном состоянии приложения. Старт: флаги `--ru`/`--en`,
//! `--light`/`--dark`/`--system`, `--normal`/`--hc`/`--hc-light`/`--hc-dark`,
//! `--magenta`, `--accent=<violet|amber|teal|rose|blue|plum>`, `--reduced`;
//! явный флаг всегда старше системного значения.

use anvil_gpui::a11y::{Semantics, button_semantics, tab_stop_handle};
use anvil_gpui::gpui::prelude::*;
use anvil_gpui::gpui::{App, Context, Div, FocusHandle, Stateful, Window, div, px};
use anvil_gpui::motion;
use anvil_gpui::palette::{CustomAccent, Palette, fallback_system_colors, set_palette_override};
use anvil_gpui::{
    AccentChoice, Button, ContrastChoice, KitSettings, Lang, Switch, ThemeChoice, current_palette, run, sizes,
    system_language, tr, typography,
};

fn col(color: anvil_gpui::gpui::Rgba) -> anvil_gpui::gpui::Hsla {
    color.into()
}

/// Сегменты контраста: id и ключ подписи по вариантам [`ContrastChoice::ALL`].
const CONTRAST_SEGMENTS: [(&str, &str); 5] = [
    ("contrast-system", "Система"),
    ("contrast-normal", "Обычный"),
    ("contrast-hc", "Высокий контраст"),
    ("contrast-hc-light", "Контраст светлый"),
    ("contrast-hc-dark", "Контраст тёмный"),
];
/// Сегменты темы: id и ключ подписи.
const THEME_SEGMENTS: [(&str, &str); 3] =
    [("theme-system", "Система"), ("theme-light", "Светлая"), ("theme-dark", "Тёмная")];
/// Акценты-пресеты: id, ключ подписи (по [`AccentChoice::ALL`]) — седьмым идёт свой пурпурный.
const ACCENT_SEGMENTS: [(&str, &str); 6] = [
    ("accent-violet", "Фиолетовый"),
    ("accent-amber", "Янтарный"),
    ("accent-teal", "Бирюзовый"),
    ("accent-rose", "Розовый"),
    ("accent-blue", "Синий"),
    ("accent-plum", "Сливовый"),
];

struct ThemesView {
    focus_lang: Vec<FocusHandle>,
    focus_theme: Vec<FocusHandle>,
    focus_contrast: Vec<FocusHandle>,
    focus_accent: Vec<FocusHandle>,
    focus_reduced: FocusHandle,
    focus_override: FocusHandle,
    override_on: bool,
    frames: u64,
}

impl ThemesView {
    fn with(cx: &mut Context<Self>) -> Self {
        ThemesView {
            focus_lang: (0..2).map(|_| tab_stop_handle(cx)).collect(),
            focus_theme: (0..3).map(|_| tab_stop_handle(cx)).collect(),
            focus_contrast: (0..5).map(|_| tab_stop_handle(cx)).collect(),
            focus_accent: (0..7).map(|_| tab_stop_handle(cx)).collect(),
            focus_reduced: tab_stop_handle(cx),
            focus_override: tab_stop_handle(cx),
            override_on: false,
            frames: 0,
        }
    }

    fn set_theme(theme: ThemeChoice, cx: &mut App) {
        KitSettings::update(cx, |settings| settings.theme = theme);
    }

    fn set_contrast(contrast: ContrastChoice, cx: &mut App) {
        KitSettings::update(cx, |settings| settings.contrast = contrast);
    }

    fn set_accent(index: usize, cx: &mut App) {
        KitSettings::update(cx, |settings| {
            if index == ACCENT_SEGMENTS.len() {
                // Свой акцент: пурпурный поверх пресета (пресет сохранён рядом).
                settings.custom_accent = Some(CustomAccent::magenta());
            } else {
                settings.accent = AccentChoice::ALL[index];
                settings.custom_accent = None;
            }
        });
    }

    fn set_reduced(reduced: bool, cx: &mut App) {
        KitSettings::update(cx, |settings| settings.reduced_motion = Some(reduced));
        motion::set_reduced(cx, reduced);
    }
}

/// Сегмент переключателя: выбранный залит акцентом, высота 30 (как в окне-примере).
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
        .border_color(if focused { col(palette.accent_text) } else { anvil_gpui::gpui::transparent_black() })
        .cursor_pointer()
        .bg(col(if selected { palette.accent } else { palette.raised }))
        .text_color(if selected { col(palette.on_accent) } else { col(palette.text) })
        .font(typography::BODY.font())
        .text_size(typography::BODY.size_px())
        .child(label.to_owned())
}

fn section_label(text: &str, palette: &Palette) -> Div {
    div()
        .font(typography::NOTE.font())
        .text_size(typography::NOTE.size_px())
        .text_color(col(palette.weak))
        .child(text.to_owned())
}

fn labeled_row(label: &str, content: Div, palette: &Palette) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .child(div().w(px(150.0)).child(section_label(label, palette)))
        .child(content)
}

/// Ячейка палитры: цветной прямоугольник 28×18 с рамкой и подпись-токен рядом.
fn swatch(label: &str, color: anvil_gpui::gpui::Rgba, palette: &Palette) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .child(
            div()
                .w(px(28.0))
                .h(px(18.0))
                .rounded_md()
                .border_1()
                .border_color(col(palette.border_strong))
                .bg(col(color)),
        )
        .child(
            div()
                .font(typography::MONO.font())
                .text_size(typography::MONO.size_px())
                .text_color(col(palette.weak))
                .child(label.to_owned()),
        )
}

impl Render for ThemesView {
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
        let palette = current_palette(cx, window);
        let lang = settings.language;
        let kind = settings.theme_kind_in_window(window);
        let reduced_now = motion::Motion::reduced(cx);

        // Шапка: заголовок и язык; остальное — секциями ниже.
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
                    .child(tr(lang, "Темы").to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(section_label(tr(lang, "Язык"), &palette))
                    .child(
                        segment(
                            Semantics::interactive("lang-ru", "RU"),
                            "RU",
                            lang == Lang::Ru,
                            self.focus_lang[0].is_focused(window),
                            &self.focus_lang[0],
                            &palette,
                        )
                        .on_click(cx.listener(|_this, _event, window, cx| {
                            KitSettings::update(cx, |settings| settings.language = Lang::Ru);
                            window.set_window_title(tr(Lang::Ru, "Темы"));
                            cx.notify();
                        })),
                    )
                    .child(
                        segment(
                            Semantics::interactive("lang-en", "EN"),
                            "EN",
                            lang == Lang::En,
                            self.focus_lang[1].is_focused(window),
                            &self.focus_lang[1],
                            &palette,
                        )
                        .on_click(cx.listener(|_this, _event, window, cx| {
                            KitSettings::update(cx, |settings| settings.language = Lang::En);
                            window.set_window_title(tr(Lang::En, "Темы"));
                            cx.notify();
                        })),
                    ),
            );

        let theme_choices = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];
        let mut theme_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        for (index, (id, key)) in THEME_SEGMENTS.iter().enumerate() {
            let choice = theme_choices[index];
            theme_row = theme_row.child(
                segment(
                    Semantics::interactive(id, tr(lang, key)),
                    tr(lang, key),
                    settings.theme == choice,
                    self.focus_theme[index].is_focused(window),
                    &self.focus_theme[index],
                    &palette,
                )
                .on_click(cx.listener(move |_this, _event, _window, cx| {
                    ThemesView::set_theme(choice, cx);
                    cx.notify();
                })),
            );
        }

        let mut contrast_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        for (index, (id, key)) in CONTRAST_SEGMENTS.iter().enumerate() {
            let choice = ContrastChoice::ALL[index];
            contrast_row = contrast_row.child(
                segment(
                    Semantics::interactive(id, tr(lang, key)),
                    tr(lang, key),
                    settings.contrast == choice,
                    self.focus_contrast[index].is_focused(window),
                    &self.focus_contrast[index],
                    &palette,
                )
                .on_click(cx.listener(move |_this, _event, _window, cx| {
                    ThemesView::set_contrast(choice, cx);
                    cx.notify();
                })),
            );
        }

        let mut accent_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        for (index, (id, key)) in ACCENT_SEGMENTS.iter().enumerate() {
            let selected = settings.custom_accent.is_none() && settings.accent == AccentChoice::ALL[index];
            accent_row = accent_row.child(
                segment(
                    Semantics::interactive(id, tr(lang, key)),
                    tr(lang, key),
                    selected,
                    self.focus_accent[index].is_focused(window),
                    &self.focus_accent[index],
                    &palette,
                )
                .on_click(cx.listener(move |_this, _event, _window, cx| {
                    ThemesView::set_accent(index, cx);
                    cx.notify();
                })),
            );
        }
        accent_row = accent_row.child(
            segment(
                Semantics::interactive("accent-magenta", tr(lang, "Пурпурный")),
                tr(lang, "Пурпурный"),
                settings.custom_accent.is_some(),
                self.focus_accent[6].is_focused(window),
                &self.focus_accent[6],
                &palette,
            )
            .on_click(cx.listener(|_this, _event, _window, cx| {
                ThemesView::set_accent(ACCENT_SEGMENTS.len(), cx);
                cx.notify();
            })),
        );

        let motion_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(
                div().w(px(320.0)).child(
                    Switch::new(palette, "reduced-switch", tr(lang, "Меньше движения"), reduced_now)
                        .focus(self.focus_reduced.clone())
                        .on_click(cx, |_this, _window, cx| {
                            let next = !motion::Motion::reduced(cx);
                            ThemesView::set_reduced(next, cx);
                            cx.notify();
                        }),
                ),
            )
            .child(section_label(tr(lang, "Подмена палитры"), &palette))
            .child({
                let label = if self.override_on {
                    tr(lang, "Снять подмену палитры")
                } else {
                    tr(lang, "Поставить подмену: тёмная контрастная")
                };
                let button = if self.override_on {
                    Button::primary(palette, "palette-override", label)
                } else {
                    Button::secondary(palette, "palette-override", label)
                };
                button.focus(self.focus_override.clone()).on_click(cx, |this, _window, cx| {
                    this.override_on = !this.override_on;
                    if this.override_on {
                        set_palette_override(cx, Some(Palette::high_contrast_from(fallback_system_colors(true), true)));
                    } else {
                        set_palette_override(cx, None);
                    }
                    cx.notify();
                })
            });

        let scheme_now = format!(
            "{} / {}",
            if kind.is_dark() { tr(lang, "Тёмная") } else { tr(lang, "Светлая") },
            if kind.is_high_contrast() {
                tr(lang, "Высокий контраст")
            } else {
                tr(lang, "Обычный")
            }
        );
        let status_line = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(section_label(tr(lang, "Исполнение"), &palette))
            .child(
                div()
                    .font(typography::BODY.font())
                    .text_size(typography::BODY.size_px())
                    .text_color(col(palette.text))
                    .child(scheme_now),
            )
            .child(
                div()
                    .font(typography::MONO.font())
                    .text_size(typography::MONO.size_px())
                    .text_color(col(palette.weak))
                    .child(format!("accent #{:06X}", anvil_gpui::palette::hex_of(palette.accent))),
            );

        let left_column = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(swatch("bg", palette.bg, &palette))
            .child(swatch("surface", palette.surface, &palette))
            .child(swatch("card", palette.card, &palette))
            .child(swatch("raised", palette.raised, &palette))
            .child(swatch("hover", palette.hover, &palette))
            .child(swatch("field", palette.field, &palette))
            .child(swatch("popup", palette.popup, &palette))
            .child(swatch("popup_hover", palette.popup_hover, &palette));
        let right_column = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(swatch("text", palette.text, &palette))
            .child(swatch("weak", palette.weak, &palette))
            .child(swatch("faint", palette.faint, &palette))
            .child(swatch("accent", palette.accent, &palette))
            .child(swatch("on_accent", palette.on_accent, &palette))
            .child(swatch("accent_text", palette.accent_text, &palette))
            .child(swatch("success", palette.success, &palette))
            .child(swatch("warning", palette.warning, &palette))
            .child(swatch("danger", palette.danger, &palette));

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
            .child(labeled_row(tr(lang, "Тема"), theme_row, &palette))
            .child(labeled_row(tr(lang, "Контраст"), contrast_row, &palette))
            .child(labeled_row(tr(lang, "Акцент"), accent_row, &palette))
            .child(labeled_row(tr(lang, "Движение"), motion_row, &palette))
            .child(status_line)
            .child(section_label(tr(lang, "Палитра"), &palette))
            .child(div().flex().flex_row().gap(px(48.0)).child(left_column).child(right_column));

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
    let mut settings = KitSettings { language: system_language(), ..KitSettings::default() };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => settings.theme = ThemeChoice::Light,
            "--dark" => settings.theme = ThemeChoice::Dark,
            "--system" => settings.theme = ThemeChoice::System,
            "--ru" => settings.language = Lang::Ru,
            "--en" => settings.language = Lang::En,
            "--normal" => settings.contrast = ContrastChoice::Normal,
            "--hc" => settings.contrast = ContrastChoice::HighContrast,
            "--hc-light" => settings.contrast = ContrastChoice::HighContrastLight,
            "--hc-dark" => settings.contrast = ContrastChoice::HighContrastDark,
            "--contrast-system" => settings.contrast = ContrastChoice::System,
            "--magenta" => settings.custom_accent = Some(CustomAccent::magenta()),
            "--reduced" => settings.reduced_motion = Some(true),
            other if let Some(name) = other.strip_prefix("--accent=") => match name {
                "violet" => settings.accent = AccentChoice::Violet,
                "amber" => settings.accent = AccentChoice::Amber,
                "teal" => settings.accent = AccentChoice::Teal,
                "rose" => settings.accent = AccentChoice::Rose,
                "blue" => settings.accent = AccentChoice::Blue,
                "plum" => settings.accent = AccentChoice::Plum,
                "magenta" => settings.custom_accent = Some(CustomAccent::magenta()),
                _ => eprintln!("unknown accent: {name}"),
            },
            other => eprintln!("unknown argument: {other}"),
        }
    }
    let title = tr(settings.language, "Темы");
    run(title, settings, |_settings, _window, cx| cx.new(ThemesView::with));
}
