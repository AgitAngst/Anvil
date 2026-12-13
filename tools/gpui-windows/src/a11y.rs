//! Вид доступности: роли, имена, Tab-цикл, Invoke — и самопроверка дерева UIA.

use std::time::Duration;

use gpui::prelude::*;
use gpui::{accesskit::ActionData, actions, div, App, Context, FocusHandle, KeyBinding, Role, Stateful, Window};

actions!(gpui_windows_probe, [FocusNext, FocusPrev]);

/// Итог режима `--a11y` для кода выхода.
#[derive(Default)]
pub struct Verdict {
    pub done: bool,
    pub failures: Vec<String>,
}

pub type VerdictHandle = std::sync::Arc<std::sync::Mutex<Verdict>>;

/// Общее состояние вида и журнала проверки (доступен из `--a11y`).
pub struct A11yView {
    pub events: State,
    pub count_focus: FocusHandle,
    pub field: FocusHandle,
    pub field_text: String,
    pub counter: i32,
    pub current_row: usize,
}

#[derive(Default)]
pub struct State {
    pub invoke_seen: bool,
    pub focus_seen: bool,
    pub tab_seen: bool,
    pub tree_first: Option<String>,
    pub tree_second: Option<String>,
    pub failures: Vec<String>,
    pub lines: Vec<String>,
}

impl State {
    pub fn line(&mut self, text: impl Into<String>) {
        let text = text.into();
        println!("{text}");
        self.lines.push(text);
    }

    pub fn pass(&mut self, name: &str, ok: bool) {
        if ok {
            self.line(format!("PASS {name}"));
        } else {
            self.line(format!("FAIL {name}"));
            self.failures.push(name.to_owned());
        }
    }
}

impl A11yView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.bind_keys([KeyBinding::new("tab", FocusNext, None), KeyBinding::new("shift-tab", FocusPrev, None)]);
        Self {
            events: State::default(),
            count_focus: cx.focus_handle().tab_stop(true),
            field: cx.focus_handle().tab_stop(true),
            field_text: String::new(),
            counter: 0,
            current_row: 0,
        }
    }

    fn record(&mut self, cx: &mut Context<Self>, text: impl Into<String>) {
        self.events.line(text);
        cx.notify();
    }

    /// Обработчик действия диктора: обёртка над `WeakEntity`, как требует `on_a11y_action`.
    fn a11y_handler<F>(cx: &mut Context<Self>, mut f: F) -> impl FnMut(Option<&ActionData>, &mut Window, &mut App)
    where
        F: FnMut(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    {
        let view = cx.entity().downgrade();
        move |_data, window, cx| {
            let _ = view.update(cx, |view, cx| f(view, window, cx));
        }
    }

    fn button(&self, id: &'static str, label: &'static str, focus: &FocusHandle) -> Stateful<gpui::Div> {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .focusable()
            .track_focus(focus)
            .tab_stop(true)
            .px_3()
            .py_1p5()
            .rounded_md()
            .cursor_pointer()
            .bg(gpui::rgb(0x4a6fa5))
            .text_color(gpui::rgb(0xffffff))
            .child(label)
    }
}

