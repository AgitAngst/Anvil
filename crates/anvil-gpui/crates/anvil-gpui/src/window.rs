//! Возможности окна, которых нет в `WindowOptions` GPUI 0.3.0: максимум,
//! стартовая позиция, поверх всех, без кнопки в панели задач, значок окна,
//! подгонка высоты под содержимое и масштаб интерфейса (zoom).
//!
//! Что даёт сам GPUI 0.3.0 (проверено по коду крейта): `WindowOptions`
//! с `window_bounds` (`WindowBounds::Windowed/Maximized/Fullscreen` от
//! `Bounds<Pixels>`), минимумом `window_min_size`, `is_resizable`,
//! `window_background` и значком `icon` (только X11 — на Windows платформа
//! его игнорирует); на живом окне — `Window::resize` (размер клиентской
//! области, позиция не меняется), `Window::bounds`, `Window::viewport_size`,
//! `Window::set_rem_size`. Максимума, перемещения окна, always-on-top и
//! панели задач в публичном API нет — их делает Win32-помощник этого модуля
//! под `cfg(windows)` (HWND — через `HasWindowHandle` GPUI), вне Windows
//! функции возвращают [`WindowApplyError::Unsupported`].

use std::path::Path;

use gpui::{Pixels, Point, Size, Window, px, size};

/// Масштаб интерфейса программы: 100, 125 или 150 процентов.
///
/// Живёт в [`KitSettings`](crate::bootstrap::KitSettings) (текущий масштаб)
/// и в [`WindowConfig`](crate::bootstrap::WindowConfig) (масштаб стартового
/// размера окна). Размеры в конфиге заданы при 100 %; фактический размер
/// окна — размер, умноженный на [`Zoom::factor`]. Свой вид пересчитывает
/// свои размеры множителем [`Zoom::scaled`]/[`Zoom::scaled_size`]; корень
/// набора сам ставит `Window::set_rem_size` (16 px × фактор), поэтому
/// размеры от `rem` масштабируются без участия вида.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Zoom {
    /// 100 %.
    #[default]
    P100,
    /// 125 %.
    P125,
    /// 150 %.
    P150,
}

/// Сериализация масштаба — числом-процентом (`100`/`125`/`150`), не строкой:
/// в файле настроек рядом с темой/языком число читается естественнее.
/// Иной процент десериализация отвергает (см. [`Zoom::from_percent`]).
#[cfg(feature = "serde")]
impl serde::Serialize for Zoom {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u16(self.percent())
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Zoom {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Zoom, D::Error> {
        struct ZoomVisitor;
        impl serde::de::Visitor<'_> for ZoomVisitor {
            type Value = Zoom;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("100, 125 or 150 (zoom percent)")
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Zoom, E> {
                let percent =
                    u16::try_from(value).map_err(|_| E::custom(format!("zoom percent out of range: {value}")))?;
                Zoom::from_percent(percent).ok_or_else(|| E::custom(format!("unsupported zoom percent: {percent}")))
            }
        }
        deserializer.deserialize_u16(ZoomVisitor)
    }
}

impl Zoom {
    /// Все масштабы по возрастанию.
    pub const ALL: [Zoom; 3] = [Zoom::P100, Zoom::P125, Zoom::P150];

    /// Множитель размеров: 1.0, 1.25 или 1.5.
    pub const fn factor(self) -> f32 {
        match self {
            Zoom::P100 => 1.0,
            Zoom::P125 => 1.25,
            Zoom::P150 => 1.5,
        }
    }

    /// Процент масштаба: 100, 125 или 150.
    pub const fn percent(self) -> u16 {
        match self {
            Zoom::P100 => 100,
            Zoom::P125 => 125,
            Zoom::P150 => 150,
        }
    }

    /// Масштаб по проценту; иного процента набор не поддерживает.
    pub const fn from_percent(percent: u16) -> Option<Zoom> {
        match percent {
            100 => Some(Zoom::P100),
            125 => Some(Zoom::P125),
            150 => Some(Zoom::P150),
            _ => None,
        }
    }

    /// Размер `value` px при масштабе 100 %, пересчитанный в текущий масштаб.
    pub fn scaled(self, value: f32) -> Pixels {
        px(value * self.factor())
    }

    /// Размер при 100 %, пересчитанный в текущий масштаб.
    pub fn scaled_size(self, value: Size<f32>) -> Size<Pixels> {
        size(px(value.width * self.factor()), px(value.height * self.factor()))
    }

    /// Размер `em` базы приложения при этом масштабе (16 px × фактор).
    pub fn rem_px(self) -> Pixels {
        px(16.0 * self.factor())
    }
}

