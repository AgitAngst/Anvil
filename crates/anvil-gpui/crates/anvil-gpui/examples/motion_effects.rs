//! Страница «Движение» набора `anvil-gpui`: готовые виджеты движения из
//! `motion::{effects, widgets, machine}` на живом драйвере GPUI.
//!
//! Тема (светлая/тёмная) и язык (RU/EN) переключаются на ходу, старт — системные
//! тема/язык и флаги `--ru`/`--en`, `--light`/`--dark`, `--reduced` (старше системных).
//! Кнопки: «Сыграть снова» меняет `id` знака результата (анимация заново), «Встряхнуть»
//! ставит `fire` в этом кадре, «Сменить значение» меняет отпечаток вспышки, раскрытие
//! открывает/закрывает блок за `LAYOUT`.
//!
//! Проверка покоя: кнопка «Остановить анимации» ставит ручную настройку (`motion::set_reduced`, старше системной);
//! счётчик кадров в строке состояния при этом перестаёт расти, циклы встают
//! (точка без пинга, точки ровные, скелетон без блика), одноразовые эффекты
//! сразу в конечном состоянии.

use anvil_gpui::a11y::{FocusNext, FocusPrev, install_tab_cycle, tab_stop_handle};
use anvil_gpui::motion::{apply_system_motion, set_reduced};
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::{
    Button, ChangedHighlight, Enter, Lang, LiveDot, ResultMark, Reveal, Shake, Skeleton, ThemeChoice, Tone, TypingDots,
    sizes, system_language, tr, typography,
};
use gpui::prelude::*;
use gpui::{App, Context, Div, ElementId, FocusHandle, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

struct MotionView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    reduced: bool,
    /// Поколение знака результата: смена `id` играет анимацию заново.
    generation: u64,
    ok: bool,
    /// `fire` встряски истинно только в кадре события (клик кнопки).
    shake_fire: bool,
    /// Отпечаток значения для вспышки изменившегося.
    flash_value: u64,
    reveal_open: bool,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_reduced: FocusHandle,
    focus_replay: FocusHandle,
    focus_shake: FocusHandle,
    focus_flash: FocusHandle,
    focus_reveal: FocusHandle,
    frames: u64,
}

impl MotionView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang, reduced_flag: bool) -> Self {
        MotionView {
            choice,
            appearance: None,
            lang,
            reduced: reduced_flag || cx.reduce_motion(),
            generation: 0,
            ok: true,
            shake_fire: false,
            flash_value: 1,
            reveal_open: false,
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_reduced: tab_stop_handle(cx),
            focus_replay: tab_stop_handle(cx),
            focus_shake: tab_stop_handle(cx),
            focus_flash: tab_stop_handle(cx),
            focus_reveal: tab_stop_handle(cx),
            frames: 0,
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(tr(lang, "Движение"));
        cx.notify();
    }

    fn set_reduced(&mut self, reduced: bool, cx: &mut Context<Self>) {
        self.reduced = reduced;
        set_reduced(cx, reduced);
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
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

/// Текст рядом с виджетом (тело, цвет текста).
fn text(label: &str, palette: &Palette) -> Div {
    div()
        .font(typography::BODY.font())
        .text_size(typography::BODY.size_px())
        .text_color(col(palette.text))
        .child(label.to_owned())
}

impl Render for MotionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.appearance.is_none() {
            self.appearance = Some(anvil_gpui::observe_system_theme(cx, window, |view| view.choice));
        }
        self.frames += 1;
        let frames = self.frames;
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
                    .flex_none()
                    .font(typography::SCREEN_TITLE.font())
                    .text_size(typography::SCREEN_TITLE.size_px())
                    .text_color(col(palette.text))
                    .child(tr(lang, "Движение").to_owned()),
            );

        // Знак результата: `id` несёт поколение — «Сыграть снова» меняет его и знак успеха/ошибки.
        let generation = self.generation;
        let ok = self.ok;
        let result_id = ElementId::from(format!("result-{generation}"));
        let result_name = tr(lang, if ok { "Готово" } else { "Ошибка" });
        let result_mark = ResultMark::at(palette, result_id, result_name, ok, 36.0);
        let replay = Button::secondary(palette, "result-replay", tr(lang, "Сыграть снова"))
            .focus(self.focus_replay.clone())
            .on_click(cx, |view, _window, cx| {
                view.generation += 1;
                view.ok = !view.ok;
                cx.notify();
            });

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
        .on_click(cx, |view, _window, cx| {
            let next = !view.reduced;
            view.set_reduced(next, cx);
        });

        let shake_button = Button::secondary(palette, "shake-fire", tr(lang, "Встряхнуть"))
            .focus(self.focus_shake.clone())
            .on_click(cx, |view, _window, cx| {
                view.shake_fire = true;
                cx.notify();
            });
        // `fire` читаем один раз в этом кадре и тут же гасим: событие было в кадре клика.
        let shake_fire = self.shake_fire;
        self.shake_fire = false;
        let shake_box = Shake::new(
            "field-shake",
            shake_fire,
            6.0,
            div()
                .w(px(220.0))
                .h(px(sizes::CONTROL_H))
                .flex()
                .items_center()
                .px(px(sizes::GAP_X))
                .rounded(px(sizes::RADIUS_CONTROL))
                .border_1()
                .border_color(col(palette.border_strong))
                .bg(col(palette.field))
                .child(text(tr(lang, "Неверный ввод"), &palette)),
        );

