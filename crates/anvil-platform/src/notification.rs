//! Тост-уведомления: отправка текста, кнопок и возврат активации вызывающей стороне.
//! Идентификатор приложения (AUMID), отображаемое имя и значок задаёт приложение, а не платформа.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

/// Куда отдать активацию уведомления и как разбудить вызывающую сторону.
pub type Clicks = (Sender<String>, Arc<dyn Fn() + Send + Sync>);

/// Уведомление: заголовок, текст; `launch` — что вернётся при щелчке по нему; кнопки — подпись и
/// что вернётся при щелчке по ней.
pub struct Toast {
    pub title: String,
    pub body: String,
    pub launch: String,
    pub buttons: Vec<(String, String)>,
}

/// Кто показывает уведомление: AUMID и его описание для Windows (имя и значок).
#[derive(Clone)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Identity {
    aumid: String,
    display_name: String,
    icon_path: PathBuf,
    icon_png: &'static [u8],
}

impl Identity {
    /// `icon_png` — байты PNG, записываемые в `icon_path`, если файла ещё нет.
    pub fn new(
        aumid: impl Into<String>,
        display_name: impl Into<String>,
        icon_path: PathBuf,
        icon_png: &'static [u8],
    ) -> Self {
        let (aumid, display_name) = (aumid.into(), display_name.into());
        assert!(!aumid.is_empty() && !aumid.contains('\0'));
        assert!(!display_name.is_empty() && !display_name.contains('\0'));
        Self { aumid, display_name, icon_path, icon_png }
    }
}

/// Показать уведомление. Активация (строка `launch` или кнопки) придёт в канал из `clicks`,
/// затем вызывающая сторона разбудится; без `clicks` уведомление просто показывается.
pub fn show(toast: &Toast, identity: &Identity, clicks: Option<Clicks>) -> Result<(), String> {
    imp(toast, identity, clicks)
}

#[cfg(any(windows, test))]
fn deliver(tx: &Sender<String>, wake: &dyn Fn(), arg: String) {
    if tx.send(arg).is_ok() {
        wake();
    }
}

#[cfg(windows)]
fn imp(toast: &Toast, identity: &Identity, clicks: Option<Clicks>) -> Result<(), String> {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager};
    use windows::core::{HSTRING, IInspectable, Interface, Ref};

    register(identity)?;
    let err = |e: windows::core::Error| e.message();
    let doc = XmlDocument::new().map_err(err)?;
    doc.LoadXml(&HSTRING::from(xml(toast))).map_err(err)?;
    let note = ToastNotification::CreateToastNotification(&doc).map_err(err)?;
    if let Some((tx, wake)) = clicks {
        // Обработчик зовётся в потоке COM, не в окне: строку — в канал, вызывающую сторону — разбудить.
        let handler = TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_: Ref<ToastNotification>, args: Ref<IInspectable>| {
                let arg = args
                    .as_ref()
                    .and_then(|a| a.cast::<ToastActivatedEventArgs>().ok())
                    .and_then(|a| a.Arguments().ok())
                    .map(|h| h.to_string_lossy())
                    .unwrap_or_default();
                deliver(&tx, &*wake, arg);
                Ok(())
            },
        );
        note.Activated(&handler).map_err(err)?;
    }
    let notifier =
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(identity.aumid.as_str())).map_err(err)?;
    notifier.Show(&note).map_err(err)?;
    if let Ok(mut live) = LIVE.lock() {
        live.push_back(note);
        while live.len() > 8 {
            live.pop_front();
        }
    }
    Ok(())
}

#[cfg(not(windows))]
use unsupported_show as imp;

#[cfg(any(not(windows), test))]
fn unsupported_show(_toast: &Toast, _identity: &Identity, _clicks: Option<Clicks>) -> Result<(), String> {
    Err("notifications are Windows only".to_owned())
}

