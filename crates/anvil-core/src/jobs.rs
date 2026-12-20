//! Очередь задач сборки и проверок: cargo-команды по одной, с живым журналом,
//! ходом по единицам сборки, разобранными ошибками компилятора, отменой дерева
//! процессов и кодом выхода — без оконных типов (задача 7.3 `migrate-anvil-desktop`).
//!
//! Перенос egui-`jobs.rs`/`tasks.rs`/`ui/jobs.rs` в ядро: здесь команды
//! ([`Task`] → [`Spec`]), модель списка задач ([`Queue`]/[`Job`]), разбор вывода
//! cargo (`--message-format=json`, итоги тестов) и фоновый исполнитель
//! ([`spawn`]) на общем [`Session`](crate::session::Session). Задачи идут строго
//! по очереди: cargo держит замок на папке сборки, а две большие сборки разом —
//! нет. Отмена убивает дерево процессов (`anvil_platform::process::force_stop`:
//! Windows `taskkill /T /F`, иначе `kill -9`), а не только прямой процесс.
//!
//! Что сознательно не перенесено из egui: шаги «до»/«после» (остановка и
//! переименование занятого exe, запуск собранного, установка, скачивание,
//! сценарий выпуска) — у GPUI-оболочки это пока делают страницы программ и
//! Пульт (`runtime.rs` оболочки); здесь только сама команда, её журнал, ход,
//! отмена и итог.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::meta::Meta;
use crate::session::Session;

/// Номер задачи в очереди.
pub type JobId = u64;

/// Сколько задач держит список: журнал больших сборок весит заметно (как в egui).
const KEEP: usize = 30;

/// Что запустить.
#[derive(Debug, Clone)]
pub struct Spec {
    pub project: PathBuf,
    /// Команда так, как её набрали бы в терминале: `cargo build --release`.
    pub title: String,
    pub program: String,
    pub args: Vec<String>,
    /// Вывод в `--message-format=json`: ход по единицам сборки и разобранные ошибки.
    pub json: bool,
    /// Сколько единиц сборки было в прошлый раз у этой же команды — для полосы хода.
    pub expected_units: Option<u32>,
    /// Ход — в байтах, а не в единицах сборки (скачивание в egui).
    pub bytes: bool,
}

/// Что можно попросить у проекта (подмножество egui-`Task`: без установки и
/// запуска собранного — их шаги остаются у страниц программ).
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    Build,
    Test,
    Clippy,
    Fmt,
    Clean,
    /// Собрать бинарник (запуск собранного — не здесь, а на странице программы).
    Run {
        bin: String,
        args: Vec<String>,
    },
}

/// Собрать команду cargo для задачи — те же аргументы, что `tasks::spec` в egui.
pub fn spec(project: &Path, meta: Option<&Meta>, task: &Task, release: bool, jobs: u32) -> Spec {
    let workspace = meta.is_some_and(|m| m.packages > 1);
    let mut args: Vec<String> = Vec::new();
    let mut json = true;
    match task {
        Task::Build => {
            args.push("build".into());
            if workspace {
                args.push("--workspace".into());
            }
        }
        Task::Test => {
            args.push("test".into());
            if workspace {
                args.push("--workspace".into());
            }
        }
        Task::Clippy => {
            args.extend(["clippy".into(), "--all-targets".into()]);
            if workspace {
                args.push("--workspace".into());
            }
        }
        Task::Fmt => {
            args.extend(["fmt", "--all", "--", "--check"].map(String::from));
            json = false;
        }
        Task::Clean => {
            args.push("clean".into());
            json = false;
        }
        Task::Run { bin, .. } => {
            args.push("build".into());
            if let Some(package) = meta.and_then(|m| m.bins.iter().find(|b| &b.name == bin)).map(|b| b.package.clone())
            {
                args.extend(["-p".into(), package]);
            }
            args.extend(["--bin".into(), bin.clone()]);
        }
    }
    if release && matches!(task, Task::Build | Task::Run { .. }) {
        args.push("--release".into());
    }
    if jobs > 0 && json && !matches!(task, Task::Clean) {
        args.extend(["-j".into(), jobs.to_string()]);
    }
    let title = format!("cargo {}", args.join(" "));
    if json {
        args.push("--message-format=json".into());
    }
    Spec {
        project: project.to_path_buf(),
        title,
        program: "cargo".into(),
        args,
        json,
        expected_units: None,
        bytes: false,
    }
}

