//! Живой пример расширенной строки списка (`rows_ext`): ведущий растровый
//! значок в фиксированном слоте (RGBA-картинка собрана здесь же, целиком
//! выдуманная), вторая строка статуса с тонами и монохвостом, правый рельс
//! «цифра · маска приватности · шеврон», варианты поверхности — карточка и
//! групповая строка с inset, плюс одна обычная строка прежнего вида рядом
//! (совместимость: без вызовов расширения `ListRow` рисуется как раньше).
//!
//! Счётчики на панели ловят главное: клик по маске растит только счётчик
//! маски, по шеврону — только раскрытие, вторичный (правый) клик по значку —
//! только счётчик значка; выбор строки при этом не меняется, фокус со
//! строки не уходит (зоны без своей остановки Tab). Имена строк для диктора
//! включают цифру и состояния — они собраны `row_accessible_name`, их видно
//! в дереве доступности при дампе `ANVIL_GPUI_A11Y_DUMP`.
//!
//! `cargo run --example rows2 -- --dark --en`

use anvil_gpui::a11y::{FocusNext, FocusPrev, install_tab_cycle, tab_stop_handle};
use anvil_gpui::buttons::IconButton;
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::icons::Icon;
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::rows::ListRow;
use anvil_gpui::rows_ext::{
    MaskKind, MaskSpec, RasterIcon, RowDensity, RowVariant, row_accessible_name, surface_border,
};
use anvil_gpui::{Lang, ThemeChoice, Tone, sizes, system_language, typography};
use gpui::prelude::*;
use gpui::{App, Context, ElementId, FocusHandle, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

/// Строк примера: четыре расширенных и одна обычная отключённая.
const ROWS: usize = 5;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Пара RU/EN своих строк примера (словарь набора их не знает — и не должен:
/// тексты программы составляет программа).
fn t(lang: Lang, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

/// Выдуманная RGBA-иконка 32×32: скруглённый прямоугольник, круг и полоса —
/// фирменные цвета вымышленных браузеров, никаких настоящих значков.
fn fictional_icon(main: [u8; 3], accent: [u8; 3]) -> RasterIcon {
    let (w, h) = (32u32, 32i32);
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    let inside_round = |x: i32, y: i32, m: i32, r: i32, size: i32| {
        if x < m || y < m || x >= size - m || y >= size - m {
            return false;
        }
        let cx = x.min(size - 1 - x).min(m + r);
        let cy = y.min(size - 1 - y).min(m + r);
        if x >= m + r && x < size - m - r || y >= m + r && y < size - m - r {
            return true;
        }
        let (dx, dy) = (cx - (m + r), cy - (m + r));
        dx * dx + dy * dy <= r * r
    };
    for y in 0..h {
        for x in 0..w as i32 {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            if inside_round(x, y, 3, 8, 32) {
                rgba[i..i + 4].copy_from_slice(&[main[0], main[1], main[2], 255]);
            }
            let (dx, dy) = (x - 16, y - 13);
            if dx * dx + dy * dy <= 64 {
                rgba[i..i + 4].copy_from_slice(&[accent[0], accent[1], accent[2], 255]);
            }
            if (22..26).contains(&y) && (9..23).contains(&x) {
                rgba[i..i + 4].copy_from_slice(&[accent[0], accent[1], accent[2], 255]);
            }
        }
    }
    RasterIcon::from_rgba(w, w, &rgba).expect("буфер 32x32x4 собран здесь же")
}

/// Окно примера: тема и язык на ходу, выбранная строка, раскрытия групп и
/// счётчики зон.
struct Rows2View {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    selected_row: Option<usize>,
    expanded: [bool; ROWS],
    mask_presses: [u32; ROWS],
    icon_presses: [u32; ROWS],
    focus_theme: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_rows: [FocusHandle; ROWS],
}

impl Rows2View {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        Rows2View {
            choice,
            appearance: None,
            lang,
            selected_row: Some(0),
            expanded: [false, true, false, false, false],
            mask_presses: [0; ROWS],
            icon_presses: [0; ROWS],
            focus_theme: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_rows: std::array::from_fn(|_| tab_stop_handle(cx)),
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

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Выдуманные браузеры примера и их вторая строка: (имя, статусы, моно).
/// Имена намеренно вымышлены — настоящих программ здесь нет.
fn row_data(lang: Lang, index: usize) -> (&'static str, Vec<(&'static str, Tone)>, Option<&'static str>) {
    match index {
        0 => (
            "Aurora",
            vec![(t(lang, "Запущен", "Running"), Tone::Success), (t(lang, "3 профиля", "3 profiles"), Tone::Neutral)],
            Some(t(lang, "88 мс", "88 ms")),
        ),
        1 => (
            "Borealis",
            vec![(t(lang, "Требует внимания", "Needs attention"), Tone::Warning)],
            Some(t(lang, "1,2 с", "1.2 s")),
        ),
        2 => ("Comet", vec![(t(lang, "Нет доступа", "No access"), Tone::Danger)], None),
        3 => ("Delta", vec![], None),
        _ => ("Echo", vec![], Some(t(lang, "64 мс", "64 ms"))),
    }
}

impl Render for Rows2View {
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
        let expanded = self.expanded;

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
                    .child(t(lang, "Строки с рельсом", "Rows with a rail")),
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
                            if dark { t(lang, "Светлая", "Light") } else { t(lang, "Тёмная", "Dark") },
                        )
                        .focus(self.focus_theme.clone())
                        .on_click(cx, |this, window, cx| {
                            let dark = this.choice.is_dark_in_window(window);
                            this.set_dark(!dark, cx);
                        }),
                    )
                    .child(
                        Segmented::new(
                            palette,
                            "lang",
                            t(lang, "Язык", "Language"),
                            vec![SegmentedOption::new(Lang::Ru, "RU"), SegmentedOption::new(Lang::En, "EN")],
                            lang,
                        )
                        .focus_handles(vec![self.focus_ru.clone(), self.focus_en.clone()])
                        .on_change(cx, |this, lang, _window, cx| this.set_lang(lang, cx)),
                    ),
            );

        // Строки: 0 и 4 — карточки, 1 и 2 — групповые на общей поверхности,
        // 3 — обычная ListRow прежнего вида с вторичным текстом справа.
        let make_row = |this: &mut Self, index: usize, cx: &mut Context<Self>| -> ListRow {
            let (name, statuses, mono) = row_data(lang, index);
            let digit = index + 1;
            let state_texts: Vec<&str> = statuses.iter().map(|(text, _)| *text).collect();
            // Имя для диктора включает цифру и состояния (row_accessible_name).
            let full_name = row_accessible_name(name, Some(digit), &state_texts);
            let mask_name = format!("{} {}", t(lang, "Открыть приватно в", "Open privately in"), name);
            let mask_tip = match index {
                1 => t(lang, "Приватный запуск здесь не поддерживается", "Private launch is not supported here")
                    .to_string(),
                _ => format!("{mask_name} · Alt+{digit}"),
            };
            let mask_kind = match index {
                1 => MaskKind::Dimmed,
                4 => MaskKind::Disabled,
                _ => MaskKind::Active,
            };
            let icon = [
                fictional_icon([0x4A, 0x6F, 0xC8], [0xE8, 0xEE, 0xFF]),
                fictional_icon([0x2E, 0xA8, 0x8A], [0xFF, 0xF2, 0xC4]),
            ];
            let mut row = ListRow::at(palette, ElementId::named_usize("rows2-row", index), full_name)
                .label(name)
                .selected(this.selected_row == Some(index))
                .focus(this.focus_rows[index].clone())
                .digit(digit, format!("{} {digit} — {name}", t(lang, "Клавиша", "Key")))
                .mask(MaskSpec::new(mask_kind, mask_name).tooltip(mask_tip))
                .icon_secondary_name(format!("{} {}", t(lang, "Папка программы", "Program folder"), name))
                .on_click(cx, move |this, _window, cx| {
                    this.selected_row = Some(index);
                    cx.notify();
                })
                .on_mask_click(cx, move |this, _window, cx| {
                    this.mask_presses[index] += 1;
                    cx.notify();
                })
                .on_expand_click(cx, move |this, _window, cx| {
                    this.expanded[index] = !this.expanded[index];
                    cx.notify();
                })
                .on_icon_secondary_click(cx, move |this, _window, cx| {
                    this.icon_presses[index] += 1;
                    cx.notify();
                });
            if index == 2 {
                // Плотность крупно и слот без картинки: инициал «C» в плитке,
                // шеврона нет — его слот рельса всё равно зарезервирован.
                row = row.density(RowDensity::LARGE).variant(RowVariant::Grouped).icon_slot(44.0, 38.0);
            } else if index == 1 {
                row = row
                    .density(RowDensity::COMPACT)
                    .variant(RowVariant::Grouped)
                    .icon(icon[1].clone())
                    .expand(expanded[index], format!("{}: {name}", t(lang, "Профили", "Profiles")));
            } else {
                row = row.density(RowDensity::COMPACT).variant(RowVariant::Card).icon(icon[index.min(1)].clone());
                if index == 0 {
                    row = row.expand(expanded[index], format!("{}: {name}", t(lang, "Профили", "Profiles")));
                }
            }
            for (text, tone) in statuses {
                row = row.detail(text, tone);
            }
            if let Some(mono) = mono {
                row = row.detail_mono(mono);
            }
            row
        };

        let card_row = make_row(self, 0, cx);
        let grouped_borealis = make_row(self, 1, cx);
        let grouped_comet = make_row(self, 2, cx);
        let echo_row = make_row(self, 4, cx);

        // Обычная строка без расширения: прежний вид и вторичный текст справа.
        let plain_row = ListRow::at(
            palette,
            ElementId::named_usize("rows2-row", 3),
            row_accessible_name("Delta", Some(4), &[t(lang, "остановлен", "stopped")]),
        )
        .label("Delta")
        .secondary(t(lang, "остановлен", "stopped"))
        .selected(self.selected_row == Some(3))
        .disabled(true)
        .focus(self.focus_rows[3].clone())
        .on_click(cx, move |this, _window, cx| {
            this.selected_row = Some(3);
            cx.notify();
        });

        let rows = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_CARDS))
            .child(card_row)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .p(px(10.0))
                    .rounded(px(sizes::RADIUS_CARD))
                    .bg(col(palette.card))
                    .border_1()
                    .border_color(col(surface_border(&palette)))
                    .child(grouped_borealis)
                    .child(grouped_comet),
            )
            .child(plain_row)
            .child(echo_row);

        let panel_lines = format!(
            "{}: {} · {}: {} · {}: {} · {}: {}",
            t(lang, "Выбрана", "Selected"),
            self.selected_row.map(|i| row_data(lang, i).0).unwrap_or("—"),
            t(lang, "Маска", "Mask"),
            self.mask_presses.iter().sum::<u32>(),
            t(lang, "Шеврон", "Chevron"),
            self.expanded.iter().filter(|e| **e).count(),
            t(lang, "Значок ПКМ", "Icon RMB"),
            self.icon_presses.iter().sum::<u32>(),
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
                    )
                    .child(
                        div()
                            .font(typography::NOTE.font())
                            .text_size(typography::NOTE.size_px())
                            .text_color(col(palette.weak))
                            .child(t(
                                lang,
                                "Клик по маске, шеврону или правый клик по значку выбор строки не меняет. Имена для диктора — с цифрой и состояниями.",
                                "Clicking the mask, chevron or right-clicking the icon does not change the row selection. Accessible names carry the digit and states.",
                            )),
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
                        "{}: {}",
                        t(lang, "Нажатий зон", "Zone presses"),
                        self.mask_presses.iter().sum::<u32>() + self.icon_presses.iter().sum::<u32>()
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
                    title: Some("anvil-gpui — rows2".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| Rows2View::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
