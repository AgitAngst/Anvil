//! Пример текстового ввода на готовой основе набора: обычное поле
//! ([`TextInput`]), поле поиска с живой фильтрацией вымышленного списка,
//! кнопкой очистки и подсказкой `Ctrl+K`, и отключённое поле с готовым
//! значением. Смена темы и языка на ходу обновляет поля через
//! `set_palette`/`set_localization` — текст и выделение при этом не
//! теряются. Счётчики изменений и отправок (Enter) на панели и в строке
//! состояния ловят двойные события и события отключённого поля; счётчик
//! кадров показывает покой без фокуса и при `--reduced`.
//!
//! `cargo run --example input -- --dark --ru`

use std::cell::RefCell;
use std::rc::Rc;

use anvil_gpui::a11y::{FocusNext, FocusPrev, install_tab_cycle, tab_stop_handle};
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::input::TextInput;
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::{Lang, ThemeChoice, sizes, system_language, tr, typography};
use gpui::prelude::*;
use gpui::{
    App, Context, ElementId, Entity, FocusHandle, KeyDownEvent, WeakEntity, Window, WindowBounds, WindowOptions, div,
    px,
};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Выдуманные проекты для живой фильтрации поиска — не словарь набора.
const PROJECTS: &[&str] = &[
    "Проект Альфа",
    "Проект Бета",
    "Gamma Service",
    "Проект Дельта",
    "Echo Bot",
    "Проект Омега",
    "Zeta Tool",
    "Проект Сигма",
];

/// Общие счётчики и слот слабой ссылки на вид (см. `notify_parent`).
type Counters = Rc<RefCell<CountState>>;
type WeakSlot = Rc<RefCell<Option<WeakEntity<InputView>>>>;

/// Счётчики полей и текущий запрос поиска: живут вне видов, потому что
/// обработчики полей зовут вид программы через слабую ссылку, которая
/// появляется только после создания сущности окна.
#[derive(Default)]
struct CountState {
    plain_changes: u32,
    search_changes: u32,
    disabled_changes: u32,
    plain_submits: u32,
    search_submits: u32,
    query: String,
}

/// Окно примера ввода: тема, язык, три поля, фильтр и счётчики.
struct InputView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    plain: Entity<TextInput>,
    search: Entity<TextInput>,
    disabled_field: Entity<TextInput>,
    counters: Counters,
    frames: u64,
    focus_theme_light: FocusHandle,
    focus_theme_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_search: FocusHandle,
}

