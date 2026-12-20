//! Общая сессия ядра для фоновых потоков оболочки: один `Wake`, поколение
//! операций рабочего потока и жизненный цикл задач — без типов окна и egui.
//!
//! Рабочий поток (`worker` в egui-приложении) ставит штамп поколения на каждое
//! событие; оболочка применяет только события не старше уже применённых
//! (`accept_worker`), а отправка устаревшего события режется ещё в потоке
//! (`send`). Задачи (`jobs`) свою очередь и переходы тоже заявляют здесь:
//! повторный `Run`, второй `Started` и второй `Finished` с тем же номером
//! не проходят, а событие после завершения оболочка отбрасывает по фазе.
//! Каналы mpsc копят события и без кадров: завершение при скрытом окне не
//! теряется, а применяется при следующем разборе — ровно один раз.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use crate::wake::Wake;

/// Поколение операции рабочего потока: монотонно растёт с каждой командой.
pub type Generation = u64;

/// Номер задачи в очереди `jobs` (там это `JobId = u64`).
pub type JobKey = u64;

/// Фаза задачи в сессии: кто перешёл дальше — тот и отправил событие.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobPhase {
    /// Поставлена в очередь, ещё не запущена.
    Queued,
    /// Работает: `Started` уже заявлен.
    Running,
    /// Завершена: `Finished` заявлен один раз, дальше события не принимаются.
    Finished,
}

#[derive(Default)]
struct State {
    /// Последнее выданное поколение (0 — команд ещё не было).
    generation: Generation,
    /// Новейшее поколение событий рабочего потока, принятое оболочкой.
    worker_watermark: Generation,
    jobs: HashMap<JobKey, JobPhase>,
}

/// Сессия одного окна: клонируется в потоки, одна на всё приложение.
#[derive(Clone)]
pub struct Session {
    wake: Wake,
    state: Arc<Mutex<State>>,
}

impl Session {
    pub fn new(wake: Wake) -> Session {
        Session { wake, state: Arc::new(Mutex::new(State::default())) }
    }

    /// Тот же сигнал пробуждения — для остальных фоновых источников оболочки.
    pub fn wake_fn(&self) -> Wake {
        self.wake.clone()
    }

    /// Разбудить окно сейчас.
    pub fn wake(&self) {
        (self.wake)();
    }

    /// Выдать следующее поколение. Рабочий поток делает это в начале каждой
    /// команды; события внутри команды несут выданный штамп.
    pub fn next_generation(&self) -> Generation {
        let mut state = self.state.lock().unwrap();
        state.generation += 1;
        state.generation
    }

    /// Последнее выданное поколение.
    pub fn generation(&self) -> Generation {
        self.state.lock().unwrap().generation
    }

    /// Штамп всё ещё текущий (поток не начал следующую команду).
    pub fn is_current(&self, stamp: Generation) -> bool {
        stamp == self.generation()
    }

    /// Принято ли событие рабочего потока: не старше уже применённого.
    /// Несколько событий одного поколения проходят все.
    pub fn accept_worker(&self, stamp: Generation) -> bool {
        let mut state = self.state.lock().unwrap();
        if stamp < state.worker_watermark {
            return false;
        }
        state.worker_watermark = stamp;
        true
    }

    /// Отправить событие рабочего потока с проверкой штампа: устаревшее не
    /// уходит в канал. Сначала отправка, потом пробуждение — оболочка при
    /// пробуждении уже видит событие.
    pub fn send<E>(&self, tx: &Sender<E>, stamp: Generation, event: E) -> bool {
        if !self.is_current(stamp) {
            return false;
        }
        if tx.send(event).is_err() {
            return false;
        }
        self.wake();
        true
    }

    /// Отправить событие без поколения (задачи): канал, затем пробуждение.
    /// Дубли здесь не режутся — их отсекает жизненный цикл ниже.
    pub fn send_now<E>(&self, tx: &Sender<E>, event: E) -> bool {
        if tx.send(event).is_err() {
            return false;
        }
        self.wake();
        true
    }

    /// Поставить задачу в очередь. Повторный номер (уже стоит, работает или
    /// завершён) отклоняется: дубль `Run` не доходит до очереди.
    pub fn enqueue_job(&self, id: JobKey) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.jobs.contains_key(&id) {
            return false;
        }
        state.jobs.insert(id, JobPhase::Queued);
        true
    }

    /// Заявить старт: первая — `true`, повторный `Started` — `false`.
    pub fn start_job(&self, id: JobKey) -> bool {
        let mut state = self.state.lock().unwrap();
        match state.jobs.get(&id) {
            Some(JobPhase::Queued) => {
                state.jobs.insert(id, JobPhase::Running);
                true
            }
            // Старт без `Run` вперёд очереди не пропускаем: это не наша задача.
            _ => false,
        }
    }

    /// Заявить завершение: ровно один раз на номер задачи. Отмена стоящей в
    /// очереди задачи заявляет то же, что и обычный конец.
    pub fn finish_job(&self, id: JobKey) -> bool {
        let mut state = self.state.lock().unwrap();
        match state.jobs.get(&id) {
            Some(JobPhase::Queued | JobPhase::Running) => {
                state.jobs.insert(id, JobPhase::Finished);
                true
            }
            _ => false,
        }
    }

    /// Фаза задачи, если сессия её знает.
    pub fn job_phase(&self, id: JobKey) -> Option<JobPhase> {
        self.state.lock().unwrap().jobs.get(&id).copied()
    }

    /// Задача ещё жива (стоит или работает): потоковые события принимаются.
    /// После завершения поздний вывод/ход/диагностика отбрасываются.
    pub fn job_live(&self, id: JobKey) -> bool {
        matches!(self.job_phase(id), Some(JobPhase::Queued | JobPhase::Running))
    }

    /// Забыть завершённую задачу (оболочка выбросила её из списка): фазу
    /// больше не держим, номер не переиспользуется — счётчик монотонный.
    pub fn forget_job(&self, id: JobKey) {
        self.state.lock().unwrap().jobs.remove(&id);
    }
}

