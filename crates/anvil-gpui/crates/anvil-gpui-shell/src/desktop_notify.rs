//! Уведомления Windows о долгих задачах Кузницы и падениях запусков (задача 9.3 OpenSpec
//! `migrate-anvil-desktop`), эталон — `crates/anvil/src/notify.rs` и щелчки тостов в
//! `crates/anvil/src/ui/mod.rs`.
//!
//! Политика показа, отправка и подавление повторов — в ядре (`anvil_core::notify`): тост уходит,
//! только если задача долгая (или это падение), уведомления включены и окно Anvil не впереди.
//! Здесь — только оболочная часть: создание отправителя один раз для рабочего профиля, мост
//! щелчков Windows → `async_channel` → `spawn_in` (как `working.rs`/`activity.rs`) и переход по
//! щелчку: `desktop_show` (трей) и журнал именно того запуска/задачи, что в тосте, — номера
//! едут в аргументах `run:{id}`/`job:{id}`, а не ключом предмета.
//!
//! В демо и `--config` системных действий нет: инициализация требует `can_edit()`, точки входа
//! молчат без отправителя.

use std::collections::HashSet;
use std::sync::Arc;

use anvil_core::jobs::{Job, Outcome};
use anvil_core::runs::Run;

use super::*;

/// Значок тостов Windows: общий с egui-оболочкой файл программы.
const ICON_PNG: &[u8] = include_bytes!("../../../../anvil/assets/icon/icon-128.png");

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Состояние уведомлений: отправитель ядра, слушатель щелчков и память уже показанного,
/// чтобы повторное событие о той же задаче/запуске второй тост не дало.
#[derive(Default)]
pub(super) struct State {
    notifier: Option<Arc<anvil_core::notify::Notifier>>,
    _listener: Option<Task<()>>,
    notified_jobs: HashSet<u64>,
    notified_runs: HashSet<u64>,
    /// Запуск, чей журнал открыла страница программы по щелчку уведомления: `program.rs`
    /// показывает журнал именно его, а не последнего запуска предмета.
    log_run: Option<u64>,
    started: bool,
}

impl State {
    /// `true` — впервые сообщаем об этой задаче.
    fn claim_job(&mut self, id: u64) -> bool {
        self.notified_jobs.insert(id)
    }

    /// `true` — впервые сообщаем о падении этого запуска.
    fn claim_run(&mut self, id: u64) -> bool {
        self.notified_runs.insert(id)
    }
}

/// Что значит щелчок по уведомлению: строка активации платформы разбирается один раз здесь.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Click {
    /// Просто окно (`show` и всё незнакомое).
    Show,
    /// Журнал задачи Кузницы по её номеру.
    Job(u64),
    /// Журнал запуска по его номеру (`run:`/`log:`/`again:`/`open:` с числом).
    Run(u64),
    /// Старый формат по ключу предмета (`open:{key}` и т.п.): последний запуск предмета.
    Key(String),
}

pub(super) fn parse_click(raw: &str) -> Click {
    let Some((kind, rest)) = raw.split_once(':') else { return Click::Show };
    match kind {
        "job" => rest.parse().map(Click::Job).unwrap_or(Click::Show),
        "run" | "log" | "again" | "open" => match rest.parse::<u64>() {
            Ok(id) => Click::Run(id),
            Err(_) if !rest.is_empty() => Click::Key(rest.to_owned()),
            Err(_) => Click::Show,
        },
        _ => Click::Show,
    }
}

/// Показываемый запуском журнал: запрошенный по номеру, иначе последний из списка
/// (список страницы уже свежими первыми и только этого предмета).
pub(super) fn pick_run(runs: &[Run], wanted: Option<u64>) -> Option<&Run> {
    match wanted {
        Some(id) => runs.iter().find(|r| r.id == id),
        None => runs.first(),
    }
}

/// Заголовок и текст тоста о падении — как `crashed` в egui-оболочке.
fn crash_text(run: &Run) -> (String, String) {
    let who = if run.profile.is_empty() { run.name.clone() } else { format!("{} · {}", run.name, run.profile) };
    let title = anvil_core::i18n::crashed(&who);
    let took = run.ended.unwrap_or(run.started) - run.started;
    let code = run.code.map(anvil_core::runs::code_text).unwrap_or_default();
    let body = format!("{} · {} {code}", anvil_core::i18n::after_launch(took), t("код"));
    (title, capital(&body))
}

