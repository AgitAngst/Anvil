//! Команды запуска и остановки, защита от двойного запуска (T15), выбор
//! экземпляра и история запусков — без оконных типов и системных вызовов.
//!
//! Запуск, мягкая и принудительная остановка и ожидание выхода — за трейтом
//! `Executor`: egui-оболочка даёт адаптер к системному слою (`runs`/`procs`),
//! тесты — подменного исполнителя. Ядро решает то, что одинаково у обеих
//! оболочек: когда второй запуск запрещён, чем кончился запуск (упал, закрылся
//! сам или остановлен нами — например, службой через Ctrl+Break), какой
//! запущенный экземпляр главный, можно ли принудительно остановить именно
//! тот процесс (PID мог достаться другому), и что история помнит для повтора.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::deck_state::{Copy, Tracked};

/// Метка запуска: чей он, какой профиль, откуда; та же форма, что у системного слоя.
#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    /// Ключ предмета Пульта.
    pub key: String,
    /// Имя для людей: «Lantern», «lantern-server».
    pub name: String,
    /// Профиль: «обычный», «test».
    pub profile: String,
    /// Откуда: «сборка 2353af9», «установлена 0.4.0».
    pub source: String,
    /// Писать вывод в файл.
    pub log: bool,
    /// Консольная служба: без окна консоли; останавливается через Ctrl+Break.
    pub service: bool,
    /// Своя сборка из кода: «Остановить» без вопроса.
    pub from_code: bool,
}

/// Что запустить: exe, аргументы, рабочая папка, окружение сверх унаследованного и метка.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchSpec {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub dir: PathBuf,
    pub env: Vec<(String, String)>,
    /// Чей это запуск: такой попадает в историю, его код выхода известен.
    pub tag: Option<Tag>,
}

/// Системные действия запуска и остановки. Реализацию даёт оболочка:
/// ядро только решает, что и когда звать.
pub trait Executor {
    /// Запустить программу отдельно от Anvil. Возвращает PID.
    fn start(&self, spec: &LaunchSpec) -> Result<u32, String>;
    /// Мягко остановить: окну — «закройся», консольной службе — Ctrl+Break
    /// (`service = true` решает адаптер, а не ядро).
    fn soft_stop(&self, pid: u32, service: bool);
    /// Остановить принудительно, вместе с дочерними процессами.
    fn force_stop(&self, pid: u32) -> Result<(), String>;
    /// Дождаться выхода не дольше `timeout`; `true` — процесс закончился.
    fn wait_exit(&self, pid: u32, timeout: Duration) -> bool;
}

/// Защита T15: предмет только что запускали — второй запуск (повторный Enter,
/// повтор клавиши, двойной ввод на странице) не стартует вторую копию, пока
/// снимок процессов не увидел первую.
#[derive(Debug, Clone, Default)]
pub struct LaunchGuard {
    at: HashMap<String, Instant>,
}

impl LaunchGuard {
    /// Сколько после запуска второй ввод считается случайным повтором.
    pub const WINDOW: Duration = Duration::from_secs(4);

    pub fn new() -> Self {
        Self::default()
    }

    /// Предмет запускали только что (в пределах окна)?
    pub fn launching(&self, key: &str, now: Instant) -> bool {
        self.at.get(key).is_some_and(|t| now.checked_duration_since(*t).is_some_and(|d| d < Self::WINDOW))
    }

    /// Запомнить запуск предмета. `false` — уже запускали в окне: запускать нельзя.
    pub fn begin(&mut self, key: &str, now: Instant) -> bool {
        if self.launching(key, now) {
            return false;
        }
        self.at.insert(key.to_owned(), now);
        true
    }
}

/// Чем кончился запуск — слова достаточно, чтобы оболочка ничего не решала сама.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EndKind {
    #[default]
    Running,
    /// Закрылся сам, код 0.
    Closed,
    /// Кончился с ненулевым кодом, и его не останавливали.
    Crashed,
    /// Остановил Anvil.
    Stopped,
    /// Код выхода узнать не удалось.
    Lost,
}

