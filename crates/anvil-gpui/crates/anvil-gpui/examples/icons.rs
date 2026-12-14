//! Визуальная проверка значков набора: все 58 значков `Icon::ALL` на одной
//! странице, каждый — в размерах набора 16 / 17 / 18 / 22 px, плюс полоса
//! `speaker(level)`. Тема (светлая/тёмная) и язык (RU/EN) переключаются
//! сегментами в шапке на ходу; все подписи и доступные имена — через
//! `Lang`/`tr`, кроме технических идентификаторов значков (`Icon::name()`),
//! которые остаются именами API на обоих языках. Цвета — только токены
//! палитры. У каждой ячейки есть доступное имя: роль `Image` и `aria_label`
//! с именем значка; сама ячейка не интерактивна и в цикл Tab не попадает
//! (остановки Tab — только у сегментов темы и языка).
//!
//! Запуск (из `crates/anvil-gpui`, после интеграции модуля):
//!
//! ```text
//! cargo run -p anvil-gpui --example icons                          :: тёмная, RU
//! cargo run -p anvil-gpui --example icons -- --light --en          :: светлая, EN
//! cargo run -p anvil-gpui --example icons -- --dark  --en --min-size :: ровно 1040×640
//! ```
//!
//! `--min-size` открывает окно ровно минимального размера 1040×640 — для
//! проверки снимком, что все 58 значков помещаются без прокрутки.
//!
//! Интегратору: новые пары словаря `lang.rs` (без них EN покажет русский
//! ключ — `tr` так устроен): «Значки набора — 58», «anvil-gpui — значки»,
//! «Динамик (speaker), уровень:», «speaker, уровень», «speaker, без звука»,
//! «без звука», «Все 58 значков видны при минимальном окне 1040×640: тема и
//! язык переключаются на ходу» — и те же ключи в `REQUIRED` теста словаря.
//!
//! Раскладка рассчитана на минимальное окно 1040×640 ([`sizes`]): сетка
//! 5 колонок × 12 рядов в области 1040 − 2×28 по ширине и 640 − 56 (шапка) −
//! 38 (строка состояния) − 2×22 (поля) по высоте; тест `fits_min_window`
//! внизу пересчитывает это из тех же констант, что стоят в коде.
//!
//! Интегратору: пример работает после `pub mod icons;` в `lib.rs`
//! (`pub use icons::Icon;` тоже подойдёт — здесь импорт через `icons::`) и
//! dev-зависимости `gpui_platform.workspace = true` в `Cargo.toml` крейта:
//! без неё `gpui_platform::application()` не собирается, а зависимости
//! примеров у крейта сейчас нет. Внешних ресурсов нет: значки рисуются
//! кодом, шрифты — системные.

use anvil_gpui::a11y::{FocusNext, FocusPrev, Semantics, button_semantics, install_tab_cycle, tab_stop_handle};
use anvil_gpui::icons::{Icon, speaker};
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::{Lang, ThemeChoice, sizes, system_language, tr, typography};
use gpui::prelude::*;
use gpui::{App, Canvas, Context, Div, FocusHandle, Role, Stateful, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

/// Колонок сетки: ширина ячейки при минимальном окне — (1040 − 2·28 − 4·6) / 5 = 192.
const COLS: usize = 5;
/// Высота ячейки и полосы speaker: стандартная высота контрола.
const CELL_H: f32 = sizes::CONTROL_H;
/// Зазор между рядами сетки.
const ROW_GAP: f32 = 4.0;
/// Зазор между ячейками в ряду.
const CELL_GAP: f32 = 6.0;
/// Боковые поля ячейки.
const CELL_PAD_X: f32 = 6.0;
/// Зазор между именем и группой значков внутри ячейки.
const NAME_GAP: f32 = 6.0;
/// Зазор между значками 16/17/18/22 внутри ячейки.
const ICON_GAP: f32 = 4.0;

/// Размеры значков по набору — столбцы внутри каждой ячейки.
const ICON_SIZES: [f32; 4] = [sizes::ICON_IN_CONTROL, sizes::ICON_BUTTON, sizes::ICON_IN_BANNER, sizes::ICON_IN_EMPTY];

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

struct IconsView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
}

