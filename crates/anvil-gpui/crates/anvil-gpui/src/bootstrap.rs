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
use gpui::{
    App, Context, Div, ElementId, Entity, SharedString, Subscription, Window, WindowBounds, WindowControlArea,
    WindowOptions, div, px,
};

use std::path::PathBuf;

use crate::a11y::{FocusNext, FocusPrev, KitFocus};
use crate::icons::Icon;
use crate::lang::{Lang, system_language};
use crate::motion::{apply_system_motion, set_reduced};
use crate::palette::{Accent, AccentChoice, CustomAccent, Palette};
use crate::sizes;
use crate::types::{ContrastChoice, ThemeChoice, ThemeKind};
use crate::typography;
use crate::window::Zoom;

/// Настройки вида, общие у всех программ семьи: тема, язык, акцент.
/// Аналог `CommonSettings` в `anvil-ui`; программу хранит у себя и применяет
/// один раз при запуске ([`run`]/[`install`]).
///
/// Значение по умолчанию: тема системы ([`ThemeChoice::System`]), язык
/// системы ([`system_language`]), акцент [`AccentChoice::Blue`], масштаб
/// интерфейса 100 % ([`Zoom::P100`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct KitSettings {
    pub theme: ThemeChoice,
    pub language: Lang,
    pub accent: AccentChoice,
    /// Контраст: по умолчанию ([`ContrastChoice::System`]) — системный флаг ОС;
    /// ручные контрастные варианты старше и темы, и флага.
    pub contrast: ContrastChoice,
    /// Произвольный акцент программы ([`CustomAccent`], напр. `magenta()`):
    /// задан — старше пресетного `accent`; `None` — пресет, как раньше.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub custom_accent: Option<CustomAccent>,
    /// Ручное «меньше движения» ([`set_reduced`](crate::motion::set_reduced)):
    /// задан — старше системного флага; `None` — решает система.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub reduced_motion: Option<bool>,
    /// Масштаб интерфейса (100/125/150 %): текущий масштаб приложения.
    /// Вид читает его в рендере и пересчитывает свои размеры
    /// ([`Zoom::scaled`](crate::window::Zoom::scaled)); размер окна в рантайме
    /// меняет [`apply_zoom`](crate::window::apply_zoom).
    pub zoom: Zoom,
}

