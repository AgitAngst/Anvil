//! Страница диалогов набора `anvil-gpui`: обычный [`Dialog`] (настройки с
//! переключателем внутри), опасное подтверждение [`ConfirmDialog`] с
//! ходом работы и [`PromptDialog`] с настоящим [`TextInput`] набора
//! (сущность с IME из задачи 3.5, поле не копируется и не подменяется).
//! Тема (светлая/тёмная) и язык (RU/EN) переключаются на ходу;
//! старт — системный язык и флаги `--ru`/`--en`, `--light`/`--dark`,
//! `--reduced` (старше системных). Все строки страницы — ключи словаря
//! набора (`tr`), словарь покрывает тест полноты в `lang.rs`.
//!
//! Что показывает страница жестом, а не подписью:
//! - открытие диалога ставит фокус внутрь (опасное подтверждение — на
//!   «Отмену»), закрытие возвращает его кнопке-инициатору;
//! - Tab/Shift+Tab внутри диалога по фону не ходят — цикл диалога;
//! - Esc и щелчок мимо в занятом подтверждении молчат: работа идёт 1,2 с,
//!   кнопки недоступны, после успеха диалог закрывается программно
//!   (`complete`), фокус — инициатору;
//! - уход после обычного закрытия — фаза `LEAVE`: диалог ещё виден и
//!   модален, повторный ответ и фон в это время недоступны;
//! - фоновое сочетание F5 (`RefreshAll`) при открытом диалоге не
//!   срабатывает: корневой обработчик смотрит `DialogState::is_open`, а
//!   перехватчик клавиш диалога (`install_key_guard`, три подписки в виде)
//!   раньше действий останавливает всё, что не адресовано диалогу. Ловушка
//!   Tab живёт там же: обработчики `FocusNext`/`FocusPrev` на корне при
//!   открытом диалоге до шагов не доходят — шаг делает перехватчик.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anvil_gpui::a11y::{FocusNext, FocusPrev, install_tab_cycle, tab_stop_handle};
use anvil_gpui::motion::apply_system_motion;
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::prompt_text_ready;
use anvil_gpui::text::Note;
use anvil_gpui::{
    Button, ConfirmDialog, Dialog, DialogState, Lang, Mono, PromptDialog, SectionLabel, Switch, TextInput, ThemeChoice,
    Title, install_key_guard, sizes, system_language, tr, typography,
};
use gpui::prelude::*;
use gpui::{
    App, Context, ElementId, Entity, EntityInputHandler, FocusHandle, KeyBinding, Subscription, Task, WeakEntity,
    Window, WindowBounds, WindowOptions, actions, div, px,
};
use gpui_platform::application;

actions!(dialogs_example, [RefreshAll]);

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Слот слабой ссылки на вид и общий текст поля prompt: обработчик поля
/// (`on_change`) живёт в сущности поля, а не в виде, — текст он кладёт в
/// общий холдер, а вид будит через слот (тот же приём, что в примере ввода).
type WeakSlot = Rc<RefCell<Option<WeakEntity<DialogsView>>>>;
type SharedText = Rc<RefCell<String>>;

fn notify_parent(slot: &WeakSlot, cx: &mut App) {
    if let Some(weak) = slot.borrow().as_ref() {
        let _ = weak.update(cx, |_this, cx| cx.notify());
    }
}

