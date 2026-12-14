//! Пример текстовых кнопок набора: все четыре вида [`Kind`] и отключённая
//! кнопка, переключение темы и языка на ходу, видимый результат каждого
//! нажатия со счётчиками по кнопкам — для проверки дублей клика, Enter,
//! Space и Invoke (UI Automation) вручную и диктором.
//!
//! Подписи кнопок динамические (счётчик дописывается в строку при отрисовке,
//! утечек строк нет — строки владеющие, из `format!`), а `id` и имя для
//! диктора у каждой кнопки — своя статическая пара: повтор одного `id` в
//! списке GPUI не поддерживает (узлы состояния ключуются по `id`).
//!
//! Запуск после подключения модуля в `lib.rs` и dev-зависимости
//! `gpui_platform` у крейта:
//! `cargo run --example buttons -- --dark --en`

use anvil_gpui::a11y::{FocusNext, FocusPrev, Semantics, button_semantics, install_tab_cycle, tab_stop_handle};
use anvil_gpui::buttons::{Button, IconButton};
use anvil_gpui::icons::Icon;
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::types::Kind;
use anvil_gpui::{Lang, ThemeChoice, sizes, system_language, tr, typography};
use gpui::prelude::*;
use gpui::{App, Context, Div, FocusHandle, Stateful, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Сколько текстовых кнопок-демо: четыре вида и отключённая.
const BUTTONS: usize = 5;
/// Сколько кнопок-значков-демо: обычная, с подсказкой и отключённая.
const ICON_BUTTONS: usize = 3;
/// Все слоты счётчиков: текстовые кнопки, затем значковые.
const SLOTS: usize = BUTTONS + ICON_BUTTONS;

/// Окно примера: тема, язык, счётчики нажатий и ручки фокуса в состоянии вида.
struct ButtonsView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    /// Счётчик активаций по кнопкам: мышь, Enter, Space и Invoke пишут сюда.
    counts: [u32; SLOTS],
    /// Какая кнопка нажалась последней (индекс в `counts`).
    last: Option<usize>,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_buttons: [FocusHandle; SLOTS],
}

impl ButtonsView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        ButtonsView {
            choice,
            appearance: None,
            lang,
            counts: [0; SLOTS],
            last: None,
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            // FocusHandle не Copy (Arc внутри) — массив собираем по одному.
            focus_buttons: std::array::from_fn(|_| tab_stop_handle(cx)),
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        self.lang = lang;
        cx.notify();
    }

    /// Одно нажатие кнопки `index` любым каналом: счётчик растёт ровно на
    /// единицу — по нему и ловится дубль (клик+Invoke, Enter+клик и т. п.).
    fn press(&mut self, index: usize, cx: &mut Context<Self>) {
        self.counts[index] += 1;
        self.last = Some(index);
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Сегмент переключателя темы или языка: та же механика, что в `window-example`.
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
        .text_color(col(if selected { palette.on_accent } else { palette.text }))
        .font(typography::BODY.font())
        .text_size(typography::BODY.size_px())
        .child(label.to_owned())
}

/// Подписи кнопок-демо по индексам: имя для диктора и текст с счётчиком
/// строятся при отрисовке из статических ключей словаря.
fn button_name(lang: Lang, index: usize) -> &'static str {
    match index {
        0 => tr(lang, "Сохранить"),
        1 => tr(lang, "Отмена"),
        2 => tr(lang, "Подробнее"),
        3 => tr(lang, "Удалить"),
        4 => tr(lang, "Недоступна"),
        5 => tr(lang, "Обновить"),
        6 => tr(lang, "Настройки"),
        _ => tr(lang, "Поиск"),
    }
}

fn icon_button_id(index: usize) -> &'static str {
    match index {
        0 => "icon-refresh",
        1 => "icon-gear",
        _ => "icon-search-disabled",
    }
}

fn button_kind(index: usize) -> Kind {
    match index {
        0 => Kind::Primary,
        1 => Kind::Secondary,
        2 => Kind::Ghost,
        3 => Kind::Danger,
        _ => Kind::Ghost,
    }
}

fn button_id(index: usize) -> &'static str {
    match index {
        0 => "btn-save",
        1 => "btn-cancel",
        2 => "btn-more",
        3 => "btn-delete",
        _ => "btn-disabled",
    }
}

