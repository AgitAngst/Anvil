//! Запуск программы одной точкой входа: приложение, окно, фокус, системное
//! движение и тема — из набора, без копирования этих строк в каждую программу.
//!
//! Потребителю нужно только: зависимость `anvil-gpui` (GPUI и платформа
//! приходят реэкспортом этого крейта, свои пины `gpui`/`gpui_platform`
//! потребитель не заводит), свой вид и один вызов [`run`]. Подписки на смену
//! системной темы и возврат окну фокуса, цикл Tab и «меньше движения» держит
//! обёртка [`KitRoot`]; настройки лежат глобальным состоянием приложения
//! (`KitSettings::of(cx)` в рендере, `KitSettings::update` при переключении),
//! а палитру вида даёт [`KitSettings::palette`] — один раз в рендере вида,
//! компоненты набора получают её готовую аргументом, как раньше.
//!
//! Минимальный потребитель (полный текст — `docs/bootstrap.md` у корня
//! workspace набора и живой потребитель `crates/window-example`):
//!
//! ```ignore
//! use anvil_gpui::bootstrap::{KitSettings, run};
//! use anvil_gpui::gpui::prelude::*;
//! use anvil_gpui::gpui::{div, px};
//!
//! struct View;
//! impl Render for View {
//!     fn render(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
//!         let palette = KitSettings::of(cx).palette(window);
//!         div().size_full().bg(palette.bg).child(px(0.0).to_string())
//!     }
//! }
//!
//! fn main() {
//!     run("Моя программа", KitSettings::default(), |settings, _window, cx| {
//!         cx.new(|_| View)
//!     });
//! }
//! ```

use gpui::prelude::*;
use gpui::{App, Context, Entity, SharedString, Subscription, Window, WindowBounds, WindowOptions, div, px};

use crate::a11y::{FocusNext, FocusPrev, KitFocus};
use crate::lang::{Lang, system_language};
use crate::motion::apply_system_motion;
use crate::palette::{Accent, AccentChoice, Palette};
use crate::sizes;
use crate::types::ThemeChoice;
use crate::typography;

/// Настройки вида, общие у всех программ семьи: тема, язык, акцент.
/// Аналог `CommonSettings` в `anvil-ui`; программу хранит у себя и применяет
/// один раз при запуске ([`run`]/[`install`]).
///
/// Значение по умолчанию: тема системы ([`ThemeChoice::System`]), язык
/// системы ([`system_language`]), акцент [`AccentChoice::Blue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct KitSettings {
    pub theme: ThemeChoice,
    pub language: Lang,
    pub accent: AccentChoice,
}

impl Default for KitSettings {
    fn default() -> KitSettings {
        KitSettings { theme: ThemeChoice::System, language: system_language(), accent: AccentChoice::Blue }
    }
}

impl gpui::Global for KitSettings {}

impl KitSettings {
    /// Настройки приложения сейчас: глобальное состояние, поставленное
    /// [`install`] при запуске; нет его — значения по умолчанию.
    pub fn of(cx: &App) -> KitSettings {
        if cx.has_global::<KitSettings>() { *cx.global::<KitSettings>() } else { KitSettings::default() }
    }

    /// Поставить настройки приложению (перезапись глобального состояния).
    pub fn set(cx: &mut App, settings: KitSettings) {
        cx.set_global(settings);
    }

    /// Изменить настройки на ходу и вернуть новое значение: тема и язык
    /// переключаются им в обработчиках (`cx.notify()` после — на совести вида).
    pub fn update(cx: &mut App, change: impl FnOnce(&mut KitSettings)) -> KitSettings {
        let mut settings = KitSettings::of(cx);
        change(&mut settings);
        KitSettings::set(cx, settings);
        settings
    }

    /// Применить эти настройки к приложению: глобальное состояние, цикл Tab
    /// ([`KitFocus`]) и системное «меньше движения»
    /// ([`apply_system_motion`](crate::motion::apply_system_motion)).
    pub fn apply(self, cx: &mut App) {
        install(cx, &self);
    }

    /// Акцент набора по выбору настроек.
    pub fn accent_value(self) -> Accent {
        self.accent.accent()
    }

    /// Тёмная ли тема сейчас в окне: явный выбор старше системного.
    pub fn is_dark_in_window(self, window: &Window) -> bool {
        self.theme.is_dark_in_window(window)
    }

    /// Палитра по этим настройкам для окна: то, что рендер вида передаёт
    /// компонентам набора (`Palette::new(dark, accent)` вручную не нужен).
    pub fn palette(self, window: &Window) -> Palette {
        self.palette_dark(self.is_dark_in_window(window))
    }

    /// Палитра по этим настройкам в приложении (без окна; системную тему
    /// спрашивает у платформы — в рендере дешевле [`palette`](Self::palette)).
    pub fn palette_in(self, cx: &App) -> Palette {
        self.palette_dark(self.theme.is_dark_in(cx))
    }

