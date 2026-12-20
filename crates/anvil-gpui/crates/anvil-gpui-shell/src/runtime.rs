//! Запуск, переключение, остановка и повтор предмета Пульта (задача 6.3):
//! те же решения, что egui (`app.rs`: `launch_item`, `stop_run`, `force_stop`,
//! `launch_profile`), поверх ядра и системного слоя `anvil_core::runs`.
//! Приём событий запусков (`runs`/`history` наполняет владелец приёма) здесь
//! не дублируется: старт из `runs::start` приходит событием туда.
//! Все четыре действия требуют `can_edit()`: в демо и read-only ничего не
//! запускается, не останавливается и не переключается.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anvil_core::config::{Output, Source};
use anvil_core::deck::{Group, Item, Kind, Profile as DeckProfile};
use anvil_core::deck_state as ds;
use anvil_core::installs;
use anvil_core::launch;
use anvil_core::runs;

use super::{Context, Instant, ShellView, Tone};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Работающий экземпляр предмета, выбранный из снимка и истории.
struct RuntimeInstance {
    pid: u32,
    /// Когда запущен по истории (точнее — по трекаемому запуску), если известен.
    run_started: Option<i64>,
    /// Консольная служба: остановка через Ctrl+Break, а не закрытие окна.
    service: bool,
    /// PID есть в текущем снимке процессов.
    in_snapshot: bool,
    /// Когда запущен процесс с этим PID по снимку (`None` — снимок время не знает).
    snapshot_started: Option<i64>,
}

/// Всё для фоновой сборки из кода и запуска после неё одним куском.
struct BuildLaunch {
    name: String,
    project: PathBuf,
    bin: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    cwd: Option<PathBuf>,
    tag: runs::Tag,
    release: bool,
    jobs: u32,
    /// Собирать в отдельную папку `target/anvil` (занятый exe не мешает).
    separate: bool,
    target_dir: PathBuf,
    copies: Vec<ds::Copy>,
}

impl ShellView {
    /// Запустить предмет выбранным профилем. `from_code` — свежую сборку из кода
    /// (`Ctrl+Enter` в egui), иначе — установленную копию либо сборку, если
    /// ставить нечего; `separate` — сборку в отдельную папку при занятом exe.
    pub(super) fn run_item(&mut self, index: usize, from_code: bool, separate: bool, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        self.runtime_launch(index, None, from_code, separate, cx);
    }

    pub(super) fn cancel_force(&mut self, pid: u32) {
        if self.runtime_force.is_some_and(|(target, _)| target == pid) {
            self.runtime_force = None;
            self.history.cancel_stopping(pid);
            for run in self.runs.iter_mut().filter(|r| r.pid == pid && r.running()) {
                run.stopping = false;
            }
        }
    }

