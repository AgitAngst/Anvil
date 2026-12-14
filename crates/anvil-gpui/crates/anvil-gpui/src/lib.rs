//! Набор компонентов `anvil-gpui` для GPUI 0.3.0 — отдельная линия `gpui-kit-v*`.
//!
//! Основа набора: типографика и размеры из `docs/STYLE.md`, основные типы
//! (тема, тон, вид кнопки), обязательная доступность в API (`a11y`) и реэкспорт
//! трёх подмодулей, которые поставляют отдельные изменения: палитра
//! ([`palette`]), локализация ([`lang`]) и движение ([`motion`]).
//!
//! Точка входа программы-потребителя — [`bootstrap::run`]: приложение, окно,
//! цикл Tab, системное движение и тема из настроек ([`KitSettings`]) ставит
//! набор; свои пины `gpui`/`gpui_platform` потребитель не заводит — оба
//! крейта реэкспортируются ниже ([`gpui`], [`gpui_platform`]). Минимальный
//! потребитель на ~20 строк — `docs/bootstrap.md` у корня workspace набора,
//! живой пример без прямых зависимостей от GPUI — `crates/window-example`.
//!
//! Границы и замысел — `docs/GPUI-KIT.md`. Крейт живёт отдельным workspace со
//! своим `Cargo.lock` и закреплённым toolchain stable 1.100.1.

/// Реэкспорт GPUI: потребитель берёт типы (`App`, `Window`, `div`, …) здесь
/// и версию крейта не пинит сам — пин держит workspace набора.
pub use gpui;
/// Реэкспорт платформенного бэкенда (desktop-фичи: `font-kit`, `wayland`,
/// `x11` — из workspace набора): точка входа [`application`] и платформа
/// приходят потребителю отсюда, отдельная зависимость ему не нужна.
pub use gpui_platform;
/// Точка входа приложения платформы — для случаев мимо [`bootstrap::run`].
pub use gpui_platform::application;

pub mod a11y;
pub mod bootstrap;
pub mod buttons;
pub mod choice;
pub mod chrome;
pub mod dialog;
pub mod icons;
pub mod input;
pub mod kbd;
pub mod lang;
pub mod menu;
pub mod motion;
pub mod palette;
pub mod progress;
pub mod rows;
pub mod select;
pub mod sizes;
pub mod split_button;
pub mod switch;
pub mod text;
pub mod toast;
pub mod types;
pub mod typography;

pub use a11y::{FocusNext, FocusPrev, KitFocus, focus_ring, focus_ring_style};
pub use bootstrap::{
    KitRoot, KitSettings, WindowConfig, current_palette, install, open_kit_window, run, run_default, run_with,
    window_options,
};
pub use buttons::{Button, IconButton};
pub use choice::{Segmented, SegmentedOption, TabOption, Tabs};
pub use chrome::{SidePanel, StatusBar, TopBar};
pub use dialog::{ConfirmDialog, Dialog, DialogState, PromptDialog, install_key_guard, prompt_text_ready};
pub use icons::Icon;
pub use input::TextInput;
pub use kbd::{Kbd, KbdCombo};
pub use lang::{Lang, system_language, tr};
pub use menu::{Menu, MenuAlign, MenuEntry, MenuItem, MenuScrim, MenuState, focus_edge_item_scrolled, menu_width};
pub use palette::{Accent, AccentChoice, Palette};
pub use progress::{Progress, Spinner};
pub use rows::{ListRow, NavItem, NavRowOption, NavRows};
pub use select::{Select, SelectOption, focus_open_item};
pub use split_button::{SplitActivation, SplitButton};
pub use switch::{Switch, Toggle};
pub use text::{Badge, CardTitle, Dot, Mono, Note, SectionLabel, Title};
pub use toast::{ToastId, ToastLayer, Toasts};
pub use types::{Kind, ThemeChoice, Tone, appearance_is_dark, observe_system_theme, system_dark};
