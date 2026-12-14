//! Пример навигации на готовой основе набора: шапка с кнопками-значками
//! ([`IconButton`] — тема и настройки), сегменты-вкладки, список строк с
//! кнопкой-значком в каждой строке (динамический составной `id` и владеющее
//! имя). Сегменты языка и вкладки — настоящие [`Segmented`]/[`Tabs`] из
//! модуля `choice` (четвёртая вкладка отключена: стрелки её пропускают,
//! повторный выбор текущей события не даёт). Строки списка — настоящие
//! [`ListRow`] из модуля `rows` (длинная подпись с многоточием и полной
//! подсказкой, вторичный текст, выбранная и отключённая строки); стрелки
//! ↑/↓ ходят по списку на уровне контейнера, пропуская отключённую. У
//! `ListRow` нет слота под trailing-значок, поэтому кнопка-значок строки
//! стоит соседом, а не ребёнком строки: её клик структурно не может
//! сработать выбором строки.
//!
//! Счётчики нажатий шапочных значков и значков строк видны на панели —
//! по ним ловятся дубли клика/Enter/Space/Invoke и проверяется, что
//! отключённая кнопка-значок не нажимается.
//!
//! `cargo run --example navigation -- --dark --en`

use anvil_gpui::a11y::{FocusNext, FocusPrev, install_tab_cycle, tab_stop_handle};
use anvil_gpui::buttons::IconButton;
use anvil_gpui::choice::{Segmented, SegmentedOption, TabOption, Tabs};
use anvil_gpui::icons::Icon;
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::rows::ListRow;
use anvil_gpui::{Lang, ThemeChoice, sizes, system_language, tr, typography};
use gpui::prelude::*;
use gpui::{App, Context, ElementId, FocusHandle, KeyDownEvent, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Вкладок в примере (последняя отключена) и строк списка.
const TABS: usize = 4;
const ROWS: usize = 3;
/// Вариантов полного сегмента: подписи длинные, на узком окне он встаёт столбиком.
const FULL_OPTIONS: usize = 3;

/// Окно примера навигации: тема, язык, выбраны вкладка и строка, счётчики.
struct NavigationView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    tab: usize,
    full_selected: usize,
    selected_row: Option<usize>,
    gear_presses: u32,
    row_presses: [u32; ROWS],
    focus_theme: FocusHandle,
    focus_gear: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_tabs: [FocusHandle; TABS],
    focus_full: [FocusHandle; FULL_OPTIONS],
    focus_rows: [FocusHandle; ROWS],
    focus_row_icons: [FocusHandle; ROWS],
}

impl NavigationView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        NavigationView {
            choice,
            appearance: None,
            lang,
            tab: 0,
            full_selected: 0,
            selected_row: None,
            gear_presses: 0,
            row_presses: [0; ROWS],
            focus_theme: tab_stop_handle(cx),
            focus_gear: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_tabs: std::array::from_fn(|_| tab_stop_handle(cx)),
            focus_full: std::array::from_fn(|_| tab_stop_handle(cx)),
            focus_rows: std::array::from_fn(|_| tab_stop_handle(cx)),
            focus_row_icons: std::array::from_fn(|_| tab_stop_handle(cx)),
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

    fn select_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    fn select_full(&mut self, value: usize, cx: &mut Context<Self>) {
        self.full_selected = value;
        cx.notify();
    }

    fn select_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.selected_row = Some(row);
        cx.notify();
    }

    /// Стрелки по списку (уровень контейнера, не строки): следующая или
    /// предыдущая включённая строка по кругу, отключённая пропускается;
    /// фокус и выбор двигаются вместе и не расходятся.
    fn on_list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let forward = match event.keystroke.key.as_str() {
            "down" | "arrowdown" => true,
            "up" | "arrowup" => false,
            _ => return,
        };
        let current = (0..ROWS).find(|index| self.focus_rows[*index].is_focused(window)).or(self.selected_row);
        let Some(next) = step_row(current, forward) else { return };
        self.focus_rows[next].focus(window, cx);
        self.select_row(next, cx);
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

