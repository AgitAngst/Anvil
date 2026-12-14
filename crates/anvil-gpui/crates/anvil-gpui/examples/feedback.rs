//! Страница обратной связи набора `anvil-gpui`: текстовые компоненты
//! ([`Title`], [`CardTitle`], [`SectionLabel`], [`Note`], [`Mono`], [`Badge`],
//! [`Dot`] из модуля `text`) и тосты ([`Toasts`] из модуля `toast`). Тема
//! (светлая/тёмная) и язык (RU/EN) переключаются на ходу настоящими кнопками
//! набора; старт — системный язык и флаги `--ru`/`--en`, `--light`/`--dark`
//! (старше системных значений). Все строки страницы — ключи словаря набора
//! (`tr`), словарь покрывает тест полноты в `lang.rs`.
//!
//! Обрезанный текст (`truncate(true)`) читается целиком наведением:
//! подсказка с полным текстом ставит компонент сам. Отступ после
//! [`CardTitle`] здесь задаёт родитель (`gap` [`sizes::GAP_Y`] = 6) —
//! столько же вносил `add_space(6)` в egui-наборе.
//!
//! Имена для диктора на странице не повторяются: декоративные варианты
//! (`Dot::decorative` рядом с видимым текстом, `Mono::decorative` в строке
//! состояния) узла не дают, а у обрезанной подписи имя короче подписи —
//! полный текст уходит в описание узла, диктор одно и то же дважды не читает.
//!
//! Тосты: один таймер вида ([`FeedbackView::arm_toasts`]) по
//! [`Toasts::next_transition_in`]. Ручка задачи одна: новый `arm` заменяет
//! её (drop отменённого таймера закрывает задачу GPUI), пересчёт — при
//! каждом push/dismiss и после каждого срабатывания. Постоянных кадров
//! нет: без тостов или с одними липкими таймер не ставится вовсе.

use std::time::Instant;

use anvil_gpui::a11y::{FocusNext, FocusPrev, install_tab_cycle, tab_stop_handle};
use anvil_gpui::icons::Icon;
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::{
    Badge, Button, CardTitle, Dot, Lang, Mono, Note, SectionLabel, ThemeChoice, Title, ToastId, Toasts, Tone, sizes,
    system_language, tr, typography,
};
use gpui::prelude::*;
use gpui::{App, Context, FocusHandle, Task, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

struct FeedbackView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    toasts: Toasts,
    sticky_toast: Option<ToastId>,
    /// Единственная ручка таймера тостов: замена отменяет предыдущий.
    toast_task: Option<Task<()>>,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_toast_plain: FocusHandle,
    focus_toast_error: FocusHandle,
    focus_toast_sticky: FocusHandle,
    focus_toast_multi: FocusHandle,
    focus_toast_long: FocusHandle,
    focus_toast_dismiss: FocusHandle,
    frames: u64,
}

