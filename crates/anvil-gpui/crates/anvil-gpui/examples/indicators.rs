//! Страница-индикаторы набора `anvil-gpui`: полоса прогресса (известная и
//! неизвестная доля), крутилка, переключатель и клавиши. Тема (светлая/тёмная)
//! и язык (RU/EN) переключаются на ходу, старт — системный язык и флаги
//! `--ru`/`--en`, `--light`/`--dark`, `--reduced` (старше системных значений).
//!
//! Проверка покоя: кнопка «Остановить анимации» ставит `App::set_reduce_motion`;
//! счётчик кадров в строке состояния при этом перестаёт расти, а известная доля
//! допрыгивает до значения и стоит. Долю меняют кнопки 0/25/50/75/100 %.
//!
//! Переключатель кликается в обе стороны (состояние хранит вид и
//! перекладывает `bool` в компонент каждый кадр).

use anvil_gpui::a11y::{FocusNext, FocusPrev, Semantics, button_semantics, install_tab_cycle, tab_stop_handle};
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::{
    Button, Kbd, KbdCombo, Lang, Progress, Spinner, Switch, ThemeChoice, sizes, system_language, tr, typography,
};
use gpui::prelude::*;
use gpui::{App, Context, Div, FocusHandle, Stateful, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

/// Доли для кнопок проверки: 0, 25, 50, 75 и 100 %.
const FRACTIONS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
/// Узлы кнопок долей (статические id, как у сегментов окна-примера).
const FRACTION_IDS: [&str; 5] = ["fraction-0", "fraction-25", "fraction-50", "fraction-75", "fraction-100"];
/// Имена кнопок долей для диктора: проценты одинаковы в RU и EN.
const FRACTION_NAMES: [&str; 5] = ["0%", "25%", "50%", "75%", "100%"];

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

struct IndicatorsView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    reduced: bool,
    fraction: f32,
    /// Состояние Switch: вид хранит `bool`, компонент только просит переключить.
    switch_on: bool,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_reduced: FocusHandle,
    focus_switch: FocusHandle,
    focus_fractions: Vec<FocusHandle>,
    frames: u64,
}

impl IndicatorsView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang, reduced_flag: bool) -> Self {
        IndicatorsView {
            choice,
            appearance: None,
            lang,
            // Флаг старта старше системного чтения; дальше движением владеет кнопка.
            reduced: reduced_flag || cx.reduce_motion(),
            fraction: 0.42,
            switch_on: false,
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_reduced: tab_stop_handle(cx),
            focus_switch: tab_stop_handle(cx),
            focus_fractions: FRACTIONS.iter().map(|_| tab_stop_handle(cx)).collect(),
            frames: 0,
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(tr(lang, "Индикаторы"));
        cx.notify();
    }

    fn set_reduced(&mut self, reduced: bool, cx: &mut Context<Self>) {
        self.reduced = reduced;
        cx.set_reduce_motion(reduced);
        cx.notify();
    }