/// Окно не применилось: платформа не умеет (вне Windows), значка нет на диске
/// или Win32 отказал. Текст ошибки — по-английски (консоль и журналы).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowApplyError {
    /// Операцию платформа не выполняет.
    Unsupported(&'static str),
    /// Значок окна не загрузился (путь — аргумент [`set_window_icon`]).
    IconLoadFailed(String),
    /// Win32 вернул код последней ошибки.
    Win32(u32),
}

impl std::fmt::Display for WindowApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WindowApplyError::Unsupported(what) => write!(f, "window operation not supported on this platform: {what}"),
            WindowApplyError::IconLoadFailed(path) => write!(f, "failed to load window icon: {path}"),
            WindowApplyError::Win32(code) => write!(f, "win32 window operation failed (error {code})"),
        }
    }
}

impl std::error::Error for WindowApplyError {}

/// Размер в логических px при 100 %, ограниченный минимумом и необязательным
/// максимумом. Минимум старше максимума: максимум меньше минимума теряет.
pub fn clamp_size_f32(value: Size<f32>, min: Size<f32>, max: Option<Size<f32>>) -> Size<f32> {
    let clamp_one = |v: f32, lo: f32, hi: Option<f32>| {
        let v = v.max(lo);
        match hi {
            Some(hi) => v.min(hi.max(lo)),
            None => v,
        }
    };
    Size {
        width: clamp_one(value.width, min.width, max.map(|m| m.width)),
        height: clamp_one(value.height, min.height, max.map(|m| m.height)),
    }
}

/// Размер при подгонке высоты: ширина — текущая окна (фикс), высота —
/// измеренное содержимое, ограниченное минимумом и максимумом.
pub fn fit_height_size(
    current: Size<Pixels>,
    content_height: Pixels,
    min_height: Pixels,
    max_height: Option<Pixels>,
) -> Size<Pixels> {
    let height = content_height.max(min_height);
    let height = match max_height {
        Some(max) => height.min(max.max(min_height)),
        None => height,
    };
    size(current.width, height)
}

/// Задать размер клиентской области окна (GPUI `Window::resize`), позиция
/// не меняется. Возвращает поставленный размер.
pub fn resize_window(window: &mut Window, size_value: Size<Pixels>) -> Size<Pixels> {
    window.resize(size_value);
    size_value
}

/// Подогнать высоту окна под измеренное содержимое при фиксированной ширине.
///
/// Измерение — через GPUI: вид ставит `Div::on_children_prepainted` на обёртку
/// содержимого, сохраняет высоту ребёнка и в следующем рендере зовёт эту
/// функцию. Повторный вызов с той же высотой окно не трогает (размер равен
/// текущему — `Window::resize` не зовётся), поэтому цикла «resize → render →
/// resize» нет.
pub fn resize_to_fit_height(
    window: &mut Window,
    content_height: Pixels,
    min_height: Pixels,
    max_height: Option<Pixels>,
) -> Size<Pixels> {
    let target = fit_height_size(window.viewport_size(), content_height, min_height, max_height);
    if target != window.viewport_size() {
        window.resize(target);
    }
    target
}

/// Применить масштаб: окно — `base` при 100 %, умноженный на фактор и
/// ограниченный минимумом/максимумом (тоже при 100 %), плюс `set_rem_size`.
/// Возвращает поставленный размер клиентской области.
pub fn apply_zoom(
    window: &mut Window,
    zoom: Zoom,
    base: Size<f32>,
    min: Size<f32>,
    max: Option<Size<f32>>,
) -> Size<Pixels> {
    let applied = zoom.scaled_size(clamp_size_f32(base, min, max));
    window.resize(applied);
    window.set_rem_size(zoom.rem_px());
    applied
}

/// Поставить границы окна: размер — нативным `Window::resize`, позицию —
/// Win32-помощником. Вне Windows позиция не двигается: размер применён,
/// возвращается `Unsupported("move window")`.
pub fn set_window_bounds(window: &mut Window, bounds: gpui::Bounds<Pixels>) -> Result<(), WindowApplyError> {
    window.resize(bounds.size);
    move_window_to(window, bounds.origin)
}

/// Окно поверх всех или обратно (в рантайме, обратимо).
pub fn set_always_on_top(window: &Window, on_top: bool) -> Result<(), WindowApplyError> {
    platform::set_always_on_top(window, on_top)
}

/// Кнопка в панели задач: `skip_taskbar=true` — без кнопки (стиль тул-окна),
/// `false` — обычная кнопка приложения. В рантайме, обратимо.
pub fn set_skip_taskbar(window: &Window, skip_taskbar: bool) -> Result<(), WindowApplyError> {
    platform::set_skip_taskbar(window, skip_taskbar)
}