struct DialogsView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    show_settings: bool,
    settings_state: DialogState,
    _guard_settings: Subscription,
    dark_switch: bool,
    show_delete: bool,
    delete_state: DialogState,
    _guard_delete: Subscription,
    delete_task: Option<Task<()>>,
    show_prompt: bool,
    prompt_state: DialogState,
    _guard_prompt: Subscription,
    prompt_field: Entity<TextInput>,
    prompt_text: SharedText,
    /// Введённое и подтверждённое имя — в строку состояния при рендере.
    prompt_done: Option<String>,
    /// Последний итог сцены — русский ключ словаря; `tr` при рендере.
    result: Option<&'static str>,
    /// Сколько раз удаление дошло до конца (двойное подтверждение ловится здесь).
    delete_count: u64,
    /// Сколько раз фоновое действие сработало при закрытых диалогах.
    bg_count: u64,
    focus_light: FocusHandle,
    focus_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_open_settings: FocusHandle,
    focus_open_delete: FocusHandle,
    focus_open_prompt: FocusHandle,
    focus_bg: FocusHandle,
    focus_settings_close: FocusHandle,
    focus_settings_switch: FocusHandle,
    focus_delete_close: FocusHandle,
    focus_delete_cancel: FocusHandle,
    focus_delete_confirm: FocusHandle,
    focus_prompt_input: FocusHandle,
    focus_prompt_close: FocusHandle,
    focus_prompt_cancel: FocusHandle,
    focus_prompt_confirm: FocusHandle,
    frames: u64,
    _started_at: Instant,
}

impl DialogsView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang, weak_slot: WeakSlot) -> Self {
        let palette = Palette::new(choice.is_dark_in(cx), Accent::default());
        // Поле prompt — сущность TextInput набора: создаётся один раз, живёт
        // в виде. `on_submit` полю НЕ вешают: путь Enter один — диалог
        // (PromptDialog), иначе подтверждение сработало бы дважды.
        let prompt_text: SharedText = Rc::new(RefCell::new(String::new()));
        let focus_prompt_input = tab_stop_handle(cx);
        let prompt_field = {
            let shared = Rc::clone(&prompt_text);
            let slot = Rc::clone(&weak_slot);
            cx.new(|_cx| {
                TextInput::new(palette, tr(lang, "Название проекта"), focus_prompt_input.clone())
                    .element_id(ElementId::from("dialogs-prompt-input"))
                    .placeholder(tr(lang, "Введите название"))
                    .on_change(move |value, _window, cx| {
                        *shared.borrow_mut() = value.to_owned();
                        notify_parent(&slot, cx);
                    })
            })
        };
        // Перехватчики клавиш диалогов: по одному на состояние, подписка
        // живёт в виде. Без них ловушка Tab не работает (действие Tab
        // останавливает распространение до панели) — см. `dialog`.
        let settings_state = DialogState::new();
        let guard_settings = install_key_guard(settings_state.clone(), cx);
        let delete_state = DialogState::new();
        let guard_delete = install_key_guard(delete_state.clone(), cx);
        let prompt_state = DialogState::new();
        let guard_prompt = install_key_guard(prompt_state.clone(), cx);
        DialogsView {
            choice,
            appearance: None,
            lang,
            show_settings: false,
            settings_state,
            _guard_settings: guard_settings,
            dark_switch: false,
            show_delete: false,
            delete_state,
            _guard_delete: guard_delete,
            delete_task: None,
            show_prompt: false,
            prompt_state,
            _guard_prompt: guard_prompt,
            prompt_field,
            prompt_text,
            prompt_done: None,
            result: None,
            delete_count: 0,
            bg_count: 0,
            focus_light: tab_stop_handle(cx),
            focus_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_open_settings: tab_stop_handle(cx),
            focus_open_delete: tab_stop_handle(cx),
            focus_open_prompt: tab_stop_handle(cx),
            focus_bg: tab_stop_handle(cx),
            focus_settings_close: tab_stop_handle(cx),
            focus_settings_switch: tab_stop_handle(cx),
            focus_delete_close: tab_stop_handle(cx),
            focus_delete_cancel: tab_stop_handle(cx),
            focus_delete_confirm: tab_stop_handle(cx),
            focus_prompt_input,
            focus_prompt_close: tab_stop_handle(cx),
            focus_prompt_cancel: tab_stop_handle(cx),
            focus_prompt_confirm: tab_stop_handle(cx),
            frames: 0,
            _started_at: Instant::now(),
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        let palette = Palette::new(dark, Accent::default());
        self.prompt_field.update(cx, |field, cx| field.set_palette(palette, cx));
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(tr(lang, "Диалоги"));
        self.prompt_field.update(cx, |field, cx| {
            field.set_localization(tr(lang, "Название проекта"), tr(lang, "Введите название"), cx);
        });
        cx.notify();
    }

