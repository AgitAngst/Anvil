//! Страница «Ползунки и контейнеры» набора `anvil-gpui`: ползунок от начала
//! (квадратичная шкала, полоска уровня, значение справа), ползунок от
//! середины (баланс словами), приглушённый и недоступный; карточка,
//! разделитель, баннер с действиями и пустое состояние. Тема и язык
//! переключаются на ходу; старт — системный язык и флаги
//! `--ru`/`--en`, `--light`/`--dark`/`--system` (старше системных значений).
//!
//! Ползунки двигаются мышью (щелчок и перетаскивание), стрелками,
//! PageUp/PageDown, Home/End и колесом над ними; значения хранят вид и
//! каждый кадр перекладываются в компонент.

use anvil_gpui::a11y::{FocusNext, FocusPrev, Semantics, button_semantics, install_tab_cycle, tab_stop_handle};
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::{
    Banner, Button, Card, CardTitle, Divider, EmptyState, Icon, Lang, Note, Slider, SliderState, ThemeChoice, Tone,
    sizes, system_language, tr, typography,
};
use gpui::prelude::*;
use gpui::{App, Context, Div, FocusHandle, Stateful, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

struct SliderView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    volume: f32,
    balance: f32,
    dimmed_volume: f32,
    disabled_volume: f32,
    banner_presses: u64,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_update: FocusHandle,
    focus_later: FocusHandle,
    focus_volume: FocusHandle,
    focus_balance: FocusHandle,
    focus_dimmed: FocusHandle,
    state_volume: SliderState,
    state_balance: SliderState,
    state_dimmed: SliderState,
    frames: u64,
}

impl SliderView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        SliderView {
            choice,
            appearance: None,
            lang,
            volume: 0.45,
            balance: 0.0,
            dimmed_volume: 0.7,
            disabled_volume: 0.3,
            banner_presses: 0,
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_update: tab_stop_handle(cx),
            focus_later: tab_stop_handle(cx),
            focus_volume: tab_stop_handle(cx),
            focus_balance: tab_stop_handle(cx),
            focus_dimmed: tab_stop_handle(cx),
            state_volume: SliderState::new(),
            state_balance: SliderState::new(),
            state_dimmed: SliderState::new(),
            frames: 0,
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(tr(lang, "Ползунки и контейнеры"));
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Сегмент переключателя темы/языка (как в примере индикаторов).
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

/// Подпись значения баланса словами: «Центр», «Л 20», «П 20» в RU и
/// «Center», «L 20», «R 20» в EN.
fn balance_words(lang: Lang, balance: f32) -> String {
    let pct = (balance * 100.0).round() as i32;
    if pct == 0 {
        tr(lang, "Центр").to_owned()
    } else if pct < 0 {
        format!("{} {}", if lang == Lang::Ru { "Л" } else { "L" }, pct.unsigned_abs())
    } else {
        format!("{} {}", if lang == Lang::Ru { "П" } else { "R" }, pct)
    }
}

impl Render for SliderView {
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