    /// Палитра для явно заданной темы и акцента настроек.
    pub fn palette_dark(self, dark: bool) -> Palette {
        Palette::new(dark, self.accent_value())
    }
}

/// Палитра приложения сейчас для окна — короткий путь для рендера вида:
/// `current_palette(cx, window)` вместо `KitSettings::of(cx).palette(window)`.
pub fn current_palette(cx: &App, window: &Window) -> Palette {
    KitSettings::of(cx).palette(window)
}

/// Поставить настройки на приложение и включить общий сервис набора:
/// настройки в глобальное состояние, цикл Tab ([`KitFocus::install`],
/// идемпотентно) и системное «меньше движения» ([`apply_system_motion`]).
/// Звать один раз при запуске; [`run`] делает это сам.
pub fn install(cx: &mut App, settings: &KitSettings) {
    KitSettings::set(cx, *settings);
    KitFocus::install(cx);
    apply_system_motion(cx);
}

/// Окно по умолчанию: заголовок и размеры набора (`1440×900`, минимум
/// `1040×640` из [`sizes`]), центрированное, обычный заголовок окна.
/// Размеры своей программы — поля структуры или `WindowConfig { width, .. }`.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: SharedString,
    pub width: f32,
    pub height: f32,
    pub min_width: f32,
    pub min_height: f32,
}

impl Default for WindowConfig {
    fn default() -> WindowConfig {
        WindowConfig {
            title: SharedString::default(),
            width: sizes::WINDOW_W,
            height: sizes::WINDOW_H,
            min_width: sizes::WINDOW_MIN_W,
            min_height: sizes::WINDOW_MIN_H,
        }
    }
}

impl WindowConfig {
    /// Конфиг по умолчанию с заголовком окна.
    pub fn new(title: impl Into<SharedString>) -> WindowConfig {
        WindowConfig { title: title.into(), ..WindowConfig::default() }
    }

    /// `WindowOptions` GPUI по этому конфигу: центрированные границы,
    /// минимальный размер и заголовок — как открывали примеры набора.
    pub fn options(&self, cx: &App) -> WindowOptions {
        let bounds = gpui::Bounds::centered(None, gpui::size(px(self.width), px(self.height)), cx);
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some(self.title.clone()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_min_size: Some(gpui::size(px(self.min_width), px(self.min_height))),
            ..Default::default()
        }
    }
}

/// `WindowOptions` окна по умолчанию с заголовком — для программ, которые
/// открывают окно сами через `cx.open_window`, а не через [`run`].
pub fn window_options(title: impl Into<SharedString>, cx: &App) -> WindowOptions {
    WindowConfig::new(title).options(cx)
}

/// Корень окна программы: обёртка набора вокруг вида потребителя.
///
/// Держит свои подписки (смена системной темы — только пока выбор
/// `System`; возврат окну фокуса — перечитать «меньше движения» сейчас),
/// обработчики действий Tab-цикла ([`FocusNext`]/[`FocusPrev`] →
/// `window.focus_next(cx)`/`focus_prev(cx)`) и базовый вид корня (фон
/// палитры, шрифт и размер текста набора). Вид потребителя ставит только
/// своё содержимое; тему и палитру в рендере берёт из
/// [`KitSettings::of(cx)`](KitSettings::of).
pub struct KitRoot<V: gpui::Render + 'static> {
    inner: Entity<V>,
    appearance: Option<Subscription>,
    activation: Option<Subscription>,
}

impl<V: gpui::Render + 'static> KitRoot<V> {
    pub fn new(inner: Entity<V>) -> KitRoot<V> {
        KitRoot { inner, appearance: None, activation: None }
    }

    /// Вид потребителя внутри обёртки.
    pub fn inner(&self) -> &Entity<V> {
        &self.inner
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

impl<V: gpui::Render + 'static> gpui::Render for KitRoot<V> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        if self.appearance.is_none() {
            // Подписка одна на приложение, выбор темы читается из настроек
            // каждый раз: явная тема старше системной и перерисовки не просит.
            self.appearance = Some(cx.observe_window_appearance(window, |_, _window, cx| {
                if KitSettings::of(cx).theme.follows_system() {
                    cx.notify();
                }
            }));
        }
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |_, window, cx| {
                if window.is_window_active() {
                    if std::env::var_os("ANVIL_GPUI_DEBUG").is_some() {
                        eprintln!("apply_system_motion_now (window activated)");
                    }
                    crate::motion::apply_system_motion_now(cx);
                }
            }));
        }
        let palette = KitSettings::of(cx).palette(window);
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette.bg)
            .font(typography::BODY.font())
            .text_size(typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .child(self.inner.clone())
    }
}