    fn any_dialog_open(&self) -> bool {
        self.settings_state.is_open() || self.delete_state.is_open() || self.prompt_state.is_open()
    }

    /// Фоновое сочетание: при открытом диалоге — не срабатывает (ни в
    /// покое, ни в уходе, ни в работе: `is_open` держит все три фазы).
    fn refresh_all(&mut self, _action: &RefreshAll, _window: &mut Window, cx: &mut Context<Self>) {
        if self.any_dialog_open() {
            return;
        }
        self.bg_count += 1;
        cx.notify();
    }

    fn open_settings(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        // Фокус инициатива запоминает состояние: сюда вернётся при закрытии.
        self.settings_state.open(_window, cx);
        self.show_settings = true;
        cx.notify();
    }

    fn open_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_state.open(window, cx);
        self.show_delete = true;
        cx.notify();
    }

    fn cancel_delete(&mut self, cx: &mut Context<Self>) {
        self.show_delete = false;
        self.result = Some("Удаление отменено");
        cx.notify();
    }

    /// Подтверждение опасного действия: работа идёт 1,2 с занятым диалогом
    /// (Esc и щелчок мимо в это время молчат), потом диалог завершает
    /// состояние само — фокус возвращается кнопке-инициатору.
    fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.result = Some("Удаление выполняется…");
        self.delete_state.set_busy(true);
        let state = self.delete_state.clone();
        let handle = window.window_handle();
        self.delete_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1200)).await;
            let _ = cx.update_window(handle, |_root, window, app| state.complete(window, app));
            let _ = this.update(cx, |this, cx| {
                this.show_delete = false;
                this.result = Some("Проект удалён");
                this.delete_count += 1;
                this.delete_task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Открыть prompt со свежим полем: текст прошлого ввода не остаётся.
    /// Очистка отложена в задачу: синхронный `set_value` из обновления вида
    /// зовёт `on_change`, а тот будит вид через слабую ссылку — повторная
    /// аренда того же вида паникует. Задача чистит поле вне обновления вида.
    fn open_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_state.open(window, cx);
        self.prompt_done = None;
        let field = self.prompt_field.clone();
        let handle = window.window_handle();
        cx.spawn(async move |_this, cx| {
            let _ = cx.update_window(handle, |_root, window, app| {
                field.update(app, |field, cx| field.set_value("", window, cx));
            });
        })
        .detach();
        self.show_prompt = true;
        cx.notify();
    }

    fn cancel_prompt(&mut self, cx: &mut Context<Self>) {
        self.show_prompt = false;
        cx.notify();
    }

    /// Подтверждение prompt (кнопка или Enter вне композиции): имя — из
    /// общего холдера поля, судья готовности — `prompt_text_ready`.
    fn confirm_prompt(&mut self, cx: &mut Context<Self>) {
        let name = self.prompt_text.borrow().trim().to_owned();
        self.prompt_done = Some(name);
        self.show_prompt = false;
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        // Не блокировать при открытом диалоге: ловушка Tab в диалоге
        // поправляет шаг после этого действия (см. шапку модуля).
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

impl Render for DialogsView {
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
            |this: &mut DialogsView, _window, cx| this.set_dark(false, cx)
        );
        let theme_dark = choice_button!(
            palette,
            "theme-dark",
            tr(lang, "Тёмная"),
            tr(lang, "Тёмная"),
            dark,
            self.focus_dark.clone(),
            cx,
            |this: &mut DialogsView, _window, cx| this.set_dark(true, cx)
        );
        let lang_ru = choice_button!(
            palette,
            "lang-ru",
            "Русский",
            "RU",
            lang == Lang::Ru,
            self.focus_ru.clone(),
            cx,
            |this: &mut DialogsView, window, cx| this.set_lang(Lang::Ru, window, cx)
        );
        let lang_en = choice_button!(
            palette,
            "lang-en",
            "English",
            "EN",
            lang == Lang::En,
            self.focus_en.clone(),
            cx,
            |this: &mut DialogsView, window, cx| this.set_lang(Lang::En, window, cx)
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
                    Title::new(palette, "dialogs-title", tr(lang, "Диалоги"))
                        .label(tr(lang, "Диалог: окно поверх затемнения"))
                        .truncate(true),
                ),
            )
            .child(SectionLabel::new(palette, "dialogs-theme-label", tr(lang, "Тема")))
            .child(theme_light)
            .child(theme_dark)
            .child(SectionLabel::new(palette, "dialogs-lang-label", tr(lang, "Язык")))
            .child(lang_ru)
            .child(lang_en);

        let open_settings = Button::secondary(palette, "dialogs-open-settings", tr(lang, "Открыть настройки"))
            .label(tr(lang, "Настройки…"))
            .focus(self.focus_open_settings.clone())
            .on_click(cx, |this, window, cx| this.open_settings(window, cx));
        let open_delete = Button::danger(palette, "dialogs-open-delete", tr(lang, "Открыть подтверждение"))
            .label(tr(lang, "Удалить проект…"))
            .focus(self.focus_open_delete.clone())
            .on_click(cx, |this, window, cx| this.open_delete(window, cx));
        let open_prompt = Button::secondary(palette, "dialogs-open-prompt", tr(lang, "Открыть переименование"))
            .label(tr(lang, "Переименовать…"))
            .focus(self.focus_open_prompt.clone())
            .on_click(cx, |this, window, cx| this.open_prompt(window, cx));
        let bg_refresh = Button::secondary(palette, "dialogs-bg-refresh", tr(lang, "Обновить всё"))
            .focus(self.focus_bg.clone())
            .on_click(cx, move |this, _window, cx| {
                if !this.any_dialog_open() {
                    this.bg_count += 1;
                    cx.notify();
                }
            });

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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .child(SectionLabel::new(palette, "dialogs-section-label", tr(lang, "Диалоги")))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .flex_wrap()
                            .gap(px(sizes::GAP_X))
                            .child(open_settings)
                            .child(open_delete)
                            .child(open_prompt)
                            .child(bg_refresh),
                    ),
            );

        let result_text = match (&self.prompt_done, self.result) {
            (Some(name), _) => Some(format!("{}: {name}", tr(lang, "Название проекта"))),
            (None, Some("Проект удалён")) => {
                Some(format!("{}: {}", tr(lang, "Проект удалён"), self.delete_count))
            }
            (None, Some(key)) => Some(tr(lang, key).to_owned()),
            (None, None) => None,
        };
        let status = div()
            .h(px(sizes::STATUS_BAR_H))
            .w_full()
            .px(px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(sizes::GAP_X))
            .bg(col(palette.surface))
            .border_t_1()
            .border_color(col(palette.border))
            // Итог и счётчик — именованные узлы: их читает дерево доступности
            // (стенд проверяет значения по дампу, а не по картинке).
            .child(
                Note::at(
                    palette,
                    ElementId::from("dialogs-result"),
                    result_text.unwrap_or_else(|| tr(lang, "Диалог закрыт").to_owned()),
                )
                .into_any_element(),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(Mono::at(
                        palette,
                        ElementId::from("dialogs-bg-count"),
                        format!("{}: {}", tr(lang, "Фоновое действие"), self.bg_count),
                    ))
                    .child(Mono::decorative(palette, format!("{frames}"))),
            );

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(col(palette.bg))
            .font(typography::BODY.font())
            .text_size(typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .on_action(cx.listener(Self::refresh_all))
            .child(header)
            .child(content)
            .child(status);

        // Обычный диалог: тело — переключатель оформления; цикл Tab —
        // крестик и переключатель, начальный фокус — переключатель.
        if self.show_settings || self.settings_state.is_open() {
            let dark_switch = self.dark_switch;
            let settings_body = div()
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .child(Note::new(
                    palette,
                    "dialogs-settings-note",
                    tr(lang, "Оформление применяется сразу, без кнопки «Сохранить»."),
                ))
                .child(
                    Switch::new(palette, "dialogs-dark-switch", tr(lang, "Тёмная тема"), dark_switch)
                        .label(tr(lang, "Тёмная тема"))
                        .focus(self.focus_settings_switch.clone())
                        .on_click(cx, move |this, _window, cx| {
                            this.dark_switch = !dark_switch;
                            cx.notify();
                        }),
                );
            root = root.child(
                Dialog::new(palette, lang, "dialogs-settings", tr(lang, "Настройки"), 520.0)
                    .state(self.settings_state.clone())
                    .focus_close(self.focus_settings_close.clone())
                    .focus_cycle([self.focus_settings_switch.clone()])
                    .initial_focus(self.focus_settings_switch.clone())
                    .child(settings_body)
                    .on_close(cx, |this, _window, cx| {
                        this.show_settings = false;
                        this.result = Some("Настройки закрыты");
                        cx.notify();
                    }),
            );
        }

        // Опасное подтверждение: начальный фокус — «Отмена» (ставит
        // конструктор), действие — красная кнопка, отказы — кнопка отмены,
        // крестик, Esc и щелчок мимо одним ядром.
        if self.show_delete || self.delete_state.is_open() {
            root = root.child(
                ConfirmDialog::new(
                    palette,
                    lang,
                    "dialogs-delete",
                    tr(lang, "Удалить проект?"),
                    tr(lang, "Удалить"),
                    true,
                )
                .state(self.delete_state.clone())
                .lines([tr(lang, "Проект будет удалён без корзины"), tr(lang, "Исходный код на диске останется")])
                .focus_close(self.focus_delete_close.clone())
                .focus_cancel(self.focus_delete_cancel.clone())
                .focus_confirm(self.focus_delete_confirm.clone())
                .on_cancel(cx, |this, _window, cx| this.cancel_delete(cx))
                .on_close(cx, |this, _window, cx| this.cancel_delete(cx))
                .on_confirm(cx, |this, window, cx| this.confirm_delete(window, cx)),
            );
        }

        // Prompt: поле — сущность TextInput набора (не копия и не заглушка).
        // Enter ведёт диалог один раз и только вне IME-композиции: проба
        // спрашивает поле в момент клавиши, свой on_submit полю не вешают.
        if self.show_prompt || self.prompt_state.is_open() {
            let probe_field = self.prompt_field.clone();
            let can_submit = prompt_text_ready(&self.prompt_text.borrow());
            root = root.child(
                PromptDialog::new(
                    palette,
                    lang,
                    "dialogs-prompt",
                    tr(lang, "Переименовать проект?"),
                    tr(lang, "Сохранить"),
                )
                .state(self.prompt_state.clone())
                .input(self.prompt_field.clone(), self.focus_prompt_input.clone())
                .composing_probe(move |window, cx| {
                    probe_field.update(cx, |field, cx| {
                        field.marked_text_range(window, cx).is_some_and(|range| range.start != range.end)
                    })
                })
                .can_submit(can_submit)
                .focus_close(self.focus_prompt_close.clone())
                .focus_cancel(self.focus_prompt_cancel.clone())
                .focus_confirm(self.focus_prompt_confirm.clone())
                .on_cancel(cx, |this, _window, cx| this.cancel_prompt(cx))
                .on_close(cx, |this, _window, cx| this.cancel_prompt(cx))
                .on_confirm(cx, |this, _window, cx| this.confirm_prompt(cx)),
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
        cx.bind_keys([KeyBinding::new("f5", RefreshAll, None)]);
        apply_system_motion(cx);
        if reduced_flag {
            cx.set_reduce_motion(true);
        }

        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(tr(lang, "Диалоги").into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| {
                let weak_slot: WeakSlot = Rc::new(RefCell::new(None));
                let entity = cx.new(|cx| DialogsView::with(cx, choice, lang, Rc::clone(&weak_slot)));
                *weak_slot.borrow_mut() = Some(entity.downgrade());
                entity
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
