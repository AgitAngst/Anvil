//! Когда уведомлять о конце долгой задачи, падении программы и ошибках, пока окно Anvil не впереди;
//! ошибка — пока Anvil в трее. Щелчки по ним возвращаются в окно, пока Anvil запущен.
//!
//! Решает поток задач, а не окно: свёрнутое окно не рисует кадров и узнало бы о конце задачи,
//! только когда его развернут. Впереди ли окно — спрашивается у `anvil-platform`, а отправку
//! и активацию тоста WinRT делает `anvil_platform::notification` по нашей идентичности (AUMID,
//! имя «Anvil», значок из папки кеша).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::time::Duration;

use anvil_platform::notification::{Clicks, Identity, Toast};

/// Задача короче — без уведомления: её конец и так видно.
pub const LONG: Duration = Duration::from_secs(15);

/// Настройка «уведомлять» (её меняет окно) и папка для значка.
pub struct Notifier {
    enabled: AtomicBool,
    crash: AtomicBool,
    identity: Identity,
    clicks: Mutex<Option<Clicks>>,
}

impl Notifier {
    pub fn new(enabled: bool, cache: PathBuf) -> Self {
        let identity = Identity::new(
            "AgitAngst.Anvil",
            "Anvil",
            cache.join("anvil.png"),
            include_bytes!(concat!(env!("OUT_DIR"), "/anvil.png")),
        );
        Self { enabled: AtomicBool::new(enabled), crash: AtomicBool::new(true), identity, clicks: Mutex::new(None) }
    }

    /// Куда отдавать щелчки по уведомлениям: строка `launch` или кнопки.
    pub fn set_clicks(&self, tx: Sender<String>, wake: crate::wake::Wake) {
        if let Ok(mut clicks) = self.clicks.lock() {
            *clicks = Some((tx, wake));
        }
    }

    /// Уведомлять ли о падениях программ, запущенных из Anvil.
    pub fn set_crash(&self, on: bool) {
        self.crash.store(on, Ordering::Relaxed);
    }

    /// Программа упала, а окно не впереди (свёрнуто, в трее, перекрыто) — уведомить. Щелчок —
    /// страница предмета, кнопки — «Журнал» и «Запустить снова» (§7.9). `true` — ушло в Windows.
    pub fn crash(&self, title: String, body: String, key: &str) -> bool {
        let show_it = self.crash.load(Ordering::Relaxed) && !in_front();
        if show_it {
            let buttons = vec![
                (crate::i18n::t("Журнал").to_owned(), format!("log:{key}")),
                (crate::i18n::t("Запустить снова").to_owned(), format!("again:{key}")),
            ];
            self.show(Toast { title, body, launch: format!("open:{key}"), buttons });
        }
        show_it
    }

    /// Ошибка, пока окна Anvil не видно (оно в трее): иначе о ней никто не узнает. Щелчок —
    /// открыть Anvil.
    pub fn alert(&self, title: String, body: String) {
        self.show(Toast { title, body, launch: "show".to_owned(), buttons: Vec::new() });
    }

    /// Разовая подсказка: крестик не закрыл Anvil, а спрятал в трей.
    pub fn hint(&self, title: String, body: String) {
        self.show(Toast { title, body, launch: "show".to_owned(), buttons: Vec::new() });
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    /// Задача кончилась: долгая, а окно не впереди — уведомить.
    pub fn job_done(&self, title: String, body: String, took: Duration) {
        if self.enabled.load(Ordering::Relaxed) && took >= LONG && !in_front() {
            self.show(Toast { title, body, launch: "show".to_owned(), buttons: Vec::new() });
        }
    }

    /// Показать в фоне.
    fn show(&self, toast: Toast) {
        let clicks = self.clicks.lock().ok().and_then(|c| c.clone());
        let identity = self.identity.clone();
        std::thread::spawn(move || {
            if let Err(e) = anvil_platform::notification::show(&toast, &identity, clicks) {
                eprintln!("notification: {e}");
            }
        });
    }
}

/// Если ОС не умеет определять активное окно, фоновые уведомления не отправляем.
fn in_front() -> bool {
    anvil_platform::in_foreground().unwrap_or(true)
}