    fn set_fraction(&mut self, fraction: f32, cx: &mut Context<Self>) {
        self.fraction = fraction;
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

/// Ряд с подписью слева и содержимым справа.
fn row(label: &str, content: impl IntoElement, palette: &Palette) -> Div {
    div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(section_label(label, palette)).child(content)
}

impl Render for IndicatorsView {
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
        // GPUI 0.3 сообщает системную тему (`WindowAppearance`): вариант System
        // следует системе, явные --light/--dark старше системного значения.
        let dark = self.choice.is_dark_in_window(window);
        let palette = Palette::new(dark, Accent::default());
        let lang = self.lang;
        let fraction = self.fraction;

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
                    .child(tr(lang, "Индикаторы").to_owned()),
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

        // Кнопки долей — настоящий `Button` набора: выбранная доля главная
        // (заливка акцентом), остальные обычные; смена на лету, доля едет плавно.
        let mut fraction_buttons = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        for (index, step) in FRACTIONS.iter().enumerate() {
            let name = FRACTION_NAMES[index];
            let selected = (fraction - step).abs() < f32::EPSILON;
            let button = if selected {
                Button::primary(palette, FRACTION_IDS[index], name)
            } else {
                Button::secondary(palette, FRACTION_IDS[index], name)
            }
            .focus(self.focus_fractions[index].clone())
            .on_click(cx, move |this, _window, cx| this.set_fraction(*step, cx));
            fraction_buttons = fraction_buttons.child(button);
        }

        let reduced_label = if self.reduced {
            tr(lang, "Включить анимации")
        } else {
            tr(lang, "Остановить анимации")
        };
        let reduced_toggle = if self.reduced {
            Button::primary(palette, "reduced-toggle", reduced_label)
        } else {
            Button::secondary(palette, "reduced-toggle", reduced_label)
        }
        .focus(self.focus_reduced.clone())
        .on_click(cx, |this, _window, cx| {
            let next = !this.reduced;
            this.set_reduced(next, cx);
        });

        let progress_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(section_label(tr(lang, "Ход работы"), &palette))
            .child(row(
                tr(lang, "Загрузка"),
                div().flex().flex_col().gap(px(sizes::GAP_Y)).child(
                    Progress::determinate(palette, "loading-progress", tr(lang, "Загрузка"), fraction).width(260.0),
                ),
                &palette,
            ))
            .child(row(
                tr(lang, "Сборка"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .child(Progress::indeterminate(palette, "build-progress", tr(lang, "Сборка")).width(260.0)),
                &palette,
            ))
            .child(row(
                tr(lang, "Работа"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(Spinner::new(palette, "work-spinner", tr(lang, "Работа")))
                    .child(
                        div()
                            .font(typography::BODY.font())
                            .text_size(typography::BODY.size_px())
                            .text_color(col(palette.text))
                            .child(tr(lang, "Работа").to_owned()),
                    ),
                &palette,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(section_label(tr(lang, "Доля"), &palette))
                    .child(fraction_buttons)
                    .child(
                        div()
                            .font(typography::MONO.font())
                            .text_size(typography::MONO.size_px())
                            .text_color(col(palette.weak))
                            .child(format!("{:.0}%", fraction * 100.0)),
                    ),
            )
            .child(div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(reduced_toggle));

        let kbd_section =
            div().flex().flex_col().gap(px(sizes::GAP_Y)).child(section_label(tr(lang, "Клавиши"), &palette)).child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        div()
                            .font(typography::BODY.font())
                            .text_size(typography::BODY.size_px())
                            .text_color(col(palette.text))
                            .child(tr(lang, "Сохранить").to_owned()),
                    )
                    .child(KbdCombo::spoken(lang, palette, "save-keys", &["Ctrl", "S"]))
                    .child(div().flex_none().w(px(sizes::GAP_X)))
                    .child(Kbd::new(palette, "save-key", tr(lang, "Сохранить")).label("Ctrl+S")),
            );

        // Switch: клик только просит переключить — значение хранит вид и каждый
        // кадр перекладывает новый `bool` в компонент (обе стороны хода).
        let switch_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(section_label(tr(lang, "Переключатель"), &palette))
            .child(
                div().w(px(320.0)).child(
                    Switch::new(palette, "demo-switch", tr(lang, "Переключатель"), self.switch_on)
                        .focus(self.focus_switch.clone())
                        .on_click(cx, |this, _window, cx| {
                            this.switch_on = !this.switch_on;
                            cx.notify();
                        }),
                ),
            );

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
            .child(progress_section)
            .child(kbd_section)
            .child(switch_section);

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
                    .child(format!("{:.0}%", fraction * 100.0)),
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
    // Стартовые тема, язык и движение для снимков и ручных прогонов:
    // --light/--dark, --ru/--en, --reduced. Без флагов язык — системный,
    // явный флаг всегда старше системного.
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
                    title: Some(tr(lang, "Индикаторы").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| IndicatorsView::with(cx, choice, lang, reduced_flag)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
