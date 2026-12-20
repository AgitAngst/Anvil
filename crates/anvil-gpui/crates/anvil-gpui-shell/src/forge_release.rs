//! Правила и мастер выпуска GPUI (задача 7.4 OpenSpec `migrate-anvil-desktop`):
//! страж правил (`anvil_core::guard`), проверки (guard, git, тесты, clippy),
//! версия (подъём или своя), заметки, план и исполнение выпуска шагами ядра
//! (`anvil_core::release::build_steps`/`run_steps`). Исполнение запускается
//! после подтверждения и только в рабочем режиме (`can_edit()`); до этого
//! момента ничего не меняется. Публикация GitHub Release здесь не выполняется:
//! токен оболочка GPUI пока не подключает (режим Upload честно недоступен на
//! шаге проверок), а шаг `Publish` ядра в этом случае не строится.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

use anvil_core::guard::{Kind as GuardKind, Report, Severity};
use anvil_core::release::{
    Bump, FileEdit, GitState, Mode, PlanInput, RunOutcome, Step, Version, build_steps, github_repo, mode_of, run_steps,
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

/// Можно ли нажать «Далее» на шаге: проверки — [`step0_ok`], версия — когда план
/// правок есть и тег свободен, заметки — когда не пустые.
fn can_next(step: usize, version_ok: bool, notes_ok: bool) -> bool {
    match step {
        1 => version_ok,
        2 => notes_ok,
        _ => false,
    }
}

/// Чистая часть шага проверок: страж пропускает, рабочая копия чиста и ветка
/// не отстала, тесты и clippy прошли, для загрузки есть токен (у GPUI его нет).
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
/// окна консоли, упаковка ядром. Публикацию не выполняет (токена нет).
fn shell_run_step(step: &Step) -> Result<String, String> {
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
            let files = anvil_core::release::package(exes, version, out)?;
            Ok(files
                .iter()
                .filter_map(|f| f.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(", "))
        }
        Step::Publish { .. } => Err(t("Публикация GitHub Release в GPUI пока недоступна: токен не подключён").into()),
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

/// Состояние экрана «Правила и выпуск». Создаётся полем `ShellView::forge_release`
/// один раз; загрузка метаданных проекта кэшируется по пути (`loaded_for`).
pub(super) struct State {
    step: usize,
    bump: Option<Bump>,
    report: Option<Report>,
    loaded_for: Option<PathBuf>,
    cargo_version: Option<String>,
    last_tag: Option<String>,
    git: Option<GitState>,
    target_dir: PathBuf,
    bins: Vec<(String, String, bool)>,
    tag_taken: Option<(String, bool)>,
    plan_for: Option<String>,
    plan: Option<Result<Vec<FileEdit>, String>>,
    custom_text: Rc<RefCell<String>>,
    custom_field: Option<Entity<TextInput>>,
    notes_for: String,
    notes: String,
    notes_texts: Vec<Rc<RefCell<String>>>,
    notes_fields: Vec<Entity<TextInput>>,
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
            report: None,
            loaded_for: None,
            cargo_version: None,
            last_tag: None,
            git: None,
            target_dir: PathBuf::new(),
            bins: Vec::new(),
            tag_taken: None,
            plan_for: None,
            plan: None,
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

fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Violation => t("нарушение"),
        Severity::Warning => t("предупреждение"),
        Severity::Info => t("справка"),
    }
}

fn tone_of(severity: Severity) -> Tone {
    match severity {
        Severity::Violation => Tone::Danger,
        Severity::Warning => Tone::Warning,
        Severity::Info => Tone::Neutral,
    }
}

/// Заголовок и пояснение найденного стража (тексты — `ui/guard.rs` egui-версии).
fn describe(kind: &GuardKind) -> (String, String) {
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
    fn forge_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_release.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Режим выпуска выбранного проекта по его git и workflow.
    fn forge_mode(&self, path: &Path) -> Mode {
        let github = self
            .forge_release
            .git
            .as_ref()
            .and_then(|g| g.remote_url.as_deref())
            .is_some_and(|u| github_repo(u).is_some());
        mode_of(github, anvil_core::release::has_release_workflow(path))
    }

    /// Прочитать метаданные выбранного проекта один раз на смену проекта
    /// (cargo metadata только чтение — `meta_locked`, сеть не используется).
    fn forge_release_load(&mut self, path: &PathBuf) {
        if self.forge_release.loaded_for.as_ref() == Some(path) {
            return;
        }
        let meta = anvil_core::meta::meta_locked(path).ok();
        self.forge_release.cargo_version = meta.as_ref().and_then(|m| m.version.clone());
        self.forge_release.target_dir = meta
            .as_ref()
            .map(|m| m.target_dir.clone())
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| path.join("target"));
        self.forge_release.bins = meta
            .as_ref()
            .map(|m| m.bins.iter().map(|b| (b.name.clone(), b.package.clone(), true)).collect())
            .unwrap_or_default();
        self.forge_release.last_tag = anvil_core::release::last_tag(path);
        self.forge_release.git = anvil_core::release::git_state(path);
        self.forge_release.loaded_for = Some(path.clone());
        let s = &mut self.forge_release;
        s.plan = None;
        s.plan_for = None;
        s.tag_taken = None;
        s.notes_for = String::new();
        s.notes = String::new();
        s.notes_texts.clear();
        s.notes_fields.clear();
        *s.custom_text.borrow_mut() = String::new();
        s.custom_field = None;
        s.tests = None;
        s.clippy = None;
        s.checks_for = None;
        s.checks_running = false;
        s.check_task = None;
        s.confirm = false;
        s.running = false;
        s.outcome = None;
        s.step = 0;
    }

    /// Проверка правил по проекту (только чтение): версия из Cargo.toml,
    /// видимость неизвестна (токен GitHub оболочка пока не подключает) — гейт
    /// трактует её как блокировку при включённом запрете, словами — файл рядом
    /// с рабочим конфигом, если он задан.
    fn forge_release_check(&mut self, path: &PathBuf) {
        let words = match self.working_path() {
            Some(config) => anvil_core::guard::load_words(&anvil_core::guard::words_path(&config)),
            None => Vec::new(),
        };
        let input = anvil_core::guard::Input {
            path: path.clone(),
            version: self.forge_release.cargo_version.clone(),
            private: None,
            target_dir: Some(self.forge_release.target_dir.clone()),
            words,
        };
        self.forge_release.report = Some(anvil_core::guard::check(&input));
        self.forge_release.git = anvil_core::release::git_state(path);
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

    /// Запустить тесты и clippy в фоне (рабочий режим); результат — в состоянии.
    fn forge_release_start_checks(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_release.checks_running {
            return;
        }
        self.forge_release.checks_for = Some(path.clone());
        self.forge_release.tests = None;
        self.forge_release.clippy = None;
        self.forge_release.checks_running = true;
        let dir = path.clone();
        let task = cx.background_executor().spawn(async move {
            let tests = run_one_check(CheckKind::Tests, &dir, shell_run_capture);
            let clippy = run_one_check(CheckKind::Clippy, &dir, shell_run_capture);
            (tests, clippy)
        });
        self.forge_release.check_task = Some(cx.spawn(async move |this, cx| {
            let (tests, clippy) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_release.tests = Some(tests);
                this.forge_release.clippy = Some(clippy);
                this.forge_release.checks_running = false;
                cx.notify();
            });
        }));
    }

    /// Собрать сценарий ядром и исполнить в фоне подтверждённый выпуск.
    fn forge_release_execute(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_release.running {
            return;
        }
        self.forge_notes_sync();
        let Ok(version) = self.forge_release_target() else { return };
        let Some(Some(Ok(edits))) = Some(self.forge_release.plan.clone()) else { return };
        let selected: Vec<(String, String)> = self
            .forge_release
            .bins
            .iter()
            .filter(|(_, _, on)| *on)
            .map(|(name, package, _)| (name.clone(), package.clone()))
            .collect();
        let git = self.forge_release.git.clone();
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
            repo: git.and_then(|g| g.remote_url).and_then(|u| github_repo(&u)),
        };
        let steps = build_steps(input);
        self.forge_release.running = true;
        self.forge_release.outcome = None;
        self.forge_release.confirm = false;
        self.forge_release.step = 4;
        let task = cx.background_executor().spawn(async move { run_steps(&steps, shell_run_step) });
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
            self.forge_release.notes.lines().map(str::to_owned).collect()
        };
        if self.forge_release.notes_fields.len() == lines.len() && self.forge_release.notes_texts.len() == lines.len() {
            return;
        }
        self.forge_release.notes_texts = lines.iter().map(|l| Rc::new(RefCell::new(l.clone()))).collect();
        let mut fields = Vec::new();
        for (i, text) in self.forge_release.notes_texts.iter().enumerate() {
            let focus = self.forge_focus(cx, &format!("note-{i}"));
            let shared = Rc::clone(text);
            let field = cx.new(|_cx| {
                TextInput::new(palette, t("Строка заметок"), focus)
                    .element_id(ElementId::from(format!("shell-forge-note-{i}")))
                    .value(shared.borrow().clone())
                    .on_change(move |value, _window, _cx| {
                        *shared.borrow_mut() = value.to_owned();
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
        let focus = self.forge_focus(cx, "custom");
        let shared = Rc::clone(&self.forge_release.custom_text);
        let field = cx.new(|_cx| {
            TextInput::new(palette, t("Своя версия"), focus)
                .element_id(ElementId::from("shell-forge-custom"))
                .placeholder("1.2.3")
                .mono(true)
                .on_change(move |value, _window, _cx| {
                    *shared.borrow_mut() = value.to_owned();
                })
        });
        self.forge_release.custom_field = Some(field);
    }

    /// Подвал шагов: «Назад» и «Далее» (доступность считает вызывающий шаг).
    fn forge_footer(&mut self, palette: Palette, cx: &mut Context<Self>, next_ok: bool) -> Div {
        let step = self.forge_release.step;
        let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        if step > 0 {
            let focus = self.forge_focus(cx, "back");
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
        let focus = self.forge_focus(cx, "next");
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
        let editable = self.can_edit();
        let mut page = Self::page_base(palette).child(Title::decorative(palette, t("Правила и выпуск")));
        let Some(path) = self.forge_project_path() else {
            return page.child(Note::decorative(palette, t("Проект не выбран: откройте проект в Кузнице.")));
        };
        self.forge_release_load(&path);
        self.forge_notes_sync();
        if editable && self.forge_release.checks_for.as_deref() != Some(path.as_path()) {
            self.forge_release_start_checks(&path, cx);
        }
        if !editable {
            page = page.child(Note::decorative(
                palette,
                t("данные только для чтения: выпуск отключён, доступна только проверка правил"),
            ));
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
        path: &PathBuf,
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
        let check_path = path.clone();
        let focus = self.forge_focus(cx, "check");
        head =
            head.child(Button::secondary(palette, "shell-forge-release-check", t("Проверить")).focus(focus).on_click(
                cx,
                move |this, _window, cx| {
                    this.forge_release_load(&check_path);
                    this.forge_release_check(&check_path);
                    cx.notify();
                },
            ));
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
        let run_path = path.clone();
        let focus = self.forge_focus(cx, "run-checks");
        body = body.child(
            Button::secondary(palette, "shell-forge-release-run-checks", t("Запустить заново"))
                .disabled(!editable || self.forge_release.checks_running)
                .focus(focus)
                .on_click(cx, move |this, _window, cx| {
                    this.forge_release_start_checks(&run_path, cx);
                    cx.notify();
                }),
        );
        if mode == Mode::Upload {
            body = body.child(Badge::decorative(palette, Tone::Danger, t("без токена GitHub выпуск не создать")));
            body = body.child(Note::decorative(
                palette,
                t("Токен GitHub оболочка GPUI пока не подключает: выпуск в этом режиме — в egui-версии."),
            ));
        }
        let ok = step0_ok(
            gate,
            git_ok(self.forge_release.git.as_ref(), mode),
            &self.forge_release.tests,
            &self.forge_release.clippy,
            false,
            mode,
        );
        body = body.child(self.forge_footer(palette, cx, ok));
        body
    }

    fn forge_version_step(&mut self, palette: Palette, path: &PathBuf, editable: bool, cx: &mut Context<Self>) -> Div {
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
        let focuses: Vec<FocusHandle> =
            ["bump-patch", "bump-minor", "bump-major", "bump-custom"].iter().map(|k| self.forge_focus(cx, k)).collect();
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
                if self.forge_release.tag_taken.as_ref().is_none_or(|(k, _)| *k != key) {
                    let taken = anvil_core::release::tag_exists(path, &format!("v{key}"));
                    self.forge_release.tag_taken = Some((key.clone(), taken));
                }
                let taken = self.forge_release.tag_taken.as_ref().is_some_and(|(_, taken)| *taken);
                if taken {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("Тег уже есть")));
                }
                if editable {
                    if self.forge_release.plan_for.as_ref() != Some(&key) {
                        let old = self.forge_release.cargo_version.clone().unwrap_or_default();
                        self.forge_release.plan = Some(anvil_core::release::plan_edits(path, &old, &key));
                        self.forge_release.plan_for = Some(key.clone());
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

    fn forge_notes_step(&mut self, palette: Palette, path: &PathBuf, editable: bool, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        if let Ok(version) = self.forge_release_target()
            && self.forge_release.notes_for != version.to_string()
        {
            self.forge_release.notes =
                anvil_core::release::draft_notes(path, self.forge_release.last_tag.as_deref(), &version);
            self.forge_release.notes_for = version.to_string();
            self.forge_release.notes_texts.clear();
            self.forge_release.notes_fields.clear();
        }
        body = body.child(Note::decorative(
            palette,
            t("Черновик — из коммитов после прошлого тега. Это тело GitHub Release и «Что нового» в программах."),
        ));
        self.forge_notes_ensure(palette, cx);
        for field in self.forge_release.notes_fields.clone() {
            body = body.child(div().w_full().child(field));
        }
        let focus = self.forge_focus(cx, "note-add");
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
        path: &PathBuf,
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
                let focus = self.forge_focus(cx, &format!("bin-{name}"));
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
            let focus = self.forge_focus(cx, "confirm");
            let exec_path = path.clone();
            body = body.child(
                Button::primary(palette, "shell-forge-release-confirm", t("Подтвердить выпуск"))
                    .disabled(!publish_allowed(editable, gate, ci, any_bin))
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.forge_release_execute(&exec_path, cx);
                    }),
            );
        } else {
            let focus = self.forge_focus(cx, "publish");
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
    fn gate_blocks_only_when_blocking_on() {
        let bad = report(vec![GuardKind::VersionTooHigh("0.10.0".into())]);
        assert_eq!(gate(Some(&bad), true, true), Gate::Blocked);
        // Нарушения без запрета — предупреждение с переходом дальше.
        assert_eq!(gate(Some(&bad), true, false), Gate::Warn);
    }

    #[test]
    fn gate_unknown_visibility_is_no_bypass() {
        let unknown = report(vec![GuardKind::VisibilityUnknown]);
        // Неизвестная видимость при включённом запрете блокирует, иначе — предупреждение.
        assert_eq!(gate(Some(&unknown), true, true), Gate::Blocked);
        assert_eq!(gate(Some(&unknown), true, false), Gate::Warn);
        let warn = report(vec![GuardKind::DocsStale(20)]);
        assert_eq!(gate(Some(&warn), true, true), Gate::Warn);
        assert_eq!(gate(Some(&report(vec![])), true, true), Gate::Ok);
        assert_eq!(gate(None, true, false), Gate::NotChecked);
        // Выключенные проверки не держат мастер.
        assert_eq!(gate(None, false, true), Gate::Ok);
    }

    #[test]
    fn step0_needs_all_checks() {
        let ok = Some(Ok("ok".into()));
        assert!(step0_ok(Gate::Warn, true, &ok, &ok, false, Mode::Local));
        assert!(!step0_ok(Gate::Blocked, true, &ok, &ok, false, Mode::Local));
        assert!(!step0_ok(Gate::Ok, false, &ok, &ok, false, Mode::Local));
        assert!(!step0_ok(Gate::Ok, true, &None, &ok, false, Mode::Local));
        assert!(!step0_ok(Gate::Ok, true, &ok, &Some(Err("x".into())), false, Mode::Local));
        // Upload без токена не проходит, с токеном (egui) — проходит.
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