impl IconsView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        IconsView {
            choice,
            appearance: None,
            lang,
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = self.choice.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(tr(lang, "anvil-gpui — значки"));
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Сегмент переключателя темы (как в `window-example`): высота 30, семантику
/// ставит набор — своим `button_semantics`.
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

/// Ячейка одного значка: доступное имя — имя значка, внутри — имя текстом и
/// четыре значка размеров набора. Ячейка не интерактивна: роль `Image` без
/// фокуса и без остановки Tab; сами канвасы значков декоративны.
fn icon_cell(icon: Icon, palette: &Palette) -> Stateful<Div> {
    // Цвета по размеру: 16/17 — текст строки, 18 — приглушённый, 22 — акцентный.
    let mut sizes_row = div().flex().flex_row().items_center().gap(px(ICON_GAP));
    for size in ICON_SIZES {
        let color = if size == sizes::ICON_IN_EMPTY {
            palette.accent_text
        } else if size == sizes::ICON_IN_BANNER {
            palette.weak
        } else {
            palette.text
        };
        sizes_row = sizes_row.child(icon.element(px(size), color));
    }
    div()
        .id(icon.name())
        .role(Role::Image)
        .aria_label(icon.name().to_owned())
        .flex_1()
        .h(px(CELL_H))
        .px(px(CELL_PAD_X))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(NAME_GAP))
        .rounded_md()
        .bg(col(palette.card))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font(typography::BODY.font())
                .text_size(typography::SMALL.size_px())
                .text_color(col(palette.weak))
                .child(icon.name().to_owned()),
        )
        .child(sizes_row)
}

/// Ячейка полосы `speaker(level)`: доступное имя и подпись — что за уровень
/// (локализованы вызывающим через `tr`).
fn speaker_cell(
    id: &'static str,
    aria_label: String,
    label: String,
    element: Canvas<()>,
    palette: &Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Image)
        .aria_label(aria_label)
        .flex_1()
        .h(px(CELL_H))
        .px(px(CELL_PAD_X))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(NAME_GAP))
        .rounded_md()
        .bg(col(palette.card))
        .child(element)
        .child(
            div()
                .font(typography::BODY.font())
                .text_size(typography::SMALL.size_px())
                .text_color(col(palette.weak))
                .child(label),
        )
}

