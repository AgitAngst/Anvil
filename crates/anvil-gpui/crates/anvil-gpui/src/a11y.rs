//! Доступность по построению. В GPUI 0.3 нет автоматической семантики:
//! приложение само ставит роли, имена и остановки Tab (проверено стендом
//! `gpui/windows-probe`), поэтому набор не даёт создать интерактивный элемент
//! без роли и имени молча.
//!
//! Правило: имя — обязательный аргумент конструктора компонента; `id`, роль,
//! фокус и остановка Tab ставит конструктор. Декоративное помечается явно
//! ([`Semantics::decorative`]) и не попадает ни в дерево, ни в цикл Tab.

use gpui::prelude::*;
use gpui::{App, Div, FocusHandle, InteractiveElement, KeyBinding, Role, Stateful, StyleRefinement, actions};

use crate::palette::Palette;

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

/// Маркер «цикл Tab уже поставлен на это приложение» в глобальном состоянии
/// GPUI (тот же приём, что `MotionState` в `motion`). Один маркер — общий для
/// [`KitFocus::install`] и [`install_tab_cycle`], поэтому пара вызовов в любом
/// порядке и повторные вызовы регистрацию не дублируют.
struct TabCycleInstalled;

impl gpui::Global for TabCycleInstalled {}

/// Привязки цикла Tab: `tab` — следующий, `shift-tab` — предыдущий, без
/// контекста (цикл работает в любом окне приложения). Порядок задают
/// остановки ([`tab_stop_handle`]), а не список привязок.
fn tab_cycle_bindings() -> [KeyBinding; 2] {
    [KeyBinding::new("tab", FocusNext, None), KeyBinding::new("shift-tab", FocusPrev, None)]
}

/// Общий цикл Tab на приложение: один раз при старте. Идемпотентно: повторный
/// вызов (или вызов после [`KitFocus::install`]) ничего не регистрирует.
/// Обработчики действий ставит корневой элемент вида (`on_action` с
/// `FocusNext`/`FocusPrev` → `window.focus_next(cx)`/`focus_prev(cx)`).
pub fn install_tab_cycle(cx: &mut App) {
    if cx.has_global::<TabCycleInstalled>() {
        return;
    }
    cx.set_global(TabCycleInstalled);
    cx.bind_keys(tab_cycle_bindings());
}

/// Фокус и Tab-цикл набора — точка входа дизайна §3.2 (`docs/GPUI-KIT.md`).
///
/// `install` ставит на приложение привязки `tab`/`shift-tab` ([`FocusNext`]/
/// [`FocusPrev`]); обработчики на корневом элементе вида зовут
/// `window.focus_next(cx)`/`focus_prev(cx)`. Это та же регистрация, что
/// [`install_tab_cycle`], и маркер у них общий: ставить можно любой из двух,
/// но не нужно оба — второй вызов станет no-op.
pub struct KitFocus;

impl KitFocus {
    /// Поставить цикл Tab на приложение (один раз при старте, идемпотентно).
    pub fn install(cx: &mut App) {
        install_tab_cycle(cx);
    }
}

/// Стиль видимой рамки фокуса: рамка 2 px токена `accent_text` (как `focus_ring`
/// в `anvil-ui` и `docs/STYLE.md` §8; новых цветов не вводит). Отдельная
/// функция, чтобы стиль можно было проверить тестом без окна.
pub fn focus_ring_style(palette: &Palette) -> StyleRefinement {
    let accent_text: gpui::Hsla = palette.accent_text.into();
    StyleRefinement::default().border_2().border_color(accent_text)
}

/// Применить видимую рамку фокуса ([`focus_ring_style`]) к интерактивному
/// элементу: работает на `Div` и на `Stateful<Div>` — на обоих видах, которыми
/// собирают компоненты набора. Вызывать один раз после `track_focus`: GPUI
/// хранит один стиль `focus_visible`, повторный вызов его заменит.
pub fn focus_ring<E: InteractiveElement>(element: E, palette: &Palette) -> E {
    let palette = *palette;
    element.focus_visible(move |_| focus_ring_style(&palette))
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

    #[test]
    fn tab_cycle_bindings_are_tab_and_shift_tab() {
        let bindings = tab_cycle_bindings();
        assert_eq!(bindings.len(), 2);

        let next = &bindings[0];
        assert!(next.action().partial_eq(&FocusNext));
        assert!(!next.action().partial_eq(&FocusPrev));
        assert_eq!(next.match_keystrokes(&[gpui::Keystroke::parse("tab").unwrap()]), Some(false));
        assert!(next.predicate().is_none());

        let prev = &bindings[1];
        assert!(prev.action().partial_eq(&FocusPrev));
        assert!(!prev.action().partial_eq(&FocusNext));
        assert_eq!(prev.match_keystrokes(&[gpui::Keystroke::parse("shift-tab").unwrap()]), Some(false));
        assert!(prev.predicate().is_none());
    }

    #[test]
    fn focus_ring_style_is_accent_text_at_2px_on_every_theme_and_accent() {
        use gpui::{AbsoluteLength, px};

        for dark in [true, false] {
            for accent in crate::palette::Accent::ALL {
                let palette = Palette::new(dark, accent);
                let style = focus_ring_style(&palette);
                assert_eq!(style.border_color, Some(palette.accent_text.into()), "{accent:?} dark={dark}");
                let edge = Some(AbsoluteLength::Pixels(px(2.0)));
                assert_eq!(style.border_widths.top, edge, "{accent:?} dark={dark}");
                assert_eq!(style.border_widths.right, edge, "{accent:?} dark={dark}");
                assert_eq!(style.border_widths.bottom, edge, "{accent:?} dark={dark}");
                assert_eq!(style.border_widths.left, edge, "{accent:?} dark={dark}");
            }
        }
    }

    #[test]
    fn focus_ring_applies_to_div_and_stateful() {
        let palette = Palette::new(true, crate::palette::Accent::VIOLET);
        let _plain = focus_ring(gpui::div(), &palette);
        let _stateful = focus_ring(gpui::div().id("save"), &palette);
    }
}