impl Default for KitSettings {
    fn default() -> KitSettings {
        KitSettings {
            theme: ThemeChoice::System,
            language: system_language(),
            accent: AccentChoice::Blue,
            contrast: ContrastChoice::System,
            custom_accent: None,
            reduced_motion: None,
            zoom: Zoom::P100,
        }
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

    /// Акцент набора по выбору настроек: произвольный задан — он, иначе пресет.
    pub fn accent_value(self) -> Accent {
        self.custom_accent.map(|custom| custom.accent()).unwrap_or_else(|| self.accent.accent())
    }

    /// Итоговая тема с контрастом для системной светлоте/темноте окна:
    /// ручной контрастный вариант старше [`ThemeChoice`], `System`/`HighContrast`
    /// следуют системному флагу контраста ОС ([`system_high_contrast`](crate::palette::system_high_contrast)).
    pub fn theme_kind_in_window(self, window: &Window) -> ThemeKind {
        self.contrast.resolve(self.theme.is_dark_in_window(window), crate::palette::system_high_contrast())
    }

    /// Тёмная ли тема сейчас в окне: явный выбор старше системного, ручной контраст старше явного.
    pub fn is_dark_in_window(self, window: &Window) -> bool {
        self.theme_kind_in_window(window).is_dark()
    }

    /// Высокий ли контраст сейчас в окне по этим настройкам.
    pub fn is_high_contrast_in_window(self, window: &Window) -> bool {
        self.theme_kind_in_window(window).is_high_contrast()
    }

    /// Палитра по этим настройкам для окна: то, что рендер вида передаёт
    /// компонентам набора (`Palette::new(dark, accent)` вручную не нужен).
    /// Подмену приложения ([`set_palette_override`](crate::palette::set_palette_override))
    /// этот метод НЕ учитывает (у окна при себе нет `App`): подмену старше настроек
    /// дают только [`current_palette`] и [`palette_in`](Self::palette_in).
    pub fn palette(self, window: &Window) -> Palette {
        self.palette_dark(self.theme.is_dark_in_window(window))
    }

    /// Палитра по этим настройкам в приложении (без окна; системную тему
    /// спрашивает у платформы — в рендере дешевле [`palette`](Self::palette)).
    /// Подмена палитры приложения старше палитры настроек.
    pub fn palette_in(self, cx: &App) -> Palette {
        crate::palette::with_palette_override(
            self.palette_dark(self.theme.is_dark_in(cx)),
            crate::palette::palette_override(cx),
        )
    }

    /// Палитра по явно заданной светлоте/темноте и настройкам: контрастный итог
    /// ([`ContrastChoice::HighContrastLight`]/`Dark` или системный флаг) строит
    /// контрастную палитру из системных цветов, акцент настроек в ней не участвует.
    pub fn palette_dark(self, dark: bool) -> Palette {
        match self.contrast.resolve(dark, crate::palette::system_high_contrast()) {
            ThemeKind::Light => Palette::new(false, self.accent_value()),
            ThemeKind::Dark => Palette::new(true, self.accent_value()),
            ThemeKind::HighContrastLight => Palette::high_contrast(false),
            ThemeKind::HighContrastDark => Palette::high_contrast(true),
        }
    }
}

/// Палитра приложения сейчас для окна — короткий путь для рендера вида:
/// `current_palette(cx, window)` вместо `KitSettings::of(cx).palette(window)`.
/// Подмена палитры ([`set_palette_override`](crate::palette::set_palette_override)) старше настроек.
pub fn current_palette(cx: &App, window: &Window) -> Palette {
    crate::palette::with_palette_override(KitSettings::of(cx).palette(window), crate::palette::palette_override(cx))
}

/// Поставить настройки на приложение и включить общий сервис набора:
/// настройки в глобальное состояние, цикл Tab ([`KitFocus::install`],
/// идемпотентно) и системное «меньше движения» ([`apply_system_motion`]).
/// Звать один раз при запуске; [`run`] делает это сам.
pub fn install(cx: &mut App, settings: &KitSettings) {
    KitSettings::set(cx, *settings);
    KitFocus::install(cx);
    apply_system_motion(cx);
    // Ручное «меньше движения» из настроек старше только что прочитанного системного.
    if let Some(reduced) = settings.reduced_motion {
        set_reduced(cx, reduced);
    }
}

/// Высота клиентской шапки окна при [`client_chrome`](WindowConfig::client_chrome)
/// в логических px при масштабе 100 %: корень набора рисует её над содержимым
/// и занимает ею верх клиентской области, поэтому окно под шапку программа
/// запрашивает выше на `CLIENT_TITLEBAR_H × zoom` (иначе содержимое сожмётся
/// на высоту шапки). Фактическая высота в рендере — она же, умноженная на
/// масштаб из настроек ([`KitSettings::zoom`]).
pub const CLIENT_TITLEBAR_H: f32 = 36.0;

/// Кнопка клиентской шапки: ширина при 100 %.
const TITLEBAR_BUTTON_W: f32 = 34.0;
/// Кнопка клиентской шапки: высота при 100 % (по вертикали центрируется
/// в [`CLIENT_TITLEBAR_H`], сверху и снизу остаётся по 5 px).
const TITLEBAR_BUTTON_H: f32 = 26.0;
/// Зазор между кнопками шапки при 100 %.
const TITLEBAR_BUTTON_GAP: f32 = 3.0;
/// Отступ после последней кнопки (крестика) до правого края окна при 100 %:
/// крестик НЕ прижат к кромке окна, как нативные caption-кнопки.
const TITLEBAR_RIGHT_PAD: f32 = 12.0;
/// Отступ названия окна от левого края при 100 %.
const TITLEBAR_LEFT_PAD: f32 = 12.0;
/// Размер значка в кнопке шапки при 100 % ([`sizes::ICON_IN_CONTROL`]).
const TITLEBAR_ICON: f32 = sizes::ICON_IN_CONTROL;
/// Hover-фон кнопки закрытия: системный красный капитан-кнопок Windows
/// (Fluent `#[E81123]`), в обеих темах; на нём — белый крестик.
const TITLEBAR_CLOSE_HOVER: u32 = 0xE8_1123;

/// Окно по умолчанию: заголовок и размеры набора (`1440×900`, минимум
/// `1040×640` из [`sizes`]), центрированное, обычный заголовок окна.
/// Размеры своей программы — поля структуры или `WindowConfig { width, .. }`.
///
/// Все размеры (`width`/`height`/минимум/максимум) заданы при масштабе
/// 100 %; фактический стартовый размер — они, умноженные на
/// [`WindowConfig::zoom`] и ограниченные минимумом и максимумом
/// ([`effective_size`](Self::effective_size)). Явные [`bounds`](Self::bounds),
/// если заданы, используются как есть (позиция + размер, без масштаба) —
/// это стартовая позиция маленького быстрого окна.
/// `always_on_top`/`skip_taskbar`/`icon_path` GPUI 0.3.0 в `WindowOptions`
/// не умеет — их применяет Win32-помощник набора после создания окна
/// ([`apply_initial`](crate::window::apply_initial), вне Windows — ошибка
/// в журнал, окно открывается как обычно); в рантайме те же функции модуля
/// [`window`](crate::window). Максимум GPUI тоже не умеет: его держат
/// стартовый размер и программный resize набора
/// ([`resize_to_fit_height`](crate::window::resize_to_fit_height),
/// [`apply_zoom`](crate::window::apply_zoom)). Важно: максимум НЕ оконный
/// потолок — при `resizable=true` рамку пользователя GPUI за
/// `max_width`/`max_height` утащит свободно; потолок держится только там,
/// где размер ставит программа (и жёстко — при `resizable=false`).
#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: SharedString,
    pub width: f32,
    pub height: f32,
    pub min_width: f32,
    pub min_height: f32,
    /// Максимум ширины при 100 % для стартового и программного размера;
    /// `None` — без максимума. Пользовательскую рамку при
    /// [`resizable`](Self::resizable) не ограничивает (см. документацию типа).
    pub max_width: Option<f32>,
    /// Максимум высоты при 100 % для стартового и программного размера;
    /// `None` — без максимума. Пользовательскую рамку при
    /// [`resizable`](Self::resizable) не ограничивает (см. документацию типа).
    pub max_height: Option<f32>,
    /// Стартовая позиция и размер окна как есть (не масштабируется zoom);
    /// `None` — центрированное окно [`effective_size`](Self::effective_size).
    pub bounds: Option<gpui::Bounds<gpui::Pixels>>,
    /// Поверх всех окон с создания (Windows; в рантайме — тем же свойством).
    pub always_on_top: bool,
    /// Без кнопки в панели задач с создания (Windows).
    pub skip_taskbar: bool,
    /// Значок окна из файла `.ico` с создания (Windows, WM_SETICON);
    /// `WindowOptions::icon` GPUI — только X11, поэтому путь применяет набор.
    pub icon_path: Option<PathBuf>,
    /// Можно ли тянуть рамку пользователю (`WindowOptions::is_resizable`);
    /// программный resize работает и при `false`.
    pub resizable: bool,
    /// Своя (клиентская) шапка окна вместо нативной подписи ОС:
    /// `TitlebarOptions.appears_transparent=true` убирает нативный заголовок
    /// Windows (клиентская область — всё окно), а [`KitRoot`] рисует над
    /// содержимым свою полосу высотой [`CLIENT_TITLEBAR_H`] (при масштабе —
    /// × zoom): слева название окна и зона перетаскивания
    /// (`WindowControlArea::Drag`, двойной щелчок разворачивает), справа
    /// кнопки «свернуть»/«развернуть»/«закрыть» зонами
    /// `Min`/`Max`/`Close` платформы (у не-`resizable` окна — только
    /// крестик, отступом от правого края). Клик и наведение кнопки
    /// обрабатывает сама платформа Windows по хитбоксам этих зон
    /// (вне Windows поведение `appears_transparent` зависит от платформы
    /// GPUI). Заголовок при этом обязателен как раньше: он идёт в имя
    /// окна (WS title — «Switcheroo», FindWindow). Программе нужно самой
    /// прибавить высоту шапки к запрашиваемым размерам окна (см.
    /// [`CLIENT_TITLEBAR_H`]) — размеры конфига шапку не учитывают.
    /// По умолчанию `false` — прежнее нативное окно.
    pub client_chrome: bool,
    /// Фон корня окна вместо цвета палитры (ClearColor); полупрозрачный
    /// фон включает прозрачный `window_background` GPUI. `None` — палитра.
    pub background: Option<gpui::Rgba>,
    /// Стартовый масштаб интерфейса: размеры окна масштабируются им
    /// ([`effective_size`](Self::effective_size)). Текущий масштаб приложения
    /// в рантайме — [`KitSettings::zoom`]; в `run` стартовый берётся оттуда,
    /// в `run_with` программу просят дать один и тот же zoom в оба места.
    pub zoom: Zoom,
}