        let header_label = |text: &str| {
            div()
                .font(typography::NOTE.font())
                .text_size(typography::NOTE.size_px())
                .text_color(col(palette.weak))
                .child(text.to_owned())
        };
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
                    .child(tr(lang, "Ползунки и контейнеры").to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(header_label(tr(lang, "Тема")))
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
                    .child(header_label(tr(lang, "Язык")))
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

        let banner_actions = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(
                Button::primary(palette, "banner-update", tr(lang, "Обновить"))
                    .focus(self.focus_update.clone())
                    .on_click(cx, |this, _window, cx| {
                        this.banner_presses += 1;
                        cx.notify();
                    }),
            )
            .child(Button::ghost(palette, "banner-later", tr(lang, "Позже")).focus(self.focus_later.clone()).on_click(
                cx,
                |this, _window, cx| {
                    this.banner_presses += 1;
                    cx.notify();
                },
            ));
        let banner = Banner::new(
            palette,
            "update-banner",
            tr(lang, "Доступно обновление"),
            Tone::Accent,
            tr(lang, "Доступно обновление"),
        )
        .text(tr(lang, "Вышла новая версия"))
        .actions(banner_actions);

        let volume_text = format!("{:.0}%", self.volume * 100.0);
        let sliders_card = Card::new(palette, "sliders-card", tr(lang, "Ползунки"))
            .child(CardTitle::new(palette, "sliders-card-title", tr(lang, "Ползунки"), Icon::Speaker))
            .child(div().h(px(sizes::GAP_Y)))
            .child(
                Slider::new(palette, "volume", tr(lang, "Громкость"), self.volume, 0.0..=1.0)
                    .quadratic(true)
                    .level(self.volume * 0.8)
                    .text(volume_text)
                    .width(320.0)
                    .focus(self.focus_volume.clone())
                    .state(self.state_volume.clone())
                    .on_change(cx, |this, value, _window, cx| {
                        this.volume = value;
                        cx.notify();
                    }),
            )
            .child(div().h(px(sizes::GAP_Y)))
            .child(
                Slider::new(palette, "balance", tr(lang, "Баланс"), self.balance, -1.0..=1.0)
                    .center()
                    .text(balance_words(lang, self.balance))
                    .width(320.0)
                    .focus(self.focus_balance.clone())
                    .state(self.state_balance.clone())
                    .on_change(cx, |this, value, _window, cx| {
                        this.balance = value;
                        cx.notify();
                    }),
            )
            .child(div().h(px(sizes::GAP_Y)))
            .child(
                Slider::new(palette, "dimmed", tr(lang, "Приглушённый ползунок"), self.dimmed_volume, 0.0..=1.0)
                    .dimmed(true)
                    .text(format!("{:.0}%", self.dimmed_volume * 100.0))
                    .width(320.0)
                    .focus(self.focus_dimmed.clone())
                    .state(self.state_dimmed.clone())
                    .on_change(cx, |this, value, _window, cx| {
                        this.dimmed_volume = value;
                        cx.notify();
                    }),
            )
            .child(div().h(px(sizes::GAP_Y)))
            .child(
                Slider::new(palette, "disabled", tr(lang, "Недоступный ползунок"), self.disabled_volume, 0.0..=1.0)
                    .disabled(true)
                    .text(format!("{:.0}%", self.disabled_volume * 100.0))
                    .width(320.0),
            )
            .child(div().h(px(sizes::GAP_Y)))
            .child(Note::new(
                palette,
                "slider-hint",
                tr(lang, "Стрелки, PageUp/PageDown, Home/End и колесо двигают ползунок в фокусе"),
            ));

        let containers_card = Card::new(palette, "containers-card", tr(lang, "Контейнеры"))
            .child(CardTitle::new(palette, "containers-card-title", tr(lang, "Контейнеры"), Icon::Layers))
            .child(div().h(px(sizes::GAP_Y)))
            .child(Divider::new(palette))
            .child(div().h(px(sizes::GAP_Y)))
            .child(
                Note::new(palette, "containers-note", tr(lang, "Карточка"))
                    .label(tr(lang, "Карточка целиком: поля 16, заголовок со значком, пояснение под ним.")),
            )
            .child(
                EmptyState::new(
                    palette,
                    "empty-notes",
                    tr(lang, "Заметок пока нет"),
                    Icon::File,
                    tr(lang, "Заметок пока нет"),
                )
                .text(tr(lang, "Здесь появятся новые заметки")),
            );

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
            .child(banner)
            .child(sliders_card)
            .child(containers_card);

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
                    .child(format!("{} {:.0}%", tr(lang, "Громкость"), self.volume * 100.0)),
            )
            .child(
                div()
                    .font(typography::MONO.font())
                    .text_size(typography::MONO.size_px())
                    .text_color(col(palette.weak))
                    .child(format!("{} · {frames}", self.banner_presses)),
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
                    title: Some(tr(lang, "Ползунки и контейнеры").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| SliderView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