impl InputView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang, weak_slot: WeakSlot, counters: Counters) -> Self {
        let palette = Palette::new(choice.is_dark_in(cx), Accent::default());
        // Ручки фокуса полей общие с видом: та же ручка у поля (остановка Tab
        // и track_focus) и у Ctrl+K в виде — иначе фокус ушёл бы в никуда.
        let focus_plain = tab_stop_handle(cx);
        let focus_search = tab_stop_handle(cx);
        let focus_disabled = tab_stop_handle(cx);
        let plain = {
            let (c1, w1) = counters_for(&counters, &weak_slot);
            let (c2, w2) = counters_for(&counters, &weak_slot);
            let focus = focus_plain.clone();
            cx.new(|_cx| {
                TextInput::new(palette, tr(lang, "Название проекта"), focus)
                    .element_id(ElementId::from("input-plain"))
                    .placeholder(tr(lang, "Введите название"))
                    .on_change(move |_value, _window, cx| {
                        c1.borrow_mut().plain_changes += 1;
                        notify_parent(&w1, cx);
                    })
                    .on_submit(move |_value, _window, cx| {
                        c2.borrow_mut().plain_submits += 1;
                        notify_parent(&w2, cx);
                    })
            })
        };
        let search = {
            let (c1, w1) = counters_for(&counters, &weak_slot);
            let (c2, w2) = counters_for(&counters, &weak_slot);
            let focus = focus_search.clone();
            cx.new(|_cx| {
                TextInput::search(
                    palette,
                    tr(lang, "Поиск проектов"),
                    tr(lang, "Найти проект…"),
                    tr(lang, "Очистить поиск"),
                    focus,
                )
                .element_id(ElementId::from("input-search"))
                .shortcut(&["Ctrl", "K"])
                .on_change(move |value, _window, cx| {
                    let mut state = c1.borrow_mut();
                    state.search_changes += 1;
                    state.query = value.to_owned();
                    drop(state);
                    notify_parent(&w1, cx);
                })
                .on_submit(move |_value, _window, cx| {
                    c2.borrow_mut().search_submits += 1;
                    notify_parent(&w2, cx);
                })
            })
        };
        let disabled_field = {
            let (c1, w1) = counters_for(&counters, &weak_slot);
            let focus = focus_disabled.clone();
            cx.new(|_cx| {
                TextInput::new(palette, tr(lang, "Поле недоступно"), focus)
                    .element_id(ElementId::from("input-disabled"))
                    .value("Проект Гамма")
                    .disabled(true)
                    .on_change(move |_value, _window, cx| {
                        c1.borrow_mut().disabled_changes += 1;
                        notify_parent(&w1, cx);
                    })
            })
        };
        InputView {
            choice,
            appearance: None,
            lang,
            plain,
            search,
            disabled_field,
            counters,
            frames: 0,
            focus_theme_light: tab_stop_handle(cx),
            focus_theme_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_search,
        }
    }

    fn set_theme(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.choice = choice;
        let palette = Palette::new(choice.is_dark_in(cx), Accent::default());
        for field in [&self.plain, &self.search, &self.disabled_field] {
            field.update(cx, |field, cx| field.set_palette(palette, cx));
        }
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        self.lang = lang;
        self.plain.update(cx, |field, cx| {
            field.set_localization(tr(lang, "Название проекта"), tr(lang, "Введите название"), cx);
        });
        self.search.update(cx, |field, cx| {
            field.set_localization(tr(lang, "Поиск проектов"), tr(lang, "Найти проект…"), cx);
            field.set_clear_name(tr(lang, "Очистить поиск"), cx);
        });
        self.disabled_field.update(cx, |field, cx| {
            field.set_localization(tr(lang, "Поле недоступно"), "", cx);
        });
        cx.notify();
    }

    /// Ctrl/Cmd+K — фокус в поиск (подсказка чипов в поле та же).
    fn on_root_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = &event.keystroke.modifiers;
        if event.keystroke.key == "k" && (mods.control || mods.platform) {
            self.focus_search.focus(window, cx);
        }
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Пара клонов общих счётчиков и слота вида — по одной паре на замыкание.
fn counters_for(counters: &Counters, weak_slot: &WeakSlot) -> (Counters, WeakSlot) {
    (Rc::clone(counters), Rc::clone(weak_slot))
}

/// Разбудить вид программы после события поля: обработчики полей живут
/// в сущностях полей, а не в виде, — ссылка на вид приходит через слот.
fn notify_parent(slot: &WeakSlot, cx: &mut App) {
    if let Some(weak) = slot.borrow().as_ref() {
        let _ = weak.update(cx, |_this, cx| cx.notify());
    }
}

/// Проекты, подходящие под запрос: подстрока без регистра, кириллица — тоже.
fn filtered(query: &str) -> Vec<&'static str> {
    let needle = query.to_lowercase();
    PROJECTS.iter().copied().filter(|project| needle.is_empty() || project.to_lowercase().contains(&needle)).collect()
}

fn field_label(palette: Palette, text: &str) -> impl IntoElement {
    div()
        .font(typography::NOTE.font())
        .text_size(typography::NOTE.size_px())
        .text_color(col(palette.weak))
        .child(text.to_owned())
}

