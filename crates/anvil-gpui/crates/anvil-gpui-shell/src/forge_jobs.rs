//! Кузница: сборки, проверки и задания выбранного проекта (задача 7.3
//! OpenSpec `migrate-anvil-desktop`): панель запуска задач `cargo` (сборка
//! debug/release, тесты, Clippy, проверка форматирования), список задач с
//! ходом и отменой, журнал выбранной задачи с вкладкой «Вывод» и
//! «Ошибки и предупреждения», кодом выхода и итогом тестов.
//!
//! Очередь, журнал, ход, диагностика, отмена дерева процессов и код выхода —
//! в ядре (`anvil_core::jobs`); здесь только экран GPUI и подключение
//! фонового исполнителя к окну (пробуждение по каналу, приём событий —
//! в `forge_jobs_drain`). Все рабочие операции — только при `can_edit()`:
//! без рабочего режима кнопки отключены, а `forge_start` отказывает сразу.
//! Метаданные проекта для команды читаются в фоне (`meta_locked`, без сети
//! и без записи `Cargo.lock`), как в `runtime.rs`.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use anvil_core::jobs::{self, Job, JobId, Level, LineKind, Task};
use anvil_core::session::Session;
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{Segmented, SegmentedOption, TabOption, Tabs};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Button, Divider, Dot, IconButton, Mono, Note, Progress, Tone};
use gpui::prelude::*;
use gpui::{ClipboardItem, Context, Div, ElementId, FocusHandle, Task as GpuiTask, Window, div, px};

use super::{Route, ShellView, col, project_label};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Состояние экрана сборок и заданий: очередь задач ядра, выбранные вкладки
/// (живут здесь, поэтому выбор вкладки переживает перерисовки и уход с экрана),
/// лениво созданный фоновый исполнитель и ручки фокуса по ключам.
#[derive(Default)]
pub(super) struct State {
    queue: jobs::Queue,
    /// Главная вкладка: 0 — «Задачи», 1 — «Журнал».
    tab: usize,
    /// Вкладка журнала: 0 — «Вывод», 1 — «Ошибки и предупреждения».
    log_tab: usize,
    runner: Option<Runner>,
    /// Чтение метаданных проекта в фоне перед постановкой задачи.
    meta_task: Option<GpuiTask<()>>,
    focus: HashMap<String, FocusHandle>,
}

struct Runner {
    cmd: std::sync::mpsc::Sender<jobs::Cmd>,
    events: std::sync::mpsc::Receiver<jobs::Event>,
    /// Слушатель пробуждений исполнителя: будит вид, вид сам разбирает события.
    _listener: GpuiTask<()>,
}

/// Сколько строк журнала рисуем: хвост, как журнал запуска на странице программы.
const LOG_SHOWN: usize = 500;

/// Тон точки и бейджа состояния задачи — как `state` в egui (`ui/jobs.rs`):
/// задача в очереди нейтральна, идущая — акцентная.
fn state_tone(job: &Job) -> Tone {
    if job.queued() {
        return Tone::Neutral;
    }
    match &job.finished {
        None => Tone::Accent,
        Some((outcome, _)) if outcome.cancelled => Tone::Neutral,
        Some((outcome, _)) if outcome.ok => Tone::Success,
        Some(_) => Tone::Danger,
    }
}

fn elapsed_text(job: &Job) -> String {
    anvil_core::i18n::span(job.elapsed().as_secs() as i64)
}

fn units_text(job: &Job) -> String {
    match job.spec.expected_units {
        // Скачивание: ход в килобайтах — показать мегабайты, как строка состояния egui.
        Some(total) if job.spec.bytes => {
            let mb = |kb: u32| format!("{:.1}", kb as f32 / 1024.0);
            format!("{}/{} {}", mb(job.units.min(total)), mb(total), t("МБ"))
        }
        Some(total) => format!("{}/{}", job.units.min(total), total),
        None if job.units > 0 => job.units.to_string(),
        None => String::new(),
    }
}

/// Чем место диагностики не годится для перехода в редактор.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiagOpenError {
    /// Пустой путь, нулевая строка/столбец или символы, опасные для командной строки редактора.
    Invalid,
    /// Путь уходит за корень проекта (`..`, чужой абсолютный путь) — вне проекта.
    Outside,
}

