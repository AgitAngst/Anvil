//! Когда уведомлять о конце долгой задачи, падении программы и ошибках, пока окно Anvil не впереди;
//! ошибка — пока Anvil в трее. Щелчки по ним возвращаются в окно, пока Anvil запущен.
//!
//! Решает вызывающая сторона / фоновый поток, а не само окно: свёрнутое или спрятанное в трей окно
//! не рисует кадров и узнало бы о конце задачи, только когда его развернут. Впереди ли окно —
//! спрашивается у `anvil-platform`, а отправку и активацию тоста WinRT делает
//! `anvil_platform::notification` по нашей идентичности (AUMID, имя «Anvil», значок из папки кеша).
//! Значок задаёт оболочка (`icon_png` в [`Notifier::new`]): egui-оболочка берёт его из своего
//! `OUT_DIR`, GPUI-оболочка — из общих ресурсов программы.
//!
//! Повторная отправка одного и того же события подавляется ключом дедупликации: повторное событие
//! о той же задаче или том же запуске второй тост не покажет.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anvil_platform::notification::{Clicks, Identity, Toast};

/// Задача короче — без уведомления: её конец и так видно.
pub const LONG: Duration = Duration::from_secs(15);

/// Сколько ключей дедупликации держать: события приходят по возрастающим номерам, старые
/// повторяться не могут, поэтому вытеснение самых давних дублей не воскрешает.
const MAX_SENT: usize = 1024;

/// Отправка тоста платформой: подменяется в тестах записывающим подменным отправителем.
type SendFn = Arc<dyn Fn(&Toast, &Identity, Option<Clicks>) -> Result<(), String> + Send + Sync>;

