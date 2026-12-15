//! Живой стенд контролов настроек набора `anvil-gpui`: равные вкладки
//! ([`EvenTabs`]), именованное моноширинное поле с ошибкой ([`NamedTextField`]
//! поверх [`TextInput`]), строки ошибки и предупреждения ([`ErrorLine`],
//! [`WarningLine`]), текстовые действия ([`TextAction`]), поверхности и
//! разделители ([`GroupSurface`], [`SurfaceFrame`], [`RowDivider`],
//! [`InsetDivider`], [`StatusSecondLine`]) и закреплённая панель «Все клавиши»
//! ([`HelpPanel`]) с прокруткой и фокусом стрелками.
//!
//! Данные стенда выдуманные (папка, счётчики, восемь сочетаний) — сцена не
//! читает настоящие настройки. Тема и язык переключаются на ходу; старт —
//! системный язык и флаги `--ru`/`--en`, `--light`/`--dark`/`--system`,
//! `--reduced` (старше системных). Строки примера — литералы RU/EN по языку
//! (`t(..)`), словарь набора не расширяется.
//!
//! Запуск: `cargo run --example controls -- --dark --ru`

use anvil_gpui::a11y::{FocusNext, FocusPrev, install_tab_cycle, tab_stop_handle};
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::surfaces::{GroupSurface, InsetDivider, RowDivider, StatusSecondLine, SurfaceFrame, surface_border};
use anvil_gpui::{
    Button, ErrorLine, EvenTabOption, EvenTabs, HelpItem, HelpPanel, Lang, NamedTextField, Segmented, SegmentedOption,
    StatusBar, TextAction, ThemeChoice, Tone, WarningLine, sizes, system_language,
};
use gpui::prelude::*;
use gpui::{App, Context, ElementId, FocusHandle, ScrollHandle, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Строка стенда на текущем языке: русский ключ — здесь, английский рядом.
fn t(lang: Lang, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

/// Пункты панели справки стенда: восемь выдуманных сочетаний (список длиннее
/// видимой части на минимальной высоте — прокручивается).
fn help_items(lang: Lang) -> Vec<HelpItem> {
    let rows: [(&[&str], &str, &str); 8] = [
        (&["Ctrl", "K"], "Открыть настройки", "Open settings"),
        (&["↑"], "Прокрутить вверх", "Scroll up"),
        (&["↓"], "Прокрутить вниз", "Scroll down"),
        (&["Enter"], "Запустить строку", "Run the row"),
        (&["F1"], "Закрепить окно", "Pin the window"),
        (&["Esc"], "Закрыть окно", "Close the window"),
        (&["Ctrl", "F"], "Найти строку", "Find a row"),
        (&["Tab"], "Следующее поле", "Next field"),
    ];
    rows.iter()
        .map(|(keys, ru, en)| {
            let label = t(lang, ru, en);
            HelpItem::with_keys(format!("{}: {label}", keys.join(" ")), label, keys)
        })
        .collect()
}

struct ControlsView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    /// Выбранная равная вкладка (0=Общие, 1=Профили, 2=Клавиши).
    tab: usize,
    /// Ошибка именованного поля показана (рамка danger + строка ошибки).
    field_error: bool,
    /// Сколько раз «Применить» дошло до конца (двойных срабатываний ловится здесь).
    apply_count: u64,
    /// Последняя применённая длина текста поля — в строку состояния.
    applied_len: Option<usize>,
    /// Панель «Все клавиши» открыта.
    show_help: bool,
    help_scroll: ScrollHandle,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_tabs: Vec<FocusHandle>,
    focus_apply: FocusHandle,
    focus_reset: FocusHandle,
    focus_error_toggle: FocusHandle,
    focus_open_help: FocusHandle,
    /// Ручки панели справки: 0 — крестик, 1.. — пункты.
    help_handles: Vec<FocusHandle>,
    /// Сущность именованного поля: создаётся один раз в `with`, рендерится каждый кадр.
    field: NamedTextField,
    frames: u64,
}

impl ControlsView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        let palette = Palette::new(choice.is_dark_in(cx), Accent::default());
        // Именованное поле создаётся один раз в виде: моноширинное, подсказка —
        // выдуманный путь; ошибку включает кнопка стенда (`set_error` на ходу).
        let focus_field = tab_stop_handle(cx);
        let field = NamedTextField::new(
            cx,
            palette,
            ElementId::from("controls-path"),
            t(lang, "Рабочая папка", "Working folder"),
            focus_field,
            true,
            false,
            r"C:\Docs\Проект",
        );
        ControlsView {
            choice,
            appearance: None,
            lang,
            tab: 0,
            field_error: false,
            apply_count: 0,
            applied_len: None,
            show_help: false,
            help_scroll: ScrollHandle::new(),
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_tabs: std::iter::from_fn(|| Some(tab_stop_handle(cx))).take(3).collect(),
            focus_apply: tab_stop_handle(cx),
            focus_reset: tab_stop_handle(cx),
            focus_error_toggle: tab_stop_handle(cx),
            focus_open_help: tab_stop_handle(cx),
            help_handles: std::iter::from_fn(|| Some(tab_stop_handle(cx))).take(9).collect(),
            frames: 0,
            field,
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

    fn toggle_error(&mut self, cx: &mut Context<Self>) {
        self.field_error = !self.field_error;
        let error = self.field_error;
        self.field.set_error(error, cx);
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        self.apply_count += 1;
        self.applied_len = Some(self.field.text_value(cx).len());
        cx.notify();
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.set_value(r"C:\Docs\Проект", window, cx);
        self.applied_len = None;
        cx.notify();
    }

    fn open_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_help = true;
        self.help_scroll = ScrollHandle::new();
        if let Some(close) = self.help_handles.first() {
            close.focus(window, cx);
        }
        cx.notify();
    }

    fn close_help(&mut self, cx: &mut Context<Self>) {
        self.show_help = false;
        cx.notify();
    }
}

