//! Большой значок окна — тот, что Windows кладёт на панель задач и в Alt+Tab.
//!
//! GPUI-вариант egui-`taskbar` из `anvil-ui`: тот же приём — `WM_SETICON` с
//! `ICON_BIG` своим `HICON`, — но кадр приходит [`RenderImage`]-ом GPUI, а не
//! `egui::IconData`. Кадра GPUI у окна не меняет: `WindowOptions` значка не
//! несёт, поэтому большой значок по-прежнему ставит этот модуль сам. В покое
//! (кадра нет) большой значок снова берётся из exe программы. На других
//! системах всё это — пустые вызовы: [`window_handle`] даёт `None`,
//! [`TaskbarIcon::set`] ничего не делает.
//!
//! ```ignore
//! // при создании окна, пока есть &Window:
//! let mut taskbar = anvil_gpui::taskbar::TaskbarIcon::new(anvil_gpui::taskbar::window_handle(window));
//! // рядом с постановкой малого значка окну:
//! match frame {
//!     Some(frame) => taskbar.set(Some(&frame)), // кадр анимации программы
//!     None => taskbar.set(None),                // покоя нет — снова значок exe
//! }
//! ```
//!
//! Грабли Windows 10: кнопка закреплённой программы, а также сгруппированная с
//! чужим окном (например консоли, откуда программу запустили), показывает
//! значок ярлыка или того окна, а не наш. В Alt+Tab значок наш всегда.
//!
//! Прежний `HICON` уничтожается при следующей постановке, как в egui-версии;
//! бросать `TaskbarIcon` с поставленным значком не надо — он живёт в состоянии
//! окна до его закрытия.

use gpui::{RenderImage, Window};

/// HWND окна программы (`None` вне Windows). Вызывать при создании окна, пока
/// есть `&Window` (в обработчике открытия или первом рендере).
///
/// У [`Window`] свой метод `window_handle()` возвращает ручку сущности GPUI,
/// поэтому сырой оконный хэндл берётся треитом [`HasWindowHandle`](raw_window_handle::HasWindowHandle)
/// по полному имени — иначе компилятор выберет встроенный метод.
pub fn window_handle(window: &Window) -> Option<isize> {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
            _ => None,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

/// Кадр для `CreateIcon`: ширина, высота, BGRA-байты и пустая маска-«И» равной
/// площади. [`RenderImage`] в GPUI уже хранит кадр в BGRA (см. `assets.rs` в
/// gpui: «cached and processed image, in BGRA format»), поэтому перестановки
/// каналов здесь нет — в egui-версии RGBA→BGRA делалась на этом месте.
/// `None` — у кадра нет пикселей или размер не сходится с байтами.
#[allow(dead_code)] // на не-Windows зовётся только тестами: Win32-вызовов там нет
fn icon_parts(image: &RenderImage) -> Option<(u32, u32, Vec<u8>, Vec<u8>)> {
    let size = image.size(0);
    let width = size.width.0.max(0) as u32;
    let height = size.height.0.max(0) as u32;
    if width == 0 || height == 0 {
        return None;
    }
    let pixels = (width as usize).checked_mul(height as usize)?;
    let bgra = image.as_bytes(0)?.to_vec();
    if bgra.len() != pixels.checked_mul(4)? {
        return None;
    }
    // Маска «И» пустая: прозрачность — в альфа-канале BGRA.
    Some((width, height, bgra, vec![0u8; pixels]))
}

/// Большой значок окна: свой `HICON` из кадра или значок exe.
#[cfg(windows)]
pub struct TaskbarIcon {
    hwnd: isize,
    /// Наш `HICON` в окне; 0 — свой не стоит, берётся значок exe.
    handle: isize,
}

#[cfg(windows)]
impl TaskbarIcon {
    /// `hwnd` — из [`window_handle`]; `None` — значок не трогаем.
    pub fn new(hwnd: Option<isize>) -> Self {
        Self { hwnd: hwnd.unwrap_or(0), handle: 0 }
    }

    /// `Some(кадр)` — поставить его большим значком окна; `None` — вернуть
    /// значок exe. Повторный `None` ничего не делает. Звать из потока окна
    /// (в рендере или обработчике вида, где есть `&mut Window`/`cx`).
    pub fn set(&mut self, icon: Option<&RenderImage>) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateIcon, DestroyIcon, ICON_BIG, SendMessageW, WM_SETICON,
        };
        if self.hwnd == 0 || (icon.is_none() && self.handle == 0) {
            return;
        }
        let new = match icon {
            Some(image) => match icon_parts(image) {
                Some((width, height, bgra, mask)) => {
                    // SAFETY: буферы живут до конца вызова, `CreateIcon` их копирует.
                    unsafe {
                        CreateIcon(
                            std::ptr::null_mut(),
                            width as i32,
                            height as i32,
                            1,
                            32,
                            mask.as_ptr(),
                            bgra.as_ptr(),
                        ) as isize
                    }
                }
                None => return,
            },
            None => 0,
        };
        if icon.is_some() && new == 0 {
            return;
        }
        // SAFETY: `hwnd` — живое окно программы, сообщение уходит из его же
        // потока; прежний значок уничтожаем после того, как окно получило
        // новый (или значок exe).
        unsafe {
            SendMessageW(self.hwnd as _, WM_SETICON, ICON_BIG as usize, new);
            if self.handle != 0 {
                DestroyIcon(self.handle as _);
            }
        }
        self.handle = new;
    }
}

/// Большой значок окна — вне Windows ничего не делает.
#[cfg(not(windows))]
pub struct TaskbarIcon;

#[cfg(not(windows))]
impl TaskbarIcon {
    pub fn new(_hwnd: Option<isize>) -> Self {
        Self
    }

    pub fn set(&mut self, _icon: Option<&RenderImage>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Кадр 2×2 с известными BGRA-байтами — как его хранит GPUI.
    fn tiny_image() -> Arc<RenderImage> {
        let buffer =
            image::ImageBuffer::from_raw(2, 2, vec![10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 0, 1, 2, 3, 4])
                .expect("буфер 2×2×4");
        Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(image::Frame::new(buffer), 1)))
    }

    #[test]
    fn icon_parts_keeps_bgra_bytes_and_makes_an_empty_mask() {
        let (width, height, bgra, mask) = icon_parts(&tiny_image()).expect("кадр 2×2 разбирается");
        assert_eq!((width, height), (2, 2));
        assert_eq!(bgra, [10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 0, 1, 2, 3, 4]);
        assert_eq!(mask, [0u8; 4], "маска пустая: прозрачность целиком в альфе");
    }

    #[test]
    fn a_missing_window_handles_nothing() {
        // Без HWND и на Windows вызовы обязаны быть пустыми: сюда Win32 не ходит.
        let image = tiny_image();
        let mut taskbar = TaskbarIcon::new(None);
        taskbar.set(None);
        taskbar.set(Some(&image));
        let mut zero = TaskbarIcon::new(Some(0));
        zero.set(Some(&image));
        zero.set(None);
    }

    #[cfg(windows)]
    #[test]
    fn a_zero_window_never_takes_a_handle() {
        let image = tiny_image();
        let mut taskbar = TaskbarIcon::new(Some(0));
        assert_eq!(taskbar.hwnd, 0);
        taskbar.set(Some(&image));
        assert_eq!(taskbar.handle, 0, "при hwnd == 0 CreateIcon не зовётся");
        taskbar.set(None);
        assert_eq!(taskbar.handle, 0);
    }
}