/// Число единиц сборки прошлых запусков: ключ — проект и команда.
pub fn units_key(spec: &Spec) -> String {
    format!("{}|{}", spec.project.to_string_lossy().to_lowercase(), spec.args.join(" "))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Обычный вывод.
    Text,
    /// Первая строка ошибки компилятора.
    Error,
    /// Первая строка предупреждения.
    Warning,
    /// Заметка самого Anvil: что он сделал до и после команды.
    Note,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub kind: LineKind,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
}

/// Ошибка или предупреждение компилятора с местом в коде.
#[derive(Debug, Clone)]
pub struct Diag {
    pub level: Level,
    pub message: String,
    /// Файл относительно корня проекта, строка, столбец.
    pub place: Option<(PathBuf, u32, u32)>,
}

/// Итог задачи: успех, отмена, код выхода процесса, ход и тесты.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub ok: bool,
    pub cancelled: bool,
    pub code: Option<i32>,
    pub units: u32,
    /// Тесты: прошло и упало (сумма по всем «test result:»).
    pub tests: Option<(u32, u32)>,
    /// Сколько ошибок компилятора.
    pub errors: usize,
}

/// Итог задачи словами: «готово за 41 с», «тестов прошло 12, упало 1», «2 ошибки».
pub fn summary(outcome: &Outcome, took: Duration) -> String {
    use crate::i18n::{self, t};
    if outcome.cancelled {
        t("задача отменена").to_owned()
    } else if let Some((passed, failed)) = outcome.tests {
        format!("{} {passed}, {} {failed}", t("тестов прошло"), t("упало"))
    } else if outcome.ok {
        format!("{} {}", t("готово за"), i18n::span(took.as_secs() as i64))
    } else if outcome.errors > 0 {
        i18n::count(outcome.errors, ["ошибка", "ошибки", "ошибок"], ["error", "errors"])
    } else {
        t("не удалось — подробности в логе").to_owned()
    }
}

/// Задача глазами окна: что запущено, что вывело, чем кончилось.
#[derive(Debug, Clone)]
pub struct Job {
    pub id: JobId,
    pub project: PathBuf,
    pub spec: Spec,
    pub lines: Vec<Line>,
    pub diags: Vec<Diag>,
    pub units: u32,
    pub started: Option<Instant>,
    pub finished: Option<(Outcome, Duration)>,
    /// Ключ для запоминания числа единиц сборки.
    pub units_key: String,
}

impl Job {
    pub fn running(&self) -> bool {
        self.started.is_some() && self.finished.is_none()
    }

    pub fn queued(&self) -> bool {
        self.started.is_none() && self.finished.is_none()
    }

    pub fn elapsed(&self) -> Duration {
        match (&self.finished, self.started) {
            (Some((_, took)), _) => *took,
            (None, Some(started)) => started.elapsed(),
            (None, None) => Duration::ZERO,
        }
    }

    pub fn errors(&self) -> usize {
        self.diags.iter().filter(|d| d.level == Level::Error).count()
    }

    pub fn warnings(&self) -> usize {
        self.diags.len() - self.errors()
    }

    /// Доля хода, если число единиц известно по прошлому разу.
    pub fn progress(&self) -> Option<f32> {
        let total = self.spec.expected_units?;
        (total > 0).then(|| (self.units as f32 / total as f32).min(1.0))
    }

    /// Подпись состояния: «в очереди», «идёт», «готово», «отменена», «2 ошибки»…
    pub fn state_text(&self) -> String {
        use crate::i18n::{self, t};
        match &self.finished {
            None if self.queued() => t("в очереди").to_owned(),
            None => t("идёт").to_owned(),
            Some((outcome, _)) if outcome.cancelled => t("отменена").to_owned(),
            Some((outcome, _)) if outcome.ok => t("готово").to_owned(),
            Some(_) if self.errors() > 0 => {
                i18n::count(self.errors(), ["ошибка", "ошибки", "ошибок"], ["error", "errors"])
            }
            Some(_) => t("не удалось").to_owned(),
        }
    }
}

/// События фонового исполнителя оболочке.
pub enum Event {
    Started(JobId),
    Lines(JobId, Vec<Line>),
    Units(JobId, u32),
    Diag(JobId, Diag),
    Finished(JobId, Outcome),
}

/// Команды исполнителю.
pub enum Cmd {
    Run(JobId, Box<Spec>),
    Cancel(JobId),
}

