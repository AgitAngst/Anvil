//! Правила и мастер выпуска GPUI (задача 7.4 OpenSpec `migrate-anvil-desktop`):
//! страж правил (`anvil_core::guard`), проверки (guard, git, тесты, clippy),
//! версия (подъём или своя), заметки, план и исполнение выпуска шагами ядра
//! (`anvil_core::release::build_steps`/`run_steps`, публикация — общий
//! `publish_with_token` по токену `anvil_core::github::find_token`).
//!
//! Всё блокирующее (cargo metadata, git, поиск слов, план правок, проверки,
//! исполнение) выполняется в фоне; результат привязан к пути проекта
//! (`bound_path`) и при смене проекта сбрасывается, чтобы не показать чужое.
//! В демо-режиме (`demo_mode()`) проект с диска не читается вовсе. Перед
//! исполнением gate стража перепроверяется в фоне, а файлы плана сверяются
//! со снимком на момент плана: изменились — отказ без правок.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

use anvil_core::config::Visibility;
use anvil_core::guard::{Input as GuardInput, Kind as GuardKind, Report, Severity};
use anvil_core::release::{
    Bump, FileEdit, FileSnapshot, GitState, Mode, PlanInput, RunOutcome, Step, Version, build_steps, github_repo,
    mode_of, plan_is_stale, publish_with_token, run_steps, snapshot_plan,
};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Button, Dot, Mono, Note, SectionLabel, TextInput, Title, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, Entity, FocusHandle, Task, Window, div, px};

use super::{ShellView, col};

fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

const STEPS: usize = 5;

fn step_name(i: usize) -> &'static str {
    match i {
        0 => t("Проверки"),
        1 => t("Версия"),
        2 => t("Заметки"),
        3 => t("Выпуск"),
        _ => t("Ход"),
    }
}

/// Гейт перехода с шага проверок: блокировка, предупреждение с переходом,
/// чисто или ещё не проверяли. Неизвестная видимость репозитория — не обход
/// блокировки: проверка слов по ней пропущена, поэтому при включённом запрете
/// это блокировка, иначе предупреждение.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gate {
    Ok,
    Warn,
    Blocked,
    NotChecked,
}

fn gate(report: Option<&Report>, enabled: bool, block: bool) -> Gate {
    if !enabled {
        return Gate::Ok;
    }
    let Some(report) = report else { return Gate::NotChecked };
    let unknown = report.findings.iter().any(|k| matches!(k, GuardKind::VisibilityUnknown));
    if block && (report.violations() > 0 || unknown) {
        Gate::Blocked
    } else if report.attention() > 0 || unknown {
        Gate::Warn
    } else {
        Gate::Ok
    }
}

/// Можно ли нажать «Далее» на шаге: версия — когда план правок есть и тег свободен,
/// заметки — когда не пустые (шаг проверок считает [`step0_ok`]).
fn can_next(step: usize, version_ok: bool, notes_ok: bool) -> bool {
    match step {
        1 => version_ok,
        2 => notes_ok,
        _ => false,
    }
}

/// Чистая часть шага проверок: страж пропускает, рабочая копия чиста и ветка
/// не отстала, тесты и clippy прошли, для загрузки есть токен GitHub.
fn step0_ok(
    gate: Gate,
    git_ok: bool,
    tests: &Option<Result<String, String>>,
    clippy: &Option<Result<String, String>>,
    token_ok: bool,
    mode: Mode,
) -> bool {
    matches!(gate, Gate::Ok | Gate::Warn)
        && git_ok
        && matches!(tests, Some(Ok(_)))
        && matches!(clippy, Some(Ok(_)))
        && (mode != Mode::Upload || token_ok)
}

/// Состояние git для проверок: чисто, не позади, upstream есть или не нужен.
fn git_ok(state: Option<&GitState>, mode: Mode) -> bool {
    match state {
        None => false,
        Some(g) => g.changes == 0 && g.behind == 0 && (g.upstream || mode == Mode::Local),
    }
}

/// Целевая версия: подъём от базы или своя строка; своя обязана разбираться
/// и быть больше базы.
fn target_version_pure(
    bump: Option<Bump>,
    custom: &str,
    cargo: Option<&str>,
    last_tag: Option<&str>,
) -> Result<Version, String> {
    let base = anvil_core::release::base(cargo, last_tag);
    let version = match bump {
        Some(b) => anvil_core::release::bump(&base, b),
        None => {
            Version::parse(custom.trim()).ok_or_else(|| t("версия — три числа: 1.2.3 или 1.2.3-beta.1").to_owned())?
        }
    };
    if version <= base {
        return Err(format!("{} v{base}", t("версия должна быть больше")));
    }
    Ok(version)
}

/// Подтверждение выпуска: только рабочий режим, без блокировки стража и не пустой выбор.
fn publish_allowed(can_edit: bool, gate: Gate, ci: bool, any_bin: bool) -> bool {
    can_edit && gate != Gate::Blocked && (ci || any_bin)
}

/// Предпроверка перед любыми изменениями при исполнении: свежий gate стража
/// и неизменность файлов с момента плана. Отказ — текст для журнала.
fn preflight(fresh_gate: Gate, stale: bool) -> Result<(), String> {
    if fresh_gate == Gate::Blocked {
        return Err(t("Страж правил не пускает выпуск").into());
    }
    if stale {
        return Err(t("Файлы изменились с момента плана: выпуск перепланирован заново").into());
    }
    Ok(())
}

/// Какая проверка cargo: тесты или clippy (шаг строит [`run_one_check`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckKind {
    Tests,
    Clippy,
}

/// Одна проверка cargo одним шагом; исполнитель — вызывающий (тесты — подмена).
fn run_one_check<F: FnMut(&Step) -> Result<String, String>>(
    kind: CheckKind,
    dir: &Path,
    mut exec: F,
) -> Result<String, String> {
    let args: Vec<String> = match kind {
        CheckKind::Tests => vec!["test".into(), "--offline".into()],
        CheckKind::Clippy => vec!["clippy".into(), "--all-targets".into(), "--offline".into()],
    };
    let step = Step::Run { dir: dir.to_path_buf(), program: "cargo".into(), args };
    let out = exec(&step)?;
    Ok(out.lines().rev().find(|l| l.contains("test result")).unwrap_or("ok").trim().to_owned())
}