impl Default for WindowConfig {
    fn default() -> WindowConfig {
        WindowConfig {
            title: SharedString::default(),
            width: sizes::WINDOW_W,
            height: sizes::WINDOW_H,
            min_width: sizes::WINDOW_MIN_W,
            min_height: sizes::WINDOW_MIN_H,
            max_width: None,
            max_height: None,
            bounds: None,
            always_on_top: false,
            skip_taskbar: false,
            icon_path: None,
            resizable: true,
            client_chrome: false,
            background: None,
            zoom: Zoom::P100,
        }
    }
}

impl WindowConfig {
    /// Конфиг по умолчанию с заголовком окна.
    pub fn new(title: impl Into<SharedString>) -> WindowConfig {
        WindowConfig { title: title.into(), ..WindowConfig::default() }
    }

    /// Стартовый размер клиентской области: заданный при 100 %, умноженный
    /// на [`zoom`](Self::zoom), ограниченный минимумом и максимумом (они
    /// тоже при 100 % и масштабируются тем же zoom).
    pub fn effective_size(&self) -> gpui::Size<gpui::Pixels> {
        let clamped = crate::window::clamp_size_f32(
            gpui::size(self.width, self.height),
            gpui::size(self.min_width, self.min_height),
            match (self.max_width, self.max_height) {
                (Some(w), Some(h)) => Some(gpui::size(w, h)),
                (Some(w), None) => Some(gpui::size(w, f32::INFINITY)),
                (None, Some(h)) => Some(gpui::size(f32::INFINITY, h)),
                (None, None) => None,
            },
        );
        self.zoom.scaled_size(clamped)
    }