/// Лексическая нормализация пути без файловой системы: `.` убирается,
/// `..` снимает предыдущий компонент; выход за корень — `None`.
fn normalized_path(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// Компоненты равны с учётом регистра там, где так устроены пути (Windows).
fn same_component(a: Component<'_>, b: Component<'_>) -> bool {
    if cfg!(windows) {
        a.as_os_str().to_string_lossy().eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    } else {
        a.as_os_str() == b.as_os_str()
    }
}

/// Лежит ли `candidate` внутри `base` (по компонентам, без обращений к диску).
fn path_within(candidate: &Path, base: &Path) -> bool {
    let mut rest = candidate.components();
    for part in base.components() {
        match rest.next() {
            Some(next) if same_component(next, part) => {}
            _ => return false,
        }
    }
    true
}

/// Куда поведёт переход из диагностики: путь файла строго внутри проекта,
/// строка и столбец от 1, без символов командной оболочки (`" % & | < > ^`
/// и управляющих) — платформенный запуск передаёт путь одним аргументом
/// через `cmd /C code -g`, и эти символы там обязаны быть запрещены заранее.
fn editor_target(project: &Path, file: &Path, line: u32, col: u32) -> Result<(PathBuf, u32, u32), DiagOpenError> {
    if line == 0 || col == 0 || file.as_os_str().is_empty() {
        return Err(DiagOpenError::Invalid);
    }
    let joined = if file.is_absolute() { file.to_path_buf() } else { project.join(file) };
    let name = joined.to_string_lossy();
    if name.chars().any(|c| c.is_control() || matches!(c, '"' | '%' | '&' | '|' | '<' | '>' | '^')) {
        return Err(DiagOpenError::Invalid);
    }
    let Some(target) = normalized_path(&joined) else { return Err(DiagOpenError::Outside) };
    let Some(base) = normalized_path(project) else { return Err(DiagOpenError::Outside) };
    if path_within(&target, &base) && path_within(&base, &target) {
        return Err(DiagOpenError::Invalid);
    }
    if !path_within(&target, &base) {
        return Err(DiagOpenError::Outside);
    }
    Ok((target, line, col))
}

impl ShellView {
    /// Ручка фокуса экрана по ключу: создаётся один раз и кэшируется.
    fn jobs_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_jobs.focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Поднять фоновый исполнитель ядра один раз: пробуждение приходит по
    /// каналу (как события запусков в `activity.rs`), приём — `forge_jobs_drain`.
    fn forge_ensure_runner(&mut self, cx: &mut Context<Self>) {
        if self.forge_jobs.runner.is_some() {
            return;
        }
        let (wake_tx, wake_rx) = async_channel::bounded::<()>(1);
        let wake: anvil_core::wake::Wake = Arc::new(move || {
            let _ = wake_tx.try_send(());
        });
        let (cmd, events) = jobs::spawn(Session::new(wake));
        let listener = cx.spawn(async move |this, cx| {
            while wake_rx.recv().await.is_ok() {
                if this
                    .update(cx, |view, cx| {
                        view.forge_jobs_drain(cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.forge_jobs.runner = Some(Runner { cmd, events, _listener: listener });
    }

    /// Разобрать накопленные события исполнителя в очередь экрана. Переход задачи
    /// в завершённое состояние — одна точка уведомления о долгой задаче (`desktop_notify.rs`):
    /// событие применено один раз, повторный разбор завершённую задачу не уведомит.
    fn forge_jobs_drain(&mut self, cx: &mut Context<Self>) {
        let mut finished: Vec<Job> = Vec::new();
        {
            let Some(runner) = &self.forge_jobs.runner else { return };
            while let Ok(event) = runner.events.try_recv() {
                let id = match &event {
                    jobs::Event::Started(id)
                    | jobs::Event::Lines(id, _)
                    | jobs::Event::Units(id, _)
                    | jobs::Event::Diag(id, _)
                    | jobs::Event::Finished(id, _) => *id,
                };
                let was_finished = self.forge_jobs.queue.job(id).is_some_and(|job| job.finished.is_some());
                self.forge_jobs.queue.apply(event);
                if !was_finished
                    && let Some(job) = self.forge_jobs.queue.job(id).cloned().filter(|job| job.finished.is_some())
                {
                    finished.push(job);
                }
            }
        }
        for job in &finished {
            self.desktop_notify_job(job, cx);
        }
    }

    /// Щелчок по уведомлению о задаче: проект задачи, вкладка заданий и журнал именно её.
    pub(super) fn desktop_notify_open_job(&mut self, id: JobId, cx: &mut Context<Self>) {
        self.forge_jobs_drain(cx);
        let Some(project) = self.forge_jobs.queue.job(id).map(|job| job.project.clone()) else {
            return;
        };
        self.forge_project.tabs.insert(project.to_string_lossy().to_lowercase(), super::forge_project::Tab::Jobs);
        self.forge_selection = Some(project);
        self.forge_jobs.queue.select(id);
        self.forge_jobs.tab = 1;
        self.forge_jobs.log_tab = 0;
        self.goto(Route::ForgeProject, cx);
    }

    /// Отменить задачу: исполнитель сам снимет её с очереди или убьёт дерево
    /// процессов, итог придёт обычным `Finished`. Завершённую не трогаем,
    /// отказ канала показываем тостом, а не теряем молча.
    fn forge_cancel(&mut self, id: JobId, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        if self.forge_jobs.queue.job(id).is_none_or(|job| job.finished.is_some()) {
            return;
        }
        let sent = self.forge_jobs.runner.as_ref().is_some_and(|runner| runner.cmd.send(jobs::Cmd::Cancel(id)).is_ok());
        if !sent {
            self.push_toast(t("Не удалось отменить задачу").to_owned(), Tone::Danger, cx);
        }
    }

    /// Перейти из диагностики в редактор (`code -g файл:строка:столбец`), как
    /// клик по месту в egui. Путь обязан лежать внутри проекта задачи и быть
    /// безопасным для командной строки (`editor_target`); отсутствующий файл
    /// и отказ запуска — тостом с ошибкой, а не молча.
    fn forge_open_diag(&mut self, project: &Path, file: &Path, line: u32, col: u32, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let reason = match editor_target(project, file, line, col) {
            Ok((target, line, col)) if target.is_file() => {
                if !project
                    .canonicalize()
                    .is_ok_and(|root| target.canonicalize().is_ok_and(|path| path.starts_with(root)))
                {
                    self.push_toast(t("Место диагностики вне проекта").to_owned(), Tone::Danger, cx);
                    return;
                }
                match anvil_platform::open_code_at(&target, line, col, project) {
                    Ok(()) => return,
                    Err(error) => error,
                }
            }
            Ok(_) => t("Файл диагностики не найден").to_owned(),
            Err(DiagOpenError::Invalid) => t("Недопустимое место диагностики").to_owned(),
            Err(DiagOpenError::Outside) => t("Место диагностики вне проекта").to_owned(),
        };
        self.push_toast(format!("{}: {reason}", t("Открыть в VS Code")), Tone::Danger, cx);
    }

    /// Поставить проверку/сборку выбранного проекта в очередь. Метаданные для
    /// команды (workspace, пакеты) читаются в фоне; сама задача — в ядро.
    fn forge_start(&mut self, task: Task, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        self.forge_ensure_runner(cx);
        if self.forge_jobs.meta_task.is_some() {
            self.push_toast(t("Подождите: команда ещё готовится").to_owned(), Tone::Warning, cx);
            return;
        }
        let Some(project) = self.forge_project_path() else {
            self.push_toast(t("Проект не выбран").to_owned(), Tone::Warning, cx);
            return;
        };
        let release = self.config.project(&project).release;
        let build_jobs = self.config.build_jobs;
        let bg_project = project.clone();
        let bg = cx.background_executor().spawn(async move { anvil_core::meta::meta_locked(&bg_project).ok() });
        self.forge_jobs.meta_task = Some(cx.spawn(async move |this, cx| {
            let meta = bg.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_jobs.meta_task = None;
                if !this.can_edit() {
                    this.push_toast(
                        t("данные только для чтения: запуск и сохранение отключены").to_owned(),
                        Tone::Warning,
                        cx,
                    );
                    return;
                }
                let spec = jobs::spec(&project, meta.as_ref(), &task, release, build_jobs);
                let id = this.forge_jobs.queue.enqueue(spec);
                let mut send_failed = true;
                if let (Some(runner), Some(job)) = (&this.forge_jobs.runner, this.forge_jobs.queue.job(id)) {
                    let run_spec = job.spec.clone();
                    send_failed = runner.cmd.send(jobs::Cmd::Run(id, Box::new(run_spec))).is_err();
                }
                if send_failed {
                    this.forge_jobs.queue.apply(jobs::Event::Finished(id, jobs::Outcome::default()));
                    this.push_toast(t("Не удалось поставить задачу в очередь").to_owned(), Tone::Danger, cx);
                }
                this.forge_jobs.tab = 0;
                cx.notify();
            });
        }));
    }

    /// Экран Кузницы «Сборки и проверки»: панель команд, вкладки «Задачи» и
    /// «Журнал» выбранного проекта (`forge_project_path` даёт оболочка).
    pub(super) fn forge_jobs(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.forge_jobs_drain(cx);
        let editable = self.can_edit();
        let project = self.forge_project_path();
        let has_project = project.is_some();
        let release = project.as_deref().is_some_and(|p| self.config.project(p).release);

        let mut page = Self::page_base(palette)
            .text_color(col(palette.text))
            .child(anvil_gpui::Title::decorative(palette, t("Сборки и проверки")));
        if let Some(path) = &project {
            page = page.child(Mono::decorative(palette, path.display().to_string()).color(palette.weak));
        } else {
            page = page.child(Note::decorative(palette, t("Проект не выбран")));
        }
        if !editable {
            page = page.child(Note::decorative(palette, t("данные только для чтения: запуск и сохранение отключены")));
        }

        // Панель команд: профиль сборки и задачи — как тулбар карточки egui.
        let can_run = editable && has_project;
        let mut toolbar = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        let seg_focus = self.jobs_focus(cx, "release-debug");
        let seg_focus2 = self.jobs_focus(cx, "release");
        toolbar = toolbar.child(
            Segmented::new(
                palette,
                "shell-forge-release",
                t("Профиль сборки"),
                vec![
                    SegmentedOption::new(false, "Debug").disabled(!can_run),
                    SegmentedOption::new(true, "Release").disabled(!can_run),
                ],
                release,
            )
            .focus_handles(vec![seg_focus, seg_focus2])
            .on_change(cx, move |this, value, _window, cx| {
                if !this.can_edit() {
                    return;
                }
                let Some(path) = this.forge_project_path() else { return };
                this.config.project_mut(&path).release = value;
                this.save_settings(cx);
                cx.notify();
            }),
        );
        // (команда, подпись, стабильный id, главная ли кнопка)
        let commands: [(Task, &'static str, &'static str, bool); 4] = [
            (Task::Build, "Собрать", "shell-forge-build", true),
            (Task::Test, "Тесты", "shell-forge-test", false),
            (Task::Clippy, "Clippy", "shell-forge-clippy", false),
            (Task::Fmt, "Проверить форматирование", "shell-forge-fmt", false),
        ];
        for (task, label, id, primary) in commands {
            let focus = self.jobs_focus(cx, id);
            let caption = if label == "Clippy" { "Clippy" } else { t(label) };
            let mut button = if primary {
                Button::primary(palette, id, caption).label(caption)
            } else {
                Button::secondary(palette, id, caption).label(caption)
            };
            button = button.disabled(!can_run).focus(focus);
            let task_for_click = task.clone();
            button = button.on_click(cx, move |this, _window, cx| {
                this.forge_start(task_for_click.clone(), cx);
                cx.notify();
            });
            toolbar = toolbar.child(button);
        }
        page = page.child(toolbar);

        // Идущая или последняя задача — как строка состояния egui.
        if let Some(shown) = self.forge_jobs.queue.shown().cloned() {
            let mut status = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
            status = status
                .child(Dot::decorative(palette, state_tone(&shown)))
                .child(div().child(project_label(&shown.project)))
                .child(Mono::decorative(palette, shown.spec.title.clone()).color(palette.weak))
                .child(Badge::decorative(palette, state_tone(&shown), shown.state_text()))
                .child(Mono::decorative(palette, elapsed_text(&shown)).color(palette.weak));
            if shown.running() || shown.queued() {
                let fraction = shown.progress();
                status = status.child(Progress::at(
                    palette,
                    ElementId::named_usize("shell-forge-job-progress-shown", shown.id as usize),
                    shown.spec.title.clone(),
                    fraction,
                ));
                let units = units_text(&shown);
                if !units.is_empty() {
                    status = status.child(Mono::decorative(palette, units).color(palette.weak));
                }
            }
            // Идущую задачу из строки состояния отменяют, завершённую — открывают журнал,
            // как клик по итогу в egui (`ui/jobs.rs::status`).
            let shown_id = shown.id;
            if shown.finished.is_none() {
                let cancel_focus = self.jobs_focus(cx, &format!("status-cancel-{shown_id}"));
                status = status.child(
                    IconButton::at(
                        palette,
                        ElementId::named_usize("shell-forge-status-cancel", shown_id as usize),
                        Icon::Stop,
                        t("Отменить задачу"),
                    )
                    .tooltip(t("Отменить задачу"))
                    .disabled(!editable)
                    .focus(cancel_focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.forge_cancel(shown_id, cx);
                        cx.notify();
                    }),
                );
            } else {
                let open_focus = self.jobs_focus(cx, &format!("status-open-{shown_id}"));
                status = status.child(
                    Button::ghost_at(
                        palette,
                        ElementId::named_usize("shell-forge-status-open", shown_id as usize),
                        t("Журнал"),
                    )
                    .label(t("Журнал"))
                    .focus(open_focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.forge_jobs.queue.select(shown_id);
                        this.forge_jobs.tab = 1;
                        this.forge_jobs.log_tab = 0;
                        cx.notify();
                    }),
                );
            }
            let queued = self.forge_jobs.queue.queued_count();
            if queued > 0 {
                status = status.child(Badge::decorative(palette, Tone::Neutral, format!("{} {queued}", t("ещё"))));
            }
            page = page.child(status);
        }

        // Вкладки экрана: выбор живёт в `forge_jobs.tab` и переживает уход.
        let tab_focus0 = self.jobs_focus(cx, "tab-jobs");
        let tab_focus1 = self.jobs_focus(cx, "tab-log");
        if self.forge_jobs.tab > 1 {
            self.forge_jobs.tab = 0;
        }
        page = page.child(
            Tabs::new(
                palette,
                "shell-forge-tabs",
                t("Задачи и журнал"),
                vec![TabOption::new(t("Задачи")), TabOption::new(t("Журнал"))],
                self.forge_jobs.tab,
            )
            .focus_handles(vec![tab_focus0, tab_focus1])
            .on_select(cx, |this, index, _window, cx| {
                this.forge_jobs.tab = index;
                cx.notify();
            }),
        );

        let body = if self.forge_jobs.tab == 1 {
            self.forge_log_view(palette, editable, cx)
        } else {
            self.forge_jobs_list(palette, editable, cx)
        };
        page.child(body)
    }

    /// Список задач свежими первыми: ход полосой, журнал — кнопкой, отмена — иконкой.
    fn forge_jobs_list(&mut self, palette: Palette, editable: bool, cx: &mut Context<Self>) -> Div {
        let mut list = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let jobs: Vec<Job> = self.forge_jobs.queue.jobs().iter().rev().cloned().collect();
        if jobs.is_empty() {
            return list.child(Note::decorative(palette, t("Здесь появятся сборки, тесты и запуски.")));
        }
        let selected = self.forge_jobs.queue.selected();
        for (n, job) in jobs.iter().enumerate() {
            if n > 0 {
                list = list.child(Divider::new(palette));
            }
            let is_selected = selected == Some(job.id);
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .rounded(px(sizes::RADIUS_CONTROL))
                .px(px(8.0))
                .py(px(6.0));
            if is_selected {
                row = row.bg(col(palette.soft(palette.accent)));
            }
            row = row.child(Dot::decorative(palette, state_tone(job))).child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().child(project_label(&job.project)))
                    .child(Mono::decorative(palette, job.spec.title.clone()).color(palette.weak).truncate(true)),
            );
            if job.finished.is_none() {
                let units = units_text(job);
                row = row.child(Progress::at(
                    palette,
                    ElementId::named_usize("shell-forge-job-progress", job.id as usize),
                    job.spec.title.clone(),
                    job.progress(),
                ));
                if !units.is_empty() {
                    row = row.child(Mono::decorative(palette, units).color(palette.weak));
                }
            }
            row = row
                .child(Badge::decorative(palette, state_tone(job), job.state_text()))
                .child(Mono::decorative(palette, elapsed_text(job)).color(palette.weak));
            if let Some((outcome, _)) = &job.finished
                && let Some(code) = outcome.code
            {
                row = row.child(Mono::decorative(palette, format!("{} {code}", t("код"))).color(palette.weak));
            }
            let open_focus = self.jobs_focus(cx, &format!("job-open-{}", job.id));
            let job_id = job.id;
            row = row.child(
                Button::ghost_at(palette, ElementId::named_usize("shell-forge-job-open", n), t("Журнал"))
                    .label(t("Журнал"))
                    .focus(open_focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.forge_jobs.queue.select(job_id);
                        this.forge_jobs.tab = 1;
                        cx.notify();
                    }),
            );
            if job.finished.is_none() {
                let cancel_focus = self.jobs_focus(cx, &format!("job-cancel-{}", job.id));
                row = row.child(
                    IconButton::at(
                        palette,
                        ElementId::named_usize("shell-forge-job-cancel", n),
                        Icon::Stop,
                        t("Отменить задачу"),
                    )
                    .tooltip(t("Отменить задачу"))
                    .disabled(!editable)
                    .focus(cancel_focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.forge_cancel(job_id, cx);
                        cx.notify();
                    }),
                );
            }
            list = list.child(row);
        }
        list
    }

    /// Журнал выбранной задачи: шапка с итогом и кодом выхода, вкладки «Вывод»
    /// и «Ошибки и предупреждения», копирование лога, отмена идущей задачи.
    fn forge_log_view(&mut self, palette: Palette, editable: bool, cx: &mut Context<Self>) -> Div {
        let mut view = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let Some(job) = self.forge_jobs.queue.selected_job().cloned() else {
            let text = if self.forge_jobs.queue.jobs().is_empty() {
                t("Здесь появятся сборки, тесты и запуски.").to_owned()
            } else {
                t("Сначала выберите задачу").to_owned()
            };
            return view.child(Note::decorative(palette, text));
        };
        let job_id = job.id;
        let mut header = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        header = header
            .child(Mono::decorative(palette, job.spec.title.clone()).color(palette.text))
            .child(Badge::decorative(palette, state_tone(&job), job.state_text()))
            .child(Mono::decorative(palette, elapsed_text(&job)).color(palette.weak));
        if let Some((outcome, took)) = &job.finished {
            if let Some(code) = outcome.code {
                header =
                    header.child(Mono::decorative(palette, format!("{}: {code}", t("Код выхода"))).color(palette.weak));
            }
            header = header.child(Note::decorative(palette, jobs::summary(outcome, *took)));
        }
        if job.finished.is_none() {
            let focus = self.jobs_focus(cx, &format!("log-cancel-{job_id}"));
            header = header.child(
                Button::danger(palette, "shell-forge-log-cancel", t("Отменить"))
                    .label(t("Отменить"))
                    .disabled(!editable)
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.forge_cancel(job_id, cx);
                        cx.notify();
                    }),
            );
        }
        let log_text = job.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
        let copy_focus = self.jobs_focus(cx, &format!("log-copy-{job_id}"));
        header = header.child(
            Button::ghost(palette, "shell-forge-log-copy", t("Копировать лог"))
                .label(t("Копировать лог"))
                .focus(copy_focus)
                .on_click(cx, move |this, _window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(log_text.clone()));
                    this.push_toast(t("Лог скопирован").to_owned(), Tone::Neutral, cx);
                }),
        );
        view = view.child(header);

        // Вкладки журнала: выбор переживает перерисовки в `forge_jobs.log_tab`.
        if self.forge_jobs.log_tab > 1 {
            self.forge_jobs.log_tab = 0;
        }
        let problems = job.errors() + job.warnings();
        let problems_label = if problems > 0 {
            format!("{} · {problems}", t("Ошибки и предупреждения"))
        } else {
            t("Ошибки и предупреждения").to_owned()
        };
        let lt0 = self.jobs_focus(cx, &format!("log-tab-out-{job_id}"));
        let lt1 = self.jobs_focus(cx, &format!("log-tab-problems-{job_id}"));
        view = view.child(
            Tabs::new(
                palette,
                "shell-forge-log-tabs",
                t("Журнал задачи"),
                vec![TabOption::new(t("Вывод")), TabOption::new(problems_label)],
                self.forge_jobs.log_tab,
            )
            .focus_handles(vec![lt0, lt1])
            .on_select(cx, |this, index, _window, cx| {
                this.forge_jobs.log_tab = index;
                cx.notify();
            }),
        );

        if self.forge_jobs.log_tab == 1 {
            if job.diags.is_empty() {
                view = view.child(Note::decorative(palette, t("Компилятор ни о чём не предупредил.")));
            } else {
                let mut diags: Vec<&jobs::Diag> = job.diags.iter().collect();
                diags.sort_by_key(|d| d.level != Level::Error);
                let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
                let diag_project = job.project.clone();
                for (n, diag) in diags.iter().enumerate() {
                    let (label, tone) = match diag.level {
                        Level::Error => (t("ошибка"), Tone::Danger),
                        Level::Warning => (t("предупреждение"), Tone::Warning),
                    };
                    let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                    row = row.child(Badge::decorative(palette, tone, label));
                    if let Some((file, line, column)) = &diag.place {
                        // Место в коде — переход в редактор, как клик в egui; путь
                        // проверяется в `forge_open_diag` (`editor_target`).
                        let place = format!("{}:{line}:{column}", file.display());
                        let diag_file = file.clone();
                        let diag_line = *line;
                        let diag_col = *column;
                        let open_project = diag_project.clone();
                        let open_focus = self.jobs_focus(cx, &format!("diag-open-{job_id}-{n}"));
                        row = row.child(
                            Button::ghost_at(
                                palette,
                                ElementId::named_usize("shell-forge-diag-open", n),
                                place.clone(),
                            )
                            .label(place)
                            .disabled(!editable)
                            .focus(open_focus)
                            .on_click(cx, move |this, _window, cx| {
                                this.forge_open_diag(&open_project, &diag_file, diag_line, diag_col, cx);
                            }),
                        );
                    }
                    row = row.child(div().flex_1().min_w(px(0.0)).child(div().child(diag.message.clone())));
                    body = body.child(row);
                }
                view = view.child(body);
            }
            return view;
        }

        if job.lines.is_empty() {
            return view.child(Note::decorative(palette, t("Вывода пока нет.")));
        }
        let tail_start = job.lines.len().saturating_sub(LOG_SHOWN);
        let mut log_box = div()
            .id(ElementId::from("shell-forge-log"))
            .w_full()
            .max_h(px(320.0))
            .overflow_y_scroll()
            .rounded(px(sizes::RADIUS_CONTROL))
            .bg(col(palette.field))
            .px(px(12.0))
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(2.0));
        for line in &job.lines[tail_start..] {
            let color = match line.kind {
                LineKind::Text => palette.text,
                LineKind::Error => palette.danger,
                LineKind::Warning => palette.warning,
                LineKind::Note => palette.accent_text,
            };
            let text = if line.text.is_empty() { " ".to_owned() } else { line.text.clone() };
            log_box = log_box.child(Mono::decorative(palette, text).color(color));
        }
        view = view.child(log_box);
        if tail_start > 0 {
            view = view.child(Note::decorative(palette, t("Показаны последние 500 строк журнала.")));
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job_after(events: &[jobs::Event]) -> Job {
        let mut queue = jobs::Queue::new();
        let id = queue.enqueue(jobs::spec(Path::new("p"), None, &Task::Build, false, 0));
        for event in events {
            queue.apply(match event {
                jobs::Event::Started(_) => jobs::Event::Started(id),
                jobs::Event::Finished(_, outcome) => jobs::Event::Finished(id, outcome.clone()),
                _ => continue,
            });
        }
        queue.jobs()[0].clone()
    }

    #[test]
    fn queued_tone_is_neutral_like_egui() {
        assert_eq!(state_tone(&job_after(&[])), Tone::Neutral, "в очереди — нейтральная, как в egui");
        assert_eq!(state_tone(&job_after(&[jobs::Event::Started(0)])), Tone::Accent, "идущая — акцентная");
    }

    #[test]
    fn finished_tones_match_outcome() {
        let ok = job_after(&[
            jobs::Event::Started(0),
            jobs::Event::Finished(0, jobs::Outcome { ok: true, code: Some(0), ..jobs::Outcome::default() }),
        ]);
        assert_eq!(state_tone(&ok), Tone::Success);
        let cancelled = job_after(&[
            jobs::Event::Started(0),
            jobs::Event::Finished(0, jobs::Outcome { cancelled: true, ..jobs::Outcome::default() }),
        ]);
        assert_eq!(state_tone(&cancelled), Tone::Neutral);
        let failed = job_after(&[
            jobs::Event::Started(0),
            jobs::Event::Finished(0, jobs::Outcome { code: Some(2), ..jobs::Outcome::default() }),
        ]);
        assert_eq!(state_tone(&failed), Tone::Danger);
    }

    #[test]
    fn units_count_and_bytes_share_the_status_row() {
        anvil_core::i18n::set_english(false);
        let mut job = job_after(&[]);
        job.spec.expected_units = Some(4);
        job.units = 3;
        assert_eq!(units_text(&job), "3/4", "единицы сборки — дробь, как в egui");
        job.spec.bytes = true;
        job.spec.expected_units = Some(2048);
        job.units = 1024;
        assert_eq!(units_text(&job), "1.0/2.0 МБ", "байты — в мегабайтах, как в egui");
    }

    #[test]
    fn editor_target_accepts_relative_path_inside_project() {
        let project = Path::new("demo-project");
        assert_eq!(
            editor_target(project, Path::new("src/main.rs"), 12, 3),
            Ok((PathBuf::from("demo-project").join("src/main.rs"), 12, 3))
        );
        // `..` внутри проекта нормализуется и остаётся внутри.
        assert_eq!(
            editor_target(project, Path::new("src/../src/lib.rs"), 1, 1),
            Ok((PathBuf::from("demo-project").join("src/lib.rs"), 1, 1))
        );
    }

    #[test]
    fn editor_target_rejects_paths_escaping_the_project() {
        let project = Path::new("demo-project");
        assert_eq!(editor_target(project, Path::new("../outside.rs"), 1, 1), Err(DiagOpenError::Outside));
        assert_eq!(editor_target(project, Path::new("src/../../outside.rs"), 1, 1), Err(DiagOpenError::Outside));
        // Сам корень проекта — не место в коде.
        assert_eq!(editor_target(project, Path::new("."), 1, 1), Err(DiagOpenError::Invalid));
    }

    #[test]
    fn editor_target_rejects_unsafe_names_and_zero_coordinates() {
        let project = Path::new("demo-project");
        for file in ["src/100%.rs", "src/a&b.rs", "src/a|b.rs", "src/a\"b.rs", ""] {
            assert_eq!(
                editor_target(project, Path::new(file), 1, 1),
                Err(DiagOpenError::Invalid),
                "путь {file:?} обязан отклоняться"
            );
        }
        assert_eq!(
            editor_target(project, Path::new("src/main.rs"), 0, 1),
            Err(DiagOpenError::Invalid),
            "строка 0 не открывает редактор"
        );
        assert_eq!(
            editor_target(project, Path::new("src/main.rs"), 1, 0),
            Err(DiagOpenError::Invalid),
            "столбец 0 не открывает редактор"
        );
    }

    #[cfg(windows)]
    #[test]
    fn editor_target_handles_absolute_windows_paths() {
        let project = Path::new(r"E:\Demo\Lantern");
        let inside = editor_target(project, Path::new(r"e:\demo\lantern\src\main.rs"), 7, 2)
            .expect("абсолютный путь внутри проекта (регистр не важен) принимается");
        assert_eq!(inside.0.file_name().map(|n| n.to_string_lossy().into_owned()), Some("main.rs".to_owned()));
        assert_eq!((inside.1, inside.2), (7, 2));
        assert_eq!(
            editor_target(project, Path::new(r"E:\other\src\main.rs"), 7, 2),
            Err(DiagOpenError::Outside),
            "чужой абсолютный путь отклоняется"
        );
    }
}