/// Показанные уведомления: живут, пока их могут нажать (Windows держит обработчик у объекта).
#[cfg(windows)]
static LIVE: std::sync::Mutex<std::collections::VecDeque<windows::UI::Notifications::ToastNotification>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// Описать AUMID для Windows: отображаемое имя и значок (PNG по пути из `Identity`).
#[cfg(windows)]
fn register(identity: &Identity) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegSetValueExW,
    };

    let icon = &identity.icon_path;
    if !icon.exists() {
        if let Some(dir) = icon.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(icon, identity.icon_png).map_err(|e| e.to_string())?;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let subkey = wide(&format!(r"Software\Classes\AppUserModelId\{}", identity.aumid));
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: строки оканчиваются нулём и живут до конца вызовов; ключ закрывается ниже.
    unsafe {
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        );
        if status != 0 {
            return Err(format!("registry: {status}"));
        }
        let icon = icon.to_string_lossy().into_owned();
        for (name, value) in [("DisplayName", identity.display_name.as_str()), ("IconUri", icon.as_str())] {
            let (name, value) = (wide(name), wide(value));
            RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32);
        }
        RegCloseKey(key);
    }
    Ok(())
}

/// XML тоста WinRT: текст и идентификаторы запуска/кнопок экранируются одинаково.
#[cfg_attr(not(windows), allow(dead_code))]
fn xml(toast: &Toast) -> String {
    let buttons: String = toast
        .buttons
        .iter()
        .map(|(label, arg)| {
            format!(
                "<action content=\"{}\" arguments=\"{}\" activationType=\"foreground\"/>",
                escape(label),
                escape(arg)
            )
        })
        .collect();
    let actions = if buttons.is_empty() { String::new() } else { format!("<actions>{buttons}</actions>") };
    format!(
        "<toast launch=\"{}\" activationType=\"foreground\"><visual><binding template=\"ToastGeneric\">\
         <text>{}</text><text>{}</text></binding></visual>{actions}</toast>",
        escape(&toast.launch),
        escape(&toast.title),
        escape(&toast.body)
    )
}

#[cfg_attr(not(windows), allow(dead_code))]
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_is_queued_before_waking() {
        let (tx, rx) = std::sync::mpsc::channel();
        for id in ["log:demo", "again:demo"] {
            deliver(&tx, &|| assert_eq!(rx.try_recv().unwrap(), id), id.into());
            assert!(rx.try_recv().is_err());
        }
        drop(rx);
        deliver(&tx, &|| panic!("closed receiver"), "show".into());
    }

    #[test]
    fn escapes_xml() {
        assert_eq!(escape(r#"a < b & "c""#), "a &lt; b &amp; &quot;c&quot;");
    }

    #[test]
    fn toast_xml_escapes_text_and_carries_button_arguments() {
        let toast = Toast {
            title: "Падение <b>".to_owned(),
            body: "код & выход".to_owned(),
            launch: "open:run-1".to_owned(),
            buttons: vec![
                ("Журнал".to_owned(), "log:run-1".to_owned()),
                ("Запустить снова".to_owned(), "again:run-1".to_owned()),
            ],
        };
        let xml = xml(&toast);
        assert!(xml.contains(r#"launch="open:run-1""#), "{xml}");
        assert!(xml.contains(r#"arguments="log:run-1""#), "{xml}");
        assert!(xml.contains(r#"arguments="again:run-1""#), "{xml}");
        assert!(xml.contains("Падение &lt;b&gt;") && xml.contains("код &amp; выход"), "{xml}");
        assert!(!xml.contains("<b>"), "{xml}");
    }

    #[test]
    fn unsupported_show_is_not_success() {
        let toast =
            Toast { title: "t".to_owned(), body: "b".to_owned(), launch: "show".to_owned(), buttons: Vec::new() };
        let identity = Identity::new("Example.App", "Example", PathBuf::from("icon.png"), b"");
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(unsupported_show(&toast, &identity, Some((tx, Arc::new(|| panic!())))).is_err());
        assert!(rx.try_recv().is_err());
    }
}