    /// Стартовый минимум окна с учётом zoom.
    pub fn effective_min_size(&self) -> gpui::Size<gpui::Pixels> {
        self.zoom.scaled_size(gpui::size(self.min_width, self.min_height))
    }

    /// Стартовый/программный максимум окна при текущем zoom (`None` — без
    /// максимума по оси). Рамку пользователя при `resizable=true` НЕ
    /// ограничивает — в отличие от минимума GPUI (`window_min_size`).
    pub fn effective_max_size(&self) -> gpui::Size<Option<gpui::Pixels>> {
        gpui::Size {
            width: self.max_width.map(|w| self.zoom.scaled(w)),
            height: self.max_height.map(|h| self.zoom.scaled(h)),
        }
    }

    /// Фон окна для GPUI: полупрозрачный заданный фон — `Transparent`,
    /// иначе непрозрачный (без содержимого/при прозрачном содержимом
    /// окно не показывает чужой рабочий стол).
    pub fn window_background(&self) -> gpui::WindowBackgroundAppearance {
        match self.background {
            Some(color) if color.a < 1.0 => gpui::WindowBackgroundAppearance::Transparent,
            _ => gpui::WindowBackgroundAppearance::Opaque,
        }
    }

    /// `WindowOptions` GPUI по этому конфигу: заданные границы или
    /// центрированные [`effective_size`](Self::effective_size), минимальный
    /// (масштабированный) размер, `is_resizable`, фон и заголовок — как
    /// открывали примеры набора. Поверх всех/панель задач/значок здесь не
    /// задаются (GPUI не умеет) — применяет
    /// [`apply_initial`](crate::window::apply_initial) при открытии.
    pub fn options(&self, cx: &App) -> WindowOptions {
        let bounds = match self.bounds {
            Some(bounds) => bounds,
            None => gpui::Bounds::centered(None, self.effective_size(), cx),
        };
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some(self.title.clone()),
                // Клиентская шапка: прозрачный заголовок платформы = нативной
                // подписи нет (Windows: клиентская область — всё окно),
                // рисует свою полосу KitRoot. Название окна при этом
                // сохраняется (title выше) — это имя окна для ОС.
                appears_transparent: self.client_chrome,
                traffic_light_position: None,
            }),
            window_min_size: Some(self.effective_min_size()),
            is_resizable: self.resizable,
            window_background: self.window_background(),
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
    /// Фон корня из [`WindowConfig::background`]; `None` — фон палитры.
    background: Option<gpui::Rgba>,
    /// Последний применённый корнем масштаб (для `set_rem_size` один раз
    /// на смену, не каждый кадр).
    applied_zoom: Option<Zoom>,
    /// Клиентская шапка из [`WindowConfig::client_chrome`]: название окна
    /// и `resizable` (от него — набор кнопок); `None` — прежнее нативное окно.
    client_chrome: Option<ClientChrome>,
}

