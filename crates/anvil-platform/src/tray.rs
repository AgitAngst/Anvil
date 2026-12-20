//! Системный значок в трее: создание значка, его меню и события щелчков.
//!
//! Платформа не знает ни имён приложений, ни переводов, ни действий приложения:
//! пункт меню несёт непрозрачный `id` (собирает вызывающая сторона), подпись и
//! подсказку тоже задаёт она. Событие щелчка приходит одно — `Click` или
//! `DoubleClick`, дальнейшая политика (ожидание двойного щелчка и т. п.) — у приложения.
//!
//! Реализация на Windows требует фичи `tray` (`tray-icon` подключается только так);
//! без неё и на других ОС — заглушка: создание возвращает ошибку, остальные методы
//! ничего не меняют. Доступность определяет этот модуль, не вызывающая сторона.

#[cfg(all(windows, feature = "tray"))]
use std::sync::Arc;
use std::time::Duration;

/// Строка меню трея. `id` пункта — непрозрачная строка вызывающей стороны:
/// что она значит, платформа не знает и обратно отдаёт её в [`TrayEvent::Menu`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// Заголовок группы: серый, не нажимается.
    Header(String),
    /// Пункт меню; `hint` (например, клавиши `Alt+1`) — только подсказка справа.
    Item {
        label: String,
        hint: Option<String>,
        id: String,
    },
    /// Подменю: подпись и пункты `(подпись, id)`.
    Sub {
        label: String,
        items: Vec<(String, String)>,
    },
    Separator,
}

/// Событие трея: выбран пункт меню (`Menu(id)`) или значок щелкнули.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    Menu(String),
    Click,
    DoubleClick,
}

/// Сколько ОС ждёт второго щелчка, чтобы счесть его двойным.
#[cfg(windows)]
pub fn double_click() -> Duration {
    // SAFETY: вызов без аргументов.
    let ms = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() };
    Duration::from_millis(u64::from(ms.clamp(200, 900)))
}

#[cfg(not(windows))]
pub fn double_click() -> Duration {
    Duration::from_millis(500)
}

/// Открыто ли сейчас всплывающее меню (меню трея): пересобрать его — значит закрыть под курсором.
#[cfg(all(windows, feature = "tray"))]
fn menu_open() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GUI_POPUPMENUMODE, GUITHREADINFO, GetGUIThreadInfo};
    // SAFETY: структура на стеке, размер задан перед вызовом; 0 — поток, который сейчас впереди.
    unsafe {
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        GetGUIThreadInfo(0, &mut info) != 0 && info.flags & GUI_POPUPMENUMODE != 0
    }
}

#[cfg(all(windows, feature = "tray"))]
type Handler = dyn Fn(TrayEvent) + Send + Sync;

// Обработчики tray-icon глобальны и устанавливаются только один раз. Слабая
// ссылка позволяет пересоздать значок, не удерживая канал закрытого окна.
#[cfg(all(windows, feature = "tray"))]
static ACTIVE: std::sync::Mutex<Option<std::sync::Weak<Handler>>> = std::sync::Mutex::new(None);

#[cfg(all(windows, feature = "tray"))]
fn dispatch(event: TrayEvent) {
    let handler = ACTIVE.lock().ok().and_then(|slot| slot.as_ref()?.upgrade());
    if let Some(handler) = handler {
        handler(event);
    }
}

#[cfg(all(windows, feature = "tray"))]
pub struct Tray {
    _handler: Arc<Handler>,
    icon: tray_icon::TrayIcon,
    plain: tray_icon::Icon,
    dot: tray_icon::Icon,
    alert: bool,
    menu: Vec<Entry>,
}

#[cfg(all(windows, feature = "tray"))]
impl Tray {
    /// Значок из RGBA (`size`×`size`) с подсказкой `tooltip` и меню; события — в `on_event`.
    /// Ошибка создания значка возвращается, полусозданного значка не остаётся.
    pub fn new(
        rgba: Vec<u8>,
        size: u32,
        tooltip: &str,
        menu: Vec<Entry>,
        on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
    ) -> Result<Tray, String> {
        use tray_icon::menu::MenuEvent;
        use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        let plain = tray_icon::Icon::from_rgba(rgba.clone(), size, size).map_err(|e| e.to_string())?;
        let dot = tray_icon::Icon::from_rgba(with_dot(rgba, size), size, size).map_err(|e| e.to_string())?;
        let icon = TrayIconBuilder::new()
            .with_icon(plain.clone())
            .with_tooltip(tooltip)
            .with_menu(Box::new(build(&menu)?))
            // Левый щелчок — событие `Click`, меню — по правому.
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;

        let handler: Arc<Handler> = Arc::new(on_event);
        {
            let mut slot = ACTIVE.lock().map_err(|e| e.to_string())?;
            if slot.as_ref().and_then(std::sync::Weak::upgrade).is_some() {
                return Err("tray already active".into());
            }
            *slot = Some(Arc::downgrade(&handler));
        }
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            dispatch(TrayEvent::Menu(event.id.0));
        }));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            let tray_event = match event {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
                    TrayEvent::Click
                }
                TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => TrayEvent::DoubleClick,
                _ => return,
            };
            dispatch(tray_event);
        }));
        Ok(Tray { _handler: handler, icon, plain, dot, alert: false, menu })
    }

    /// Красная точка на значке.
    pub fn set_alert(&mut self, on: bool) {
        if on != self.alert {
            self.alert = on;
            let icon = if on { self.dot.clone() } else { self.plain.clone() };
            let _ = self.icon.set_icon(Some(icon));
        }
    }

    /// Пересобрать меню, если оно изменилось.
    pub fn set_menu(&mut self, entries: Vec<Entry>) {
        // Меню открыто — не трогать: пересобранное закрыло бы его под курсором.
        if entries == self.menu || menu_open() {
            return;
        }
        if let Ok(menu) = build(&entries) {
            self.icon.set_menu(Some(Box::new(menu)));
            self.menu = entries;
        }
    }
}