    /// Остановить работающий экземпляр предмета. Первый вызов — мягко и только
    /// проверенный PID; не закрылся за `runs.force_after` — второй вызов тем же
    /// «Остановить» останавливает принудительно (после повторной проверки).
    pub(super) fn stop_instance(&mut self, index: usize, pid: u32, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(item) = self.items.get(index).cloned() else { return };
        if item.is_self() {
            return;
        }
        let Some(instance) = self.instance_by_pid(&item, pid) else { return };

        // Вторая фаза: мягкая остановка не дождалась — спрашивали принудительную.
        if let Some((pid, run_started)) = self.runtime_force
            && pid == instance.pid
        {
            self.runtime_force = None;
            let now_started = instance.in_snapshot.then_some(instance.snapshot_started);
            if launch::force_allowed(now_started, run_started)
                && run_started == instance.run_started
                && Self::runtime_verified(&instance)
            {
                let name = item.name.clone();
                let task_key = format!("stop:{}", instance.pid);
                let bg = cx.background_executor().spawn(async move {
                    if !Self::runtime_verified(&instance) {
                        return Ok(());
                    }
                    runs::force_stop(pid)
                });
                let done_key = task_key.clone();
                self.runtime_tasks.insert(
                    task_key,
                    cx.spawn(async move |this, cx| {
                        let result = bg.await;
                        let _ = this.update(cx, |this, cx| {
                            this.runtime_tasks.remove(&done_key);
                            match result {
                                Ok(()) => {
                                    this.push_toast(format!("{name} {}", t("остановлен")), Tone::Success, cx);
                                }
                                Err(error) => {
                                    this.push_toast(format!("{name}: {error}"), Tone::Danger, cx);
                                }
                            }
                            this.refresh_live(cx);
                        });
                    }),
                );
            } else {
                // PID уже не тот процесс (или его нет): принудительно не трогаем.
                self.push_toast(format!("{} {}", item.name, t("остановлен")), Tone::Success, cx);
                self.refresh_live(cx);
            }
            return;
        }

        if !Self::runtime_verified(&instance) {
            // Снимок протух: PID мог достаться другому процессу.
            self.refresh_live(cx);
            return;
        }
        let task_key = format!("stop:{}", instance.pid);
        if self.runtime_tasks.contains_key(&task_key) {
            return;
        }
        self.history.mark_stopping(instance.pid);
        for run in self.runs.iter_mut().filter(|run| run.pid == instance.pid && run.running()) {
            run.stopping = true;
        }
        runs::set_force_after(self.config.runs.force_after);
        let wait = Duration::from_secs(u64::from(self.config.runs.force_after.clamp(1, 300)));
        let secs = wait.as_secs();
        let name = item.name.clone();
        let pid = instance.pid;
        let service = instance.service;
        let run_started = instance.run_started;
        let bg = cx.background_executor().spawn(async move {
            if !Self::runtime_verified(&instance) {
                return (pid, true);
            }
            runs::soft_stop(pid, service);
            (pid, anvil_platform::process::wait_exit(pid, wait))
        });
        let done_key = task_key.clone();
        self.runtime_tasks.insert(
            task_key,
            cx.spawn(async move |this, cx| {
                let (pid, exited) = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.runtime_tasks.remove(&done_key);
                    if exited {
                        if this.runtime_force.is_some_and(|(waiting, _)| waiting == pid) {
                            this.runtime_force = None;
                        }
                        this.push_toast(format!("{name} {}", t("остановлен")), Tone::Success, cx);
                    } else {
                        this.runtime_force = Some((pid, run_started));
                        this.push_toast(
                            format!(
                                "{name}: {} — {}",
                                anvil_core::i18n::force_question(secs),
                                t("Нажмите «Остановить» ещё раз, чтобы остановить принудительно")
                            ),
                            Tone::Danger,
                            cx,
                        );
                    }
                    this.refresh_live(cx);
                });
            }),
        );
    }

    /// Запустить снова тем же профилем, что последний запуск предмета
    /// (как «Запустить снова» из уведомления о падении в egui).
    pub(super) fn repeat_item(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(item) = self.items.get(index).cloned() else { return };
        if item.is_self() {
            return;
        }
        let Some(latest) = self.history.latest(&item.key).cloned() else {
            self.runtime_launch(index, None, false, false, cx);
            return;
        };
        let profile_name = latest.profile.clone();
        // Падение видели — бейдж «упал» погашен (как `seen` в egui).
        if self.history.mark_seen(&item.key) {
            for run in self.runs.iter_mut().filter(|run| run.key == item.key && !run.seen) {
                run.seen = true;
            }
        }
        let changed = anvil_core::navigation::choose_profile(&mut self.config.deck.profile, &item.key, &profile_name);

        // Та же копия с тем же профилем уже работает: окно — показать, службу —
        // выбрать на Пульте (страницу с журналом открывает владелец страницы).
        let same = self
            .runs
            .iter()
            .rev()
            .find(|run| run.key == item.key && run.running() && run.profile == profile_name)
            .cloned();
        if let Some(run) = same {
            if run.service {
                self.open_program(index, cx);
            } else if runs::same_process(run.pid, run.started) && anvil_platform::activate_window(run.pid) {
                // Окно уже впереди.
            } else if runs::same_process(run.pid, run.started) {
                self.push_toast(
                    format!("{}: {}", run.name, t("окна не видно — возможно, программа в трее")),
                    Tone::Neutral,
                    cx,
                );
            } else {
                self.refresh_live(cx);
            }
            if changed && !self.launch_guard.launching(&item.key, Instant::now()) {
                self.save_settings(cx);
            }
            return;
        }

        self.runtime_launch(index, Some(&profile_name), false, false, cx);
        if changed && !self.launch_guard.launching(&item.key, Instant::now()) {
            self.save_settings(cx);
        }
    }

    /// Показать окно работающего экземпляра предмета.
    pub(super) fn switch_item(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(item) = self.items.get(index).cloned() else { return };
        if item.is_self() {
            return;
        }
        let Some(instance) = self.runtime_instance(index, &item) else { return };
        self.switch_instance(index, instance.pid, cx);
    }

    pub(super) fn switch_instance(&mut self, index: usize, pid: u32, cx: &mut Context<Self>) {
        let Some(item) = self.items.get(index).filter(|item| self.can_edit() && !item.is_self()) else { return };
        let Some(instance) = self.instance_by_pid(item, pid) else { return };
        if !Self::runtime_verified(&instance) {
            self.refresh_live(cx);
            return;
        }
        if !anvil_platform::activate_window(instance.pid) {
            self.push_toast(
                format!("{}: {}", item.name, t("окна не видно — возможно, программа в трее")),
                Tone::Neutral,
                cx,
            );
        }
    }

    /// Запуск по профилю: установленный, собранный в фоне или (Godot) экспортный.
    /// `profile_name` — явный профиль (повтор), `None` — выбранный в настройках.
    fn runtime_launch(
        &mut self,
        index: usize,
        profile_name: Option<&str>,
        from_code: bool,
        separate: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.items.get(index).cloned() else { return };
        if item.is_self() || self.launch_guard.launching(&item.key, Instant::now()) {
            return;
        }
        let started = match item.kind {
            Kind::Rust => {
                let Some(bin) = item.bin.clone() else { return };
                let installed = installs::inspect(&bin);
                let presets = self.config.project(&item.project).presets;
                let all = anvil_core::deck::profiles(&item, &presets, installed.is_some());
                let chosen_name =
                    profile_name.map(str::to_owned).or_else(|| self.config.deck.profile.get(&item.key).cloned());
                let profile = anvil_core::deck::chosen(&all, chosen_name.as_deref()).clone();
                if let Some(installation) = installed.as_ref()
                    && !from_code
                    && profile.source == Source::Installed
                {
                    self.runtime_launch_installed(&item, &profile, installation, cx)
                } else {
                    // Занятый exe без отдельной папки сборка честно отклонит в фоне.
                    self.runtime_run_from_code(&item, &profile, separate, cx)
                }
            }
            Kind::Godot => {
                if from_code {
                    // Экспорт игры — задача Кузницы, не Пульта.
                    self.push_toast(t("Экспорт из кода пока недоступен в этой оболочке").to_owned(), Tone::Warning, cx);
                    false
                } else {
                    self.runtime_launch_godot(&item, cx)
                }
            }
            Kind::Unity | Kind::Git => return,
        };
        if started {
            self.runtime_mark_launched(&item, cx);
            self.refresh_live(cx);
        }
    }

    /// Запомнить запуск: гард T15, время в сортировке Пульта и запись настроек.
    fn runtime_mark_launched(&mut self, item: &Item, cx: &mut Context<Self>) {
        self.launch_guard.begin(&item.key, Instant::now());
        self.config.deck.launched.insert(item.key.clone(), anvil_core::i18n::now());
        self.save_settings(cx);
    }

    /// Метка запуска: чей он, какой профиль, откуда; вывод — по настройке «Запуск».
    fn runtime_tag(&self, item: &Item, profile: &str, source: String, from_code: bool) -> runs::Tag {
        let service = item.group == Group::Services;
        runs::Tag {
            key: item.key.clone(),
            name: item.name.clone(),
            profile: profile.to_owned(),
            source,
            log: match self.config.runs.output {
                Output::Services => service || from_code,
                Output::All => true,
                Output::Nothing => false,
            },
            service,
            from_code,
        }
    }

    /// Запустить через системный слой; ошибку — в уведомление. `true` — запустилось.
    fn runtime_start(
        &mut self,
        name: &str,
        exe: PathBuf,
        args: &[String],
        dir: Option<PathBuf>,
        tag: Option<runs::Tag>,
        cx: &mut Context<Self>,
    ) -> bool {
        let dir = dir.or_else(|| exe.parent().map(Path::to_path_buf)).unwrap_or_default();
        let spec = runs::Launch { exe, args: args.to_vec(), dir, env: Vec::new(), tag };
        match runs::start(&spec) {
            Ok(_) => true,
            Err(error) => {
                self.push_toast(format!("{name}: {error}"), Tone::Danger, cx);
                false
            }
        }
    }

    /// Установленная копия с аргументами профиля.
    fn runtime_launch_installed(
        &mut self,
        item: &Item,
        profile: &DeckProfile,
        installed: &installs::Installed,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(bin) = item.bin.clone() else { return false };
        let current = installs::root(&bin).join("current");
        let version = installed.current.clone().unwrap_or_default();
        let source = if version.is_empty() {
            "установлена".to_owned()
        } else {
            format!("установлена {version}")
        };
        let exe = current.join(format!("{bin}{}", std::env::consts::EXE_SUFFIX));
        let dir = profile.cwd.clone().unwrap_or(current);
        let spec = runs::Launch {
            exe,
            args: split_args(&expand_env(&profile.args)),
            dir,
            env: profile.env.clone(),
            tag: Some(self.runtime_tag(item, &profile.name, source, false)),
        };
        match runs::start(&spec) {
            Ok(_) => true,
            Err(error) => {
                self.push_toast(format!("{}: {error}", item.name), Tone::Danger, cx);
                false
            }
        }
    }

    /// Собрать из кода в фоне и запустить с профилем после успешной сборки.
    /// `true` — задача встала (как у egui: запуск ещё не состоялся, выбор сделан).
    fn runtime_run_from_code(
        &mut self,
        item: &Item,
        profile: &DeckProfile,
        separate: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(bin) = item.bin.clone() else { return false };
        let task_key = format!("build:{}", item.key);
        if self.runtime_tasks.contains_key(&task_key) {
            self.push_toast(t("Сборка этого предмета уже идёт").to_owned(), Tone::Neutral, cx);
            return false;
        }
        let settings = self.config.project(&item.project);
        let source = match self.snapshot.built.get(&bin) {
            Some(label) => format!("сборка {label}"),
            None => "сборка".to_owned(),
        };
        let job = BuildLaunch {
            name: item.name.clone(),
            project: item.project.clone(),
            bin: bin.clone(),
            args: split_args(&expand_env(&profile.args)),
            env: profile.env.clone(),
            cwd: profile.cwd.clone(),
            tag: self.runtime_tag(item, &profile.name, source, true),
            release: settings.release,
            jobs: self.config.build_jobs,
            separate,
            target_dir: self
                .snapshot
                .targets
                .get(&item.project)
                .cloned()
                .unwrap_or_else(|| item.project.join("target")),
            copies: self.runtime_copies(item),
        };
        let bg = cx.background_executor().spawn(async move { runtime_build_and_start(job) });
        let done_key = task_key.clone();
        self.runtime_tasks.insert(
            task_key,
            cx.spawn(async move |this, cx| {
                let result = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.runtime_tasks.remove(&done_key);
                    if let Err(error) = result {
                        this.push_toast(error, Tone::Danger, cx);
                    }
                    this.refresh_live(cx);
                });
            }),
        );
        true
    }

    /// Godot без сборки из кода: экспортный exe, а нет его — редактор из настроек.
    fn runtime_launch_godot(&mut self, item: &Item, cx: &mut Context<Self>) -> bool {
        let engine = self.snapshot.engines.get(&item.project);
        let export = engine.and_then(|state| state.export.clone()).filter(|exe| exe.is_file());
        if let Some(exe) = export {
            let at = engine.and_then(|state| state.exported_at).map(anvil_core::i18n::date).unwrap_or_default();
            let source = if at.is_empty() { "экспорт".to_owned() } else { format!("экспорт {at}") };
            let tag = self.runtime_tag(item, "", source, false);
            return self.runtime_start(&item.name, exe, &[], Some(item.project.clone()), Some(tag), cx);
        }
        match &self.config.godot {
            Some(godot) if godot.is_file() => {
                let tag = self.runtime_tag(item, "", "исходники".to_owned(), false);
                let dir = item.project.to_string_lossy().into_owned();
                let args = ["--path".to_owned(), dir];
                self.runtime_start(&item.name, godot.clone(), &args, Some(item.project.clone()), Some(tag), cx)
            }
            _ => {
                self.push_toast(
                    t("Godot не найден: укажите путь к редактору в меню строки").to_owned(),
                    Tone::Warning,
                    cx,
                );
                false
            }
        }
    }

    /// Запущенные копии предмета по снимку: у Godot — кандидаты по стволу имени экспорта.
    fn runtime_copies(&self, item: &Item) -> Vec<ds::Copy> {
        if item.kind == Kind::Godot {
            let Some(export) = self.snapshot.engines.get(&item.project).and_then(|state| state.export.as_deref())
            else {
                return Vec::new();
            };
            let Some(stem) = export.file_stem() else { return Vec::new() };
            let stem = stem.to_string_lossy().to_lowercase();
            return self
                .snapshot
                .godot_copies
                .iter()
                .filter(|copy| {
                    copy.path
                        .as_deref()
                        .and_then(|path| path.file_stem())
                        .is_some_and(|name| name.to_string_lossy().to_lowercase() == stem)
                })
                .cloned()
                .collect();
        }
        item.bin.as_deref().map_or_else(Vec::new, |bin| self.snapshot.copies.get(bin).cloned().unwrap_or_default())
    }

    /// Главный экземпляр предмета: своя сборка из кода, потом трекаемая, потом вид строки.
    fn runtime_instance(&self, index: usize, item: &Item) -> Option<RuntimeInstance> {
        let copies = self.runtime_copies(item);
        let tracked = self.history.tracked_for(&item.key);
        let picked = launch::pick_instance(&copies, &tracked).map(|copy| (copy.pid, copy.started));
        let from_look = self.looks.get(index).and_then(|look| look.running);
        let from_tracked = tracked.iter().rev().find(|run| run.running).map(|run| (run.pid, None));
        let (pid, _) = picked.or(from_look).or(from_tracked)?;
        self.instance_by_pid(item, pid)
    }

    fn instance_by_pid(&self, item: &Item, pid: u32) -> Option<RuntimeInstance> {
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let copies = self.runtime_copies(item);
        let run = self.runs.iter().rev().find(|run| run.key == item.key && run.pid == pid && run.running());
        let service = run.as_ref().map_or_else(|| self.history.service_of(pid), |run| run.service);
        let snapshot_started = copies.iter().find(|copy| copy.pid == pid).and_then(|copy| copy.started);
        Some(RuntimeInstance {
            pid,
            run_started: run.map(|run| run.started).or(snapshot_started),
            service,
            in_snapshot: copies.iter().any(|copy| copy.pid == pid),
            snapshot_started,
        })
    }

    /// Без времени запуска нельзя отличить процесс от нового с тем же PID.
    fn runtime_verified(instance: &RuntimeInstance) -> bool {
        match instance.run_started {
            Some(started) => runs::same_process(instance.pid, started),
            None => false,
        }
    }
}