/// Настройка «уведомлять» (её меняет окно) и папка для значка.
pub struct Notifier {
    enabled: AtomicBool,
    crash: AtomicBool,
    identity: Identity,
    clicks: Mutex<Option<Clicks>>,
    sent: Mutex<VecDeque<String>>,
    send: SendFn,
    foreground: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl Notifier {
    pub fn new(enabled: bool, cache: PathBuf, icon_png: &'static [u8]) -> Self {
        let identity = Identity::new("AgitAngst.Anvil", "Anvil", cache.join("anvil.png"), icon_png);
        Self {
            enabled: AtomicBool::new(enabled),
            crash: AtomicBool::new(true),
            identity,
            clicks: Mutex::new(None),
            sent: Mutex::new(VecDeque::new()),
            send: Arc::new(anvil_platform::notification::show),
            foreground: Arc::new(in_front),
        }
    }

    /// Куда отдавать щелчки по уведомлениям: строка `launch` или кнопки.
    pub fn set_clicks(&self, tx: std::sync::mpsc::Sender<String>, wake: crate::wake::Wake) {
        if let Ok(mut clicks) = self.clicks.lock() {
            *clicks = Some((tx, wake));
        }
    }

    /// Уведомлять ли о падениях программ, запущенных из Anvil.
    pub fn set_crash(&self, on: bool) {
        self.crash.store(on, Ordering::Relaxed);
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    /// Программа упала, а окно не впереди (свёрнуто, в трее, перекрыто) — уведомить. Щелчок —
    /// страница предмета, кнопки — «Журнал» и «Запустить снова» (§7.9). `true` — ушло в Windows
    /// (или уже уходило раньше по тому же ключу: дубль тост не покажет, но и в окно второй раз
    /// сообщать не нужно).
    pub fn crash(&self, title: String, body: String, key: &str) -> bool {
        let show_it = self.crash.load(Ordering::Relaxed) && !self.front();
        if show_it {
            let buttons = vec![
                (crate::i18n::t("Журнал").to_owned(), format!("log:{key}")),
                (crate::i18n::t("Запустить снова").to_owned(), format!("again:{key}")),
            ];
            self.show(Toast { title, body, launch: format!("open:{key}"), buttons });
        }
        show_it
    }

    /// Падение конкретного запуска: щелчок и кнопка «Журнал» несут номер запуска (`run:{id}`),
    /// чтобы оболочка открыла журнал именно его, а не последний запуск того же предмета.
    /// `true` — ушло в Windows или уже показывалось по этому запуску.
    pub fn crash_run(&self, title: String, body: String, run_id: u64) -> bool {
        if !self.crash.load(Ordering::Relaxed) || self.front() {
            return false;
        }
        if !self.claim(&format!("run:{run_id}")) {
            return true;
        }
        let arg = format!("run:{run_id}");
        let buttons = vec![(crate::i18n::t("Журнал").to_owned(), arg.clone())];
        self.show(Toast { title, body, launch: arg, buttons });
        true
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

    /// Задача кончилась: долгая, а окно не впереди — уведомить. Щелчок только показывает окно.
    pub fn job_done(&self, title: String, body: String, took: Duration) -> bool {
        self.job_done_launch(title, body, took, "show".to_owned(), "")
    }

    /// Задача кончилась — уведомить, если она долгая, уведомления включены и окно не впереди.
    /// `launch` — что вернётся по щелчку по тосту (например, `job:{id}` — журнал задачи);
    /// `dedup_key` — ключ подавления повторов (`""` — без подавления). `true` — ушло в Windows
    /// или уже показывалось по этому ключу.
    pub fn job_done_launch(
        &self,
        title: String,
        body: String,
        took: Duration,
        launch: String,
        dedup_key: &str,
    ) -> bool {
        if !self.enabled.load(Ordering::Relaxed) || took < LONG || self.front() {
            return false;
        }
        if !dedup_key.is_empty() && !self.claim(dedup_key) {
            return true;
        }
        let buttons = if launch.starts_with("job:") {
            vec![(crate::i18n::t("Журнал").to_owned(), launch.clone())]
        } else {
            Vec::new()
        };
        self.show(Toast { title, body, launch, buttons });
        true
    }

    /// Запомнить ключ отправки: `true` — впервые, `false` — уже показывали.
    fn claim(&self, key: &str) -> bool {
        let Ok(mut sent) = self.sent.lock() else { return true };
        if sent.iter().any(|seen| seen == key) {
            return false;
        }
        sent.push_back(key.to_owned());
        while sent.len() > MAX_SENT {
            sent.pop_front();
        }
        true
    }

    fn front(&self) -> bool {
        (self.foreground)()
    }

    /// Показать в фоне: отправка WinRT не должна держать ни окно, ни поток задач.
    fn show(&self, toast: Toast) {
        let clicks = self.clicks.lock().ok().and_then(|c| c.clone());
        let identity = self.identity.clone();
        let send = self.send.clone();
        std::thread::spawn(move || {
            if let Err(e) = send(&toast, &identity, clicks) {
                eprintln!("notification: {e}");
            }
        });
    }
}

/// Если ОС не умеет определять активное окно, фоновые уведомления не отправляем.
fn in_front() -> bool {
    anvil_platform::in_foreground().unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Record = (String, String, String, Vec<(String, String)>);

    fn fake(enabled: bool, crash_on: bool, front: bool) -> (Notifier, Arc<Mutex<Vec<Record>>>, Arc<AtomicBool>) {
        let records = Arc::new(Mutex::new(Vec::new()));
        let front_flag = Arc::new(AtomicBool::new(front));
        let mut notifier = Notifier::new(enabled, PathBuf::from("cache"), b"png");
        notifier.set_crash(crash_on);
        let sink = records.clone();
        notifier.send = Arc::new(move |toast, _identity, _clicks| {
            sink.lock().unwrap().push((
                toast.title.clone(),
                toast.body.clone(),
                toast.launch.clone(),
                toast.buttons.clone(),
            ));
            Ok(())
        });
        let flag = front_flag.clone();
        notifier.foreground = Arc::new(move || flag.load(Ordering::Relaxed));
        (notifier, records, front_flag)
    }

    fn wait_for(records: &Arc<Mutex<Vec<Record>>>, count: usize) -> Vec<Record> {
        for _ in 0..400 {
            let seen = records.lock().unwrap().clone();
            if seen.len() >= count {
                return seen;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        records.lock().unwrap().clone()
    }

    #[test]
    fn long_job_reaches_windows_once_per_key() {
        let (notifier, records, _) = fake(true, true, false);
        assert!(notifier.job_done_launch("t".into(), "b".into(), LONG, "job:7".into(), "job:7"));
        assert!(notifier.job_done_launch("t".into(), "b".into(), LONG, "job:7".into(), "job:7"), "дубль подавлен");
        let seen = wait_for(&records, 1);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].2, "job:7");
        assert_eq!(seen[0].3[0].1, "job:7");
    }

    #[test]
    fn short_job_and_disabled_and_front_window_stay_silent_without_claiming() {
        let (notifier, records, front) = fake(true, true, false);
        assert!(!notifier.job_done_launch(
            "t".into(),
            "b".into(),
            LONG - Duration::from_secs(1),
            "job:1".into(),
            "job:1"
        ));
        front.store(true, Ordering::Relaxed);
        assert!(!notifier.job_done_launch("t".into(), "b".into(), LONG, "job:1".into(), "job:1"));
        assert_eq!(records.lock().unwrap().len(), 0);
        // Подавлялись, но не помечались отправленными: окно ушло на второй план — тост уходит.
        front.store(false, Ordering::Relaxed);
        assert!(notifier.job_done_launch("t".into(), "b".into(), LONG, "job:1".into(), "job:1"));
        assert_eq!(wait_for(&records, 1).len(), 1);

        let (off, off_records, _) = fake(false, true, false);
        assert!(!off.job_done("t".into(), "b".into(), LONG));
        assert_eq!(off_records.lock().unwrap().len(), 0);
    }

    #[test]
    fn crash_run_carries_run_id_and_dedups() {
        let (notifier, records, _) = fake(true, true, false);
        assert!(notifier.crash_run("упал".into(), "тело".into(), 42));
        assert!(notifier.crash_run("упал".into(), "тело".into(), 42), "тот же запуск повторно не тостим");
        let seen = wait_for(&records, 1);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].2, "run:42");
        assert!(seen[0].3.iter().any(|(_, arg)| arg == "run:42"), "кнопка журнала — тот же запуск");
        assert_eq!(seen[0].3.len(), 1);
    }

    #[test]
    fn crash_run_silent_when_disabled_or_in_front() {
        let (off, off_records, _) = fake(true, false, false);
        assert!(!off.crash_run("t".into(), "b".into(), 1));
        assert_eq!(off_records.lock().unwrap().len(), 0);
        let (front, front_records, _) = fake(true, true, true);
        assert!(!front.crash_run("t".into(), "b".into(), 2));
        assert_eq!(front_records.lock().unwrap().len(), 0);
    }

    #[test]
    fn legacy_crash_keeps_key_arguments() {
        let (notifier, records, _) = fake(true, true, false);
        assert!(notifier.crash("t".into(), "b".into(), "demo"));
        let seen = wait_for(&records, 1);
        assert_eq!(seen[0].2, "open:demo");
        assert!(seen[0].3.iter().any(|(_, arg)| arg == "log:demo"));
        assert!(seen[0].3.iter().any(|(_, arg)| arg == "again:demo"));
    }

    #[test]
    fn claim_evicts_oldest_beyond_capacity() {
        let (notifier, _, _) = fake(true, true, false);
        assert!(notifier.claim("k0"));
        assert!(!notifier.claim("k0"));
        for i in 1..=MAX_SENT {
            assert!(notifier.claim(&format!("k{i}")));
        }
        assert!(notifier.claim("k0"), "самый давний ключ вытеснен — его повтор снова пройдёт");
    }
}
