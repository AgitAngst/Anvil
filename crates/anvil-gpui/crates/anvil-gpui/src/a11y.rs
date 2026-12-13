//! Доступность по построению. В GPUI 0.3 нет автоматической семантики:
//! приложение само ставит роли, имена и остановки Tab (проверено стендом
//! `gpui/windows-probe`), поэтому набор не даёт создать интерактивный элемент
//! без роли и имени молча.
//!
//! Правило: имя — обязательный аргумент конструктора компонента; `id`, роль,
//! фокус и остановка Tab ставит конструктор. Декоративное помечается явно
//! ([`Semantics::decorative`]) и не попадает ни в дерево, ни в цикл Tab.

use gpui::prelude::*;
use gpui::{App, Div, FocusHandle, KeyBinding, Role, Stateful, actions};

actions!(anvil_gpui_focus, [FocusNext, FocusPrev]);

/// Семантика элемента: интерактивный с именем или явно декоративный.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Semantics {
    /// Интерактивный: `id` узла и имя для диктора (непустое).
    Interactive {
        /// Идентификатор узла; без него узел не попадает в дерево.
        id: &'static str,
        /// Имя для диктора; у кнопки-значка оно же — подсказка.
        name: &'static str,
    },
    /// Декоративный: не узел дерева, не остановка Tab. Пометка видна в коде.
    Decorative,
}

impl Semantics {
    /// Интерактивная семантика: единственный способ получить узел с ролью.
    pub fn interactive(id: &'static str, name: &'static str) -> Semantics {
        debug_assert!(!name.is_empty(), "интерактивный элемент без имени: {id}");
        Semantics::Interactive { id, name }
    }

    /// Явная декоративность.
    pub fn decorative() -> Semantics {
        Semantics::Decorative
    }

    /// Имя для диктора, если элемент интерактивный.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Semantics::Interactive { name, .. } => Some(name),
            Semantics::Decorative => None,
        }
    }

    /// Идентификатор узла, если элемент интерактивный.
    pub fn id(self) -> Option<&'static str> {
        match self {
            Semantics::Interactive { id, .. } => Some(id),
            Semantics::Decorative => None,
        }
    }
}

/// Ручка фокуса с остановкой Tab. Ставится на ручке, а не на элементе:
/// `.tab_stop(true)` рядом с `track_focus` в GPUI 0.3 молча не работает.
/// Ручку хранят в состоянии вида, иначе фокус теряется между кадрами.
pub fn tab_stop_handle(cx: &App) -> FocusHandle {
    cx.focus_handle().tab_stop(true)
}

/// Общий цикл Tab на приложение: один раз при старте. Порядок задают остановки
/// ([`tab_stop_handle`]); обработчики действий ставит корневой элемент вида
/// (`on_action` с `FocusNext`/`FocusPrev` → `window.focus_next(cx)`).
pub fn install_tab_cycle(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("tab", FocusNext, None), KeyBinding::new("shift-tab", FocusPrev, None)]);
}

/// Применить кнопочную семантику к уже созданному узлу с `id`:
/// роль, имя, фокус. Остановку Tab несёт ручка ([`tab_stop_handle`]).
pub fn button_semantics(element: Stateful<Div>, name: &str, focus: &FocusHandle) -> Stateful<Div> {
    debug_assert!(!name.is_empty(), "кнопка без имени для диктора");
    element.role(Role::Button).aria_label(name.to_owned()).focusable().track_focus(focus)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantics_are_explicit() {
        let button = Semantics::interactive("save", "Сохранить");
        assert_eq!(button.name(), Some("Сохранить"));
        assert_eq!(button.id(), Some("save"));
        let deco = Semantics::decorative();
        assert_eq!(deco.name(), None);
        assert_eq!(deco.id(), None);
    }
}