/// Последний снимок с поколением: новее — только с новее штампом.
/// Рабочий поток публикует сюда снимок процессов; оболочка читает его,
/// когда событие дошло и принято по поколению.
pub struct SnapshotSlot<T> {
    cell: Arc<Mutex<Option<(Generation, T)>>>,
}

impl<T> SnapshotSlot<T> {
    pub fn new() -> SnapshotSlot<T> {
        SnapshotSlot { cell: Arc::new(Mutex::new(None)) }
    }

    /// Положить снимок, если его поколение не старше уже лежащего.
    pub fn publish(&self, stamp: Generation, value: T) -> bool {
        let mut cell = self.cell.lock().unwrap();
        if cell.as_ref().is_some_and(|(current, _)| stamp < *current) {
            return false;
        }
        *cell = Some((stamp, value));
        true
    }

    /// Снимок с его поколением, если публиковали.
    pub fn get(&self) -> Option<(Generation, T)>
    where
        T: Clone,
    {
        self.cell.lock().unwrap().clone()
    }
}

impl<T> Clone for SnapshotSlot<T> {
    fn clone(&self) -> SnapshotSlot<T> {
        SnapshotSlot { cell: self.cell.clone() }
    }
}

impl<T> Default for SnapshotSlot<T> {
    fn default() -> SnapshotSlot<T> {
        SnapshotSlot::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    fn quiet() -> Session {
        Session::new(Arc::new(|| {}))
    }

    #[test]
    fn stale_worker_event_is_dropped_after_newer_generation_applied() {
        let session = quiet();
        let first = session.next_generation();
        assert!(session.accept_worker(first));
        assert!(session.accept_worker(first), "события одного поколения идут пачкой");
        let second = session.next_generation();
        assert!(session.accept_worker(second));
        assert!(!session.accept_worker(first), "поздний ответ старого поколения");
        assert!(!session.is_current(first));
        assert!(session.is_current(second));
    }

    #[test]
    fn send_delivers_before_waking_and_drops_stale_stamp() {
        let (tx, rx) = std::sync::mpsc::channel::<u32>();
        let rx_slot = Arc::new(StdMutex::new(Some(rx)));
        let woken = Arc::new(StdMutex::new(Vec::new()));
        let (wake_rx, woken_wake) = (rx_slot.clone(), woken.clone());
        // Wake забирает уже отправленное из канала: пробуждение раньше отправки дало бы пусто.
        let session = Session::new(Arc::new(move || {
            let slot = wake_rx.lock().unwrap();
            if let Some(rx) = slot.as_ref() {
                let mut seen = woken_wake.lock().unwrap();
                while let Ok(value) = rx.try_recv() {
                    seen.push(value);
                }
            }
        }));
        let stamp = session.next_generation();
        assert!(session.send(&tx, stamp, 7));
        let newer = session.next_generation();
        assert!(!session.send(&tx, stamp, 9), "штамп устарел, пока команда шла");
        assert!(session.send(&tx, newer, 8));
        assert_eq!(*woken.lock().unwrap(), vec![7, 8]);
    }

    #[test]
    fn cancelled_and_repeated_job_events_apply_once() {
        let session = quiet();
        assert!(session.enqueue_job(1));
        assert!(!session.enqueue_job(1), "дубль Run с тем же номером");
        // Отмена до старта: завершение заявлено один раз, старт потом не проходит.
        assert!(session.finish_job(1));
        assert!(!session.finish_job(1), "повторное Finished");
        assert!(!session.start_job(1), "Started после отмены");
        assert!(!session.job_live(1), "поздний вывод после завершения не принимается");
        assert_eq!(session.job_phase(1), Some(JobPhase::Finished));

        assert!(session.enqueue_job(2));
        assert!(session.start_job(2));
        assert!(!session.start_job(2), "повторный Started");
        assert!(session.job_live(2));
        assert!(session.finish_job(2));
        assert!(!session.job_live(2));

        session.forget_job(2);
        assert_eq!(session.job_phase(2), None, "список задач выбросил — сессия забыла");
    }

    #[test]
    fn completion_while_hidden_is_kept_for_later_drain() {
        // Окна нет в кадрах: события копятся в канале, пробуждения ничего не теряют.
        let (tx, rx) = std::sync::mpsc::channel::<&str>();
        let wakes = Arc::new(StdMutex::new(0u32));
        let counter = wakes.clone();
        let session = Session::new(Arc::new(move || *counter.lock().unwrap() += 1));
        assert!(session.enqueue_job(5));
        assert!(session.start_job(5));
        assert!(session.send_now(&tx, "lines"));
        assert!(session.finish_job(5));
        assert!(session.send_now(&tx, "finished"));
        assert_eq!(*wakes.lock().unwrap(), 2);
        // При показе окна разбор отдаёт всё по порядку, один раз.
        assert_eq!(rx.try_recv(), Ok("lines"));
        assert_eq!(rx.try_recv(), Ok("finished"));
        assert_eq!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty));
    }

    #[test]
    fn snapshot_slot_keeps_newest_generation_only() {
        let slot = SnapshotSlot::new();
        assert!(slot.publish(1, "первый"));
        assert!(slot.publish(2, "второй"));
        assert!(!slot.publish(1, "старый"), "устаревший снимок не затирает свежий");
        assert_eq!(slot.get(), Some((2, "второй")));
    }
}