impl Render for ControlsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        if self.appearance.is_none() {
            self.appearance = Some(anvil_gpui::observe_system_theme(cx, window, |view| view.choice));
        }
        let lang = self.lang;
        let palette = Palette::new(self.choice.is_dark_in_window(window), Accent::default());
        let tt = |ru: &'static str, en: &'static str| t(lang, ru, en);

        // Шапка: заголовок и переключатели темы и языка (сегменты набора).
        let header = div()
            .h(px(sizes::TOP_BAR_H))
            .w_full()
            .px(px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .bg(col(palette.surface))
            .border_b_1()
            .border_color(col(palette.border))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .font(anvil_gpui::typography::BODY.font())
                    .text_size(anvil_gpui::typography::BODY.size_px())
                    .text_color(col(palette.text))
                    .child(tt("Контролы настроек", "Settings controls").to_owned()),
            )
            .child(
                Segmented::new(
                    palette,
                    "controls-theme",
                    tt("Тема", "Theme"),
                    vec![
                        SegmentedOption::new(ThemeChoice::Light, tt("Светлая", "Light")),
                        SegmentedOption::new(ThemeChoice::Dark, tt("Тёмная", "Dark")),
                    ],
                    self.choice,
                )
                .focus_handles(vec![self.focus_light.clone(), self.focus_dark.clone()])
                .on_change(cx, |this, value, _w, cx| this.set_dark(value == ThemeChoice::Dark, cx)),
            )
            .child(
                Segmented::new(
                    palette,
                    "controls-lang",
                    tt("Язык", "Language"),
                    vec![
                        SegmentedOption::new(Lang::Ru, tt("Русский", "Русский")),
                        SegmentedOption::new(Lang::En, tt("English", "English")),
                    ],
                    lang,
                )
                .focus_handles(vec![self.focus_ru.clone(), self.focus_en.clone()])
                .on_change(cx, |this, value, _w, cx| this.set_lang(value, cx)),
            );

        // Группа настроек: поле с ошибкой, разделители, вторая строка статуса.
        let field_row = div().flex().flex_col().gap(px(sizes::GAP_Y)).child(
            div()
                .font(anvil_gpui::typography::BODY.font())
                .text_size(anvil_gpui::typography::BODY.size_px())
                .text_color(col(palette.text))
                .child(tt("Рабочая папка", "Working folder").to_owned()),
        );
        let field_row = field_row.child(self.field.clone());
        let field_row = if self.field_error {
            field_row.child(ErrorLine::new(
                palette,
                "controls-path-error",
                tt("Папка недоступна: проверьте путь", "Folder unavailable: check the path"),
            ))
        } else {
            field_row
        };
        let field_row = field_row.child(WarningLine::new(
            palette,
            "controls-path-warn",
            tt("Папка будет создана при сохранении", "The folder will be created on save"),
        ));

        let status_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(
                div()
                    .font(anvil_gpui::typography::BODY.font())
                    .text_size(anvil_gpui::typography::BODY.size_px())
                    .text_color(col(palette.text))
                    .child(tt("Состояние", "State").to_owned()),
            )
            .child(StatusSecondLine::new(palette, Tone::Success, tt("Свободно", "Free")));

        let group = GroupSurface::new(palette)
            .padding_x(16.0)
            .padding_y(12.0)
            .child(field_row)
            .child(div().h(px(sizes::GAP_CARDS)).flex_none())
            .child(RowDivider::new(palette).indent(12.0))
            .child(div().h(px(sizes::GAP_CARDS)).flex_none())
            .child(status_row)
            .child(div().h(px(sizes::GAP_CARDS)).flex_none())
            .child(InsetDivider::new(palette).margin_x(0.0));

        // Кадр поверхности с полями вызывающего (как surface_frame там).
        let framed = SurfaceFrame::new(palette.raised, surface_border(&palette), sizes::RADIUS_CARD, 14.0, 6.0).child(
            div()
                .font(anvil_gpui::typography::NOTE.font())
                .text_size(anvil_gpui::typography::NOTE.size_px())
                .text_color(col(palette.weak))
                .child(tt("Кадр поверхности: поля 14 × 6", "Surface frame: 14 × 6 padding").to_owned()),
        );

        // Текстовые действия: главное полужирным, обычное, отключённое.
        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_CARDS))
            .child(
                TextAction::new(palette, "controls-apply", tt("Применить", "Apply"))
                    .semibold(true)
                    .color(palette.accent_text)
                    .focus(self.focus_apply.clone())
                    .on_click(cx, |this, _w, cx| this.apply(cx)),
            )
            .child(
                TextAction::new(palette, "controls-reset", tt("Сбросить значение", "Reset value"))
                    .focus(self.focus_reset.clone())
                    .on_click(cx, |this, w, cx| this.reset(w, cx)),
            )
            .child(TextAction::new(palette, "controls-unavailable", tt("Недоступно", "Unavailable")).disabled(true))
            .child(
                TextAction::new(palette, "controls-error-toggle", tt("Показать ошибку поля", "Toggle field error"))
                    .focus(self.focus_error_toggle.clone())
                    .on_click(cx, |this, _w, cx| this.toggle_error(cx)),
            );

        // Равные вкладки во всю ширину блока 640; тело — одна строка по вкладке.
        let tabs_block = div()
            .w(px(640.0))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(
                EvenTabs::new(
                    palette,
                    "controls-tabs",
                    tt("Разделы настроек", "Settings sections"),
                    vec![
                        EvenTabOption::new(tt("Общие", "General")),
                        EvenTabOption::new(tt("Профили", "Profiles")),
                        EvenTabOption::new(tt("Клавиши", "Keys")),
                    ],
                    self.tab,
                )
                .available_width(640.0)
                .focus_handles(self.focus_tabs.clone())
                .on_select(cx, |this, index, _w, cx| {
                    this.tab = index;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .font(anvil_gpui::typography::NOTE.font())
                    .text_size(anvil_gpui::typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(
                        match self.tab {
                            0 => tt("Общие настройки страницы.", "General page settings."),
                            1 => tt("Профили: значения полей по именам.", "Profiles: field values by name."),
                            _ => tt("Сочетания клавиш — кнопкой ниже.", "Key bindings — by the button below."),
                        }
                        .to_owned(),
                    ),
            );

        let help_button_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(
            Button::secondary(palette, "controls-help-open", tt("Все клавиши", "All keys"))
                .focus(self.focus_open_help.clone())
                .on_click(cx, |this, w, cx| this.open_help(w, cx)),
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
            .child(group)
            .child(framed)
            .child(actions)
            .child(tabs_block)
            .child(help_button_row);

        let status_text = match self.applied_len {
            Some(len) => format!(
                "{}: {} · {}: {}",
                tt("Применено", "Applied"),
                self.apply_count,
                tt("Длина значения", "Value length"),
                len
            ),
            None => format!("{}: {}", tt("Применено", "Applied"), self.apply_count),
        };
        let status = StatusBar::new(palette, "controls-status", tt("Состояние окна примера", "Example window status"))
            .leading(
                div()
                    .font(anvil_gpui::typography::NOTE.font())
                    .text_size(anvil_gpui::typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(status_text),
            )
            .trailing(
                div()
                    .flex_none()
                    .font(anvil_gpui::typography::MONO.font())
                    .text_size(anvil_gpui::typography::MONO.size_px())
                    .text_color(col(palette.faint))
                    .child(format!("{}: {}", tt("Кадры", "Frames"), self.frames)),
            );

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(col(palette.bg))
            .font(anvil_gpui::typography::BODY.font())
            .text_size(anvil_gpui::typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .child(header)
            .child(content)
            .child(status);

        // Панель «Все клавиши» — последним слоем поверх окна (корень relative).
        if self.show_help {
            let viewport = window.viewport_size();
            root = root.child(
                HelpPanel::new(
                    palette,
                    "controls-help",
                    tt("Клавиши", "Keys"),
                    tt("Закрыть помощь", "Close help"),
                    tt("Esc — закрыть помощь", "Esc — close help"),
                    help_items(lang),
                )
                .content_width(f32::from(viewport.width))
                .window_height(f32::from(viewport.height))
                .reserved_bottom_h(sizes::STATUS_BAR_H + 6.0)
                .focus_handles(self.help_handles.clone())
                .scroll_handle(self.help_scroll.clone())
                .on_close(cx, |this, _w, cx| this.close_help(cx)),
            );
        }
        root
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
        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("anvil-gpui — контролы настроек".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| ControlsView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