impl EndKind {
    /// Классификация выхода: остановленный нами — не падение, даже с кодом.
    pub fn from_exit(stopping: bool, code: Option<u32>) -> Self {
        match (stopping, code) {
            (true, _) => Self::Stopped,
            (false, Some(0)) => Self::Closed,
            (false, Some(_)) => Self::Crashed,
            (false, None) => Self::Lost,
        }
    }
}

/// Запись истории: та же форма, что хранит системный слой в `runs.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRecord {
    pub id: u64,
    pub key: String,
    pub name: String,
    pub profile: String,
    pub source: String,
    pub pid: u32,
    /// Секунды Unix.
    pub started: i64,
    pub ended: Option<i64>,
    pub code: Option<u32>,
    pub end: EndKind,
    pub log: Option<PathBuf>,
    pub service: bool,
    pub from_code: bool,
    /// Падение видели: бейдж «упал» погашен.
    pub seen: bool,
    /// Его останавливает Anvil: ненулевой код — не падение.
    pub stopping: bool,
}

impl RunRecord {
    pub fn running(&self) -> bool {
        self.end == EndKind::Running
    }
}

/// Итог применения выхода процесса к истории.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitedOutcome {
    pub end: EndKind,
    /// Упал и бейдж ещё не погашен: оболочка уведомляет ровно об этом.
    pub crashed: bool,
}

/// История запусков в хронологическом порядке. Оболочка подаёт события
/// старта/выхода и спрашивает решения; хранение на диск — её дело.
#[derive(Debug, Clone, Default)]
pub struct History {
    runs: Vec<RunRecord>,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_records(runs: Vec<RunRecord>) -> Self {
        Self { runs }
    }

    pub fn records(&self) -> &[RunRecord] {
        &self.runs
    }

    /// Запуск начался: запись в конце истории.
    pub fn apply_started(&mut self, run: RunRecord) -> bool {
        if self.runs.iter().any(|r| r.id == run.id) {
            return false;
        }
        self.runs.push(run);
        true
    }

    /// Процесс кончился: код и время — в запись, итог решает `EndKind::from_exit`.
    /// Неизвестный id — `None`: оболочка ничего не показывает и не сохраняет.
    pub fn apply_exited(&mut self, id: u64, code: Option<u32>, at: i64) -> Option<ExitedOutcome> {
        let run = self.runs.iter_mut().find(|r| r.id == id && r.running())?;
        run.ended = Some(at);
        run.code = code;
        run.end = EndKind::from_exit(run.stopping, code);
        let crashed = run.end == EndKind::Crashed;
        if crashed {
            run.seen = false;
        }
        Some(ExitedOutcome { end: run.end, crashed })
    }

    /// Anvil останавливает этот PID: его конец не будет падением. `true` — кого-то помечали.
    pub fn mark_stopping(&mut self, pid: u32) -> bool {
        let mut marked = false;
        for run in self.runs.iter_mut().filter(|r| r.pid == pid && r.running()) {
            run.stopping = true;
            marked = true;
        }
        marked
    }

    /// Передумали останавливать: программа остаётся работать, и её настоящий
    /// конец снова считается настоящим. `true` — кого-то снимали.
    pub fn cancel_stopping(&mut self, pid: u32) -> bool {
        let mut cleared = false;
        for run in self.runs.iter_mut().filter(|r| r.pid == pid && r.running() && r.stopping) {
            run.stopping = false;
            cleared = true;
        }
        cleared
    }

    /// Падения предмета видели — погасить бейдж «упал». `true` — что-то изменилось
    /// (оболочка по этому решает, стоит ли переписывать историю на диск).
    pub fn mark_seen(&mut self, key: &str) -> bool {
        let mut changed = false;
        for run in self.runs.iter_mut().filter(|r| r.key == key && !r.seen) {
            run.seen = true;
            changed = true;
        }
        changed
    }