/// Состояние клиентской шапки одного окна: что рисует [`KitRoot`].
#[derive(Debug, Clone)]
struct ClientChrome {
    title: SharedString,
    resizable: bool,
}

impl<V: gpui::Render + 'static> KitRoot<V> {
    pub fn new(inner: Entity<V>) -> KitRoot<V> {
        KitRoot { inner, appearance: None, activation: None, background: None, applied_zoom: None, client_chrome: None }
    }

    /// Корень с фоном и стартовым масштабом из конфига окна
    /// (`open_kit_window` зовёт сам; вручную — своему окну).
    pub fn with_config(inner: Entity<V>, config: &WindowConfig) -> KitRoot<V> {
        KitRoot {
            background: config.background,
            client_chrome: config
                .client_chrome
                .then(|| ClientChrome { title: config.title.clone(), resizable: config.resizable }),
            ..KitRoot::new(inner)
        }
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
                let settings = KitSettings::of(cx);
                if settings.theme.follows_system() || settings.contrast.follows_system() {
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
                    // Флаг контраста ОС могли поменять в другом окне: перечитать и перерисоваться,
                    // только если выбор контраста за ним следует.
                    crate::palette::system_high_contrast_now();
                    if KitSettings::of(cx).contrast.follows_system() {
                        cx.notify();
                    }
                }
            }));
        }
        let settings = KitSettings::of(cx);
        let palette = settings.palette(window);
        // Масштаб интерфейса набора: rem ставится один раз на смену zoom из
        // настроек; размеры в px вид пересчитывает сам (Zoom::scaled).
        if self.applied_zoom != Some(settings.zoom) {
            window.set_rem_size(settings.zoom.rem_px());
            self.applied_zoom = Some(settings.zoom);
        }
        let root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(self.background.unwrap_or(palette.bg))
            .font(typography::BODY.font())
            .text_size(typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev));
        match &self.client_chrome {
            // Прежнее окно: содержимое одно, как до клиентской шапки.
            None => root.child(self.inner.clone()),
            // Своя шапка сверху, содержимое — в оставшейся высоте (flex_1):
            // размеры содержимого те же, что без шапки, окно программа
            // запрашивает выше на высоту шапки (см. CLIENT_TITLEBAR_H).
            Some(chrome) => {
                let z = settings.zoom.factor();
                root.child(client_titlebar(palette, window, chrome, z))
                    .child(div().flex_1().min_h(px(0.0)).child(self.inner.clone()))
            }
        }
    }
}