#[cfg(all(windows, feature = "tray"))]
fn build(entries: &[Entry]) -> Result<tray_icon::menu::Menu, String> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

    let err = |e: tray_icon::menu::Error| e.to_string();
    let menu = Menu::new();
    for (n, entry) in entries.iter().enumerate() {
        match entry {
            Entry::Header(text) => {
                menu.append(&MenuItem::with_id(format!("header:{n}"), text, false, None)).map_err(err)?;
            }
            Entry::Item { label, hint, id } => {
                // Подсказка — после табуляции: так Windows ставит её справа, как у сочетаний.
                let text = match hint {
                    Some(hint) => format!("{label}\t{hint}"),
                    None => label.clone(),
                };
                menu.append(&MenuItem::with_id(id.clone(), text, true, None)).map_err(err)?;
            }
            Entry::Sub { label, items } => {
                let sub = Submenu::with_id(format!("sub:{n}"), label, true);
                for (text, id) in items {
                    sub.append(&MenuItem::with_id(id.clone(), text, true, None)).map_err(err)?;
                }
                menu.append(&sub).map_err(err)?;
            }
            Entry::Separator => menu.append(&PredefinedMenuItem::separator()).map_err(err)?,
        }
    }
    Ok(menu)
}

/// Красная точка Ø6 из 16 в правом нижнем углу, с прозрачным кольцом: видна на любой
/// панели задач.
#[cfg(all(windows, feature = "tray"))]
fn with_dot(mut px: Vec<u8>, size: u32) -> Vec<u8> {
    let [dr, dg, db] = [0xF2_u8, 0x67, 0x6B];
    let s = size as f32;
    let (r, ring) = (s * 3.0 / 16.0, s / 16.0);
    let c = s - r - ring;
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            let i = ((y * size + x) * 4) as usize;
            let hole = (r + ring + 0.5 - d).clamp(0.0, 1.0);
            let a = f32::from(px[i + 3]) / 255.0 * (1.0 - hole);
            let cover = (r + 0.5 - d).clamp(0.0, 1.0);
            let out = cover + a * (1.0 - cover);
            if out > 0.0 {
                for (k, dc) in [dr, dg, db].into_iter().enumerate() {
                    let v = (f32::from(dc) * cover + f32::from(px[i + k]) * a * (1.0 - cover)) / out;
                    px[i + k] = v.round() as u8;
                }
            }
            px[i + 3] = (out * 255.0).round() as u8;
        }
    }
    px
}

/// Заглушка: трей не реализован на этой платформе или без фичи `tray`.
#[cfg(not(all(windows, feature = "tray")))]
pub struct Tray;

#[cfg(not(all(windows, feature = "tray")))]
impl Tray {
    pub fn new(
        _rgba: Vec<u8>,
        _size: u32,
        _tooltip: &str,
        _menu: Vec<Entry>,
        _on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
    ) -> Result<Tray, String> {
        Err("tray is not supported on this platform".to_owned())
    }

    pub fn set_alert(&mut self, _on: bool) {}

    pub fn set_menu(&mut self, _entries: Vec<Entry>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(windows, feature = "tray"))]
    #[test]
    fn failed_creation_and_recreation_do_not_leak_handlers() {
        assert!(Tray::new(vec![0; 3], 16, "Example", vec![], |_| panic!()).is_err());
        for _ in 0..2 {
            let (tx, rx) = std::sync::mpsc::channel();
            let tray = Tray::new(vec![255; 16 * 16 * 4], 16, "Example", vec![], move |event| {
                tx.send(event).unwrap();
            })
            .unwrap();
            dispatch(TrayEvent::Click);
            assert_eq!(rx.try_recv().unwrap(), TrayEvent::Click);
            drop(tray);
            dispatch(TrayEvent::DoubleClick);
            assert_eq!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
        }
    }

    #[test]
    fn double_click_time_is_in_the_system_range() {
        let ms = double_click().as_millis();
        assert!((200..=900).contains(&ms), "double click time {ms} ms out of range");
    }

    #[cfg(not(all(windows, feature = "tray")))]
    #[test]
    fn stub_tray_fails_without_side_effects() {
        let result = Tray::new(vec![0; 4], 1, "Example", Vec::new(), |_| {});
        assert!(result.is_err(), "unsupported tray must not report success");
    }
}