impl FeedbackView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        FeedbackView {
            choice,
            appearance: None,
            lang,
            toasts: Toasts::new(),
            sticky_toast: None,
            toast_task: None,
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_toast_plain: tab_stop_handle(cx),
            focus_toast_error: tab_stop_handle(cx),
            focus_toast_sticky: tab_stop_handle(cx),
            focus_toast_multi: tab_stop_handle(cx),
            focus_toast_long: tab_stop_handle(cx),
            focus_toast_dismiss: tab_stop_handle(cx),
            frames: 0,
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(tr(lang, "Текст набора"));
        cx.notify();
    }

    /// Один отменяемый таймер по ближайшей границе стопки: предыдущая ручка
    /// заменяется (drop задачи GPUI её отменяет), новая ставится только при
    /// непустой границе. Пересчёт — здесь, при каждом изменении стопки.
    fn arm_toasts(&mut self, cx: &mut Context<Self>) {
        self.toast_task = None;
        if let Some(delay) = self.toasts.next_transition_in(Instant::now()) {
            self.toast_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |this, cx| {
                    this.toasts.tick(Instant::now());
                    // Кадр на каждой границе: в начале ухода тост ещё жив, но фаза
                    // уже Leaving — без кадра анимация ухода не стартует. Границ
                    // не больше двух на тост, постоянных кадров это не даёт.
                    cx.notify();
                    this.arm_toasts(cx);
                });
            }));
        }
    }

    fn push_toast(&mut self, text: &'static str, tone: Tone, cx: &mut Context<Self>) {
        self.toasts.push(text, tone);
        self.arm_toasts(cx);
        cx.notify();
    }

    fn push_sticky(&mut self, text: &'static str, tone: Tone, cx: &mut Context<Self>) {
        if let Some(old) = self.sticky_toast.take() {
            self.toasts.dismiss(old);
        }
        self.sticky_toast = self.toasts.push_sticky(text, tone);
        self.arm_toasts(cx);
        cx.notify();
    }

    fn dismiss_sticky(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.sticky_toast.take() {
            self.toasts.dismiss(id);
        }
        self.arm_toasts(cx);
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Кнопка выбора с двумя состояниями: выбранная — главная (заливка акцентом).
macro_rules! choice_button {
    ($palette:expr, $id:literal, $name:expr, $label:expr, $selected:expr, $focus:expr, $cx:expr, $action:expr) => {{
        let selected = $selected;
        let button =
            if selected { Button::primary($palette, $id, $name) } else { Button::secondary($palette, $id, $name) };
        button.label($label).focus($focus).on_click($cx, $action)
    }};
}

impl Render for FeedbackView {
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
        let dark = self.choice.is_dark_in_window(window);
        let palette = Palette::new(dark, Accent::default());
        let lang = self.lang;

        let theme_light = choice_button!(
            palette,
            "theme-light",
            tr(lang, "Светлая"),
            tr(lang, "Светлая"),
            !dark,
            self.focus_light.clone(),
            cx,
            |this: &mut FeedbackView, _window, cx| this.set_dark(false, cx)
        );
        let theme_dark = choice_button!(
            palette,
            "theme-dark",
            tr(lang, "Тёмная"),
            tr(lang, "Тёмная"),
            dark,
            self.focus_dark.clone(),
            cx,
            |this: &mut FeedbackView, _window, cx| this.set_dark(true, cx)
        );
        // Имя кнопки языка — на нём самом («Русский»/«English»), подпись — RU/EN:
        // подпись короче, а диктор слышит имя целиком, дубля с подписью нет.
        let lang_ru = choice_button!(
            palette,
            "lang-ru",
            "Русский",
            "RU",
            lang == Lang::Ru,
            self.focus_ru.clone(),
            cx,
            |this: &mut FeedbackView, window, cx| this.set_lang(Lang::Ru, window, cx)
        );
        let lang_en = choice_button!(
            palette,
            "lang-en",
            "English",
            "EN",
            lang == Lang::En,
            self.focus_en.clone(),
            cx,
            |this: &mut FeedbackView, window, cx| this.set_lang(Lang::En, window, cx)
        );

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
                div().flex_1().min_w(px(0.0)).child(
                    Title::new(palette, "feedback-title", tr(lang, "Текст набора"))
                        .label(tr(lang, "Текст набора: заголовки, пояснения, бейджи и точки"))
                        .truncate(true),
                ),
            )
            .child(SectionLabel::new(palette, "feedback-theme-label", tr(lang, "Тема")))
            .child(theme_light)
            .child(theme_dark)
            .child(SectionLabel::new(palette, "feedback-lang-label", tr(lang, "Язык")))
            .child(lang_ru)
            .child(lang_en);

        // Карточка: отступ после CardTitle — gap родителя (GAP_Y = 6, как
        // add_space(6) в egui-варианте card_title).
        let card = div()
            .bg(col(palette.card))
            .border_1()
            .border_color(col(palette.border))
            .rounded(px(sizes::RADIUS_CARD))
            .px(px(sizes::CARD_PAD))
            .py(px(sizes::CARD_PAD))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(CardTitle::new(palette, "feedback-card-title", tr(lang, "Сборка"), Icon::Hammer))
            .child(Note::new(
                palette,
                "feedback-card-note",
                tr(lang, "Карточка целиком: поля 16, заголовок со значком, пояснение под ним."),
            ))
            .child(div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(Mono::new(
                palette,
                "feedback-hash",
                "2353af9",
            )));

        let headings_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(SectionLabel::new(palette, "feedback-headings-label", tr(lang, "Заголовки")))
            .child(card)
            .child(Title::dialog(palette, "feedback-dialog-title", tr(lang, "Выпустить Lantern?")));

        // Длинный текст: первый Note переносится целиком, обрезанные Note и
        // Mono ограничены шириной 320 и читаются наведением подсказки.
        let text_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(SectionLabel::new(palette, "feedback-text-label", tr(lang, "Текст")))
            .child(Note::new(
                palette,
                "feedback-wrapped-note",
                tr(lang, "Пояснение к сборке: если компилятор сообщает, что не хватает места на диске E:, остановите сборку и освободите место — артефакты набор сам не удаляет, чужие файлы не трогает."),
            ))
            .child(
                div().w(px(320.0)).child(
                    Note::new(palette, "feedback-truncated-note", tr(lang, "Что произойдёт при выпуске"))
                        .label(tr(lang, "Сначала собираются все пакеты рабочей области, затем прогоняются тесты и линтер, и только после этого создаётся тег версии; если что-то упадёт, окно останется открытым и покажет ошибку целиком."))
                        .truncate(true),
                ),
            )
            .child(
                div().w(px(320.0)).child(
                    Mono::new(palette, "feedback-long-path", tr(lang, "Путь к файлу"))
                        .label("C:\\Сад\\Каталог\\ДлинноеНазвание\\Листья\\образец.rs")
                        .truncate(true),
                ),
            )
            .child(
                div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(
                    Mono::new(palette, "feedback-strong-mono", "0.4.0").color(palette.text),
                ),
            );

        let state_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(SectionLabel::new(palette, "feedback-state-label", tr(lang, "Состояние")))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(sizes::GAP_X))
                    .child(Badge::new(palette, "feedback-badge-version", "0.4.0", Tone::Neutral))
                    .child(Badge::new(palette, "feedback-badge-new", tr(lang, "+4 коммита"), Tone::Accent))
                    .child(Badge::new(palette, "feedback-badge-ci", tr(lang, "CI пройден"), Tone::Success))
                    .child(Badge::new(palette, "feedback-badge-dirty", tr(lang, "Есть правки"), Tone::Warning))
                    .child(Badge::new(palette, "feedback-badge-failed", tr(lang, "CI упал"), Tone::Danger)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    // Именованная точка — отдельный узел со своим именем;
                    // декоративная рядом с текстом — без узла и без дубля:
                    // смысл несёт сама строка.
                    .child(Dot::new(palette, "feedback-dot-running", tr(lang, "Запущено"), Tone::Success))
                    .child(Dot::decorative(palette, Tone::Warning))
                    .child(Note::new(palette, "feedback-read-note", tr(lang, "Состояние прочитано"))),
            );

        let toast_plain = Button::secondary(palette, "feedback-toast-plain", tr(lang, "Обычный тост"))
            .focus(self.focus_toast_plain.clone())
            .on_click(cx, move |this, _window, cx| {
                this.push_toast(tr(lang, "Проект собран"), Tone::Success, cx);
            });
        let toast_error = Button::danger(palette, "feedback-toast-error", tr(lang, "Тост ошибки"))
            .focus(self.focus_toast_error.clone())
            .on_click(cx, move |this, _window, cx| {
                this.push_toast(tr(lang, "Сборка упала"), Tone::Danger, cx);
            });
        let toast_sticky = Button::secondary(palette, "feedback-toast-sticky", tr(lang, "Постоянный тост"))
            .focus(self.focus_toast_sticky.clone())
            .on_click(cx, move |this, _window, cx| {
                this.push_sticky(tr(lang, "Держится до закрытия"), Tone::Warning, cx);
            });
        let toast_multi = Button::secondary(palette, "feedback-toast-multi", tr(lang, "Несколько подряд"))
            .focus(self.focus_toast_multi.clone())
            .on_click(cx, move |this, _window, cx| {
                this.toasts.push(tr(lang, "Первый тост"), Tone::Neutral);
                this.toasts.push(tr(lang, "Второй тост"), Tone::Accent);
                this.toasts.push(tr(lang, "Третий тост"), Tone::Success);
                this.arm_toasts(cx);
                cx.notify();
            });
        let toast_long = Button::secondary(palette, "feedback-toast-long", tr(lang, "Длинный тост"))
            .focus(self.focus_toast_long.clone())
            .on_click(cx, move |this, _window, cx| {
                this.push_toast(
                    tr(lang, "Длинное уведомление о завершении сборки: собрано 214 файлов из 301, тесты ещё идут, окно можно свернуть — уведомление останется здесь до конца своей жизни."),
                    Tone::Neutral,
                    cx,
                );
            });
        let toast_dismiss = Button::ghost(palette, "feedback-toast-dismiss", tr(lang, "Закрыть постоянное"))
            .focus(self.focus_toast_dismiss.clone())
            .on_click(cx, move |this, _window, cx| {
                this.dismiss_sticky(cx);
            });

        let toasts_section = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(SectionLabel::new(palette, "feedback-toasts-label", tr(lang, "Оповещения")))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(sizes::GAP_X))
                    .child(toast_plain)
                    .child(toast_error)
                    .child(toast_sticky)
                    .child(toast_multi)
                    .child(toast_long)
                    .child(toast_dismiss),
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
            .child(headings_section)
            .child(text_section)
            .child(state_section)
            .child(toasts_section);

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
            .child(Mono::decorative(palette, tr(lang, "Текст набора")))
            .child(Mono::decorative(palette, format!("{frames}")));

        div()
            .relative()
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
            // Слой тостов — последним, поверх строки состояния (якорь снизу 48).
            .child(self.toasts.layer(palette, lang))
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
                    title: Some(tr(lang, "Текст набора").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| FeedbackView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