/// Реальный исполнитель шага для фонового потока: запись файла, команда без
/// окна консоли, упаковка ядром, публикация по токену ядра.
fn shell_run_step(step: &Step, files: &mut Vec<PathBuf>) -> Result<String, String> {
    match step {
        Step::Write { path, text } => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok("ok".into())
        }
        Step::Run { .. } => {
            let out = shell_run_capture(step)?;
            Ok(out.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ok").trim().to_owned())
        }
        Step::Package { exes, version, out } => {
            *files = anvil_core::release::package(exes, version, out)?;
            Ok(files
                .iter()
                .filter_map(|f| f.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(", "))
        }
        Step::Publish { repo, tag, notes, prerelease, .. } => {
            if files.is_empty() {
                return Err("no packaged assets".into());
            }
            let (token, _source) = anvil_core::github::find_token();
            let token = token.ok_or_else(|| t("без токена GitHub выпуск не создать").to_owned())?;
            publish_with_token(&token, repo, tag, notes, *prerelease, files)
        }
    }
}

/// Команда шага с захватом вывода (для проверок нужен полный текст).
fn shell_run_capture(step: &Step) -> Result<String, String> {
    let Step::Run { dir, program, args } = step else { return Err("not a run step".into()) };
    let mut cmd = Command::new(program);
    cmd.current_dir(dir).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let out = cmd.args(args).output().map_err(|e| format!("{program}: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() {
        Ok(text)
    } else {
        Err(text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("error").trim().to_owned())
    }
}

/// Результат фоновой загрузки проекта (cargo metadata, git, страж, токен).
struct LoadOutcome {
    path: PathBuf,
    cargo_version: Option<String>,
    last_tag: Option<String>,
    git: Option<GitState>,
    target_dir: PathBuf,
    bins: Vec<(String, String, bool)>,
    report: Report,
    mode: Mode,
}

/// Фоновая загрузка проекта: только чтение, вызывающий решает демо сам.
fn load_project_bg(path: PathBuf, private: Option<bool>, words: Vec<String>) -> LoadOutcome {
    let meta = anvil_core::meta::meta_locked(&path).ok();
    let target_dir = meta
        .as_ref()
        .map(|m| m.target_dir.clone())
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| path.join("target"));
    let report = anvil_core::guard::check(&GuardInput {
        path: path.clone(),
        version: meta.as_ref().and_then(|m| m.version.clone()),
        private,
        target_dir: Some(target_dir.clone()),
        words,
    });
    let git = anvil_core::release::git_state(&path);
    let github = git.as_ref().and_then(|g| g.remote_url.as_deref()).is_some_and(|u| github_repo(u).is_some());
    LoadOutcome {
        path: path.clone(),
        cargo_version: meta.as_ref().and_then(|m| m.version.clone()),
        last_tag: anvil_core::release::last_tag(&path),
        git,
        mode: mode_of(github, anvil_core::release::has_release_workflow(&path)),
        target_dir,
        bins: meta
            .as_ref()
            .map(|m| m.bins.iter().map(|b| (b.name.clone(), b.package.clone(), true)).collect())
            .unwrap_or_default(),
        report,
    }
}

/// Состояние экрана «Правила и выпуск». Создаётся полем `ShellView::forge_release`
/// один раз; всё привязано к `bound_path` — смена проекта сбрасывает состояние.
pub(super) struct State {
    step: usize,
    bump: Option<Bump>,
    bound_path: Option<PathBuf>,
    loading: bool,
    load_task: Option<Task<()>>,
    loaded_for: Option<PathBuf>,
    cargo_version: Option<String>,
    last_tag: Option<String>,
    git: Option<GitState>,
    target_dir: PathBuf,
    bins: Vec<(String, String, bool)>,
    report: Option<Report>,
    /// Отдельная проверка стража для вкладки «Правила» проекта: свои путь,
    /// отчёт и задача. Не зовёт `forge_release_reset` и не трогает черновик
    /// мастера (план, заметки, custom-текст, проверки сборки).
    guard_path: Option<PathBuf>,
    guard_report: Option<Report>,
    guard_loading: bool,
    guard_task: Option<Task<()>>,
    token_present: Option<bool>,
    mode: Option<Mode>,
    tag_taken: Option<(String, bool)>,
    plan_for: Option<String>,
    plan: Option<Result<Vec<FileEdit>, String>>,
    plan_snapshot: Vec<FileSnapshot>,
    plan_loading: Option<String>,
    plan_task: Option<Task<()>>,
    custom_text: Rc<RefCell<String>>,
    pub(super) custom_field: Option<Entity<TextInput>>,
    notes_for: String,
    notes: String,
    notes_texts: Vec<Rc<RefCell<String>>>,
    pub(super) notes_fields: Vec<Entity<TextInput>>,
    tests: Option<Result<String, String>>,
    clippy: Option<Result<String, String>>,
    checks_for: Option<PathBuf>,
    checks_running: bool,
    check_task: Option<Task<()>>,
    confirm: bool,
    running: bool,
    outcome: Option<RunOutcome>,
    run_task: Option<Task<()>>,
    dyn_focus: HashMap<String, FocusHandle>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            step: 0,
            bump: Some(Bump::Patch),
            bound_path: None,
            loading: false,
            load_task: None,
            loaded_for: None,
            cargo_version: None,
            last_tag: None,
            git: None,
            target_dir: PathBuf::new(),
            bins: Vec::new(),
            report: None,
            guard_path: None,
            guard_report: None,
            guard_loading: false,
            guard_task: None,
            token_present: None,
            mode: None,
            tag_taken: None,
            plan_for: None,
            plan: None,
            plan_snapshot: Vec::new(),
            plan_loading: None,
            plan_task: None,
            custom_text: Rc::new(RefCell::new(String::new())),
            custom_field: None,
            notes_for: String::new(),
            notes: String::new(),
            notes_texts: Vec::new(),
            notes_fields: Vec::new(),
            tests: None,
            clippy: None,
            checks_for: None,
            checks_running: false,
            check_task: None,
            confirm: false,
            running: false,
            outcome: None,
            run_task: None,
            dyn_focus: HashMap::new(),
        }
    }
}

pub(super) fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Violation => t("нарушение"),
        Severity::Warning => t("предупреждение"),
        Severity::Info => t("справка"),
    }
}

pub(super) fn tone_of(severity: Severity) -> Tone {
    match severity {
        Severity::Violation => Tone::Danger,
        Severity::Warning => Tone::Warning,
        Severity::Info => Tone::Neutral,
    }
}

