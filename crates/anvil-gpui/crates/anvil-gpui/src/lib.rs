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
/// и версию крейта не пинит сам — пин держит манифест этого крейта.
pub use gpui;
/// Реэкспорт платформенного бэкенда (desktop-фичи: `font-kit`, `wayland`,
/// `x11` — из манифеста этого крейта): точка входа [`application`] и платформа
/// приходят потребителю отсюда, отдельная зависимость ему не нужна.
pub use gpui_platform;
/// Точка входа приложения платформы — для случаев мимо [`bootstrap::run`].
pub use gpui_platform::application;

pub mod a11y;
pub mod appicon;
pub mod bootstrap;
pub mod buttons;
pub mod chips;
pub mod choice;
pub mod chrome;
pub mod controls;
pub mod dialog;
pub mod family;
pub mod fields;
pub mod help;
pub mod icons;
pub mod input;
pub mod kbd;
pub mod lang;
pub mod menu;
pub mod motion;
pub mod palette;
pub mod progress;
pub mod rows;
pub mod rows_ext;
pub mod select;
pub mod sizes;
pub mod slider;
pub mod split_button;
pub mod surfaces;
pub mod switch;
pub mod taskbar;
pub mod text;
pub mod toast;
pub mod types;
pub mod typography;
/// Обои — только с фичей `wallpaper` (по умолчанию выключена: модуль тянет
/// path-зависимость на `anvil-wallpaper`, ядро набора самодостаточно).
#[cfg(feature = "wallpaper")]
pub mod wallpaper;
pub mod widgets_container;
pub mod window;

pub use a11y::{FocusNext, FocusPrev, KitFocus, focus_ring, focus_ring_style};
pub use appicon::{IconData, icon_data, rgba};
pub use bootstrap::{
    CLIENT_TITLEBAR_H, KitRoot, KitSettings, WindowConfig, current_palette, install, open_kit_window, run, run_default,
    run_with, window_options,
};
pub use buttons::{Button, IconButton};
pub use chips::{
    Chain, ChainNode, ItemMark, MarkStack, RunningChip, SourceChip, fill_rect, mark_colors, paint_mark,
    running_chip_name,
};
pub use choice::{Segmented, SegmentedOption, TabOption, Tabs};
pub use chrome::{
    About, AboutAction, AppInfo, AppMark, Brand, CommonSettings, CommonSettingsSection, SettingRow, SidePanel,
    StatusBar, TopBar, clear_color, clear_color_in, clear_color_of,
};
/// Высоты полос под именами egui-набора (`chrome::TOP_BAR`/`STATUS_BAR` там,
/// `sizes::TOP_BAR_H`/`STATUS_BAR_H` здесь) — реэкспорт для программ-мигрантов.
pub use chrome::{STATUS_BAR, TOP_BAR};
pub use controls::{ErrorLine, EvenTabOption, EvenTabs, NamedTextField, TextAction, WarningLine};
pub use dialog::{ConfirmDialog, Dialog, DialogState, PromptDialog, install_key_guard, prompt_text_ready};
pub use family::{MARKS, Mark, mark_of, neutral};
pub use fields::{FieldRow, HotkeyField, KeyHints, key_hints_name};
pub use help::{
    HelpItem, HelpPanel, help_item_of_focus, help_layout, help_move, help_panel_width, help_rows_height,
    help_visible_rows,
};
pub use icons::Icon;
pub use input::TextInput;
pub use kbd::{Kbd, KbdCombo};
pub use lang::{Lang, language, set_language, system_language, tr, tr_ctx};
pub use menu::{Menu, MenuAlign, MenuEntry, MenuItem, MenuScrim, MenuState, focus_edge_item_scrolled, menu_width};
pub use motion::MotionPref;
pub use motion::widgets::{ChangedHighlight, Enter, LiveDot, ResultMark, Reveal, Shake, Skeleton, TypingDots};
pub use palette::{
    Accent, AccentChoice, CustomAccent, Palette, SystemColors, accent, choose, palette_override, set_accent,
    set_palette_override, system_high_contrast,
};
pub use progress::{Progress, Spinner};
pub use rows::{ListRow, NavItem, NavRowOption, NavRows};
pub use rows_ext::{
    DigitMark, ExpandMark, MaskKind, MaskSpec, RasterIcon, RowDensity, RowVariant, row_accessible_name,
};
pub use select::{Select, SelectOption, focus_open_item};
pub use slider::{Slider, SliderFill, SliderState};
pub use split_button::{SplitActivation, SplitButton};
pub use surfaces::{GroupSurface, InsetDivider, RowDivider, StatusSecondLine, SurfaceFrame, surface_border};
pub use switch::{Switch, Toggle};
pub use text::{Badge, CardTitle, Dot, Mono, Note, SectionLabel, Title};
pub use toast::{ToastId, ToastLayer, Toasts};
pub use types::{
    ContrastChoice, Kind, ThemeChoice, ThemeKind, Tone, appearance_is_dark, observe_system_theme, system_dark,
};
/// Полужирная роль/семейство под именами egui-набора (`theme::semibold(size)`,
/// `theme::SEMIBOLD`) — см. модуль [`typography`].
pub use typography::{SEMIBOLD, semibold};
pub use widgets_container::{Banner, Card, Divider, EmptyState, card_frame_style};
pub use window::{
    WindowApplyError, Zoom, apply_initial, apply_zoom, clamp_size_f32, fit_height_size, resize_to_fit_height,
    resize_window, set_always_on_top, set_skip_taskbar, set_window_bounds, set_window_icon,
};