fn tab_name(lang: Lang, index: usize) -> &'static str {
    match index {
        0 => tr(lang, "Обзор"),
        1 => tr(lang, "Задачи"),
        2 => tr(lang, "Ресурсы"),
        _ => tr(lang, "Журнал"),
    }
}

/// Подписи полного сегмента: длинные намеренно — при узком окне подписи не
/// помещаются в долю, и сегменты встают столбиком (как `segmented_full`).
fn full_name(lang: Lang, index: usize) -> &'static str {
    match index {
        0 => tr(lang, "Автоматически определять тему оформления по текущей системе"),
        1 => tr(lang, "Всегда показывать светлое оформление всего интерфейса программы"),
        _ => tr(lang, "Всегда показывать тёмное оформление всего интерфейса программы"),
    }
}

/// Подписи строк — выдуманные данные примера, не строки словаря; первая
/// намеренно длинная: обрежется многоточием, целиком — в подсказке и имени.
fn row_name(index: usize) -> &'static str {
    match index {
        0 => "Проект Альфа — очень длинное название службы, которое не помещается в строку",
        1 => "Проект Бета",
        _ => "Проект Гамма",
    }
}

/// Вторичный текст строк — тоже выдуманные данные примера.
fn row_secondary(index: usize) -> &'static str {
    match index {
        0 => "запущен · 2:14",
        1 => "остановлен",
        _ => "нет доступа",
    }
}

/// Следующая включённая строка от `current` по кругу (последняя строка
/// примера отключена и пропускается); без текущей — первая или последняя
/// включённая по направлению.
fn step_row(current: Option<usize>, forward: bool) -> Option<usize> {
    let enabled = |index: usize| index != ROWS - 1;
    let Some(start) = current else {
        let enabled_rows: Vec<usize> = (0..ROWS).filter(|index| enabled(*index)).collect();
        return if forward { enabled_rows.first().copied() } else { enabled_rows.last().copied() };
    };
    for distance in 1..=ROWS {
        let index = if forward { (start + distance) % ROWS } else { (start + ROWS - distance % ROWS) % ROWS };
        if enabled(index) {
            return Some(index);
        }
    }
    None
}