/// Список задач: очередь, журнал, выбранная задача и память числа единиц
/// сборки прошлых запусков той же команды (для полосы хода).
#[derive(Debug, Default)]
pub struct Queue {
    jobs: Vec<Job>,
    next: JobId,
    selected: Option<JobId>,
    units: HashMap<String, u32>,
}

impl Queue {
    pub fn new() -> Queue {
        Queue::default()
    }

    /// Поставить задачу с новыми номером; ожидаемое число единиц берётся из памяти.
    /// Выбранная работающая задача не сбрасывается (как `enqueue` в egui).
    pub fn enqueue(&mut self, mut spec: Spec) -> JobId {
        let key = units_key(&spec);
        spec.expected_units = self.units.get(&key).copied();
        let id = self.next.max(1);
        self.next = id + 1;
        self.jobs.push(Job {
            id,
            project: spec.project.clone(),
            spec,
            lines: Vec::new(),
            diags: Vec::new(),
            units: 0,
            started: None,
            finished: None,
            units_key: key,
        });
        // Хранить последние 30 задач: логи больших сборок весят заметно.
        let excess = self.jobs.len().saturating_sub(KEEP);
        if excess > 0 {
            let old: Vec<JobId> =
                self.jobs.iter().filter(|j| j.finished.is_some()).take(excess).map(|j| j.id).collect();
            if !old.is_empty() {
                let kept_selected = self.selected.filter(|id| !old.contains(id));
                self.jobs.retain(|j| !old.contains(&j.id));
                self.selected = kept_selected.or_else(|| self.jobs.last().map(|j| j.id));
            }
        }
        let showing_running = self.jobs.iter().any(|j| Some(j.id) == self.selected && j.running());
        if !showing_running {
            self.selected = Some(id);
        }
        id
    }

    /// Применить событие исполнителя. Поздние события после завершения и
    /// события неизвестных задач отбрасываются.
    pub fn apply(&mut self, event: Event) {
        let id = match &event {
            Event::Started(id)
            | Event::Lines(id, _)
            | Event::Units(id, _)
            | Event::Diag(id, _)
            | Event::Finished(id, _) => *id,
        };
        let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) else { return };
        if job.finished.is_some() {
            return;
        }
        match event {
            Event::Started(_) => {
                if job.started.is_none() {
                    job.started = Some(Instant::now());
                }
            }
            Event::Lines(_, lines) => job.lines.extend(lines),
            Event::Units(_, units) => job.units = units,
            Event::Diag(_, diag) => job.diags.push(diag),
            Event::Finished(_, outcome) => {
                let took = job.started.map_or(Duration::ZERO, |started| started.elapsed());
                if outcome.units > 0 {
                    job.units = outcome.units;
                }
                let key = job.units_key.clone();
                let units = job.units;
                job.finished = Some((outcome, took));
                if units > 0 {
                    self.units.insert(key, units);
                }
            }
        }
    }

    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    pub fn job(&self, id: JobId) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    pub fn selected(&self) -> Option<JobId> {
        self.selected
    }

    pub fn select(&mut self, id: JobId) {
        if self.job(id).is_some() {
            self.selected = Some(id);
        }
    }

    pub fn selected_job(&self) -> Option<&Job> {
        self.selected.and_then(|id| self.job(id))
    }

    /// Идущая или последняя завершённая — для строки состояния (как `status` в egui).
    pub fn shown(&self) -> Option<&Job> {
        self.jobs
            .iter()
            .find(|j| j.running())
            .or_else(|| self.jobs.iter().rev().find(|j| j.finished.is_some() && j.started.is_some()))
    }

    pub fn queued_count(&self) -> usize {
        self.jobs.iter().filter(|j| j.queued()).count()
    }
}

/// Запустить фоновый исполнитель задач в отдельном потоке. Команды и события —
/// обычные mpsc: завершение при скрытом окне не теряется, а сессия заявляет
/// каждую фазу один раз (дубль `Run`/`Started`/`Finished` не проходит).
pub fn spawn(session: Session) -> (Sender<Cmd>, Receiver<Event>) {
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("anvil-jobs".into())
        .spawn(move || Runner { session, events: event_tx, queue: VecDeque::new() }.run(cmd_rx))
        .expect("spawn jobs");
    (cmd_tx, event_rx)
}

struct Runner {
    session: Session,
    events: Sender<Event>,
    queue: VecDeque<(JobId, Spec)>,
}

/// Что пришло от потоков, читающих вывод.
enum Output {
    Out(String),
    Err(String),
    Closed,
}

impl Runner {
    fn send(&self, event: Event) {
        let _ = self.session.send_now(&self.events, event);
    }