/// Заголовок и пояснение найденного стража (тексты — `ui/guard.rs` egui-версии).
pub(super) fn describe(kind: &GuardKind) -> (String, String) {
    use GuardKind as K;
    match kind {
        K::VersionInvalid(v) => (t("Версия не по схеме").to_owned(), format!("{v} — {}", t("нужно X.Y.Z"))),
        K::VersionTooHigh(v) => (t("После 0.9.x идёт 1.0.0").to_owned(), v.clone()),
        K::DocsStale(n) => (
            t("Документация отстала от кода").to_owned(),
            format!(
                "{} {}",
                anvil_core::i18n::count(*n as usize, ["коммит", "коммита", "коммитов"], ["commit", "commits"]),
                t("кода после последней правки docs/")
            ),
        ),
        K::NoDocs => (
            t("Нет docs/README.md").to_owned(),
            t("Проект настроен (есть openspec/), а оглавления документации нет").to_owned(),
        ),
        K::NoClaude => (
            t("Нет CLAUDE.md").to_owned(),
            t("Проект настроен (есть openspec/), а правил проекта для агентов нет").to_owned(),
        ),
        K::PublicWord(word, place) => {
            let place = match place.strip_prefix("commit ") {
                Some(hash) => format!("{} {hash}", t("коммит")),
                None => place.clone(),
            };
            (t("Слово из списка в публичном репозитории").to_owned(), format!("{word} — {place}"))
        }
        K::PublicMore(n) => (t("Ещё места со словами из списка").to_owned(), n.to_string()),
        K::NoWords => (
            t("Список слов пуст").to_owned(),
            t("Репозиторий публичный, а проверять нечем: добавьте слова в файл слов (Настройки → Кузница)").to_owned(),
        ),
        K::VisibilityUnknown => (
            t("Видимость репозитория не известна").to_owned(),
            t("Нужен вход в GitHub или выбор «Публичный» или «Закрытый» в карточке Git").to_owned(),
        ),
        K::BuildOutsideE(path) => (t("Сборка не на диске E:").to_owned(), path.to_string_lossy().into_owned()),
        K::CiTriggers(file, events) => (
            t("CI закрытого репозитория запускается сам").to_owned(),
            format!("{file}: {events} — {}", t("минуты Actions считаны, запуск должен быть по кнопке")),
        ),
    }
}

impl ShellView {
    /// Ручка фокуса по ключу: создаётся один раз и кэшируется (как на странице программы).
    fn release_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_release.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Режим выпуска из фоновой загрузки (в рендере файлов не читаем).
    fn forge_mode(&self, _path: &Path) -> Mode {
        self.forge_release.mode.unwrap_or(Mode::Local)
    }

    /// Видимость репозитория из настроек проекта (ручной выбор владельца), иначе
    /// неизвестна — и неизвестное не обходит блокировку (см. [`gate`]).
    fn forge_private(&self, path: &Path) -> Option<bool> {
        self.config.project(path).visibility.map(|v| v == Visibility::Private)
    }

    /// Снимок стража для вкладки «Правила» проекта (`forge_project`):
    /// проект отдельной проверки, её последний отчёт и идёт ли проверка.
    /// Загрузка мастера сюда не входит: у отдельной проверки своё состояние.
    pub(super) fn forge_guard_snapshot(&self) -> (Option<PathBuf>, Option<Report>, bool) {
        (
            self.forge_release.guard_path.clone(),
            self.forge_release.guard_report.clone(),
            self.forge_release.guard_loading,
        )
    }