/// Клиентская шапка окна: полоса [`CLIENT_TITLEBAR_H`] × `z` на фоне
/// `surface` с нижней кромкой `border` 1 px. Слева — зона перетаскивания
/// (`Drag`, двойной щелчок — развернуть) с названием окна, справа
/// кнопки зонами управления платформы: «свернуть» и «развернуть/восстановить»
/// только у `resizable`-окна, «закрыть» — всегда, с отступом
/// [`TITLEBAR_RIGHT_PAD`] от правого края. Клик и наведение обрабатывает
/// платформа (WM_NCHITTEST/WM_NCMOUSEMOVE по хитбоксам
/// `window_control_area`): GPUI-слушателей у кнопок нет намеренно —
/// с `on_click` клик перехватил бы вид, а не платформа.
fn client_titlebar(palette: Palette, window: &Window, chrome: &ClientChrome, z: f32) -> Div {
    // Зона перетаскивания на всю высоту полосы: название окна внутри неё —
    // перетаскивание и двойной щелчок по названию ведут себя как по шапке.
    let drag = div()
        .id(ElementId::from("anvil-titlebar-drag"))
        .window_control_area(WindowControlArea::Drag)
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .flex()
        .items_center()
        .pl(px(TITLEBAR_LEFT_PAD * z))
        .child(
            div()
                .min_w(px(0.0))
                .truncate()
                .whitespace_nowrap()
                .font(typography::semibold(12.5).font())
                .text_size(px(12.5 * z))
                .text_color(palette.text)
                .child(chrome.title.clone()),
        );

    let close = chrome_button(
        z,
        "anvil-titlebar-close",
        WindowControlArea::Close,
        chrome_icon(Icon::Close, z, palette.weak),
        chrome_icon(Icon::Close, z, gpui::Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }),
        gpui::rgb(TITLEBAR_CLOSE_HOVER),
        palette.danger_line(),
    );
    let mut buttons = div().flex().flex_row().items_center().flex_none().pr(px(TITLEBAR_RIGHT_PAD * z));
    if chrome.resizable {
        let min = chrome_button(
            z,
            "anvil-titlebar-min",
            WindowControlArea::Min,
            chrome_icon(Icon::Minus, z, palette.weak),
            chrome_icon(Icon::Minus, z, palette.text),
            palette.hover,
            palette.raised,
        );
        let max = chrome_button(
            z,
            "anvil-titlebar-max",
            WindowControlArea::Max,
            maximize_glyph(palette.weak, palette.surface, z, window.is_maximized()),
            maximize_glyph(palette.text, palette.hover, z, window.is_maximized()),
            palette.hover,
            palette.raised,
        );
        buttons = buttons
            .child(min)
            .child(div().w(px(TITLEBAR_BUTTON_GAP * z)).flex_none())
            .child(max)
            .child(div().w(px(TITLEBAR_BUTTON_GAP * z)).flex_none());
    }
    buttons = buttons.child(close);

    div()
        .w_full()
        .h(px(CLIENT_TITLEBAR_H * z))
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .bg(palette.surface)
        .border_b_1()
        .border_color(palette.border)
        .child(drag)
        .child(buttons)
}

/// Значок кнопки шапки фиксированного размера ([`TITLEBAR_ICON`] × `z`).
fn chrome_icon(icon: Icon, z: f32, color: gpui::Rgba) -> Div {
    let size = px(TITLEBAR_ICON * z);
    div().w(size).h(size).flex_none().child(icon.element(size, color))
}

/// Глиф «развернуть/восстановить»: квадрат 10×10 рамкой 1 px (при
/// развёрнутом окне — два перекрывающихся квадрата: задний сверху справа
/// залит фоном `back_bg`, чтобы скрыть кромки переднего под ним).
/// Своей иконки-квадрата в наборе значков нет — рисуется рамками div.
fn maximize_glyph(line: gpui::Rgba, back_bg: gpui::Rgba, z: f32, maximized: bool) -> Div {
    if maximized {
        let square = px(8.0 * z);
        let frame = |bg: Option<gpui::Rgba>| {
            let mut d = div().absolute().w(square).h(square).border_1().border_color(line);
            if let Some(bg) = bg {
                d = d.bg(bg);
            }
            d
        };
        div()
            .relative()
            .w(px(12.0 * z))
            .h(px(12.0 * z))
            .flex_none()
            .child(frame(Some(back_bg)).top(px(0.0)).right(px(0.0)))
            .child(frame(None).bottom(px(0.0)).left(px(0.0)))
    } else {
        div().w(px(10.0 * z)).h(px(10.0 * z)).flex_none().border_1().border_color(line)
    }
}