/// Значок окна из файла `.ico` (WM_SETICON: большой и малый размер).
/// На Windows набор сам значок не рисует — файл выставки даёт программа.
pub fn set_window_icon(window: &Window, icon_path: &Path) -> Result<(), WindowApplyError> {
    platform::set_window_icon(window, icon_path)
}

/// Стартовые свойства окна из конфига после создания: поверх всех, без
/// панели задач, значок. Ошибка первого отказавшего шага возвращается;
/// шаги до него уже применены. Зовёт `open_kit_window`; вручную — после
/// `cx.open_window` своим окнам потребителя.
pub fn apply_initial(window: &mut Window, config: &crate::bootstrap::WindowConfig) -> Result<(), WindowApplyError> {
    if config.always_on_top {
        set_always_on_top(window, true)?;
    }
    if config.skip_taskbar {
        set_skip_taskbar(window, true)?;
    }
    if let Some(icon_path) = &config.icon_path {
        set_window_icon(window, icon_path)?;
    }
    Ok(())
}

fn move_window_to(window: &Window, origin: Point<Pixels>) -> Result<(), WindowApplyError> {
    platform::move_window_to(window, origin)
}

#[cfg(windows)]
mod platform {
    use super::{Point, WindowApplyError};
    use std::path::Path;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{GetLastError, HWND, POINT, RECT, SetLastError};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, HICON, HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG, ICON_SMALL,
        IMAGE_ICON, LR_LOADFROMFILE, LR_SHARED, SMTO_ABORTIFHUNG, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW, SetWindowLongPtrW, SetWindowPos, WM_SETICON,
    };

    /// `WS_EX_TOOLWINDOW`: окно без кнопки в панели задач и без Alt+Tab.
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    /// `WS_EX_APPWINDOW`: обычная кнопка приложения в панели задач.
    const WS_EX_APPWINDOW: u32 = 0x0004_0000;

    fn hwnd_of(window: &gpui::Window) -> Result<HWND, WindowApplyError> {
        match <gpui::Window as HasWindowHandle>::window_handle(window) {
            Ok(handle) => match handle.as_raw() {
                RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get() as HWND),
                _ => Err(WindowApplyError::Unsupported("win32 window handle")),
            },
            Err(_) => Err(WindowApplyError::Win32(0)),
        }
    }

    fn last_error() -> WindowApplyError {
        WindowApplyError::Win32(unsafe { GetLastError() })
    }

    pub(super) fn set_always_on_top(window: &gpui::Window, on_top: bool) -> Result<(), WindowApplyError> {
        let hwnd = hwnd_of(window)?;
        let insert_after = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let ok = unsafe { SetWindowPos(hwnd, insert_after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        if ok == 0 { Err(last_error()) } else { Ok(()) }
    }

    pub(super) fn set_skip_taskbar(window: &gpui::Window, skip: bool) -> Result<(), WindowApplyError> {
        let hwnd = hwnd_of(window)?;
        // У Get/SetWindowLongPtrW ноль — валидное значение: ошибку показывает
        // только GetLastError после предварительного обнуления.
        unsafe { SetLastError(0) };
        let current = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        if current == 0 && unsafe { GetLastError() } != 0 {
            return Err(last_error());
        }
        let updated = if skip {
            (current | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW
        } else {
            (current | WS_EX_APPWINDOW) & !WS_EX_TOOLWINDOW
        };
        if updated == current {
            return Ok(());
        }
        unsafe { SetLastError(0) };
        let previous = unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated as isize) };
        if previous == 0 && unsafe { GetLastError() } != 0 {
            return Err(last_error());
        }
        // Смена расширенного стиля вступает в силу только с FRAMECHANGED.
        let ok = unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
        if ok == 0 { Err(last_error()) } else { Ok(()) }
    }

    pub(super) fn move_window_to(window: &gpui::Window, origin: Point<gpui::Pixels>) -> Result<(), WindowApplyError> {
        let current = window.bounds().origin;
        if current == origin {
            return Ok(());
        }
        let hwnd = hwnd_of(window)?;
        // GPUI точки — логические px, а `Window::bounds().origin` на Windows —
        // начало КЛИЕНТСКОЙ области (рамка и заголовок уже вычтены, замерено
        // стендом при 125 % дисплея). Win32 двигает внешнюю рамку, поэтому
        // поправка на рамку обязательна, иначе окно уедет ровно на заголовок.
        let scale = window.scale_factor();
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
            return Err(last_error());
        }
        let mut client = POINT { x: 0, y: 0 };
        if unsafe { ClientToScreen(hwnd, &mut client) } == 0 {
            return Err(last_error());
        }
        let inset_x = client.x - rect.left;
        let inset_y = client.y - rect.top;
        let x = (f32::from(origin.x) * scale).round() as i32 - inset_x;
        let y = (f32::from(origin.y) * scale).round() as i32 - inset_y;
        let ok =
            unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER) };
        if ok == 0 { Err(last_error()) } else { Ok(()) }
    }

    pub(super) fn set_window_icon(window: &gpui::Window, icon_path: &Path) -> Result<(), WindowApplyError> {
        use std::os::windows::ffi::OsStrExt;

        let hwnd = hwnd_of(window)?;
        let wide: Vec<u16> = icon_path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let icon = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::LoadImageW(
                std::ptr::null_mut(),
                wide.as_ptr(),
                IMAGE_ICON,
                0,
                0,
                LR_LOADFROMFILE | LR_SHARED,
            )
        };
        if icon.is_null() {
            return Err(WindowApplyError::IconLoadFailed(icon_path.display().to_string()));
        }
        let icon = icon as HICON;
        let mut first_error: Option<WindowApplyError> = None;
        for which in [ICON_BIG, ICON_SMALL] {
            let mut result: usize = 0;
            // SendMessageTimeoutW возвращает 0 при тайм-ауте/отказе окна;
            // молча глотать нельзя — вызывающий решит, важен ли значок.
            let sent = unsafe {
                SendMessageTimeoutW(
                    hwnd,
                    WM_SETICON,
                    which as usize,
                    icon as isize,
                    SMTO_ABORTIFHUNG,
                    1000,
                    &mut result,
                )
            };
            if sent == 0 && first_error.is_none() {
                let code = unsafe { GetLastError() };
                first_error = Some(WindowApplyError::Win32(code));
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{Point, WindowApplyError};
    use std::path::Path;

    pub(super) fn set_always_on_top(_window: &gpui::Window, _on_top: bool) -> Result<(), WindowApplyError> {
        Err(WindowApplyError::Unsupported("always on top"))
    }

    pub(super) fn set_skip_taskbar(_window: &gpui::Window, _skip: bool) -> Result<(), WindowApplyError> {
        Err(WindowApplyError::Unsupported("skip taskbar"))
    }

    pub(super) fn move_window_to(_window: &gpui::Window, _origin: Point<gpui::Pixels>) -> Result<(), WindowApplyError> {
        Err(WindowApplyError::Unsupported("move window"))
    }

    pub(super) fn set_window_icon(_window: &gpui::Window, _icon_path: &Path) -> Result<(), WindowApplyError> {
        Err(WindowApplyError::Unsupported("window icon"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_factors_and_percents_pair_up() {
        let cases = [(Zoom::P100, 1.0, 100), (Zoom::P125, 1.25, 125), (Zoom::P150, 1.5, 150)];
        for (zoom, factor, percent) in cases {
            assert_eq!(zoom.factor(), factor);
            assert_eq!(zoom.percent(), percent);
            assert_eq!(Zoom::from_percent(percent), Some(zoom));
            assert_eq!(zoom.rem_px(), px(16.0 * factor));
        }
        assert_eq!(Zoom::from_percent(110), None);
        assert_eq!(Zoom::default(), Zoom::P100);
        assert_eq!(Zoom::ALL.len(), 3);
    }

    #[test]
    fn scaled_sizes_multiply_by_factor() {
        assert_eq!(Zoom::P150.scaled(420.0), px(630.0));
        assert_eq!(Zoom::P125.scaled_size(size(420.0, 300.0)), size(px(525.0), px(375.0)));
        assert_eq!(Zoom::P100.scaled_size(size(420.0, 300.0)), size(px(420.0), px(300.0)));
    }

    #[test]
    fn clamp_prefers_minimum_over_smaller_maximum() {
        let clamped = clamp_size_f32(size(100.0, 2000.0), size(320.0, 180.0), Some(size(560.0, 520.0)));
        assert_eq!(clamped, size(320.0, 520.0));
        let crossed = clamp_size_f32(size(10.0, 10.0), size(320.0, 180.0), Some(size(100.0, 50.0)));
        assert_eq!(crossed, size(320.0, 180.0));
        let unbounded = clamp_size_f32(size(10.0, 9999.0), size(320.0, 180.0), None);
        assert_eq!(unbounded, size(320.0, 9999.0));
    }

    #[test]
    fn fit_height_keeps_width_and_clamps_height() {
        let current = size(px(420.0), px(300.0));
        assert_eq!(fit_height_size(current, px(450.0), px(180.0), Some(px(520.0))), size(px(420.0), px(450.0)));
        assert_eq!(fit_height_size(current, px(60.0), px(180.0), Some(px(520.0))), size(px(420.0), px(180.0)));
        assert_eq!(fit_height_size(current, px(900.0), px(180.0), Some(px(520.0))), size(px(420.0), px(520.0)));
        assert_eq!(fit_height_size(current, px(900.0), px(180.0), None), size(px(420.0), px(900.0)));
    }
}