impl Render for A11yView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field_focus = self.field.clone();
        let field_text = if self.field_text.is_empty() { "—".to_owned() } else { self.field_text.clone() };
        let rows: Vec<&'static str> = vec!["Строка 1", "Строка 2", "Строка 3"];
        let mut list = div().id("a11y-list").role(Role::List).aria_label("Список строк").flex().flex_col().gap_1();
        for (n, name) in rows.iter().enumerate() {
            list = list.child(
                div()
                    .id(("a11y-row", n))
                    .role(Role::ListItem)
                    .aria_label(*name)
                    .aria_selected(n == self.current_row)
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(gpui::rgb(0x2b2f36))
                    .child(*name),
            );
        }

        div()
            .id("a11y-root")
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(gpui::rgb(0x202226))
            .text_color(gpui::rgb(0xf2f2f2))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| {
                this.events.tab_seen = true;
                window.focus_next(cx);
                let focused = window.focused(cx).map(|handle| format!("{handle:?}"));
                this.record(cx, format!("a11y: Tab → следующий, в фокусе {focused:?}"));
            }))
            .on_action(cx.listener(|this, _: &FocusPrev, window, cx| {
                this.events.tab_seen = true;
                window.focus_prev(cx);
                this.record(cx, "a11y: Shift+Tab → предыдущий".to_owned());
            }))
            .child(
                div()
                    .id("a11y-heading")
                    .role(Role::Heading)
                    .aria_label("Доступность: стенд")
                    .text_xl()
                    .child("Доступность: стенд"),
            )
            .child(
                self.button("a11y-count", "Счёт", &self.count_focus)
                    .on_a11y_action(
                        gpui::AccessibleAction::Click,
                        Self::a11y_handler(cx, |this, _window, cx| {
                            this.events.invoke_seen = true;
                            this.counter += 1;
                            this.record(cx, format!("a11y: Invoke → Счёт = {}", this.counter));
                        }),
                    )
                    .on_a11y_action(
                        gpui::AccessibleAction::Focus,
                        Self::a11y_handler(cx, |this, _window, cx| {
                            this.events.focus_seen = true;
                            this.record(cx, "a11y: фокус от диктора на «Счёт»".to_owned());
                        }),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.counter += 1;
                        this.record(cx, format!("клик: Счёт = {}", this.counter));
                    })),
            )
            .child(
                div()
                    .id("a11y-name")
                    .role(Role::TextInput)
                    .aria_label("Имя")
                    .aria_value(field_text.clone())
                    .focusable()
                    .track_focus(&field_focus)
                    .tab_stop(true)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(gpui::rgb(0x2b2f36))
                    .child(format!("Имя: {field_text}"))
                    .on_a11y_action(
                        gpui::AccessibleAction::Focus,
                        Self::a11y_handler(cx, |this, _window, cx| {
                            this.events.focus_seen = true;
                            this.record(cx, "a11y: фокус от диктора на «Имя»".to_owned());
                        }),
                    )
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                        if let Some(text) = event.keystroke.key_char.as_deref() {
                            if text.chars().count() == 1 && text != "\t" {
                                this.field_text.push_str(text);
                                this.record(cx, format!("ввод: «{}»", this.field_text));
                                window.refresh();
                            }
                        }
                        cx.notify();
                    })),
            )
            .child(list)
            // Контроль: тот же вид кнопки без роли, имени и Tab-остановки.
            .child(
                div().id("a11y-plain").px_3().py_1p5().rounded_md().bg(gpui::rgb(0x3a3f47)).child("Кнопка без ролей"),
            )
            .child(div().text_sm().child(format!(
                "счёт: {} · строк: {} · ввод: {field_text}",
                self.counter,
                rows.len()
            )))
    }
}

/// Дерево доступности окна для `--a11y`: печатает и сверяет ожидаемые имена и роли.
pub fn snapshot_tree(view: &mut A11yView, window: &mut Window, tag: &str) {
    let json = window.debug_a11y_tree_json().unwrap_or_else(|| "<нет дерева>".to_owned());
    println!("a11y: дерево ({tag}), {json}");
    if view.events.tree_first.is_none() {
        view.events.tree_first = Some(json);
    } else {
        view.events.tree_second = Some(json);
    }
}

/// Проверки дерева: имена, роли, отсутствие контрольного элемента без ролей.
pub fn check_tree(state: &mut State, json: &str) {
    for (name, needle) in [
        ("кнопка «Счёт» с ролью Button", "Счёт"),
        ("поле «Имя» с ролью TextInput", "Имя"),
        ("строка списка «Строка 1»", "Строка 1"),
    ] {
        state.pass(name, json.contains(needle));
    }
    for (name, needle) in [("роль Button", "Button"), ("роль TextInput", "TextInput"), ("роль ListItem", "ListItem")]
    {
        state.pass(name, json.contains(needle));
    }
    state.pass("контроль без ролей отсутствует в дереве", !json.contains("Кнопка без ролей"));
    state.pass("в дереве две Tab-остановки", json.contains("\"tab_stop_count\": 2"));
}

pub const A11Y_WINDOW: Duration = Duration::from_secs(15);