/// Фоновая сборка cargo и запуск после неё. Блокирующая работа — только здесь,
/// на фоновом исполнителе; в ошибку уходит строка для тоста как есть.
fn runtime_build_and_start(mut job: BuildLaunch) -> Result<u32, String> {
    let name = job.name.clone();
    let failed = |detail: String| format!("{}: {name}: {detail}", t("Сборка не удалась"));

    let meta = anvil_core::meta::meta_locked(&job.project).ok();
    let package =
        meta.as_ref().and_then(|meta| meta.bins.iter().find(|bin| bin.name == job.bin).map(|bin| bin.package.clone()));
    let workspace = meta.as_ref().is_some_and(|meta| meta.packages > 1);
    let mut target = match meta.as_ref().filter(|meta| !meta.target_dir.as_os_str().is_empty()) {
        Some(meta) => meta.target_dir.clone(),
        None => job.target_dir.clone(),
    };
    if job.separate {
        target = target.join("anvil");
    }
    let mut exe_name = job.bin.clone();
    exe_name.push_str(std::env::consts::EXE_SUFFIX);
    let exe = target.join(if job.release { "release" } else { "debug" }).join(exe_name);

    if !job.separate
        && job
            .copies
            .iter()
            .any(|copy| copy.path.as_deref().is_some_and(|path| anvil_core::source::same_dir(path, &exe)))
    {
        return Err(t("Exe сейчас запущен: закройте программу или соберите в отдельную папку").to_owned());
    }

    let mut cargo_args: Vec<String> = vec!["build".to_owned()];
    if workspace && let Some(package) = &package {
        cargo_args.push("-p".to_owned());
        cargo_args.push(package.clone());
    }
    cargo_args.push("--bin".to_owned());
    cargo_args.push(job.bin.clone());
    if job.release {
        cargo_args.push("--release".to_owned());
    }
    if job.jobs > 0 {
        cargo_args.push("-j".to_owned());
        cargo_args.push(job.jobs.to_string());
    }
    if job.separate {
        cargo_args.push("--target-dir".to_owned());
        cargo_args.push(target.to_string_lossy().into_owned());
    }

    let mut cmd = Command::new("cargo");
    cmd.args(&cargo_args).current_dir(&job.project).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let output = cmd.output().map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr.lines().rev().find(|line| !line.trim().is_empty()).map(str::trim).unwrap_or_default();
        let line =
            if line.chars().count() > 200 { line.chars().take(200).collect::<String>() } else { line.to_owned() };
        return Err(failed(line));
    }
    if !exe.is_file() {
        return Err(failed(exe.display().to_string()));
    }

    // Метка сборки — свежий коммит, а не снимок на момент постановки задачи.
    if let Some(head) = runtime_git_short(&job.project) {
        job.tag.source = format!("сборка {head}");
    }
    let spec = runs::Launch {
        exe,
        args: job.args.clone(),
        dir: job.cwd.clone().unwrap_or_else(|| job.project.clone()),
        env: job.env.clone(),
        tag: Some(job.tag.clone()),
    };
    runs::start(&spec).map_err(|error| format!("{name}: {error}"))
}

/// Короткий хеш `HEAD` проекта для метки сборки; нет git — `None`.
fn runtime_git_short(project: &Path) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(["rev-parse", "--short", "HEAD"]).current_dir(project).stdin(Stdio::null());
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Аргументы строкой → список: пробелы делят, кавычки склеивают (`--profile "my test"`).
/// Те же правила, что в egui-оболочке (`launch::split_args`); в ядре их пока нет.
fn split_args(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut has = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has {
                    args.push(std::mem::take(&mut current));
                    has = false;
                }
            }
            c => {
                current.push(c);
                has = true;
            }
        }
    }
    if has {
        args.push(current);
    }
    args
}

/// `%VAR%` в аргументах профиля → значение переменной окружения; неизвестная остаётся как есть.
fn expand_env(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 && after[..end].chars().all(|c| c.is_alphanumeric() || c == '_') => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(value) => out.push_str(&value),
                    Err(_) => out.push_str(&rest[start..start + end + 2]),
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