impl Render for InputView {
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
        let state = self.counters.borrow();
        let (plain_changes, search_changes, disabled_changes, plain_submits, search_submits, query) = (
            state.plain_changes,
            state.search_changes,
            state.disabled_changes,
            state.plain_submits,
            state.search_submits,
            state.query.clone(),
        );
        drop(state);
        let plain_value = self.plain.read(cx).text_value().to_owned();
        let matches = filtered(&query);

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
                    .child(tr(lang, "Ввод").to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        Segmented::new(
                            palette,
                            "input-theme",
                            tr(lang, "Тема"),
                            vec![
                                SegmentedOption::new(ThemeChoice::Light, tr(lang, "Светлая")),
                                SegmentedOption::new(ThemeChoice::Dark, tr(lang, "Тёмная")),
                            ],
                            self.choice,
                        )
                        .focus_handles(vec![self.focus_theme_light.clone(), self.focus_theme_dark.clone()])
                        .on_change(cx, |this, choice, _window, cx| this.set_theme(choice, cx)),
                    )
                    .child(
                        Segmented::new(
                            palette,
                            "input-lang",
                            tr(lang, "Язык"),
                            vec![SegmentedOption::new(Lang::Ru, "RU"), SegmentedOption::new(Lang::En, "EN")],
                            self.lang,
                        )
                        .focus_handles(vec![self.focus_ru.clone(), self.focus_en.clone()])
                        .on_change(cx, |this, lang, _window, cx| this.set_lang(lang, cx)),
                    ),
            );

        let mut results = div().flex().flex_col().gap(px(sizes::GAP_Y));
        if matches.is_empty() {
            results = results.child(
                div()
                    .font(typography::BODY.font())
                    .text_size(typography::BODY.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(lang, "Ничего не найдено").to_owned()),
            );
        } else {
            for project in &matches {
                results = results.child(
                    div()
                        .font(typography::BODY.font())
                        .text_size(typography::BODY.size_px())
                        .text_color(col(palette.text))
                        .child((*project).to_owned()),
                );
            }
        }

        let counters_line = format!(
            "{}: {} · {}: {} · {}: {} · {}: {}/{}/{}",
            tr(lang, "Название проекта"),
            plain_changes,
            tr(lang, "Поиск проектов"),
            search_changes,
            tr(lang, "Поле недоступно"),
            disabled_changes,
            tr(lang, "Отправок"),
            plain_submits,
            search_submits,
            plain_submits + search_submits,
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
            .child(field_label(palette, tr(lang, "Название проекта")))
            .child(div().w(px(420.0)).child(self.plain.clone()))
            .child(
                div()
                    .font(typography::MONO.font())
                    .text_size(typography::MONO.size_px())
                    .text_color(col(palette.weak))
                    .child(if plain_value.is_empty() { "—".to_owned() } else { plain_value }),
            )
            .child(field_label(palette, tr(lang, "Поиск проектов")))
            .child(div().w(px(420.0)).child(self.search.clone()))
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
                            .font(typography::NOTE.font())
                            .text_size(typography::NOTE.size_px())
                            .text_color(col(palette.weak))
                            .child(format!("{}: {}", tr(lang, "Подходит проектов"), matches.len())),
                    )
                    .child(results),
            )
            .child(field_label(palette, tr(lang, "Поле недоступно")))
            .child(div().w(px(420.0)).child(self.disabled_field.clone()))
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
                            .child(counters_line),
                    ),
            )
            .child(field_label(
                palette,
                tr(lang, "Ctrl+K — фокус в поиск; Enter — отправить; Esc в поиске — очистить"),
            ));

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
                    .child(format!("{}: {frames}", tr(lang, "Кадры"))),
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
            .on_key_down(cx.listener(Self::on_root_key))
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
            cx.set_reduce_motion(true);
        }

        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), gpui::px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("anvil-gpui — ввод".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window: &mut Window, cx: &mut App| {
                let weak_slot: WeakSlot = Rc::new(RefCell::new(None));
                let counters = Rc::new(RefCell::new(CountState::default()));
                let entity =
                    cx.new(|cx| InputView::with(cx, choice, lang, Rc::clone(&weak_slot), Rc::clone(&counters)));
                *weak_slot.borrow_mut() = Some(entity.downgrade());
                entity
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