    /// Невиденное падение предмета, последнее по времени.
    pub fn unseen_crash(&self, key: &str) -> Option<&RunRecord> {
        self.runs
            .iter()
            .filter(|r| r.key == key && r.end == EndKind::Crashed && !r.seen)
            .max_by_key(|r| r.ended.unwrap_or(r.started))
    }

    /// Есть ли хоть одно невиденное падение (точка на значке, счётчик Пульта).
    pub fn any_unseen_crash(&self) -> bool {
        self.runs.iter().any(|r| r.end == EndKind::Crashed && !r.seen)
    }

    /// Последний ещё работающий запуск с этим PID.
    pub fn latest_running(&self, pid: u32) -> Option<&RunRecord> {
        self.runs.iter().rev().find(|r| r.pid == pid && r.running())
    }

    /// Служба ли процесс с этим PID: по нему оболочка выбирает Ctrl+Break, а не закрытие окна.
    pub fn service_of(&self, pid: u32) -> bool {
        self.latest_running(pid).is_some_and(|r| r.service)
    }

    /// Своя ли это сборка из кода: такой запуск останавливается без вопроса.
    pub fn own_from_code(&self, pid: u32) -> bool {
        self.latest_running(pid).is_some_and(|r| r.from_code)
    }

    /// Запуск для «Пересобрать и перезапустить»: последний работающий свой, из кода.
    pub fn running_from_code(&self, key: &str) -> Option<&RunRecord> {
        self.runs.iter().rev().find(|r| r.key == key && r.running() && r.from_code)
    }

    /// Последний запуск предмета (для повтора «Запустить снова»).
    pub fn latest(&self, key: &str) -> Option<&RunRecord> {
        self.runs.iter().rev().find(|r| r.key == key)
    }

    /// Последний запуск предмета с данным профилем.
    pub fn latest_with_profile(&self, key: &str, profile: &str) -> Option<&RunRecord> {
        self.runs.iter().rev().find(|r| r.key == key && r.profile == profile)
    }

    /// Профиль последнего запуска предмета — тем же профилем повторяют упавшее.
    pub fn latest_profile(&self, key: &str) -> Option<String> {
        self.latest(key).map(|r| r.profile.clone())
    }

    /// Служба ли и где вывод последнего запуска — для перехода по уведомлению о падении.
    pub fn last_log(&self, key: &str) -> Option<(bool, Option<PathBuf>)> {
        self.latest(key).map(|r| (r.service, r.log.clone()))
    }

    /// Работающие и закончившиеся запуски предмета снимком для вида строки Пульта.
    pub fn tracked_for(&self, key: &str) -> Vec<Tracked> {
        self.runs
            .iter()
            .filter(|r| r.key == key)
            .map(|r| Tracked {
                pid: r.pid,
                profile: r.profile.clone(),
                source: r.source.clone(),
                from_code: r.from_code,
                running: r.running(),
            })
            .collect()
    }
}

/// Можно ли принудительно остановить именно тот процесс: PID мог достаться
/// другому после выхода нашего. `now_started` — когда запущен процесс с этим
/// PID по текущему снимку процессов, `run_started` — из истории; оба в секундах
/// Unix. PID нет — останавливать нельзя; время неизвестно хотя бы с одной стороны —
/// можно (других сведений нет, а процесс по снимку есть).
pub fn force_allowed(now_started: Option<Option<i64>>, run_started: Option<i64>) -> bool {
    match (now_started, run_started) {
        (None, _) => false,
        (Some(Some(now)), Some(started)) => now.abs_diff(started) <= 3,
        (Some(_), _) => true,
    }
}