    fn run(mut self, commands: Receiver<Cmd>) {
        loop {
            while self.queue.is_empty() {
                match commands.recv() {
                    Ok(cmd) => {
                        self.accept(cmd, None);
                    }
                    Err(_) => return,
                }
            }
            let (id, spec) = self.queue.pop_front().expect("queue is not empty");
            let outcome = self.execute(id, &spec, &commands);
            if self.session.finish_job(id) {
                self.send(Event::Finished(id, outcome));
            }
        }
    }

    /// Команда во время работы или ожидания. Возвращает `true`, если отменили текущую задачу.
    fn accept(&mut self, cmd: Cmd, current: Option<JobId>) -> bool {
        match cmd {
            Cmd::Run(id, spec) => {
                if self.session.enqueue_job(id) {
                    self.queue.push_back((id, *spec));
                }
            }
            Cmd::Cancel(id) if Some(id) == current => return true,
            Cmd::Cancel(id) => {
                if let Some(pos) = self.queue.iter().position(|(queued, _)| *queued == id) {
                    self.queue.remove(pos);
                    if self.session.finish_job(id) {
                        self.send(Event::Finished(id, Outcome { cancelled: true, ..Outcome::default() }));
                    }
                }
            }
        }
        false
    }

    fn note(&self, id: JobId, text: impl Into<String>) {
        self.send(Event::Lines(id, vec![Line { kind: LineKind::Note, text: text.into() }]));
    }

    /// Выполнить задачу; итог отправляет вызывающий.
    fn execute(&mut self, id: JobId, spec: &Spec, commands: &Receiver<Cmd>) -> Outcome {
        if self.session.start_job(id) {
            self.send(Event::Started(id));
        }
        self.note(id, format!("› {}", spec.title));

        let started = Instant::now();
        let mut child = match spawn_child(spec) {
            Ok(child) => child,
            Err(e) => {
                self.note(id, format!("{}: {e}", spec.program));
                return Outcome::default();
            }
        };

        let (out_tx, out_rx) = std::sync::mpsc::channel();
        read_lines(child.stdout.take(), out_tx.clone(), Output::Out);
        read_lines(child.stderr.take(), out_tx, Output::Err);

        let mut outcome = Outcome::default();
        let mut lines = Vec::new();
        let mut last_flush = Instant::now();
        let mut open_pipes = 2;
        let mut cancelled = false;
        while open_pipes > 0 {
            match out_rx.recv_timeout(Duration::from_millis(100)) {
                Ok(Output::Out(text)) => self.stdout_line(id, spec, text, &mut lines, &mut outcome),
                Ok(Output::Err(text)) => lines.push(Line { kind: stderr_kind(&text), text }),
                Ok(Output::Closed) => open_pipes -= 1,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(cmd) = commands.try_recv() {
                if self.accept(cmd, Some(id)) && !cancelled {
                    cancelled = true;
                    kill_tree(&mut child);
                    lines.push(Line { kind: LineKind::Note, text: "› cancelled".into() });
                }
            }
            if !lines.is_empty() && (last_flush.elapsed() >= Duration::from_millis(100) || lines.len() > 500) {
                self.send(Event::Lines(id, std::mem::take(&mut lines)));
                last_flush = Instant::now();
            }
        }
        if !lines.is_empty() {
            self.send(Event::Lines(id, lines));
        }

        let status = child.wait().ok();
        outcome.code = status.and_then(|s| s.code());
        outcome.cancelled = cancelled;
        outcome.ok = !cancelled && status.is_some_and(|s| s.success());
        self.note(
            id,
            format!("› {} ({:.1} s)", if outcome.ok { "ok" } else { "failed" }, started.elapsed().as_secs_f32()),
        );
        outcome
    }

    fn stdout_line(&self, id: JobId, spec: &Spec, text: String, lines: &mut Vec<Line>, outcome: &mut Outcome) {
        if spec.json && text.starts_with('{') {
            match parse_message(&text) {
                Some(Message::Unit) => {
                    outcome.units += 1;
                    self.send(Event::Units(id, outcome.units));
                }
                Some(Message::Diagnostic { diag, rendered }) => {
                    let mut rendered = rendered.lines();
                    if let Some(first) = rendered.next() {
                        let kind = match diag.as_ref().map(|d| d.level) {
                            Some(Level::Error) => LineKind::Error,
                            Some(Level::Warning) => LineKind::Warning,
                            None if first.starts_with("error") => LineKind::Error,
                            None if first.starts_with("warning") => LineKind::Warning,
                            None => LineKind::Text,
                        };
                        lines.push(Line { kind, text: first.to_owned() });
                    }
                    lines.extend(rendered.map(|l| Line { kind: LineKind::Text, text: l.to_owned() }));
                    if let Some(diag) = diag {
                        outcome.errors += usize::from(diag.level == Level::Error);
                        self.send(Event::Diag(id, diag));
                    }
                }
                Some(Message::Other) => {}
                None => lines.push(Line { kind: LineKind::Text, text }),
            }
            return;
        }
        if let Some((passed, failed)) = test_result(&text) {
            let (p, f) = outcome.tests.unwrap_or((0, 0));
            outcome.tests = Some((p + passed, f + failed));
        }
        lines.push(Line { kind: LineKind::Text, text });
    }
}

/// Команда без мелькающего окна консоли и без ожидания ввода (как в egui).
fn command(program: &str, dir: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.current_dir(dir).stdin(Stdio::null());
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    cmd
}

fn spawn_child(spec: &Spec) -> std::io::Result<Child> {
    command(&spec.program, &spec.project)
        .args(&spec.args)
        .env("CARGO_TERM_COLOR", "never")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// Строки cargo в stderr: «error…» и «warning…» подсвечиваются, остальное — обычный текст.
fn stderr_kind(text: &str) -> LineKind {
    if text.starts_with("error") {
        LineKind::Error
    } else if text.starts_with("warning") {
        LineKind::Warning
    } else {
        LineKind::Text
    }
}

/// Читать поток построчно в отдельном потоке. Невалидный UTF-8 не рвёт чтение.
fn read_lines(pipe: Option<impl Read + Send + 'static>, tx: Sender<Output>, wrap: fn(String) -> Output) {
    let Some(pipe) = pipe else {
        let _ = tx.send(Output::Closed);
        return;
    };
    std::thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_owned();
                    if tx.send(wrap(text)).is_err() {
                        return;
                    }
                }
            }
        }
        let _ = tx.send(Output::Closed);
    });
}