/// Одна кнопка клиентской шапки: зона управления окном платформы
/// (`window_control_area`: хитбокс создаётся самой зоной и hover-стилем,
/// id — стабильный) с двумя слоями глифа (обычный и hover — поверх,
/// проявление группой, как `IconButton` кита: цвет глифа стилем не
/// перекрасить, canvas рисует цвет из рендера). Клика в виде нет:
/// нажатие, отпускание и наведение ведёт платформа по hit-test зоны.
fn chrome_button(
    z: f32,
    id: &'static str,
    area: WindowControlArea,
    glyph: Div,
    glyph_hover: Div,
    hover_bg: gpui::Rgba,
    active_bg: gpui::Rgba,
) -> gpui::Stateful<Div> {
    let group = SharedString::from(format!("{id}-group"));
    div()
        .id(ElementId::from(id))
        .group(group.clone())
        .window_control_area(area)
        .w(px(TITLEBAR_BUTTON_W * z))
        .h(px(TITLEBAR_BUTTON_H * z))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(sizes::RADIUS_CONTROL * z))
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .active(move |style| style.bg(active_bg))
        .child(div().relative().flex_none().child(glyph).child(
            div().absolute().inset_0().opacity(0.0).group_hover(group, |style| style.opacity(1.0)).child(glyph_hover),
        ))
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
    let initial = config.clone();
    let result = cx.open_window(options, move |window, cx| {
        let inner = make_view(settings, window, cx);
        let root = cx.new(|_| KitRoot::with_config(inner, &initial));
        // Поверх всех / панель задач / значок GPUI в опциях не умеет:
        // Win32-помощник набора ставит их на живом окне; отказ (не Windows,
        // нет файла значка) — в журнал, окно открывается как обычное.
        if let Err(error) = crate::window::apply_initial(window, &initial) {
            eprintln!("window: initial options not applied: {error}");
        }
        root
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
    // Стартовый размер окна масштабируется zoom настроек: один источник zoom.
    let mut config = WindowConfig::new(title);
    config.zoom = settings.zoom;
    run_with(config, settings, make_view);
}

/// То же, что [`run`], но окно — свой [`WindowConfig`] (размер, минимум,
/// максимум, стартовая позиция, поверх всех, панель задач, значок, фон,
/// `resizable`, стартовый zoom). Стартовый zoom конфига и
/// [`KitSettings::zoom`] в рантайме программа держит одинаковыми сама.
pub fn run_with<V>(
    config: WindowConfig,
    settings: KitSettings,
    make_view: impl FnOnce(KitSettings, &mut Window, &mut App) -> Entity<V> + 'static,
) where
    V: gpui::Render + 'static,
{
    gpui_platform::application().run(move |cx: &mut App| {
        let opening = open_kit_window(cx, config, settings, make_view);
        // Окно не открылось (ошибка платформы) или приложение осталось без
        // окон — не висим фоновым процессом, который держит ресурсы (у
        // Switcheroo — мьютекс единственного экземпляра): печатаем причину и
        // выходим. Страховка через 6 с ловит и подвисшее создание окна.
        cx.spawn(async move |cx| {
            if let Err(error) = opening.await {
                eprintln!("window: failed to open: {error}");
                let _ = cx.update(|cx| cx.quit());
                return;
            }
            cx.background_executor()
                .timer(std::time::Duration::from_secs(6))
                .await;
            let _ = cx.update(|cx| {
                if cx.windows().is_empty() {
                    eprintln!("window: no windows left; quitting background application");
                    cx.quit();
                }
            });
        })
        .detach();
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
    use gpui::px;

    use super::*;

    #[test]
    fn default_settings_are_system_theme_and_blue_accent() {
        let settings = KitSettings::default();
        assert_eq!(settings.theme, ThemeChoice::System);
        assert_eq!(settings.accent, AccentChoice::Blue);
        assert_eq!(settings.accent_value(), Accent::BLUE);
        assert_eq!(settings.contrast, ContrastChoice::System);
        assert_eq!(settings.custom_accent, None);
        assert_eq!(settings.reduced_motion, None);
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
        // Новые поля по умолчанию не меняют прежнее окно: без максимума,
        // центрированное, обычная панель задач и рамка, фон палитры, 100 %.
        assert_eq!(config.max_width, None);
        assert_eq!(config.max_height, None);
        assert!(config.bounds.is_none());
        assert!(!config.always_on_top);
        assert!(!config.skip_taskbar);
        assert!(config.icon_path.is_none());
        assert!(config.resizable);
        // Клиентская шапка по умолчанию выключена: прежнее нативное окно.
        assert!(!config.client_chrome);
        assert_eq!(CLIENT_TITLEBAR_H, 36.0);
        assert!(config.background.is_none());
        assert_eq!(config.zoom, Zoom::P100);
    }

    #[test]
    fn small_window_config_scales_and_clamps_at_zoom() {
        // Маленькое быстрое окно: стартовая позиция, потолок, поверх всех.
        let config = WindowConfig {
            title: "Быстрое окно".into(),
            width: 420.0,
            height: 300.0,
            min_width: 320.0,
            min_height: 180.0,
            max_width: Some(560.0),
            max_height: Some(520.0),
            bounds: Some(gpui::Bounds::new(gpui::point(px(140.0), px(90.0)), gpui::size(px(420.0), px(300.0)))),
            always_on_top: true,
            skip_taskbar: true,
            resizable: false,
            client_chrome: true,
            zoom: Zoom::P150,
            ..WindowConfig::default()
        };
        // Кламп — при 100 % (420 в пределах 320..560), потом масштаб 150 %.
        assert!(config.client_chrome);
        assert_eq!(config.effective_size(), gpui::size(px(630.0), px(450.0)));
        assert_eq!(config.effective_min_size(), gpui::size(px(480.0), px(270.0)));
        let max = config.effective_max_size();
        assert_eq!(max.width, Some(px(840.0)));
        assert_eq!(max.height, Some(px(780.0)));
        assert_eq!(config.window_background(), gpui::WindowBackgroundAppearance::Opaque);
        let translucent = WindowConfig { background: Some(gpui::Rgba { r: 0.2, g: 0.3, b: 0.6, a: 0.5 }), ..config };
        assert_eq!(translucent.window_background(), gpui::WindowBackgroundAppearance::Transparent);
    }

    #[test]
    fn custom_accent_wins_over_preset_and_contrast_forces_kind() {
        // Произвольный акцент (в т.ч. пурпурный) старше пресета, пресет на месте.
        let settings = KitSettings {
            accent: AccentChoice::Violet,
            custom_accent: Some(CustomAccent::magenta()),
            ..KitSettings::default()
        };
        // Производный акцент: заливки — пурпурные константы, свотчи досчитаны под контраст.
        assert_eq!(settings.accent_value().dark.fill, Accent::MAGENTA.dark.fill);
        assert_eq!(settings.accent_value().light.fill, Accent::MAGENTA.light.fill);
        assert_eq!(settings.accent, AccentChoice::Violet);
        // Ручной контраст старше светлоте: тёмная тема настроек палитру в светлую контрастную не крадёт.
        let hc_light =
            KitSettings { theme: ThemeChoice::Dark, contrast: ContrastChoice::HighContrastLight, ..settings };
        let palette = hc_light.palette_dark(true);
        assert!(!palette.dark);
        assert_eq!(palette.accent, Palette::high_contrast(false).accent);
        let hc_dark = KitSettings { contrast: ContrastChoice::HighContrastDark, ..settings };
        assert!(hc_dark.palette_dark(false).dark);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn settings_round_trip_through_json() {
        let settings = KitSettings {
            theme: ThemeChoice::Dark,
            language: Lang::Ru,
            accent: AccentChoice::Violet,
            contrast: ContrastChoice::HighContrastDark,
            custom_accent: Some(CustomAccent::magenta()),
            reduced_motion: Some(true),
            zoom: Zoom::P125,
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            json,
            r#"{"theme":"dark","language":"ru","accent":"violet","contrast":"highcontrastdark","custom_accent":{"dark_fill":16711935,"light_fill":12583104},"reduced_motion":true,"zoom":125}"#
        );
        assert_eq!(serde_json::from_str::<KitSettings>(&json).unwrap(), settings);
        // Отсутствующие поля — значения по умолчанию (как `CommonSettings` в `anvil-ui`):
        // старые конфиги без контраста/акцента/движения/zoom грузятся как раньше.
        let partial: KitSettings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(partial.theme, ThemeChoice::Light);
        assert_eq!(partial.accent, AccentChoice::Blue);
        assert_eq!(partial.contrast, ContrastChoice::System);
        assert_eq!(partial.custom_accent, None);
        assert_eq!(partial.reduced_motion, None);
        assert_eq!(partial.zoom, Zoom::P100);
        let legacy: KitSettings =
            serde_json::from_str(r#"{"theme":"dark","language":"ru","accent":"violet"}"#).unwrap();
        assert_eq!(legacy.accent, AccentChoice::Violet);
        assert_eq!(legacy.zoom, Zoom::P100);
        // Пустые опциональные поля в JSON не пишутся.
        let plain = KitSettings {
            theme: ThemeChoice::Dark,
            language: Lang::Ru,
            accent: AccentChoice::Violet,
            ..KitSettings::default()
        };
        assert_eq!(
            serde_json::to_string(&plain).unwrap(),
            r#"{"theme":"dark","language":"ru","accent":"violet","contrast":"system","zoom":100}"#
        );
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