/// Главный запущенный экземпляр предмета: сначала своя сборка из кода, потом
/// любая трекаемая Anvil'ом, потом первая копия — как решала строка Пульта.
pub fn pick_instance<'a>(copies: &'a [Copy], tracked: &'a [Tracked]) -> Option<&'a Copy> {
    let find = |pid: u32| tracked.iter().rev().find(|x| x.pid == pid && x.running);
    copies
        .iter()
        .find(|r| find(r.pid).is_some_and(|x| x.from_code))
        .or_else(|| copies.iter().find(|r| find(r.pid).is_some()))
        .or_else(|| copies.first())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Подменный исполнитель: записывает команды, сам ничего не запускает.
    struct FakeExecutor {
        started: RefCell<Vec<LaunchSpec>>,
        soft: RefCell<Vec<(u32, bool)>>,
        forced: RefCell<Vec<u32>>,
        waits: RefCell<Vec<(u32, Duration)>>,
        wait_ok: Cell<bool>,
        fail: bool,
        pid: Cell<u32>,
    }

    impl FakeExecutor {
        fn new() -> Self {
            Self {
                started: RefCell::new(Vec::new()),
                soft: RefCell::new(Vec::new()),
                forced: RefCell::new(Vec::new()),
                waits: RefCell::new(Vec::new()),
                wait_ok: Cell::new(true),
                fail: false,
                pid: Cell::new(4242),
            }
        }
    }

    impl Executor for FakeExecutor {
        fn start(&self, spec: &LaunchSpec) -> Result<u32, String> {
            if self.fail {
                return Err("exe не найден".into());
            }
            self.started.borrow_mut().push(spec.clone());
            let pid = self.pid.get();
            self.pid.set(pid + 1);
            Ok(pid)
        }

        fn soft_stop(&self, pid: u32, service: bool) {
            self.soft.borrow_mut().push((pid, service));
        }

        fn force_stop(&self, pid: u32) -> Result<(), String> {
            self.forced.borrow_mut().push(pid);
            Ok(())
        }

        fn wait_exit(&self, pid: u32, timeout: Duration) -> bool {
            self.waits.borrow_mut().push((pid, timeout));
            self.wait_ok.get()
        }
    }

    fn spec(key: &str, service: bool, from_code: bool) -> LaunchSpec {
        LaunchSpec {
            exe: PathBuf::from("app.exe"),
            args: vec!["--profile".into(), "test".into()],
            dir: PathBuf::from("/dev/x"),
            env: vec![("K".into(), "V".into())],
            tag: Some(Tag {
                key: key.into(),
                name: "App".into(),
                profile: "test".into(),
                source: "сборка abc".into(),
                log: true,
                service,
                from_code,
            }),
        }
    }

    fn record(id: u64, key: &str, pid: u32, service: bool, from_code: bool) -> RunRecord {
        RunRecord {
            id,
            key: key.into(),
            name: "App".into(),
            profile: "test".into(),
            source: "сборка abc".into(),
            pid,
            started: 100,
            ended: None,
            code: None,
            end: EndKind::Running,
            log: None,
            service,
            from_code,
            seen: true,
            stopping: false,
        }
    }

    #[test]
    fn t15_second_launch_inside_window_is_blocked() {
        let mut guard = LaunchGuard::new();
        let t0 = Instant::now();
        assert!(guard.begin("k", t0));
        assert!(guard.launching("k", t0 + Duration::from_secs(1)));
        // Двойной ввод: вторая попытка в окне — отказ, время не сдвигается.
        assert!(!guard.begin("k", t0 + Duration::from_secs(1)));
        assert!(guard.launching("k", t0 + Duration::from_secs(3)));
        // Окно вышло — запускать снова можно; другой предмет не блокируется никогда.
        assert!(!guard.launching("k", t0 + Duration::from_secs(5)));
        assert!(guard.begin("k", t0 + Duration::from_secs(5)));
        assert!(guard.begin("другой", t0 + Duration::from_secs(1)));
        assert!(!guard.launching("чужой", t0));
    }

    #[test]
    fn start_reaches_executor_with_spec_intact() {
        let exec = FakeExecutor::new();
        let want = spec("k", true, true);
        assert_eq!(exec.start(&want), Ok(4242));
        assert_eq!(exec.start(&want), Ok(4243));
        let seen = exec.started.borrow();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0], want);
        let tag = seen[0].tag.as_ref().unwrap();
        assert!(tag.service && tag.from_code && tag.log);
        assert_eq!(seen[0].args, ["--profile", "test"]);
        assert_eq!(seen[0].env, [("K".into(), "V".into())]);

        let mut failing = FakeExecutor::new();
        failing.fail = true;
        assert!(failing.start(&want).is_err());
        assert!(failing.started.borrow().is_empty(), "незапуск не должен попадать в историю");
    }

    #[test]
    fn service_stop_goes_through_ctrl_break_flag() {
        // Служба: ядро по истории говорит адаптеру service=true — тот шлёт Ctrl+Break.
        let mut history = History::new();
        history.apply_started(record(1, "k", 7, true, true));
        history.apply_started(record(2, "k", 8, false, false));
        let exec = FakeExecutor::new();
        exec.soft_stop(7, history.service_of(7));
        exec.soft_stop(8, history.service_of(8));
        assert_eq!(*exec.soft.borrow(), [(7, true), (8, false)]);

        // Конец службы после Ctrl+Break с ненулевым кодом — остановка, не падение.
        assert!(history.mark_stopping(7));
        let out = history.apply_exited(1, Some(1), 200).unwrap();
        assert_eq!(out, ExitedOutcome { end: EndKind::Stopped, crashed: false });
        assert!(!history.any_unseen_crash());
    }

    #[test]
    fn crash_is_unseen_until_seen_and_repeat_uses_latest_profile() {
        let mut history = History::new();
        assert!(history.apply_started(record(1, "k", 7, false, false)));
        assert!(!history.apply_started(record(1, "k", 7, false, false)));
        let out = history.apply_exited(1, Some(101), 200).unwrap();
        assert!(history.apply_exited(1, Some(0), 201).is_none());
        assert_eq!(out, ExitedOutcome { end: EndKind::Crashed, crashed: true });
        assert_eq!(history.unseen_crash("k").map(|r| r.id), Some(1));
        assert!(history.any_unseen_crash());

        assert!(history.mark_seen("k"));
        assert!(history.unseen_crash("k").is_none());
        assert!(!history.mark_seen("k"), "повторное гашение ничего не меняет");

        // «Запустить снова» из уведомления о падении берёт профиль последнего запуска.
        history.apply_started(record(2, "k", 9, false, false));
        assert_eq!(history.latest_profile("k").as_deref(), Some("test"));
        assert_eq!(history.latest_with_profile("k", "test").map(|r| r.id), Some(2));
        assert!(history.latest_with_profile("k", "нет").is_none());
        assert_eq!(history.last_log("k"), Some((false, None)));
    }

    #[test]
    fn exit_kinds_and_cancelled_stop() {
        let mut history = History::new();
        history.apply_started(record(1, "k", 7, false, false));
        history.apply_started(record(2, "k", 8, false, false));
        history.apply_started(record(3, "k", 9, false, false));
        assert_eq!(history.apply_exited(1, Some(0), 200).unwrap().end, EndKind::Closed);
        assert_eq!(history.apply_exited(2, None, 200).unwrap().end, EndKind::Lost);
        // Передумали останавливать — конец снова настоящий: ненулевой код — падение.
        assert!(history.mark_stopping(9));
        assert!(history.cancel_stopping(9));
        assert!(!history.cancel_stopping(9));
        let out = history.apply_exited(3, Some(5), 200).unwrap();
        assert_eq!(out, ExitedOutcome { end: EndKind::Crashed, crashed: true });
        assert!(history.apply_exited(99, Some(0), 200).is_none());
    }

    #[test]
    fn soft_stop_timeout_then_force_only_same_process() {
        let exec = FakeExecutor::new();
        exec.wait_ok.set(false);
        exec.soft_stop(7, false);
        assert!(!exec.wait_exit(7, Duration::from_secs(5)));
        assert_eq!(*exec.waits.borrow(), [(7, Duration::from_secs(5))]);

        // Тот же процесс (время совпало в пределах 3 с) — принудительно можно.
        assert!(force_allowed(Some(Some(101)), Some(100)));
        exec.force_stop(7).unwrap();
        assert_eq!(*exec.forced.borrow(), [7]);
        // PID достался другому процессу или снимка нет — останавливать нельзя.
        assert!(!force_allowed(Some(Some(200)), Some(100)));
        assert!(!force_allowed(None, Some(100)));
        // Время старта неизвестно с обеих сторон — процесс по снимку есть, можно.
        assert!(force_allowed(Some(None), Some(100)));
        assert!(force_allowed(Some(Some(100)), None));
    }

    #[test]
    fn pick_instance_prefers_own_build_then_tracked_then_first() {
        let copy = |pid: u32| Copy { pid, path: None, started: None };
        let track = |pid: u32, from_code: bool| Tracked {
            pid,
            profile: String::new(),
            source: String::new(),
            from_code,
            running: true,
        };
        let copies = vec![copy(1), copy(2), copy(3)];
        let tracked = vec![track(2, false), track(3, true)];
        assert_eq!(pick_instance(&copies, &tracked).map(|c| c.pid), Some(3), "своя сборка — главная");
        let tracked_plain = vec![track(2, false)];
        assert_eq!(pick_instance(&copies, &tracked_plain).map(|c| c.pid), Some(2), "трекаемая — раньше первой");
        assert_eq!(pick_instance(&copies, &[]).map(|c| c.pid), Some(1), "нет трекаемых — первая копия");
        assert!(pick_instance(&[], &tracked).is_none());
    }

    #[test]
    fn rebuild_target_and_own_flags_come_from_history() {
        let mut history = History::new();
        history.apply_started(record(1, "k", 1, false, true));
        history.apply_started(record(2, "k", 2, false, true));
        history.apply_started(record(3, "k", 3, false, false));
        // Пересборка с перезапуском берёт последний свой работающий запуск, не чужой новый.
        assert_eq!(history.running_from_code("k").map(|r| r.pid), Some(2));
        assert_eq!(history.running_from_code("нет").map(|r| r.pid), None);
        assert!(history.own_from_code(2));
        assert!(!history.own_from_code(3));
        assert!(!history.own_from_code(99));
        // Закончившийся свой запуск целью пересборки уже не является.
        history.apply_exited(2, Some(0), 300).unwrap();
        assert_eq!(history.running_from_code("k").map(|r| r.pid), Some(1));
    }

    #[test]
    fn full_cycle_on_fake_executor() {
        // Тот же порядок, что у оболочки: гард → запуск → история → остановка → выход.
        let mut guard = LaunchGuard::new();
        let mut history = History::new();
        let exec = FakeExecutor::new();
        let t0 = Instant::now();
        let spec = spec("k", true, true);
        assert!(guard.begin("k", t0));
        assert!(!guard.begin("k", t0));
        let pid = exec.start(&spec).unwrap();
        let mut run = record(1, "k", pid, true, true);
        run.started = 100;
        history.apply_started(run);
        assert!(history.mark_stopping(pid));
        exec.soft_stop(pid, history.service_of(pid));
        assert_eq!(*exec.soft.borrow(), [(pid, true)], "служба останавливается через Ctrl+Break");
        assert!(exec.wait_exit(pid, Duration::from_secs(5)));
        let out = history.apply_exited(1, Some(1), 160).unwrap();
        assert_eq!(out.end, EndKind::Stopped);
        assert!(!history.any_unseen_crash());
        assert_eq!(history.tracked_for("k").len(), 1);
        assert!(!history.tracked_for("k")[0].running);
    }
}