impl Render for NavigationView {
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
        let presses = self.row_presses;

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
                    .child(tr(lang, "Навигация").to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        IconButton::new(
                            palette,
                            "toggle-theme",
                            if dark { Icon::Sun } else { Icon::Moon },
                            if dark { tr(lang, "Светлая") } else { tr(lang, "Тёмная") },
                        )
                        .focus(self.focus_theme.clone())
                        .on_click(cx, |this, window, cx| {
                            let dark = this.choice.is_dark_in_window(window);
                            this.set_dark(!dark, cx);
                        }),
                    )
                    .child(
                        IconButton::new(palette, "open-settings", Icon::Gear, tr(lang, "Настройки"))
                            .focus(self.focus_gear.clone())
                            .on_click(cx, |this, _window, cx| {
                                this.gear_presses += 1;
                                cx.notify();
                            }),
                    )
                    .child(
                        Segmented::new(
                            palette,
                            "lang",
                            tr(lang, "Язык"),
                            vec![SegmentedOption::new(Lang::Ru, "RU"), SegmentedOption::new(Lang::En, "EN")],
                            self.lang,
                        )
                        .focus_handles(vec![self.focus_ru.clone(), self.focus_en.clone()])
                        .on_change(cx, |this, lang, _window, cx| this.set_lang(lang, cx)),
                    ),
            );

        // Вкладки из choice: четвёртая отключена — стрелки/Home/End её
        // пропускают, повторный выбор текущей вкладки события не даёт.
        let tabs = Tabs::new(
            palette,
            "nav-tabs",
            tr(lang, "Навигация"),
            vec![
                TabOption::new(tab_name(lang, 0)),
                TabOption::new(tab_name(lang, 1)),
                TabOption::new(tab_name(lang, 2)),
                TabOption::new(tab_name(lang, 3)).disabled(true),
            ],
            self.tab,
        )
        .focus_handles(self.focus_tabs.to_vec())
        .on_select(cx, |this, index, _window, cx| this.select_tab(index, cx));

        // Полный сегмент: ширина контейнера — реальная ширина основной области
        // (окно минус поля), передаётся явно: у RenderOnce своей доступной
        // ширины родителя нет. На узком окне подписи не помещаются в доли —
        // сегменты встают столбиком.
        let available = (f32::from(window.viewport_size().width) - sizes::CONTENT_PAD_X * 2.0).max(0.0);
        let full_segmented = Segmented::new(
            palette,
            "full-theme",
            tr(lang, "Во всю ширину"),
            vec![
                SegmentedOption::new(0usize, full_name(lang, 0)),
                SegmentedOption::new(1usize, full_name(lang, 1)),
                SegmentedOption::new(2usize, full_name(lang, 2)),
            ],
            self.full_selected,
        )
        .full(true)
        .available_width(available)
        .focus_handles(self.focus_full.to_vec())
        .on_change(cx, |this, value, _window, cx| this.select_full(value, cx));

        // Строки списка — настоящие ListRow::at: имя для диктора и подсказка
        // несут полный текст, подпись с счётчиком обрезается многоточием.
        // Кнопка-значок — сосед строки снаружи (слота trailing у ListRow нет):
        // её клик не всплывает в выбор строки по построению, а не по флагу.
        // Стрелки ↑/↓ — обработчик контейнера выше (on_list_key).
        let mut rows = div().flex().flex_col().gap(px(sizes::GAP_Y)).on_key_down(cx.listener(Self::on_list_key));
        for index in 0..ROWS {
            let label = row_name(index);
            let secondary = row_secondary(index);
            let full = format!("{label}, {secondary}");
            let row = ListRow::at(palette, ElementId::named_usize("nav-row", index), full.clone())
                .label(format!("{label} · {}", presses[index]))
                .secondary(secondary)
                .selected(self.selected_row == Some(index))
                .disabled(index == ROWS - 1)
                .focus(self.focus_rows[index].clone())
                .tooltip(full)
                .on_click(cx, move |this, _window, cx| this.select_row(index, cx));
            let icon = IconButton::at(
                palette,
                ElementId::named_usize("nav-row-open", index),
                Icon::Pencil,
                format!("Открыть {label}"),
            )
            .focus(self.focus_row_icons[index].clone())
            .disabled(index == ROWS - 1)
            .on_click(cx, move |this, _window, cx| {
                this.row_presses[index] += 1;
                cx.notify();
            });
            rows = rows.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .w_full()
                    .child(div().flex_1().min_w(px(0.0)).child(row))
                    .child(icon),
            );
        }

        let panel_lines = format!(
            "{}: {} · {}: {} · {}: {} · {}",
            tr(lang, "Вкладка"),
            tab_name(lang, self.tab),
            tr(lang, "Настройки"),
            self.gear_presses,
            match self.selected_row {
                Some(index) => row_name(index),
                None => "—",
            },
            presses.iter().sum::<u32>(),
            full_name(lang, self.full_selected),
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
            .child(tabs)
            .child(
                div()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(lang, "Во всю ширину").to_owned()),
            )
            .child(full_segmented)
            .child(rows)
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
                            .child(panel_lines),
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
                    .child(format!(
                        "{}: {total}",
                        tr(lang, "Всего нажатий"),
                        total = self.gear_presses + presses.iter().sum::<u32>()
                    )),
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
            cx.set_reduce_motion(true);
        }

        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), gpui::px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("anvil-gpui — навигация".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| NavigationView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