impl Render for ButtonsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.appearance.is_none() {
            self.appearance = Some(anvil_gpui::observe_system_theme(cx, window, |view| view.choice));
        }
        if let Ok(path) = std::env::var("ANVIL_GPUI_A11Y_DUMP")
            && let Some(json) = window.debug_a11y_tree_json()
        {
            let _ = std::fs::write(&path, json);
        }
        let dark = self.choice.is_dark_in_window(window);
        let palette = Palette::new(dark, Accent::default());
        let lang = self.lang;
        let counts = self.counts;
        let total: u32 = counts.iter().sum();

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
                    .child(tr(lang, "Кнопки").to_owned()),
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
                            .font(typography::NOTE.font())
                            .text_size(typography::NOTE.size_px())
                            .text_color(col(palette.weak))
                            .child(tr(lang, "Тема").to_owned()),
                    )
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
                    .child(
                        div()
                            .font(typography::NOTE.font())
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
                        .on_click(cx.listener(|this, _event, _window, cx| this.set_lang(Lang::Ru, cx))),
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
                        .on_click(cx.listener(|this, _event, _window, cx| this.set_lang(Lang::En, cx))),
                    ),
            );

        let mut row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        for (index, count) in counts.iter().take(BUTTONS).enumerate() {
            let name = button_name(lang, index);
            // Динамическая подпись со счётчиком: владеющая строка из format!,
            // имя для диктора остаётся статическим ключом словаря.
            let label = format!("{name} · {count}");
            let button = Button::new(button_kind(index), palette, button_id(index), name)
                .label(label)
                .focus(self.focus_buttons[index].clone())
                .disabled(index == BUTTONS - 1)
                .on_click(cx, move |this, _window, cx| this.press(index, cx));
            row = row.child(button);
        }

        // Кнопки-значки: имя — оно же подсказка при наведении; счётчики общие
        // с текстовыми (слоты BUTTONS..SLOTS), отключённая не нажимается.
        let mut icon_row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        let icons = [Icon::Refresh, Icon::Gear, Icon::Search];
        for (index, icon) in icons.iter().enumerate() {
            let slot = BUTTONS + index;
            let name = button_name(lang, slot);
            let button = IconButton::new(palette, icon_button_id(index), *icon, name)
                .focus(self.focus_buttons[slot].clone())
                .disabled(index == ICON_BUTTONS - 1)
                .on_click(cx, move |this, _window, cx| this.press(slot, cx));
            icon_row = icon_row.child(button);
        }

        let last_now = match self.last {
            Some(index) => format!(
                "{}: {} ({} {})",
                tr(lang, "Последняя активация"),
                button_name(lang, index),
                counts[index],
                tr(lang, "нажатий")
            ),
            None => tr(lang, "Нажмите любую кнопку — здесь появится результат").to_owned(),
        };

        let content = div()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .px(px(sizes::CONTENT_PAD_X))
            .py(px(sizes::CONTENT_PAD_Y))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_CARDS))
            .bg(col(palette.bg))
            .child(row)
            .child(
                div()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(lang, "Кнопки-значки").to_owned()),
            )
            .child(icon_row)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .p(px(sizes::CARD_PAD))
                    .rounded(px(sizes::RADIUS_CARD))
                    .bg(col(palette.card))
                    .border_1()
                    .border_color(col(palette.border))
                    .child(
                        div()
                            .font(typography::BODY.font())
                            .text_size(typography::BODY.size_px())
                            .text_color(col(palette.text))
                            .child(last_now),
                    )
                    .child(
                        div()
                            .font(typography::MONO.font())
                            .text_size(typography::MONO.size_px())
                            .text_color(col(palette.weak))
                            .child(format!("{}: {total}", tr(lang, "Всего нажатий"))),
                    ),
            )
            .child(
                div()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(
                        tr(lang, "Tab ходит по теме, языку и кнопкам; Enter и Space нажимают сфокусированную кнопку; отключённая не получает фокус")
                            .to_owned(),
                    ),
            );

        let status = div()
            .h(px(sizes::STATUS_BAR_H))
            .w_full()
            .px(px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .bg(col(palette.surface))
            .border_t_1()
            .border_color(col(palette.border))
            .child(
                div()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(lang, "Каждое нажатие — плюс один к счётчику своей кнопки").to_owned()),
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
    // Стартовые тема и язык для снимков и ручных прогонов: --light/--dark, --ru/--en, --reduced.
    let mut choice = ThemeChoice::System;
    let mut lang = system_language();
    let mut reduced_flag = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => choice = ThemeChoice::Light,
            "--dark" => choice = ThemeChoice::Dark,
            "--system" => choice = ThemeChoice::System,
            "--ru" => lang = Lang::Ru,
            "--en" => lang = Lang::En,
            "--reduced" => reduced_flag = true,
            other => eprintln!("unknown argument: {other}"),
        }
    }
    application().run(move |cx: &mut App| {
        install_tab_cycle(cx);
        apply_system_motion(cx);
        if reduced_flag {
            cx.set_reduce_motion(true);
        }

        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("anvil-gpui — кнопки".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| ButtonsView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
