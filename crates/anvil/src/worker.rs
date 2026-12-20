//! Фоновый поток: ищет проекты, читает git и cargo, следит за процессами.
//! Окно никогда не ждёт внешних команд — только получает готовые события.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use anvil_core::session::{Generation, Session, SnapshotSlot};

use crate::git::{self, GitState};
use crate::procs::{self, Snapshot};
use crate::registry::{self, Kind, Meta};

/// Всё, что известно о проекте.
#[derive(Debug, Clone)]
pub struct Project {
    pub path: PathBuf,
    pub kind: Kind,
    /// Сведения cargo; `None` — ещё не прочитаны (или в этом обновлении не перечитывались).
    pub meta: Option<Result<Meta, String>>,
    /// `Ok(None)` — папка не под git.
    pub git: Result<Option<GitState>, String>,
    /// Заметки проекта и время их правки.
    pub notes: Vec<(String, i64)>,
    /// Проект Godot или Unity: версия движка, собранная игра.
    pub engine: Option<crate::engines::Info>,
}

impl Project {
    pub fn name(&self) -> String {
        display_name(&self.path)
    }

    pub fn git(&self) -> Option<&GitState> {
        self.git.as_ref().ok().and_then(Option::as_ref)
    }

    pub fn meta(&self) -> Option<&Meta> {
        self.meta.as_ref()?.as_ref().ok()
    }

    /// Принять свежие сведения; то, что не перечитывалось, остаётся прежним.
    pub fn merge(&mut self, update: Project) {
        if update.meta.is_some() {
            self.meta = update.meta;
        }
        self.git = update.git;
        self.notes = update.notes;
        self.engine = update.engine;
    }
}

/// Имя проекта — имя папки с заглавной буквы: `lantern` → `Lantern`, `FFMincer` как есть.
/// Реализация — в ядре (общий источник с GPUI).
pub fn display_name(path: &Path) -> String {
    anvil_core::deck::project_display_name(path)
}

pub enum Cmd {
    /// Заново найти проекты включённых видов в этих корнях и прочитать всё.
    Rescan(Vec<PathBuf>, Vec<String>),
    /// Перечитать git и заметки у всех (cargo — только если `full`).
    Refresh { full: bool },
    /// Спросить origin у всех проектов, потом перечитать.
    Fetch,
}

/// События несут штамп поколения команды, их породившей: оболочка отбрасывает
/// те, что старше уже применённых (поздний ответ после новой команды).
pub enum Event {
    /// Найденные проекты, в порядке поиска. Пришедших раньше, но пропавших — убрать.
    Found(Generation, Vec<(PathBuf, Kind)>),
    Project(Generation, Box<Project>),
    Procs(Generation, Snapshot),
    /// Чем поток сейчас занят; `None` — ничем.
    Busy(Generation, Option<Busy>),
    /// Итог опроса origin: сколько проектов не ответило и первая ошибка.
    Fetched {
        generation: Generation,
        failed: usize,
        first_error: Option<String>,
    },
}

impl Event {
    pub fn generation(&self) -> Generation {
        match self {
            Event::Found(g, _) | Event::Project(g, _) | Event::Procs(g, _) | Event::Busy(g, _) => *g,
            Event::Fetched { generation, .. } => *generation,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    Scanning,
    Refreshing,
    Fetching,
}

const PROCS_EVERY: Duration = Duration::from_secs(3);
const GIT_EVERY: Duration = Duration::from_secs(20);

/// Третий результат — слот последнего снимка процессов: оболочка читает его,
/// когда событие `Procs` принято по поколению.
pub fn spawn(session: Session) -> (Sender<Cmd>, Receiver<Event>, SnapshotSlot<Snapshot>) {
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let procs_slot = SnapshotSlot::new();
    let worker_slot = procs_slot.clone();
    std::thread::Builder::new()
        .name("anvil-worker".into())
        .spawn(move || {
            Worker { session, events: event_tx, found: Vec::new(), stamp: 0, procs_slot: worker_slot }.run(cmd_rx)
        })
        .expect("spawn worker");
    (cmd_tx, event_rx, procs_slot)
}

struct Worker {
    session: Session,
    events: Sender<Event>,
    found: Vec<(PathBuf, Kind)>,
    /// Поколение текущей команды; фоновые снимки несут его же.
    stamp: Generation,
    procs_slot: SnapshotSlot<Snapshot>,
}

impl Worker {
    /// Устаревшее событие (поток начал следующую команду) в канал не уходит.
    fn send(&self, event: Event) {
        let stamp = event.generation();
        let _ = self.session.send(&self.events, stamp, event);
    }

    fn run(mut self, commands: Receiver<Cmd>) {
        let mut last_procs = Instant::now() - PROCS_EVERY;
        let mut last_git = Instant::now();
        loop {
            if last_procs.elapsed() >= PROCS_EVERY {
                let snapshot = procs::snapshot();
                self.procs_slot.publish(self.stamp, snapshot.clone());
                self.send(Event::Procs(self.stamp, snapshot));
                last_procs = Instant::now();
            }
            if last_git.elapsed() >= GIT_EVERY && !self.found.is_empty() {
                self.refresh(false, false);
                last_git = Instant::now();
            }
            match commands.recv_timeout(PROCS_EVERY.saturating_sub(last_procs.elapsed())) {
                Ok(Cmd::Rescan(roots, kinds)) => {
                    self.stamp = self.session.next_generation();
                    self.send(Event::Busy(self.stamp, Some(Busy::Scanning)));
                    self.found = registry::scan(&roots, &kinds);
                    self.send(Event::Found(self.stamp, self.found.clone()));
                    self.refresh(true, true);
                    last_git = Instant::now();
                }
                Ok(Cmd::Refresh { full }) => {
                    self.stamp = self.session.next_generation();
                    self.refresh(full, true);
                    last_git = Instant::now();
                }
                Ok(Cmd::Fetch) => {
                    self.stamp = self.session.next_generation();
                    self.fetch();
                    last_git = Instant::now();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Прочитать все проекты параллельно. `show` — показывать ли занятость (фоновое тихое обновление — нет).
    fn refresh(&self, full: bool, show: bool) {
        if show {
            self.send(Event::Busy(self.stamp, Some(Busy::Refreshing)));
        }
        std::thread::scope(|scope| {
            // Штамп захватываем до потоков: поколение сменится только со следующей командой.
            let stamp = self.stamp;
            for (path, kind) in &self.found {
                scope.spawn(move || {
                    let project = Project {
                        path: path.clone(),
                        kind: *kind,
                        // cargo — только у проектов на Rust.
                        meta: (full && *kind == Kind::Rust).then(|| registry::meta(path)),
                        git: git::read(path),
                        notes: registry::notes(path),
                        engine: crate::engines::read(path, *kind),
                    };
                    self.send(Event::Project(stamp, Box::new(project)));
                });
            }
        });
        if show {
            self.send(Event::Busy(self.stamp, None));
        }
    }

    fn fetch(&self) {
        self.send(Event::Busy(self.stamp, Some(Busy::Fetching)));
        let results: Vec<Result<(), String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = self
                .found
                .iter()
                .map(|(p, _)| p)
                .filter(|p| p.join(".git").exists())
                .map(|path| scope.spawn(move || git::fetch(path).map_err(|e| format!("{}: {e}", display_name(path)))))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("fetch panicked".into()))).collect()
        });
        let errors: Vec<String> = results.into_iter().filter_map(Result::err).collect();
        self.send(Event::Fetched {
            generation: self.stamp,
            failed: errors.len(),
            first_error: errors.into_iter().next(),
        });
        self.refresh(false, true);
    }
}