/// Остановить команду вместе с дочерними процессами, которых она запустила
/// (cargo с rustc и компоновщиком): Windows — `taskkill /T /F` дерева через
/// платформенный слой, иначе только прямой процесс.
fn kill_tree(child: &mut Child) {
    if anvil_platform::process::force_stop(child.id()).is_err() {
        let _ = child.kill();
    }
}

enum Message {
    /// Готова единица сборки (крейт или запуск build.rs) — шаг полосы хода.
    Unit,
    Diagnostic {
        diag: Option<Diag>,
        rendered: String,
    },
    Other,
}

fn parse_message(text: &str) -> Option<Message> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let reason = value.get("reason")?.as_str()?;
    Some(match reason {
        "compiler-artifact" | "build-script-executed" => Message::Unit,
        "compiler-message" => {
            let message = value.get("message")?;
            let rendered = message.get("rendered").and_then(|r| r.as_str()).unwrap_or_default().to_owned();
            let level = match message.get("level").and_then(|l| l.as_str()) {
                Some("error" | "error: internal compiler error") => Some(Level::Error),
                Some("warning") => Some(Level::Warning),
                _ => None,
            };
            let place = message.get("spans").and_then(|s| s.as_array()).and_then(|spans| {
                let span = spans.iter().find(|s| s.get("is_primary").and_then(|p| p.as_bool()) == Some(true))?;
                Some((
                    PathBuf::from(span.get("file_name")?.as_str()?),
                    span.get("line_start")?.as_u64()? as u32,
                    span.get("column_start")?.as_u64()? as u32,
                ))
            });
            // «N warnings emitted» и прочие итоги без места в коде — только в лог.
            let diag = match (level, place) {
                (Some(level), Some(place)) => Some(Diag {
                    level,
                    message: message.get("message").and_then(|m| m.as_str()).unwrap_or_default().to_owned(),
                    place: Some(place),
                }),
                _ => None,
            };
            Message::Diagnostic { diag, rendered }
        }
        _ => Message::Other,
    })
}

