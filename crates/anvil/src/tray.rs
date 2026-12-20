//! Значок в трее (§7.9) со стороны приложения: переводы меню, просьбы окна
//! (`Request`), сборка строк меню и передача системной части в `anvil-platform`.
//!
//! Системную часть — значок, его меню и события щелчков — создаёт `anvil_platform::tray`:
//! платформа получает RGBA-значок, подпись-подсказку и готовые строки меню
//! с непрозрачными id; id обратно разбирает `Request::parse`. Красная точка —
//! что-то упало или не удалось, пока окна не видно.
//!
//! Значок живёт в главном потоке (там же, где окно): его сообщения разбирает цикл
//! окна, а обработчики отправляют просьбы в канал и будят окно.

use std::sync::mpsc::Sender;

/// Что попросили в трее.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Show,
    Quick,
    Quit,
    /// Главное действие предмета (ключ Пульта): к окну, запустить.
    Main(String),
    /// Страница предмета.
    Page(String),
    /// Остановить предмет (своё из кода — сразу, остальное — с вопросом в окне).
    Stop(String),
}

impl Request {
    fn id(&self) -> String {
        match self {
            Request::Show => "show".to_owned(),
            Request::Quick => "quick".to_owned(),
            Request::Quit => "quit".to_owned(),
            Request::Main(key) => format!("main:{key}"),
            Request::Page(key) => format!("page:{key}"),
            Request::Stop(key) => format!("stop:{key}"),
        }
    }

    /// Обратно из id пункта меню.
    pub fn parse(id: &str) -> Option<Request> {
        match id {
            "show" => return Some(Request::Show),
            "quick" => return Some(Request::Quick),
            "quit" => return Some(Request::Quit),
            _ => {}
        }
        let (kind, key) = id.split_once(':')?;
        let key = key.to_owned();
        match kind {
            "main" => Some(Request::Main(key)),
            "page" => Some(Request::Page(key)),
            "stop" => Some(Request::Stop(key)),
            _ => None,
        }
    }
}

/// Сколько ОС ждёт второго щелчка, чтобы счесть его двойным: спрашивает платформа.
pub fn double_click() -> std::time::Duration {
    anvil_platform::tray::double_click()
}

/// Строка меню трея со стороны приложения: переведённый текст и `Request`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// Заголовок группы: серый, не нажимается.
    Header(String),
    /// Пункт; клавиши справа (`Alt+1`) — только подсказка.
    Item(String, Option<String>, Request),
    /// Подменю: подпись и пункты.
    Sub(String, Vec<(String, Request)>),
    Separator,
}

impl Entry {
    /// Строка системной части: тот же текст, id — из `Request`.
    fn to_platform(&self) -> anvil_platform::tray::Entry {
        use anvil_platform::tray::Entry as Platform;
        match self {
            Entry::Header(text) => Platform::Header(text.clone()),
            Entry::Item(text, hint, request) => {
                Platform::Item { label: text.clone(), hint: hint.clone(), id: request.id() }
            }
            Entry::Sub(text, items) => Platform::Sub {
                label: text.clone(),
                items: items.iter().map(|(label, request)| (label.clone(), request.id())).collect(),
            },
            Entry::Separator => Platform::Separator,
        }
    }
}

pub struct Tray {
    inner: anvil_platform::tray::Tray,
}

impl Tray {
    /// Значок с меню; просьбы — в `tx`, после каждой окно будится.
    pub fn new(tx: Sender<Request>, wake: crate::wake::Wake, menu: Vec<Entry>) -> Result<Tray, String> {
        const SIZE: u32 = 32;
        let rgba = include_bytes!(concat!(env!("OUT_DIR"), "/tray.rgba")).to_vec();
        let entries: Vec<anvil_platform::tray::Entry> = menu.iter().map(Entry::to_platform).collect();
        let inner = anvil_platform::tray::Tray::new(rgba, SIZE, "Anvil", entries, move |event| {
            use anvil_platform::tray::TrayEvent;
            let request = match event {
                TrayEvent::Click => Request::Quick,
                TrayEvent::DoubleClick => Request::Show,
                TrayEvent::Menu(id) => match Request::parse(&id) {
                    Some(request) => request,
                    // Заголовки и подменю: id не разбирается — не действие.
                    None => return,
                },
            };
            let _ = tx.send(request);
            wake();
        })?;
        Ok(Tray { inner })
    }

    /// Красная точка на значке.
    pub fn set_alert(&mut self, on: bool) {
        self.inner.set_alert(on);
    }

    /// Пересобрать меню, если оно изменилось.
    pub fn set_menu(&mut self, entries: Vec<Entry>) {
        self.inner.set_menu(entries.iter().map(Entry::to_platform).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip_through_menu_ids() {
        for request in [
            Request::Show,
            Request::Quick,
            Request::Quit,
            Request::Main(r"d:\dev\lantern|lantern-desktop".into()),
            Request::Page("k|x".into()),
            Request::Stop("k|y".into()),
        ] {
            assert_eq!(Request::parse(&request.id()), Some(request));
        }
        assert_eq!(Request::parse("header:3"), None);
    }

    #[test]
    fn entries_carry_the_request_id_to_the_platform() {
        use anvil_platform::tray::Entry as Platform;
        assert_eq!(
            Entry::Item("Открыть Anvil".into(), None, Request::Show).to_platform(),
            Platform::Item { label: "Открыть Anvil".into(), hint: None, id: "show".into() }
        );
        assert_eq!(
            Entry::Sub("Служба".into(), vec![("Журнал".into(), Request::Page("k".into()))]).to_platform(),
            Platform::Sub { label: "Служба".into(), items: vec![("Журнал".into(), "page:k".into())] }
        );
        assert_eq!(Entry::Header("Anvil".into()).to_platform(), Platform::Header("Anvil".into()));
        assert_eq!(Entry::Separator.to_platform(), Platform::Separator);
    }
}
