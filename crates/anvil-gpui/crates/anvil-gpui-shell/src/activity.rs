//! События своих запусков будят сессию сразу. Снимки внешних процессов
//! запрашиваются в фоне; одинаковый результат не требует нового кадра.
use super::*;
use anvil_core::{launch::History, runs};
use std::sync::Arc;
use std::time::Duration;

pub(super) struct Activity {
    file: PathBuf,
    _events: Task<()>,
    _timer: Task<()>,
    scan: Option<Task<()>>,
}

impl ShellView {
    pub(super) fn start_activity(&mut self, path: &Path, cx: &mut Context<Self>) {
        runs::set_force_after(self.config.runs.force_after);
        if self.activity.is_some() || !self.can_edit() {
            return;
        }
        let mut cache = path.with_file_name("cache");
        let mut logs = runs::default_dir(path);
        if !path.file_name().is_some_and(|s| s.eq_ignore_ascii_case("anvil.toml")) {
            let mut sidecar = path.as_os_str().to_owned();
            sidecar.push(".cache");
            cache = sidecar.into();
            logs = cache.join("run");
        }
        let file = cache.join("runs.json");
        self.runs = runs::load(&file);
        self.history = History::from_records(self.runs.iter().map(runs::record_of).collect());
        let next = self.runs.iter().map(|r| r.id).max().unwrap_or(0).saturating_add(1);
        let (wake, ready) = async_channel::bounded(1);
        let events = runs::init(
            Arc::new(move || {
                let _ = wake.try_send(());
            }),
            logs,
            next,
        );
        for run in self.runs.iter().filter(|run| run.running()) {
            runs::watch(run);
        }
        let listener = cx.spawn(async move |this, cx| {
            while ready.recv().await.is_ok() {
                if this
                    .update(cx, |view, cx| {
                        let mut changed = false;
                        for event in events.try_iter() {
                            match event {
                                runs::Event::Started(run) => {
                                    if !view.history.apply_started(runs::record_of(&run)) {
                                        continue;
                                    }
                                    view.runs.push(*run);
                                }
                                runs::Event::Exited { id, at, code } => {
                                    let Some(result) = view.history.apply_exited(id, code, at) else { continue };
                                    let Some(run) = view.runs.iter_mut().find(|r| r.id == id) else { continue };
                                    run.ended = Some(at);
                                    run.code = code;
                                    run.end = runs::end_of(result.end);
                                    if result.crashed {
                                        run.seen = false;
                                        let crashed = run.clone();
                                        view.desktop_notify_crash(&crashed, cx);
                                    }
                                }
                            }
                            changed = true;
                        }
                        if changed {
                            view.save_runs();
                            view.refresh_live(cx);
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                if this
                    .update(cx, |view, cx| {
                        if view.activity.as_ref().is_some_and(|a| a.scan.is_none()) {
                            view.refresh_live(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.activity = Some(Activity { file, _events: listener, _timer: timer, scan: None });
    }

    fn save_runs(&self) {
        if let Some(activity) = &self.activity
            && let Some(dir) = activity.file.parent()
        {
            if let Err(err) = std::fs::create_dir_all(dir) {
                eprintln!("run history: {err}");
                return;
            }
            runs::save(&activity.file, &self.runs);
        }
    }

    pub(super) fn refresh_live(&mut self, cx: &mut Context<Self>) {
        let Some(activity) = &mut self.activity else { return };
        let (config, items, runs) = (self.config.clone(), self.items.clone(), self.runs.clone());
        let targets = self.snapshot.targets.clone();
        let task = cx.background_executor().spawn(async move { live::snapshot(&config, &items, &runs, targets) });
        activity.scan = Some(cx.spawn(async move |this, cx| {
            let snapshot = task.await;
            let _ = this.update(cx, |view, cx| {
                if let Some(a) = &mut view.activity {
                    a.scan = None;
                }
                let looks = deck_looks(&view.config, &view.items, &snapshot, anvil_core::i18n::now());
                let recent =
                    if view.items.is_empty() { vec![] } else { ds::recent(&snapshot.recent_runs, &view.items) };
                let changed = looks != view.looks
                    || recent != view.recent
                    || snapshot.live != view.live
                    || snapshot.copies != view.snapshot.copies
                    || snapshot.installed != view.snapshot.installed
                    || snapshot.versions != view.snapshot.versions;
                view.live = snapshot.live;
                view.snapshot = snapshot;
                view.looks = looks;
                view.focus_recent.resize_with(recent.len(), || tab_stop_handle(cx));
                view.recent = recent;
                if changed {
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn open_program(&mut self, index: usize, cx: &mut Context<Self>) {
        // Обычный переход снова показывает последний запуск; журнал нужного запуска
        // ставит обработчик уведомления уже после этого перехода.
        self.desktop_notify_clear_log();
        let Some(key) = self.items.get(index).map(|item| item.key.clone()) else { return };
        self.goto(Route::Deck, cx);
        self.selected_program = Some(index);
        if self.can_edit() && self.history.unseen_crash(&key).is_some() && self.history.mark_seen(&key) {
            for run in self.runs.iter_mut().filter(|r| r.key == key) {
                run.seen = true;
            }
            self.save_runs();
            self.refresh_live(cx);
        }
        self.program_key = Some(key);
    }

    pub(super) fn item_primary(&mut self, index: usize, shift: bool, ctrl: bool, cx: &mut Context<Self>) {
        use ds::MainAction::*;
        let Some(look) = self.looks.get(index) else { return };
        self.selected_program = Some(index);
        if shift {
            self.open_forge_project(self.items[index].project.clone(), cx);
        } else if !self.can_edit() || !self.live || look.this {
            self.open_program(index, cx);
        } else if ctrl {
            // Движки — через `engines` (Godot из кода = экспорт, Unity = редактор).
            self.engine_run_item(index, true, false, cx);
        } else {
            match look.main {
                Focus(pid) => self.switch_instance(index, pid, cx),
                Launch | Editor => self.engine_run_item(index, false, false, cx),
                FromCode => self.engine_run_item(index, true, false, cx),
                Install | Journal | Nothing => self.open_program(index, cx),
            }
        }
    }
}