/// Открыть окно программы в уже запущенном приложении: [`install`] настроек,
/// окно по [`WindowConfig::options`], вид потребителя в обёртке [`KitRoot`],
/// `cx.activate(true)` — как в примерах набора до bootstrap. Возвращает задачу
/// `cx.open_window` (вызывающий решает, глушить ли ошибку журналом —
/// `Task::detach_and_log_err`).
pub fn open_kit_window<V>(
    cx: &mut App,
    config: WindowConfig,
    settings: KitSettings,
    make_view: impl FnOnce(KitSettings, &mut Window, &mut App) -> Entity<V> + 'static,
) -> gpui::Task<gpui::Result<gpui::WindowHandle<KitRoot<V>>>>
where
    V: gpui::Render + 'static,
{
    install(cx, &settings);
    let options = config.options(cx);
    let result = cx.open_window(options, move |window, cx| {
        let inner = make_view(settings, window, cx);
        cx.new(|_| KitRoot::new(inner))
    });
    cx.activate(true);
    result
}

/// Запустить программу: платформа набора (`gpui_platform::application`),
/// [`install`] настроек, одно окно по умолчанию с заголовком `title` и вид
/// из `make_view` (ему настройки передаются готовыми — копия вида берёт их
/// в конструктор, дальше читает из `KitSettings::of(cx)`).
pub fn run<V>(
    title: impl Into<SharedString>,
    settings: KitSettings,
    make_view: impl FnOnce(KitSettings, &mut Window, &mut App) -> Entity<V> + 'static,
) where
    V: gpui::Render + 'static,
{
    run_with(WindowConfig::new(title), settings, make_view);
}

/// То же, что [`run`], но окно — свой [`WindowConfig`] (размер, минимум).
pub fn run_with<V>(
    config: WindowConfig,
    settings: KitSettings,
    make_view: impl FnOnce(KitSettings, &mut Window, &mut App) -> Entity<V> + 'static,
) where
    V: gpui::Render + 'static,
{
    gpui_platform::application().run(move |cx: &mut App| {
        open_kit_window(cx, config, settings, make_view).detach_and_log_err(cx);
    });
}

/// Запуск с настройками по умолчанию ([`KitSettings::default`]: системные
/// тема и язык, синий акцент) — точка входа программы без своих настроек.
pub fn run_default<V>(
    title: impl Into<SharedString>,
    make_view: impl FnOnce(KitSettings, &mut Window, &mut App) -> Entity<V> + 'static,
) where
    V: gpui::Render + 'static,
{
    run(title, KitSettings::default(), make_view);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_system_theme_and_blue_accent() {
        let settings = KitSettings::default();
        assert_eq!(settings.theme, ThemeChoice::System);
        assert_eq!(settings.accent, AccentChoice::Blue);
        assert_eq!(settings.accent_value(), Accent::BLUE);
        assert!(matches!(settings.language, Lang::Ru | Lang::En));
    }

    #[test]
    fn explicit_theme_wins_in_palette() {
        let light = KitSettings { theme: ThemeChoice::Light, ..KitSettings::default() };
        assert!(!light.palette_dark(false).dark);
        // Явный выбор старше системного в обе стороны; акцент настроек — в палитре.
        assert!(!light.theme.is_dark(true));
        let dark_settings = KitSettings { theme: ThemeChoice::Dark, ..light };
        assert!(dark_settings.theme.is_dark(false));
        let dark = dark_settings.palette_dark(true);
        assert!(dark.dark);
        assert_eq!(dark.accent, Accent::BLUE.dark.fill);
    }

    #[test]
    fn window_config_defaults_match_sizes() {
        let config = WindowConfig::new("Моя программа");
        assert_eq!(config.title.as_ref(), "Моя программа");
        assert_eq!((config.width, config.height), (sizes::WINDOW_W, sizes::WINDOW_H));
        assert_eq!((config.min_width, config.min_height), (sizes::WINDOW_MIN_W, sizes::WINDOW_MIN_H));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn settings_round_trip_through_json() {
        let settings = KitSettings { theme: ThemeChoice::Dark, language: Lang::Ru, accent: AccentChoice::Violet };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(json, r#"{"theme":"dark","language":"ru","accent":"violet"}"#);
        assert_eq!(serde_json::from_str::<KitSettings>(&json).unwrap(), settings);
        // Отсутствующие поля — значения по умолчанию (как `CommonSettings` в `anvil-ui`).
        let partial: KitSettings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(partial.theme, ThemeChoice::Light);
        assert_eq!(partial.accent, AccentChoice::Blue);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn theme_choice_and_lang_serde_are_lowercase() {
        assert_eq!(serde_json::to_string(&ThemeChoice::System).unwrap(), r#""system""#);
        assert_eq!(serde_json::to_string(&Lang::En).unwrap(), r#""en""#);
        assert_eq!(serde_json::from_str::<ThemeChoice>(r#""dark""#).unwrap(), ThemeChoice::Dark);
        assert_eq!(serde_json::from_str::<Lang>(r#""ru""#).unwrap(), Lang::Ru);
    }
}