        let flash_button = Button::secondary(palette, "flash-change", tr(lang, "Сменить значение"))
            .focus(self.focus_flash.clone())
            .on_click(cx, |view, _window, cx| {
                view.flash_value += 1;
                cx.notify();
            });
        let flash_row = ChangedHighlight::new(
            palette,
            "changed-row",
            self.flash_value,
            div()
                .w(px(220.0))
                .h(px(sizes::CONTROL_H))
                .flex()
                .items_center()
                .px(px(sizes::GAP_X))
                .child(text(tr(lang, "Строка списка"), &palette)),
        );

        let reveal_button_label = if self.reveal_open {
            tr(lang, "Скрыть детали")
        } else {
            tr(lang, "Показать детали")
        };
        let reveal_button = if self.reveal_open {
            Button::secondary(palette, "reveal-toggle", reveal_button_label)
        } else {
            Button::primary(palette, "reveal-toggle", reveal_button_label)
        }
        .focus(self.focus_reveal.clone())
        .on_click(cx, |view, _window, cx| {
            view.reveal_open = !view.reveal_open;
            cx.notify();
        });
        // Высота раскрытия — явная (высота одной строки текста-деталей), как в контракте Reveal.
        let reveal = Reveal::new(
            "details-reveal",
            self.reveal_open,
            sizes::CONTROL_H,
            div().h_full().flex().items_center().child(text(tr(lang, "Детали показа"), &palette)),
        );

        // Появление трёх строк списком (STAGGER по index).
        let mut enter_rows = div().flex().flex_col().gap(px(sizes::GAP_Y));
        for index in 0..3 {
            let label = format!("{} {}", tr(lang, "Строка списка"), index + 1);
            enter_rows = enter_rows.child(Enter::at(
                ElementId::named_usize("enter-row", index),
                index,
                div().h(px(sizes::CONTROL_H)).flex().items_center().child(text(&label, &palette)),
            ));
        }

        // Тема и язык на ходу — обычными кнопками набора в содержимом (шапка — только заголовок).
        let theme_light = if dark {
            Button::secondary(palette, "theme-light", tr(lang, "Светлая"))
        } else {
            Button::primary(palette, "theme-light", tr(lang, "Светлая"))
        }
        .focus(self.focus_light.clone())
        .on_click(cx, |this, _window, cx| this.set_dark(false, cx));
        let theme_dark = if dark {
            Button::primary(palette, "theme-dark", tr(lang, "Тёмная"))
        } else {
            Button::secondary(palette, "theme-dark", tr(lang, "Тёмная"))
        }
        .focus(self.focus_dark.clone())
        .on_click(cx, |this, _window, cx| this.set_dark(true, cx));
        let lang_ru = if lang == Lang::Ru {
            Button::primary(palette, "lang-ru", "RU")
        } else {
            Button::secondary(palette, "lang-ru", "RU")
        }
        .focus(self.focus_ru.clone())
        .on_click(cx, |this, window, cx| this.set_lang(Lang::Ru, window, cx));
        let lang_en = if lang == Lang::En {
            Button::primary(palette, "lang-en", "EN")
        } else {
            Button::secondary(palette, "lang-en", "EN")
        }
        .focus(self.focus_en.clone())
        .on_click(cx, |this, window, cx| this.set_lang(Lang::En, window, cx));

        let cycles_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(section_label(tr(lang, "Движение"), &palette))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(section_label(tr(lang, "Тема"), &palette))
                    .child(theme_light)
                    .child(theme_dark)
                    .child(section_label(tr(lang, "Язык"), &palette))
                    .child(lang_ru)
                    .child(lang_en),
            )
            .child(row(
                tr(lang, "Скелетон"),
                Skeleton::new(palette, "skeleton-1", tr(lang, "Загрузка"), 220.0, 14.0),
                &palette,
            ))
            .child(row(
                tr(lang, "Живая точка"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(LiveDot::new(palette, "live-link", tr(lang, "Связь есть"), Tone::Success))
                    .child(text(tr(lang, "Связь есть"), &palette)),
                &palette,
            ))
            .child(row(tr(lang, "Печатает…"), TypingDots::new(palette, "typing-1", tr(lang, "Печатает…")), &palette))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(reduced_toggle)
                    .child(section_label(tr(lang, "Кадры"), &palette))
                    .child(
                        div()
                            .font(typography::MONO.font())
                            .text_size(typography::MONO.size_px())
                            .text_color(col(palette.weak))
                            .child(format!("{frames}")),
                    ),
            );

        let once_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(section_label(tr(lang, "Результат"), &palette))
            .child(div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(result_mark).child(replay))
            .child(section_label(tr(lang, "Встряска"), &palette))
            .child(div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(shake_box).child(shake_button))
            .child(section_label(tr(lang, "Появление"), &palette))
            .child(enter_rows)
            .child(section_label(tr(lang, "Изменилось"), &palette))
            .child(div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(flash_row).child(flash_button))
            .child(section_label(tr(lang, "Раскрытие"), &palette))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .child(div().flex().flex_row().items_center().child(reveal_button))
                    .child(div().w(px(280.0)).child(reveal)),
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
            .child(cycles_section)
            .child(once_section);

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
                    .child(tr(lang, "Движение").to_owned()),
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
            set_reduced(cx, true);
        }
        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(tr(lang, "Движение").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| MotionView::with(cx, choice, lang, reduced_flag)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