impl Render for IconsView {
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
        let lang = self.lang;
        let palette = Palette::new(dark, Accent::default());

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
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        div()
                            .font(typography::SCREEN_TITLE.font())
                            .text_size(typography::SCREEN_TITLE.size_px())
                            .text_color(col(palette.text))
                            .child(tr(lang, "Значки набора — 58").to_owned()),
                    )
                    .child(
                        div()
                            .font(typography::BODY.font())
                            .text_size(typography::NOTE.size_px())
                            .text_color(col(palette.weak))
                            .child(format!(
                                "{} · {} · {} · {} px",
                                sizes::ICON_IN_CONTROL,
                                sizes::ICON_BUTTON,
                                sizes::ICON_IN_BANNER,
                                sizes::ICON_IN_EMPTY
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        div()
                            .font(typography::BODY.font())
                            .text_size(typography::BODY.size_px())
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
                            .font(typography::BODY.font())
                            .text_size(typography::BODY.size_px())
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

        let speaker_strip = div()
            .h(px(CELL_H))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CELL_GAP))
            .child(
                div()
                    .font(typography::BODY.font())
                    .text_size(typography::SMALL.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(lang, "Динамик (speaker), уровень:").to_owned()),
            )
            .child(speaker_cell(
                "speaker-level-0",
                format!("{} 0", tr(lang, "speaker, уровень")),
                "0".to_owned(),
                speaker(px(sizes::ICON_BUTTON), palette.accent_text, 0.0, false),
                &palette,
            ))
            .child(speaker_cell(
                "speaker-level-half",
                format!("{} 0.5", tr(lang, "speaker, уровень")),
                "0.5".to_owned(),
                speaker(px(sizes::ICON_BUTTON), palette.accent_text, 0.5, false),
                &palette,
            ))
            .child(speaker_cell(
                "speaker-level-full",
                format!("{} 1", tr(lang, "speaker, уровень")),
                "1".to_owned(),
                speaker(px(sizes::ICON_BUTTON), palette.accent_text, 1.0, false),
                &palette,
            ))
            .child(speaker_cell(
                "speaker-muted",
                tr(lang, "speaker, без звука").to_owned(),
                tr(lang, "без звука").to_owned(),
                speaker(px(sizes::ICON_BUTTON), palette.accent_text, 1.0, true),
                &palette,
            ));

        let mut grid = div().flex().flex_col().gap(px(ROW_GAP));
        for row in Icon::ALL.chunks(COLS) {
            let mut cells = div().h(px(CELL_H)).flex().flex_row().items_center().gap(px(CELL_GAP));
            for &icon in row {
                cells = cells.child(icon_cell(icon, &palette));
            }
            for _ in row.len()..COLS {
                cells = cells.child(div().flex_1().h(px(CELL_H)));
            }
            grid = grid.child(cells);
        }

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
            .child(speaker_strip)
            .child(grid);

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
                    .font(typography::BODY.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(
                        tr(
                            lang,
                            "Все 58 значков видны при минимальном окне 1040×640: тема и язык переключаются на ходу",
                        )
                        .to_owned(),
                    ),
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
    // Стартовые тема и язык — для снимков обеих тем × RU/EN: --light/--dark,
    // --ru/--en (по умолчанию тёмная и системный язык). --min-size открывает окно ровно
    // 1040×640 — проверка, что все 58 значков помещаются без прокрутки.
    let mut choice = ThemeChoice::System;
    let mut lang = system_language();
    let mut min_size = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => choice = ThemeChoice::Light,
            "--dark" => choice = ThemeChoice::Dark,
            "--system" => choice = ThemeChoice::System,
            "--ru" => lang = Lang::Ru,
            "--en" => lang = Lang::En,
            "--min-size" => min_size = true,
            other => eprintln!("unknown argument: {other}"),
        }
    }
    let (window_w, window_h) =
        if min_size { (sizes::WINDOW_MIN_W, sizes::WINDOW_MIN_H) } else { (sizes::WINDOW_W, sizes::WINDOW_H) };
    application().run(move |cx: &mut App| {
        install_tab_cycle(cx);
        apply_system_motion(cx);

        let bounds = gpui::Bounds::centered(None, gpui::size(px(window_w), px(window_h)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(tr(lang, "anvil-gpui — значки").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| IconsView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> usize {
        Icon::ALL.len().div_ceil(COLS)
    }

    /// Страница помещается в минимальное окно 1040×640: высота — шапка +
    /// полоса speaker + зазор + сетка + поля + строка состояния; ширина —
    /// ячейка держит имя (самое длинное — 13 символов) и четыре значка.
    #[test]
    fn fits_min_window() {
        assert_eq!(Icon::ALL.len(), 58);
        assert!(rows() * COLS >= Icon::ALL.len() && (rows() - 1) * COLS < Icon::ALL.len());

        let grid_h = rows() as f32 * CELL_H + (rows() - 1) as f32 * ROW_GAP;
        let total_h =
            sizes::TOP_BAR_H + sizes::STATUS_BAR_H + 2.0 * sizes::CONTENT_PAD_Y + CELL_H + sizes::GAP_Y + grid_h;
        assert!(
            total_h <= sizes::WINDOW_MIN_H,
            "высота страницы {total_h} больше минимального окна {}",
            sizes::WINDOW_MIN_H
        );

        let usable_w = sizes::WINDOW_MIN_W - 2.0 * sizes::CONTENT_PAD_X;
        let cell_w = (usable_w - (COLS - 1) as f32 * CELL_GAP) / COLS as f32;
        let icons_sum: f32 = ICON_SIZES.iter().sum();
        let icons_total_w = icons_sum + (ICON_SIZES.len() - 1) as f32 * ICON_GAP;
        // Самое длинное имя — «speaker_muted» (13 букв); шрифт SMALL — 12 px
        // Segoe UI, буква в среднем не шире 6.5 px (замер — снимком при интеграции).
        let longest_name_w = 13.0 * 6.5;
        let needed_w = 2.0 * CELL_PAD_X + NAME_GAP + icons_total_w + longest_name_w;
        assert!(
            needed_w <= cell_w,
            "ячейка {cell_w} px уже нужных {needed_w} px (имя {longest_name_w} + значки {icons_total_w})"
        );
    }
}