/// `test result: ok. 12 passed; 0 failed; …` → (12, 0).
fn test_result(line: &str) -> Option<(u32, u32)> {
    let (_, counts) = line.strip_prefix("test result: ")?.split_once(". ")?;
    let (mut passed, mut failed) = (None, 0);
    for part in counts.split(';') {
        let mut words = part.split_whitespace();
        let (Some(n), Some(word)) = (words.next().and_then(|n| n.parse().ok()), words.next()) else { continue };
        match word {
            "passed" => passed = Some(n),
            "failed" => failed = n,
            _ => {}
        }
    }
    Some((passed?, failed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::Bin;
    use std::sync::Arc;

    fn quiet_session() -> Session {
        Session::new(Arc::new(|| {}))
    }

    fn meta() -> Meta {
        Meta {
            releases_repo: None,
            packages: 3,
            bins: vec![
                Bin { name: "lantern-desktop".into(), package: "lantern-desktop".into(), ..Bin::default() },
                Bin { name: "lantern-server".into(), package: "lantern-server".into(), ..Bin::default() },
            ],
            target_dir: PathBuf::from(r"D:\p\target"),
            ..Meta::default()
        }
    }

    #[test]
    fn spec_titles_match_egui() {
        let m = meta();
        // Заголовок — без `--message-format=json`: он добавляется в аргументы после.
        assert_eq!(
            spec(Path::new("p"), Some(&m), &Task::Build, true, 4).title,
            "cargo build --workspace --release -j 4"
        );
        assert_eq!(spec(Path::new("p"), Some(&m), &Task::Test, false, 0).title, "cargo test --workspace");
        assert_eq!(
            spec(Path::new("p"), Some(&m), &Task::Clippy, false, 0).title,
            "cargo clippy --all-targets --workspace"
        );
        let fmt = spec(Path::new("p"), Some(&m), &Task::Fmt, false, 4);
        assert_eq!(fmt.title, "cargo fmt --all -- --check");
        assert!(!fmt.json);
        let clean = spec(Path::new("p"), None, &Task::Clean, true, 4);
        assert_eq!(clean.title, "cargo clean");
        assert!(!clean.json);
        let run = spec(
            Path::new("p"),
            Some(&m),
            &Task::Run { bin: "lantern-server".into(), args: vec!["--x".into()] },
            true,
            0,
        );
        assert_eq!(run.title, "cargo build -p lantern-server --bin lantern-server --release");
        assert_eq!(run.args.last().map(String::as_str), Some("--message-format=json"));
        assert_eq!(run.program, "cargo");
        // Без метаданных — не workspace и без пакета.
        assert_eq!(spec(Path::new("p"), None, &Task::Build, false, 0).title, "cargo build");
    }

    #[test]
    fn test_result_lines() {
        assert_eq!(test_result("test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured"), Some((12, 0)));
        assert_eq!(test_result("test result: FAILED. 3 passed; 2 failed; 0 ignored"), Some((3, 2)));
        assert_eq!(test_result("running 3 tests"), None);
    }

    #[test]
    fn compiler_message_with_place() {
        let text = r#"{"reason":"compiler-message","message":{"rendered":"error[E0599]: no method\n --> src/ui/project.rs:368:57\n","level":"error","message":"no method named `x`","spans":[{"file_name":"src\\ui\\project.rs","line_start":368,"column_start":57,"is_primary":true}]}}"#;
        let Some(Message::Diagnostic { diag: Some(diag), rendered }) = parse_message(text) else {
            panic!("не разобрано")
        };
        assert_eq!(diag.level, Level::Error);
        assert_eq!(diag.place, Some((PathBuf::from("src\\ui\\project.rs"), 368, 57)));
        assert!(rendered.starts_with("error[E0599]"));
    }

    #[test]
    fn artifacts_count_as_units() {
        assert!(matches!(parse_message(r#"{"reason":"compiler-artifact","fresh":true}"#), Some(Message::Unit)));
        assert!(matches!(parse_message(r#"{"reason":"build-finished","success":true}"#), Some(Message::Other)));
        assert!(parse_message("not json").is_none());
    }

    #[test]
    fn queue_tracks_progress_log_and_remembers_units() {
        let mut q = Queue::new();
        let s = spec(Path::new("p"), None, &Task::Build, false, 0);
        let id = q.enqueue(s.clone());
        assert_eq!(id, 1);
        assert!(q.job(id).unwrap().queued());
        assert_eq!(q.selected(), Some(id));
        q.apply(Event::Started(id));
        q.apply(Event::Units(id, 3));
        q.apply(Event::Lines(id, vec![Line { kind: LineKind::Text, text: "hi".into() }]));
        q.apply(Event::Finished(id, Outcome { ok: true, code: Some(0), units: 5, ..Outcome::default() }));
        let job = q.job(id).unwrap();
        assert_eq!(job.units, 5);
        assert_eq!(job.finished.as_ref().unwrap().0.code, Some(0));
        assert_eq!(job.state_text(), "готово");
        // Та же команда в следующий раз знает ожидаемое число единиц.
        let id2 = q.enqueue(s);
        assert_eq!(q.job(id2).unwrap().spec.expected_units, Some(5));
        assert_eq!(q.job(id2).unwrap().progress(), Some(0.0));
        q.apply(Event::Units(id2, 99));
        assert_eq!(q.job(id2).unwrap().progress(), Some(1.0), "ход не превышает 100%");
        q.apply(Event::Finished(id2, Outcome { ok: false, code: Some(2), ..Outcome::default() }));
        q.apply(Event::Lines(id2, vec![Line { kind: LineKind::Text, text: "after".into() }]));
        let late = q.job(id2).unwrap();
        assert!(!late.lines.iter().any(|l| l.text == "after"), "вывод после Finished не принимается");
        // Старше 30 задач самая старая завершённая выбрасывается.
        for _ in 0..40 {
            let i = q.enqueue(spec(Path::new("p"), None, &Task::Test, false, 0));
            q.apply(Event::Finished(i, Outcome { ok: true, ..Outcome::default() }));
        }
        assert!(q.jobs().len() <= 30, "список усечён до 30: {}", q.jobs().len());
    }

    // ---- Безопасная локальная подмена для сквозного теста исполнителя ----
    //
    // Дочерний процесс — сам тестовый бинарь (`current_exe`) с единственным
    // тестом `stub_child` и флагом режима после `--`. Так проверяется настоящий
    // конвейер (поры, журнал, ход, код выхода, отмена дерева), но никакой
    // cargo-команды и никакой сборки проекта не запускается.

    fn stub_spec(mode: &str, extra: &[String]) -> Spec {
        let mut args = vec![
            "--exact".to_owned(),
            "jobs::tests::stub_child".to_owned(),
            "--nocapture".to_owned(),
            "--".to_owned(),
            format!("--anvil-stub-{mode}"),
        ];
        args.extend(extra.iter().cloned());
        Spec {
            project: std::env::temp_dir(),
            title: format!("stub {mode}"),
            program: std::env::current_exe().unwrap().to_string_lossy().into_owned(),
            args,
            json: true,
            expected_units: Some(4),
            bytes: false,
        }
    }

    /// Точка входа подмены: в обычном прогоне — пустой тест, с флагом режима —
    /// поведение подменной команды (печать, сон, порождение внука).
    #[test]
    fn stub_child() {
        use std::io::Write as _;
        let argv: Vec<String> = std::env::args().collect();
        let flag = |name: &str| argv.iter().any(|a| a == name);
        let arg_of = |prefix: &str| argv.iter().find_map(|a| a.strip_prefix(prefix)).map(str::to_owned);
        if flag("--anvil-stub-heartbeat") {
            let file = arg_of("--anvil-stub-file=").expect("heartbeat file");
            let thread = std::thread::sleep;
            for _ in 0..600 {
                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(&file) {
                    let _ = f.write_all(b"x\n");
                }
                thread(Duration::from_millis(100));
            }
            std::process::exit(0);
        }
        if flag("--anvil-stub-ok") {
            println!(r#"{{"reason":"compiler-artifact"}}"#);
            println!(r#"{{"reason":"compiler-artifact"}}"#);
            let diag_line = r#"{"reason":"compiler-message","message":{"rendered":"error[E0599]: boom\n","level":"error","message":"boom","spans":[{"file_name":"src/main.rs","line_start":1,"column_start":2,"is_primary":true}]}}"#;
            println!("{diag_line}");
            println!("test result: FAILED. 3 passed; 1 failed; 0 ignored");
            eprintln!("warning: stub warning");
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().flush();
            std::process::exit(3);
        }
        if flag("--anvil-stub-tree") {
            let file = arg_of("--anvil-stub-file=").expect("tree file");
            let exe = std::env::current_exe().unwrap();
            std::process::Command::new(exe)
                .args(["--exact", "jobs::tests::stub_child", "--nocapture", "--", "--anvil-stub-heartbeat"])
                .arg(format!("--anvil-stub-file={file}"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("grandchild");
            println!("ready");
            let _ = std::io::stdout().flush();
            for _ in 0..600 {
                std::thread::sleep(Duration::from_millis(100));
            }
            std::process::exit(0);
        }
        if flag("--anvil-stub-sleep") {
            println!("ready");
            let _ = std::io::stdout().flush();
            for _ in 0..600 {
                std::thread::sleep(Duration::from_millis(100));
            }
            std::process::exit(0);
        }
    }

    fn drain_until_finished(rx: &Receiver<Event>, q: &mut Queue, timeout: Duration) -> Outcome {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "исполнитель не закончил задачу вовремя");
            match rx.recv_timeout(left) {
                Ok(Event::Finished(id, outcome)) => {
                    q.apply(Event::Finished(id, outcome.clone()));
                    return outcome;
                }
                Ok(event) => q.apply(event),
                Err(e) => panic!("канал событий закрылся: {e}"),
            }
        }
    }

    fn drain_until_ready(rx: &Receiver<Event>, q: &mut Queue, id: JobId, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "подмена не напечатала ready вовремя");
            match rx.recv_timeout(left) {
                Ok(Event::Finished(finished, _)) => {
                    q.apply(Event::Finished(finished, Outcome::default()));
                    panic!("подмена завершилась раньше отмены");
                }
                Ok(event) => {
                    let ready = matches!(&event, Event::Lines(i, lines) if *i == id && lines.iter().any(|l| l.text.trim() == "ready"));
                    q.apply(event);
                    if ready {
                        return;
                    }
                }
                Err(e) => panic!("канал событий закрылся: {e}"),
            }
        }
    }

    #[test]
    fn runner_stub_exit_code_progress_and_log() {
        let (cmd, rx) = spawn(quiet_session());
        let mut q = Queue::new();
        let id = q.enqueue(stub_spec("ok", &[]));
        cmd.send(Cmd::Run(id, Box::new(q.job(id).unwrap().spec.clone()))).unwrap();
        let outcome = drain_until_finished(&rx, &mut q, Duration::from_secs(20));
        assert_eq!(outcome.code, Some(3));
        assert!(!outcome.ok);
        assert_eq!(outcome.tests, Some((3, 1)));
        assert_eq!(outcome.errors, 1);
        let job = q.job(id).unwrap();
        assert!(job.units >= 2, "единицы сборки из json: {}", job.units);
        assert_eq!(job.errors(), 1);
        assert_eq!(job.warnings(), 0);
        assert!(job.lines.iter().any(|l| l.kind == LineKind::Error && l.text.starts_with("error[E0599]")));
        assert!(job.lines.iter().any(|l| l.kind == LineKind::Warning), "stderr warning подсвечен");
        assert_eq!(job.finished.as_ref().unwrap().0.code, Some(3));
    }

    #[test]
    fn runner_stub_cancel_kills_tree() {
        let (cmd, rx) = spawn(quiet_session());
        let mut q = Queue::new();
        let id = q.enqueue(stub_spec("sleep", &[]));
        cmd.send(Cmd::Run(id, Box::new(q.job(id).unwrap().spec.clone()))).unwrap();
        drain_until_ready(&rx, &mut q, id, Duration::from_secs(20));
        cmd.send(Cmd::Cancel(id)).unwrap();
        let at = Instant::now();
        let outcome = drain_until_finished(&rx, &mut q, Duration::from_secs(20));
        assert!(outcome.cancelled);
        assert!(!outcome.ok);
        assert!(at.elapsed() < Duration::from_secs(10), "отмена не ждала час: {:?}", at.elapsed());
        assert_eq!(q.job(id).unwrap().state_text(), "отменена");

        // Дерево: внук, пишущий файл, умирает вместе с родителем (Windows taskkill /T).
        let file = std::env::temp_dir().join(format!("anvil-jobs-tree-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let extra = vec![format!("--anvil-stub-file={}", file.display())];
        let id2 = q.enqueue(stub_spec("tree", &extra));
        cmd.send(Cmd::Run(id2, Box::new(q.job(id2).unwrap().spec.clone()))).unwrap();
        drain_until_ready(&rx, &mut q, id2, Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(400));
        cmd.send(Cmd::Cancel(id2)).unwrap();
        let outcome = drain_until_finished(&rx, &mut q, Duration::from_secs(20));
        assert!(outcome.cancelled);
        if cfg!(windows) {
            let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
            std::thread::sleep(Duration::from_millis(300));
            let first = size(&file);
            std::thread::sleep(Duration::from_millis(600));
            let second = size(&file);
            assert!(first > 0, "внук писал файл до отмены");
            assert_eq!(first, second, "внук выжил после отмены дерева");
        }
        let _ = std::fs::remove_file(&file);
    }
}