/// Заголовок и текст тоста о долгой задаче: проект, команда и итог словами из ядра.
fn job_text(job: &Job, outcome: &Outcome, took: std::time::Duration) -> (String, String) {
    let title = format!("Anvil · {}", project_label(&job.project));
    let body = format!("{} — {}", job.spec.title, anvil_core::jobs::summary(outcome, took));
    (title, body)
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

impl ShellView {
    /// Поднять отправителя и слушателя щелчков один раз: только рабочий профиль
    /// (`--working` и `can_edit()`), в демо и `--config` системных действий нет.
    /// Зовётся оркестратором после `attach_working`.
    pub(super) fn desktop_notify_init(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desktop_notify.started || !self.can_edit() {
            return;
        }
        let Some(cache) = self.working.as_ref().map(|work| work.cache_dir()) else { return };
        let _ = std::fs::create_dir_all(&cache);
        let notifier = Arc::new(anvil_core::notify::Notifier::new(self.config.notify, cache, ICON_PNG));
        notifier.set_crash(self.config.notify_crash);
        // Платформа отдаёт активацию в `mpsc`, а слушатель GPUI ждёт в `async_channel`:
        // пробуждение приходит после постановки строки в канал, поэтому приём не теряет щелчков
        // и при спрятанном в трей окне (слушатель живёт на `spawn_in`, а не в кадре).
        let (click_tx, click_rx) = std::sync::mpsc::channel::<String>();
        let (wake_tx, wake_rx) = async_channel::bounded::<()>(1);
        let wake: anvil_core::wake::Wake = Arc::new(move || {
            let _ = wake_tx.try_send(());
        });
        notifier.set_clicks(click_tx, wake);
        let listener = cx.spawn_in(window, async move |this, cx| {
            while wake_rx.recv().await.is_ok() {
                let mut batch = Vec::new();
                while let Ok(click) = click_rx.try_recv() {
                    batch.push(click);
                }
                for click in batch {
                    if this
                        .update_in(cx, |view, window, cx| {
                            view.desktop_notify_click(&click, window, cx);
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            }
        });
        self.desktop_notify.notifier = Some(notifier);
        self.desktop_notify._listener = Some(listener);
        self.desktop_notify.started = true;
    }

    /// Перечитать настройки уведомлений из конфига: после сохранения и после F5.
    pub(super) fn desktop_notify_sync(&mut self, cx: &mut Context<Self>) {
        if let Some(notifier) = &self.desktop_notify.notifier {
            notifier.set_enabled(self.config.notify);
            notifier.set_crash(self.config.notify_crash);
        }
        cx.notify();
    }

    pub(super) fn desktop_notify_hint(&self) {
        if let Some(notifier) = &self.desktop_notify.notifier {
            notifier.hint(
                t("Anvil работает в трее").to_owned(),
                t("Крестик прячет окно. Выход — в меню значка; запущенное продолжит работать.").to_owned(),
            );
        }
    }

    /// Задача Кузницы кончилась: долгая и окно не впереди — тост в Windows, щелчок — её журнал.
    /// Повторное событие о той же задаче тост не дублирует; отменённую задачу не показываем.
    pub(super) fn desktop_notify_job(&mut self, job: &Job, _cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(notifier) = self.desktop_notify.notifier.clone() else { return };
        if !self.desktop_notify.claim_job(job.id) {
            return;
        }
        let Some((outcome, took)) = &job.finished else { return };
        if outcome.cancelled {
            return;
        }
        let (title, body) = job_text(job, outcome, *took);
        let arg = format!("job:{}", job.id);
        notifier.job_done_launch(title, body, *took, arg.clone(), &arg);
    }

    /// Запуск упал (точка входа из приёма событий в `activity.rs`): тост в Windows, если окно
    /// не впереди; иначе — тост в самом окне, как в egui. Второй раз об одном запуске не сообщаем.
    pub(super) fn desktop_notify_crash(&mut self, run: &Run, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(notifier) = self.desktop_notify.notifier.clone() else { return };
        if !self.desktop_notify.claim_run(run.id) {
            return;
        }
        let (title, body) = crash_text(run);
        if !notifier.crash_run(title.clone(), body.clone(), run.id) {
            self.push_toast(format!("{title} — {body}"), Tone::Danger, cx);
        }
    }

    /// Щелчок по уведомлению: сначала окно (трей: `desktop_show` — даже если оно спрятано),
    /// затем именно нужный журнал.
    fn desktop_notify_click(&mut self, raw: &str, window: &mut Window, cx: &mut Context<Self>) {
        match parse_click(raw) {
            Click::Show => self.desktop_show(window, cx),
            Click::Job(id) => {
                self.desktop_show(window, cx);
                self.desktop_notify_open_job(id, cx);
            }
            Click::Run(id) => {
                self.desktop_show(window, cx);
                self.desktop_notify_open_run(id, cx);
            }
            Click::Key(key) => {
                self.desktop_show(window, cx);
                let run = self.runs.iter().rev().find(|run| run.key == key).map(|run| run.id);
                if let Some(id) = run {
                    self.desktop_notify_open_run(id, cx);
                }
            }
        }
    }

    /// Страница предмета этого запуска с журналом именно его: `open_program` гасит бейдж
    /// падения и сбрасывает цель журнала, номер ставим после неё.
    fn desktop_notify_open_run(&mut self, run_id: u64, cx: &mut Context<Self>) {
        let Some(run) = self.runs.iter().find(|r| r.id == run_id).cloned() else { return };
        let Some(index) = self.items.iter().position(|item| item.key == run.key) else { return };
        self.open_program(index, cx);
        self.desktop_notify.log_run = Some(run_id);
        cx.notify();
    }

    /// Запуск, чей журнал хочет показать страница программы (`program.rs`), если переход
    /// пришёл из уведомления.
    pub(super) fn desktop_notify_log_run(&self) -> Option<u64> {
        self.desktop_notify.log_run
    }

    /// Сброс цели журнала: обычный переход на страницу снова показывает последний запуск.
    pub(super) fn desktop_notify_clear_log(&mut self) {
        self.desktop_notify.log_run = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    fn run(id: u64, key: &str) -> Run {
        Run {
            id,
            key: key.into(),
            name: "Demo".into(),
            profile: "test".into(),
            source: String::new(),
            pid: 7,
            started: 100,
            ended: Some(160),
            code: Some(42),
            end: anvil_core::runs::End::Crashed,
            log: None,
            service: false,
            from_code: false,
            seen: false,
            stopping: false,
        }
    }

    #[test]
    fn click_arguments_parse_to_exact_targets() {
        assert_eq!(parse_click("show"), Click::Show);
        assert_eq!(parse_click("job:7"), Click::Job(7));
        assert_eq!(parse_click("run:42"), Click::Run(42));
        assert_eq!(parse_click("log:42"), Click::Run(42));
        assert_eq!(parse_click("open:demo"), Click::Key("demo".into()));
        assert_eq!(parse_click("whatever"), Click::Show);
        assert_eq!(parse_click("job:x"), Click::Show);
    }

    #[test]
    fn pick_run_prefers_exact_id_over_latest() {
        let runs = [run(3, "demo"), run(2, "demo"), run(1, "demo")];
        assert_eq!(pick_run(&runs, Some(2)).map(|r| r.id), Some(2));
        assert_eq!(pick_run(&runs, None).map(|r| r.id), Some(3));
        assert!(pick_run(&runs, Some(99)).is_none());
    }

    #[test]
    fn state_claims_each_job_and_run_once() {
        let mut state = State::default();
        assert!(state.claim_job(5));
        assert!(!state.claim_job(5));
        assert!(state.claim_run(9));
        assert!(!state.claim_run(9));
        assert!(state.claim_job(6));
    }

    #[test]
    fn crash_text_names_program_profile_and_code() {
        let (title, body) = crash_text(&run(1, "demo"));
        assert!(title.contains("Demo") && title.contains("test"), "{title}");
        assert!(body.contains("42"), "{body}");
    }

    #[test]
    fn job_text_names_project_command_and_summary() {
        let job = Job {
            id: 4,
            project: PathBuf::from("E:/demo/Lantern"),
            spec: anvil_core::jobs::Spec {
                project: PathBuf::from("E:/demo/Lantern"),
                title: "cargo test".into(),
                program: "cargo".into(),
                args: vec!["test".into()],
                json: true,
                expected_units: None,
                bytes: false,
            },
            lines: Vec::new(),
            diags: Vec::new(),
            units: 0,
            started: None,
            finished: Some((Outcome { ok: true, ..Outcome::default() }, Duration::from_secs(30))),
            units_key: String::new(),
        };
        let (outcome, took) = job.finished.as_ref().unwrap();
        let (title, body) = job_text(&job, outcome, *took);
        assert!(title.contains("Lantern"), "{title}");
        assert!(body.contains("cargo test"), "{body}");
    }
}