    /// Фоновая проверка правил только чтением (метаданные `--locked` и
    /// `guard::check`), без сброса мастера: `forge_release_reset` не зовётся,
    /// черновик выпуска (план, заметки, поля) не трогается. Повторный вызов
    /// при идущей проверке молчит; без `force` готовый отчёт того же проекта
    /// повторно не считается. В демо не зовётся вовсе.
    pub(super) fn forge_guard_check(&mut self, path: &Path, cx: &mut Context<Self>, force: bool) {
        if self.demo_mode() || self.forge_release.guard_loading {
            return;
        }
        let same = self.forge_release.guard_path.as_deref().is_some_and(|p| anvil_core::source::same_dir(p, path));
        if !force && same && self.forge_release.guard_report.is_some() {
            return;
        }
        if !same {
            self.forge_release.guard_report = None;
        }
        self.forge_release.guard_path = Some(path.to_path_buf());
        self.forge_release.guard_loading = true;
        let private = self.forge_private(path);
        let words = self.forge_words();
        let wanted = path.to_path_buf();
        let dir = path.to_path_buf();
        let task = cx.background_executor().spawn(async move {
            let meta = anvil_core::meta::meta_locked(&dir).ok();
            let target_dir = meta
                .as_ref()
                .map(|m| m.target_dir.clone())
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| dir.join("target"));
            anvil_core::guard::check(&GuardInput {
                path: dir,
                version: meta.and_then(|m| m.version),
                private,
                target_dir: Some(target_dir),
                words,
            })
        });
        self.forge_release.guard_task = Some(cx.spawn(async move |this, cx| {
            let report = task.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_release.guard_task = None;
                // Проверка завершена всегда снимает флаг, даже если проект
                // сменился: иначе экран «Правил» зависнет в «Проверяю…».
                this.forge_release.guard_loading = false;
                if this.forge_release.guard_path.as_deref().is_some_and(|p| anvil_core::source::same_dir(p, &wanted)) {
                    this.forge_release.guard_report = Some(report);
                }
                cx.notify();
            });
        }));
    }

    /// Слова стража из файла рядом с рабочим конфигом (путь — без чтения содержимого здесь).
    fn forge_words(&self) -> Vec<String> {
        match self.working_path() {
            Some(config) => anvil_core::guard::load_words(&anvil_core::guard::words_path(&config)),
            None => Vec::new(),
        }
    }

    /// Сбросить всё привязанное к проекту (отчёт, план, проверки, итог, заметки):
    /// старые результаты не должны показаться для другого проекта.
    fn forge_release_reset(&mut self) {
        let s = &mut self.forge_release;
        s.bound_path = None;
        s.loading = false;
        s.load_task = None;
        s.loaded_for = None;
        s.cargo_version = None;
        s.last_tag = None;
        s.git = None;
        s.target_dir = PathBuf::new();
        s.bins.clear();
        s.report = None;
        s.token_present = None;
        s.mode = None;
        s.tag_taken = None;
        s.plan_for = None;
        s.plan = None;
        s.plan_snapshot.clear();
        s.plan_loading = None;
        s.plan_task = None;
        *s.custom_text.borrow_mut() = String::new();
        s.custom_field = None;
        s.notes_for = String::new();
        s.notes = String::new();
        s.notes_texts.clear();
        s.notes_fields.clear();
        s.tests = None;
        s.clippy = None;
        s.checks_for = None;
        s.checks_running = false;
        s.check_task = None;
        s.confirm = false;
        s.running = false;
        s.outcome = None;
        s.run_task = None;
        s.step = 0;
    }

    /// Фоновая загрузка проекта: сброс прежнего отчёта сразу, результат применяется
    /// только если проект всё ещё выбранный. В демо не зовётся вовсе.
    pub(super) fn forge_release_start_load(&mut self, path: &PathBuf, cx: &mut Context<Self>, force: bool) {
        if self.demo_mode() {
            return;
        }
        if !force && self.forge_release.bound_path.as_ref() == Some(path) {
            return;
        }
        self.forge_release_reset();
        self.forge_release.bound_path = Some(path.clone());
        self.forge_release.loading = true;
        let private = self.forge_private(path);
        let words = self.forge_words();
        let dir = path.clone();
        let task = cx.background_executor().spawn(async move { load_project_bg(dir, private, words) });
        self.forge_release.load_task = Some(cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.forge_release.bound_path.as_ref() == Some(&outcome.path) {
                    this.forge_release.cargo_version = outcome.cargo_version;
                    this.forge_release.last_tag = outcome.last_tag;
                    this.forge_release.git = outcome.git;
                    this.forge_release.target_dir = outcome.target_dir;
                    this.forge_release.bins = outcome.bins;
                    this.forge_release.report = Some(outcome.report);
                    this.forge_release.mode = Some(outcome.mode);
                    this.forge_release.loaded_for = Some(outcome.path);
                    this.forge_release.loading = false;
                }
                cx.notify();
            });
        }));
    }

    /// Фоновая проверка (тесты и clippy) в рабочем режиме; результат привязан к проекту.
    fn forge_release_start_checks(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_release.checks_running || self.forge_release.loading {
            return;
        }
        if self.forge_project_path().as_ref() != Some(path) || self.forge_release.loaded_for.as_ref() != Some(path) {
            return;
        }
        self.forge_release.checks_for = Some(path.clone());
        let upload = self.forge_mode(path) == Mode::Upload;
        self.forge_release.tests = None;
        self.forge_release.clippy = None;
        self.forge_release.checks_running = true;
        let dir = path.clone();
        let bound = self.forge_release.bound_path.clone();
        let task = cx.background_executor().spawn(async move {
            let tests = run_one_check(CheckKind::Tests, &dir, shell_run_capture);
            let clippy = run_one_check(CheckKind::Clippy, &dir, shell_run_capture);
            (tests, clippy, !upload || anvil_core::github::find_token().0.is_some())
        });
        self.forge_release.check_task = Some(cx.spawn(async move |this, cx| {
            let (tests, clippy, token_ok) = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.forge_release.bound_path == bound {
                    this.forge_release.token_present = Some(token_ok);
                    this.forge_release.tests = Some(tests);
                    this.forge_release.clippy = Some(clippy);
                    this.forge_release.checks_running = false;
                }
                cx.notify();
            });
        }));
    }

    /// Фоновый план правок манифестов со снимком файлов на момент плана.
    fn forge_release_start_plan(&mut self, path: &Path, key: &str, cx: &mut Context<Self>) {
        if self.forge_release.plan_loading.as_deref() == Some(key) {
            return;
        }
        self.forge_release.plan_loading = Some(key.to_owned());
        self.forge_release.plan = None;
        self.forge_release.plan_snapshot.clear();
        let dir = path.to_owned();
        let new_version = key.to_owned();
        let old = self.forge_release.cargo_version.clone().unwrap_or_default();
        let last_tag = self.forge_release.last_tag.clone();
        let bound = self.forge_release.bound_path.clone();
        let task = cx.background_executor().spawn(async move {
            let plan = anvil_core::release::plan_edits(&dir, &old, &new_version);
            let snapshot = match &plan {
                Ok(edits) => snapshot_plan(edits, &|p| std::fs::read_to_string(p).ok()),
                Err(_) => Vec::new(),
            };
            let taken = anvil_core::release::tag_exists(&dir, &format!("v{new_version}"));
            let version = Version::parse(&new_version).unwrap_or(Version { major: 0, minor: 1, patch: 0, pre: None });
            let draft = anvil_core::release::draft_notes(&dir, last_tag.as_deref(), &version);
            (dir, new_version, plan, snapshot, taken, draft)
        });
        self.forge_release.plan_task = Some(cx.spawn(async move |this, cx| {
            let (_dir, new_version, plan, snapshot, taken, draft) = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.forge_release.bound_path == bound
                    && this.forge_release.plan_loading.as_deref() == Some(&new_version)
                {
                    this.forge_release.tag_taken = Some((new_version.clone(), taken));
                    this.forge_release.plan_for = Some(new_version.clone());
                    this.forge_release.plan_loading = None;
                    this.forge_release.plan_snapshot = snapshot;
                    this.forge_release.plan = Some(plan);
                    if this.forge_release.notes_for != new_version {
                        this.forge_release.notes = draft;
                        this.forge_release.notes_for = new_version;
                        this.forge_release.notes_texts.clear();
                        this.forge_release.notes_fields.clear();
                    }
                }
                cx.notify();
            });
        }));
    }

    /// Целевая версия шага «Версия» (подъём или своя из поля).
    fn forge_release_target(&self) -> Result<Version, String> {
        target_version_pure(
            self.forge_release.bump,
            &self.forge_release.custom_text.borrow(),
            self.forge_release.cargo_version.as_deref(),
            self.forge_release.last_tag.as_deref(),
        )
    }

    /// Собрать сценарий ядром и исполнить в фоне подтверждённый выпуск.
    /// В фоне перед любыми изменениями: свежий gate стража и снимок файлов плана.
    fn forge_release_execute(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_release.running || self.forge_release.loading {
            return;
        }
        self.forge_notes_sync();
        let Ok(version) = self.forge_release_target() else { return };
        if self.forge_project_path().as_ref() != Some(path)
            || self.forge_release.checks_for.as_ref() != Some(path)
            || !self.forge_release.confirm
        {
            return;
        }
        let Some(Ok(edits)) = self.forge_release.plan.clone() else { return };
        let snapshot = self.forge_release.plan_snapshot.clone();
        let selected: Vec<(String, String)> = self
            .forge_release
            .bins
            .iter()
            .filter(|(_, _, on)| *on)
            .map(|(name, package, _)| (name.clone(), package.clone()))
            .collect();
        let git = self.forge_release.git.clone();
        let mode = self.forge_mode(path);
        let expected = version.to_string();
        let state = &self.forge_release;
        if state.plan_for.as_ref() != Some(&expected)
            || state.tag_taken.as_ref() != Some(&(expected.clone(), false))
            || !step0_ok(
                gate(state.report.as_ref(), self.config.guard.enabled, self.config.guard.block_release),
                git_ok(git.as_ref(), mode),
                &state.tests,
                &state.clippy,
                state.token_present.unwrap_or(false),
                mode,
            )
            || (mode != Mode::Ci && selected.is_empty())
            || state.notes.trim().is_empty()
        {
            return;
        }
        let input = PlanInput {
            dir: path.clone(),
            branch: git.as_ref().and_then(|g| g.branch.clone()).unwrap_or_else(|| "HEAD".into()),
            upstream: git.as_ref().is_some_and(|g| g.upstream),
            mode: self.forge_mode(path),
            version,
            edits,
            notes: self.forge_release.notes.clone(),
            bins: selected,
            target_dir: self.forge_release.target_dir.clone(),
            repo: git.as_ref().and_then(|g| g.remote_url.as_deref()).and_then(github_repo),
        };
        let steps = build_steps(input);
        // Данные для свежей перепроверки стража в фоне.
        let fresh_input = GuardInput {
            path: path.clone(),
            version: self.forge_release.cargo_version.clone(),
            private: self.forge_private(path),
            target_dir: Some(self.forge_release.target_dir.clone()),
            words: self.forge_words(),
        };
        let (guard_on, block_on) = (self.config.guard.enabled, self.config.guard.block_release);
        self.forge_release.running = true;
        self.forge_release.outcome = None;
        self.forge_release.confirm = false;
        self.forge_release.step = 4;
        let task = cx.background_executor().spawn(async move {
            let fresh = anvil_core::guard::check(&fresh_input);
            let stale = anvil_core::release::git_state(&fresh_input.path) != git
                || anvil_core::release::tag_exists(&fresh_input.path, &format!("v{expected}"))
                || plan_is_stale(&snapshot, &|p| std::fs::read_to_string(p).ok());
            let mut files = Vec::new();
            match preflight(gate(Some(&fresh), guard_on, block_on), stale) {
                Ok(()) => run_steps(&steps, |step| shell_run_step(step, &mut files)),
                Err(error) => RunOutcome { log: Vec::new(), failed: Some(error) },
            }
        });
        self.forge_release.run_task = Some(cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_release.outcome = Some(outcome);
                this.forge_release.running = false;
                cx.notify();
            });
        }));
    }

    /// Синхронизировать заметки из полей строк (поля — источник правок).
    fn forge_notes_sync(&mut self) {
        if !self.forge_release.notes_texts.is_empty() {
            let joined =
                self.forge_release.notes_texts.iter().map(|text| text.borrow().clone()).collect::<Vec<_>>().join("\n");
            self.forge_release.notes = format!("{joined}\n");
        }
    }

    /// Поля построчного ввода заметок создать/пересоздать при смене числа строк.
    fn forge_notes_ensure(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.forge_notes_sync();
        let lines: Vec<String> = if self.forge_release.notes.is_empty() {
            vec![String::new()]
        } else {
            self.forge_release.notes.split('\n').map(str::to_owned).collect()
        };
        if self.forge_release.notes_fields.len() == lines.len() && self.forge_release.notes_texts.len() == lines.len() {
            return;
        }
        self.forge_release.notes_texts = lines.iter().map(|l| Rc::new(RefCell::new(l.clone()))).collect();
        let mut fields = Vec::new();
        for (i, line) in lines.into_iter().enumerate() {
            let focus = self.release_focus(cx, &format!("note-{i}"));
            let shared = Rc::clone(&self.forge_release.notes_texts[i]);
            let owner = cx.entity().downgrade();
            let field = cx.new(|_cx| {
                TextInput::new(palette, t("Строка заметок"), focus)
                    .element_id(ElementId::from(format!("shell-forge-note-{i}")))
                    .value(line)
                    .on_change(move |value, _window, cx| {
                        *shared.borrow_mut() = value.to_owned();
                        let _ = owner.update(cx, |_, cx| cx.notify());
                    })
            });
            fields.push(field);
        }
        self.forge_release.notes_fields = fields;
    }

    /// Поле своей версии создать один раз.
    fn forge_custom_ensure(&mut self, palette: Palette, cx: &mut Context<Self>) {
        if self.forge_release.custom_field.is_some() {
            return;
        }
        let focus = self.release_focus(cx, "custom");
        let shared = Rc::clone(&self.forge_release.custom_text);
        let owner = cx.entity().downgrade();
        let field = cx.new(|_cx| {
            TextInput::new(palette, t("Своя версия"), focus)
                .element_id(ElementId::from("shell-forge-custom"))
                .placeholder("1.2.3")
                .mono(true)
                .on_change(move |value, _window, cx| {
                    *shared.borrow_mut() = value.to_owned();
                    let _ = owner.update(cx, |_, cx| cx.notify());
                })
        });
        self.forge_release.custom_field = Some(field);
    }

    /// Подвал шагов: «Назад» и «Далее» (доступность считает вызывающий шаг).
    fn forge_footer(&mut self, palette: Palette, cx: &mut Context<Self>, next_ok: bool) -> Div {
        let step = self.forge_release.step;
        let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        if step > 0 {
            let focus = self.release_focus(cx, "back");
            row = row.child(Button::ghost(palette, "shell-forge-release-back", t("Назад")).focus(focus).on_click(
                cx,
                move |this, _window, cx| {
                    this.forge_release.step = this.forge_release.step.saturating_sub(1);
                    this.forge_release.confirm = false;
                    cx.notify();
                },
            ));
        }
        if step >= 3 {
            return row;
        }
        let focus = self.release_focus(cx, "next");
        row = row.child(
            Button::primary(palette, "shell-forge-release-next", t("Далее")).disabled(!next_ok).focus(focus).on_click(
                cx,
                move |this, _window, cx| {
                    if this.forge_release.step < 3 {
                        this.forge_release.step += 1;
                    }
                    cx.notify();
                },
            ),
        );
        row
    }

    pub(super) fn forge_release(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let _ = window;
        let mut page = Self::page_base(palette).child(Title::decorative(palette, t("Правила и выпуск")));
        // Демо ничего с диска не читает: ни загрузки, ни проверок, ни токена.
        if self.demo_mode() {
            return page
                .child(Note::decorative(palette, t("В демо-режиме проект не читается: откройте рабочий профиль.")));
        }
        let editable = self.can_edit();
        if self.forge_release.running {
            return page
                .child(Note::decorative(
                    palette,
                    self.forge_release.bound_path.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
                ))
                .child(anvil_gpui::Spinner::new(palette, "release-running", t("Выпуск")));
        }
        let Some(path) = self.forge_project_path() else {
            if self.forge_release.bound_path.is_some() {
                self.forge_release_reset();
            }
            return page.child(Note::decorative(palette, t("Проект не выбран: откройте проект в Кузнице.")));
        };
        if self.forge_release.bound_path.as_ref() != Some(&path) {
            self.forge_release_start_load(&path, cx, false);
        }
        self.forge_notes_sync();
        if !editable {
            page = page.child(Note::decorative(
                palette,
                t("данные только для чтения: выпуск отключён, доступна только проверка правил"),
            ));
        }
        if self.forge_release.loading {
            page = page.child(Note::decorative(palette, t("Загружаю проект…")));
        }
        let current = self.forge_release.step;
        let mut header = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        for i in 0..STEPS {
            let tone = match i.cmp(&current) {
                std::cmp::Ordering::Less => Tone::Success,
                std::cmp::Ordering::Equal => Tone::Accent,
                std::cmp::Ordering::Greater => Tone::Neutral,
            };
            header = header.child(Badge::decorative(palette, tone, (i + 1).to_string()));
            header = header.child(Note::decorative(palette, step_name(i)));
        }
        page = page.child(header);

        let gate = gate(self.forge_release.report.as_ref(), self.config.guard.enabled, self.config.guard.block_release);
        page = page.child(match current {
            0 => self.forge_guard_step(palette, &path, editable, gate, cx),
            1 => self.forge_version_step(palette, &path, editable, cx),
            2 => self.forge_notes_step(palette, &path, editable, cx),
            3 => self.forge_publish_step(palette, &path, editable, gate, cx),
            _ => self.forge_done_step(palette),
        });
        page
    }

    fn forge_guard_step(
        &mut self,
        palette: Palette,
        path: &Path,
        editable: bool,
        gate: Gate,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let mode = self.forge_mode(path);
        // --- Страж правил ---
        let report = self.forge_release.report.clone();
        let when = match &report {
            Some(r) => format!("{} {}", t("Проверено"), anvil_core::i18n::ago(r.checked)),
            None => t("Ещё не проверяли").to_owned(),
        };
        let mut head = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        head = head.child(Note::decorative(palette, when));
        let check_path = path.to_owned();
        let focus = self.release_focus(cx, "check");
        head = head.child(
            Button::secondary(palette, "shell-forge-release-check", t("Проверить"))
                .disabled(self.forge_release.loading)
                .focus(focus)
                .on_click(cx, move |this, _window, cx| {
                    this.forge_release_start_load(&check_path, cx, true);
                    cx.notify();
                }),
        );
        body = body.child(head);
        if !self.config.guard.enabled {
            body = body.child(Note::decorative(palette, t("Проверки правил выключены в настройках.")));
        } else if let Some(report) = &report {
            if report.findings.is_empty() {
                body = body.child(Note::decorative(palette, t("Все проверки правил прошли.")));
            }
            for finding in &report.findings {
                let (title, detail) = describe(finding);
                let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                row = row.child(Dot::decorative(palette, tone_of(finding.severity())));
                row = row.child(Note::decorative(palette, title));
                row = row.child(Badge::decorative(
                    palette,
                    tone_of(finding.severity()),
                    severity_label(finding.severity()),
                ));
                body = body.child(row);
                body = body.child(Note::decorative(palette, detail));
            }
            match gate {
                Gate::Blocked => {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("Страж правил не пускает выпуск")));
                    body = body.child(Note::decorative(
                        palette,
                        t("Исправьте их на вкладке «Правила» или отключите блокировку в настройках."),
                    ));
                }
                Gate::Warn => {
                    body = body.child(Badge::decorative(palette, Tone::Warning, t("Есть замечания правил")));
                    body = body.child(Note::decorative(palette, t("Дальше можно: замечания не блокируют выпуск.")));
                }
                _ => {}
            }
        }
        // --- Состояние git ---
        body = body.child(SectionLabel::new(palette, "shell-forge-release-git", t("Рабочая версия")));
        match &self.forge_release.git {
            None => {
                body = body.child(Badge::decorative(palette, Tone::Danger, t("папка не под git")));
            }
            Some(g) => {
                let (tone, text) = if g.changes > 0 {
                    (
                        Tone::Danger,
                        format!(
                            "{} — {}",
                            anvil_core::i18n::count(
                                g.changes,
                                ["изменение", "изменения", "изменений"],
                                ["change", "changes"]
                            ),
                            t("закоммитьте или уберите")
                        ),
                    )
                } else if g.behind > 0 {
                    (Tone::Danger, format!("{} {} — {}", t("позади на"), g.behind, t("нужен git pull")))
                } else if !g.upstream && mode != Mode::Local {
                    (Tone::Danger, t("ветка не связана с origin").to_owned())
                } else {
                    (Tone::Success, t("чисто").to_owned())
                };
                let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                row = row.child(Dot::decorative(palette, tone));
                row = row.child(Note::decorative(palette, text));
                body = body.child(row);
            }
        }
        // --- Тесты и clippy ---
        body = body.child(SectionLabel::new(palette, "shell-forge-release-cargo", t("Проверки сборки")));
        for (label, result) in [(t("Тесты"), &self.forge_release.tests), ("Clippy", &self.forge_release.clippy)] {
            let (tone, text) = if self.forge_release.checks_running && result.is_none() {
                (Tone::Accent, t("идёт…").to_owned())
            } else {
                match result {
                    Some(Ok(summary)) => (Tone::Success, summary.clone()),
                    Some(Err(e)) => (Tone::Danger, e.clone()),
                    None => (Tone::Neutral, t("не запускали").to_owned()),
                }
            };
            let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
            row = row.child(Dot::decorative(palette, tone));
            row = row.child(Note::decorative(palette, label));
            row = row.child(Note::decorative(palette, text));
            body = body.child(row);
        }
        let run_path = path.to_owned();
        let focus = self.release_focus(cx, "run-checks");
        body = body.child(
            Button::secondary(
                palette,
                "shell-forge-release-run-checks",
                if self.forge_release.checks_for.is_some() {
                    t("Запустить заново")
                } else {
                    t("Запустить проверки")
                },
            )
            .disabled(!editable || self.forge_release.checks_running || self.forge_release.loading)
            .focus(focus)
            .on_click(cx, move |this, _window, cx| {
                this.forge_release_start_checks(&run_path, cx);
                cx.notify();
            }),
        );
        if mode == Mode::Upload && self.forge_release.token_present == Some(false) {
            body = body.child(Badge::decorative(palette, Tone::Danger, t("без токена GitHub выпуск не создать")));
        }
        let ok = step0_ok(
            gate,
            git_ok(self.forge_release.git.as_ref(), mode),
            &self.forge_release.tests,
            &self.forge_release.clippy,
            self.forge_release.token_present.unwrap_or(false),
            mode,
        );
        body = body.child(self.forge_footer(palette, cx, ok));
        body
    }

    fn forge_version_step(&mut self, palette: Palette, path: &Path, editable: bool, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let base = anvil_core::release::base(
            self.forge_release.cargo_version.as_deref(),
            self.forge_release.last_tag.as_deref(),
        );
        body = body.child(Note::decorative(
            palette,
            format!(
                "Cargo.toml: {} · {}: v{base}",
                self.forge_release.cargo_version.as_deref().unwrap_or("—"),
                t("последний тег")
            ),
        ));
        let focuses: Vec<FocusHandle> = ["bump-patch", "bump-minor", "bump-major", "bump-custom"]
            .iter()
            .map(|k| self.release_focus(cx, k))
            .collect();
        body = body.child(
            Segmented::new(
                palette,
                "shell-forge-release-bump",
                t("Следующая версия"),
                vec![
                    SegmentedOption::new(
                        Some(Bump::Patch),
                        format!("Patch · {}", anvil_core::release::bump(&base, Bump::Patch)),
                    ),
                    SegmentedOption::new(
                        Some(Bump::Minor),
                        format!("Minor · {}", anvil_core::release::bump(&base, Bump::Minor)),
                    ),
                    SegmentedOption::new(
                        Some(Bump::Major),
                        format!("Major · {}", anvil_core::release::bump(&base, Bump::Major)),
                    ),
                    SegmentedOption::new(None, t("Своя")),
                ],
                self.forge_release.bump,
            )
            .focus_handles(focuses)
            .on_change(cx, |this, value, _window, cx| {
                this.forge_release.bump = value;
                cx.notify();
            }),
        );
        if self.forge_release.bump.is_none() {
            self.forge_custom_ensure(palette, cx);
            if let Some(field) = self.forge_release.custom_field.clone() {
                body = body.child(div().w_full().child(field));
            }
        }
        let mut version_ok = false;
        match self.forge_release_target() {
            Err(error) => {
                body = body.child(Badge::decorative(palette, Tone::Warning, t("Такую версию не выпустить")));
                body = body.child(Note::decorative(palette, error));
            }
            Ok(version) => {
                let key = version.to_string();
                body = body.child(Title::decorative(palette, format!("v{key}")));
                let taken = self.forge_release.tag_taken.as_ref().is_some_and(|(k, taken)| k == &key && *taken);
                if taken {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("Тег уже есть")));
                }
                if editable {
                    if self.forge_release.plan_for.as_ref() != Some(&key)
                        && self.forge_release.plan_loading.as_deref() != Some(key.as_str())
                    {
                        self.forge_release_start_plan(path, &key, cx);
                    }
                    if self.forge_release.plan_loading.as_deref() == Some(key.as_str()) {
                        body = body.child(Note::decorative(palette, t("Считаю план правок…")));
                    }
                    match &self.forge_release.plan {
                        Some(Ok(edits)) if !edits.is_empty() => {
                            body =
                                body.child(SectionLabel::new(palette, "shell-forge-version-plan", t("Что поменяется")));
                            for edit in edits {
                                let file = edit.path.strip_prefix(path).unwrap_or(&edit.path);
                                body = body.child(Note::decorative(
                                    palette,
                                    format!("{} — {}", file.display(), edit.what.join(", ")),
                                ));
                            }
                            body = body.child(Mono::decorative(palette, "Cargo.lock"));
                            version_ok = !taken;
                        }
                        Some(Ok(_)) => {
                            body = body.child(Badge::decorative(
                                palette,
                                Tone::Danger,
                                t("Версия не найдена в Cargo.toml"),
                            ));
                        }
                        Some(Err(e)) => {
                            body = body.child(Badge::decorative(palette, Tone::Danger, t("Cargo.toml не прочитан")));
                            body = body.child(Note::decorative(palette, e.clone()));
                        }
                        None => {}
                    }
                } else {
                    body = body.child(Note::decorative(palette, t("План правок покажет рабочий режим.")));
                }
            }
        }
        body = body.child(self.forge_footer(palette, cx, can_next(1, version_ok, false)));
        body
    }

    fn forge_notes_step(&mut self, palette: Palette, path: &Path, editable: bool, cx: &mut Context<Self>) -> Div {
        let _ = path;
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        // Черновик посчитан в фоне вместе с планом версии; здесь только показываем.
        body = body.child(Note::decorative(
            palette,
            t("Черновик — из коммитов после прошлого тега. Это тело GitHub Release и «Что нового» в программах."),
        ));
        self.forge_notes_ensure(palette, cx);
        for field in self.forge_release.notes_fields.clone() {
            body = body.child(div().w_full().child(field));
        }
        let focus = self.release_focus(cx, "note-add");
        body = body.child(
            Button::ghost(palette, "shell-forge-release-note-add", t("Добавить строку"))
                .disabled(!editable)
                .focus(focus)
                .on_click(cx, move |this, _window, cx| {
                    if this.can_edit() {
                        this.forge_release.notes_texts.push(Rc::new(RefCell::new(String::new())));
                        this.forge_release.notes_fields.clear();
                        cx.notify();
                    }
                }),
        );
        self.forge_notes_sync();
        let ok = can_next(2, false, !self.forge_release.notes.trim().is_empty());
        body = body.child(self.forge_footer(palette, cx, ok));
        body
    }

    fn forge_publish_step(
        &mut self,
        palette: Palette,
        path: &Path,
        editable: bool,
        gate: Gate,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let Ok(version) = self.forge_release_target() else {
            body = body.child(Note::decorative(palette, t("Такую версию не выпустить")));
            return body.child(self.forge_footer(palette, cx, false));
        };
        let mode = self.forge_mode(path);
        let ci = mode == Mode::Ci;
        if gate == Gate::Blocked {
            body = body.child(Badge::decorative(palette, Tone::Danger, t("Страж правил не пускает выпуск")));
        }
        if !ci {
            body = body.child(SectionLabel::new(palette, "shell-forge-publish-bins", t("Что упаковать")));
            let bins = self.forge_release.bins.clone();
            for (i, (name, _, on)) in bins.iter().enumerate() {
                let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                row = row.child(Mono::decorative(palette, name.clone()));
                row = row.child(Badge::decorative(
                    palette,
                    if *on { Tone::Success } else { Tone::Neutral },
                    if *on { t("включён") } else { t("выключен") },
                ));
                let focus = self.release_focus(cx, &format!("bin-{name}"));
                let id = ElementId::named_usize("shell-forge-release-bin", i);
                row = row.child(
                    Button::secondary_at(palette, id, t("Переключить")).disabled(!editable).focus(focus).on_click(
                        cx,
                        move |this, _window, cx| {
                            if this.can_edit() {
                                if let Some((_, _, on)) = this.forge_release.bins.get_mut(i) {
                                    *on = !*on;
                                }
                                cx.notify();
                            }
                        },
                    ),
                );
                body = body.child(row);
            }
        }
        body = body.child(SectionLabel::new(palette, "shell-forge-publish-plan", t("По порядку")));
        let selected: Vec<String> =
            self.forge_release.bins.iter().filter(|(_, _, on)| *on).map(|(b, _, _)| b.clone()).collect();
        for line in self.forge_plan_lines(&version, &selected, ci) {
            body = body.child(Mono::decorative(palette, line));
        }
        body = body.child(Note::decorative(
            palette,
            t("Сборка — до коммита и тега: если она не пройдёт, наружу ничего не уйдёт."),
        ));
        let any_bin = !selected.is_empty();
        if self.forge_release.confirm {
            body = body.child(Badge::decorative(palette, Tone::Warning, t("Push не отменить.")));
            body = body.child(Note::decorative(palette, t("Тег и выпуск увидят все.")));
            let focus = self.release_focus(cx, "confirm");
            let exec_path = path.to_owned();
            body = body.child(
                Button::primary(palette, "shell-forge-release-confirm", t("Подтвердить выпуск"))
                    .disabled(!publish_allowed(editable, gate, ci, any_bin))
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.forge_release_execute(&exec_path, cx);
                    }),
            );
        } else {
            let focus = self.release_focus(cx, "publish");
            body = body.child(
                Button::primary_at(
                    palette,
                    ElementId::from("shell-forge-release-publish"),
                    format!("{} v{version}…", t("Выпустить")),
                )
                .disabled(!publish_allowed(editable, gate, ci, any_bin))
                .focus(focus)
                .on_click(cx, move |this, _window, cx| {
                    if this.can_edit() {
                        this.forge_release.confirm = true;
                        cx.notify();
                    }
                }),
            );
        }
        body = body.child(self.forge_footer(palette, cx, false));
        body.text_color(col(palette.text))
    }

    /// Строки плана из сценария ядра (тот же порядок, что исполнится).
    fn forge_plan_lines(&self, version: &Version, bins: &[String], ci: bool) -> Vec<String> {
        let tag = format!("v{version}");
        let mut lines =
            vec![format!("{} → {version}", t("Cargo.toml: версия")), "cargo update --workspace --offline".to_owned()];
        if !ci {
            lines.push(format!("cargo build --release --bin {}", bins.join(" --bin ")));
            lines.push(format!(
                "{} + SHA256SUMS",
                bins.iter().map(|b| format!("{b}-{version}-windows-x64.zip")).collect::<Vec<_>>().join(", ")
            ));
        }
        lines.push(format!("git commit -m \"Release {tag}\""));
        lines.push(format!("git tag -a {tag}"));
        lines.push("git push --atomic origin HEAD ".to_owned() + &tag);
        lines
    }

    fn forge_done_step(&mut self, palette: Palette) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        if self.forge_release.running {
            body = body.child(Badge::decorative(palette, Tone::Accent, t("Выпуск идёт…")));
        } else if let Some(outcome) = &self.forge_release.outcome {
            if outcome.done() {
                body = body.child(Badge::decorative(palette, Tone::Success, t("Выпуск выполнен")));
            } else {
                body = body.child(Badge::decorative(palette, Tone::Danger, t("Выпуск не удался")));
                body = body.child(Mono::decorative(palette, outcome.failed.clone().unwrap_or_default()));
            }
            for line in &outcome.log {
                body = body.child(Mono::decorative(palette, line.clone()));
            }
        } else {
            body = body.child(Note::decorative(palette, t("Выпуск ещё не подтверждён.")));
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(findings: Vec<GuardKind>) -> Report {
        Report { checked: 0, findings }
    }

    #[test]
    fn guard_only_state_starts_empty_and_separate_from_wizard_report() {
        let state = State::default();
        assert!(state.guard_path.is_none() && state.guard_report.is_none() && !state.guard_loading);
        assert!(state.guard_task.is_none() && state.report.is_none() && state.bound_path.is_none());
    }

    #[test]
    fn gate_blocks_only_when_blocking_on() {
        let bad = report(vec![GuardKind::VersionTooHigh("0.10.0".into())]);
        assert_eq!(gate(Some(&bad), true, true), Gate::Blocked);
        assert_eq!(gate(Some(&bad), true, false), Gate::Warn);
    }

    #[test]
    fn gate_unknown_visibility_is_no_bypass() {
        let unknown = report(vec![GuardKind::VisibilityUnknown]);
        assert_eq!(gate(Some(&unknown), true, true), Gate::Blocked);
        assert_eq!(gate(Some(&unknown), true, false), Gate::Warn);
        let warn = report(vec![GuardKind::DocsStale(20)]);
        assert_eq!(gate(Some(&warn), true, true), Gate::Warn);
        assert_eq!(gate(Some(&report(vec![])), true, true), Gate::Ok);
        assert_eq!(gate(None, true, false), Gate::NotChecked);
        assert_eq!(gate(None, false, true), Gate::Ok);
    }

    #[test]
    fn preflight_rechecks_gate_and_plan() {
        assert!(preflight(Gate::Ok, false).is_ok());
        assert!(preflight(Gate::Warn, false).is_ok());
        assert!(preflight(Gate::Blocked, false).is_err());
        assert!(preflight(Gate::Ok, true).is_err());
    }

    #[test]
    fn step0_needs_all_checks() {
        let ok = Some(Ok("ok".into()));
        assert!(step0_ok(Gate::Warn, true, &ok, &ok, false, Mode::Local));
        assert!(!step0_ok(Gate::Blocked, true, &ok, &ok, false, Mode::Local));
        assert!(!step0_ok(Gate::Ok, false, &ok, &ok, false, Mode::Local));
        assert!(!step0_ok(Gate::Ok, true, &None, &ok, false, Mode::Local));
        assert!(!step0_ok(Gate::Ok, true, &ok, &Some(Err("x".into())), false, Mode::Local));
        assert!(!step0_ok(Gate::Ok, true, &ok, &ok, false, Mode::Upload));
        assert!(step0_ok(Gate::Ok, true, &ok, &ok, true, Mode::Upload));
    }

    #[test]
    fn custom_version_rules() {
        assert_eq!(
            target_version_pure(Some(Bump::Minor), "", Some("0.3.1"), Some("v0.3.0")).unwrap().to_string(),
            "0.4.0"
        );
        assert_eq!(target_version_pure(None, "1.2.3-beta.1", Some("0.3.1"), None).unwrap().to_string(), "1.2.3-beta.1");
        assert!(target_version_pure(None, "abc", Some("0.3.1"), None).is_err());
        assert!(target_version_pure(None, "0.3.1", Some("0.3.1"), None).is_err());
        assert!(target_version_pure(None, "0.2.0", Some("0.3.1"), None).is_err());
    }

    #[test]
    fn checks_run_on_substitute() {
        let dir = Path::new("proj");
        let mut seen: Vec<String> = Vec::new();
        let result = run_one_check(CheckKind::Tests, dir, |step| {
            seen.push(step.describe());
            Ok("running\ntest result: ok. 3 passed\n".into())
        });
        assert_eq!(result.unwrap(), "test result: ok. 3 passed");
        assert!(seen[0].contains("cargo test --offline"), "{seen:?}");
        let failed = run_one_check(CheckKind::Clippy, dir, |step| {
            assert!(step.describe().contains("clippy --all-targets --offline"));
            Err("clippy failed".into())
        });
        assert_eq!(failed.unwrap_err(), "clippy failed");
    }

    #[test]
    fn publish_needs_working_mode_and_no_block() {
        assert!(!publish_allowed(false, Gate::Ok, true, false));
        assert!(!publish_allowed(true, Gate::Blocked, true, false));
        assert!(publish_allowed(true, Gate::Warn, true, false));
        assert!(!publish_allowed(true, Gate::Ok, false, false));
        assert!(publish_allowed(true, Gate::Ok, false, true));
    }

    #[test]
    fn step_transitions() {
        assert!(can_next(1, true, false));
        assert!(!can_next(1, false, false));
        assert!(can_next(2, false, true));
        assert!(!can_next(2, false, false));
        assert!(!can_next(3, true, true));
    }
}
