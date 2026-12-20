//! Экран выбранного проекта Кузницы (задача 7.3 OpenSpec
//! `migrate-anvil-desktop`, приёмка 10.6): сводка по egui-карточке проекта
//! (`crates/anvil/src/ui/project.rs`) и функциональные вкладки той же
//! карточки — коммиты, изменения, CI, выпуски, установка, зависимости,
//! правила и заметки. Рядом сохранены доступ к сводке, заданиям и
//! источникам, а также мастеру выпуска (`forge_release`): вкладки двумя
//! рядами, чтобы двенадцать разделов укладывались при 1040×640.
//! Задания рисуют `forge_jobs`, источники — `forge_sources`, мастер —
//! `forge_release`, установку магазина переиспользуют методы
//! `forge_store`, специализированную карточку сводки — `forge_special`.
//! Вкладки CI и выпусков берут уже спрошенные сведения GitHub
//! (`forge_sources`), сеть здесь не ходят сами: обновление — общей кнопкой
//! источников.
//!
//! Данные проекта читаются фоном один раз на выбранную папку
//! (`anvil_core::deps::read_project` и списки git: только чтение, без сети)
//! и лежат в [`State`] вместе с выбранной вкладкой: уход с экрана и возврат
//! вкладку не сбрасывают, смена проекта восстанавливает сохранённую, если
//! она видна для его вида. В демо чтение заменено вымышленными данными.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anvil_core::deck::Kind;
use anvil_core::deps::{AdvisoryHit, Change, ProjectData, Report};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{TabOption, Tabs};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Button, Card, CardTitle, Dot, FieldRow, Mono, Note, Spinner, Title, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Task, Window, div, px};

use super::{ShellView, col};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Вкладка экрана проекта. Первый ряд — доступы оболочки (сводка, задания,
/// мастер выпуска, источники — соседние исполнители); второй ряд —
/// функциональные вкладки egui-карточки проекта (`ui/project.rs`):
/// коммиты, изменения, CI, выпуски, установка, зависимости, правила,
/// заметки. `Release` — мастер, а не список выпусков: список — `Releases`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Tab {
    #[default]
    Summary,
    Jobs,
    Release,
    Sources,
    Commits,
    Changes,
    Ci,
    Releases,
    Install,
    Deps,
    Rules,
    Notes,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Summary => t("Сводка"),
            Tab::Jobs => t("Задания"),
            Tab::Release => t("Мастер выпуска"),
            Tab::Sources => t("Источники"),
            Tab::Commits => t("Коммиты"),
            Tab::Changes => t("Изменения"),
            Tab::Ci => t("CI"),
            Tab::Releases => t("Выпуски"),
            Tab::Install => t("Установка"),
            Tab::Deps => t("Зависимости"),
            Tab::Rules => t("Правила"),
            Tab::Notes => t("Заметки"),
        }
    }
}

/// Первый ряд вкладок: сводка, задания, мастер выпуска, источники.
const SHELL_TABS: [Tab; 4] = [Tab::Summary, Tab::Jobs, Tab::Release, Tab::Sources];

/// Второй ряд: функциональные вкладки egui в её порядке. Установка и
/// зависимости — только у Rust-проектов (как egui прячет `Install`/`Deps`
/// у остальных видов), остальные — у всех.
fn functional_tabs(rust: bool) -> Vec<Tab> {
    let mut tabs = vec![Tab::Commits, Tab::Changes, Tab::Ci, Tab::Releases];
    if rust {
        tabs.push(Tab::Install);
        tabs.push(Tab::Deps);
    }
    tabs.push(Tab::Rules);
    tabs.push(Tab::Notes);
    tabs
}

/// Все видимые вкладки: первый ряд, затем второй (для восстановления выбора).
fn tabs_for(rust: bool) -> Vec<Tab> {
    let mut tabs = SHELL_TABS.to_vec();
    tabs.extend(functional_tabs(rust));
    tabs
}

/// Восстановить выбранную вкладку для проекта: сохранённая, если видна,
/// иначе первая видимая (как egui берёт позицию 0 отфильтрованного списка).
fn restore_tab(saved: Tab, rust: bool) -> Tab {
    let tabs = tabs_for(rust);
    if tabs.contains(&saved) { saved } else { tabs[0] }
}

/// Ключ карты вкладок по проекту: путь папки в нижнем регистре, как ключи
/// настроек egui (`a|b` у предметов Пульта здесь не нужен — проект один).
fn tab_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Вкладка конкретного проекта из карты памяти: своя у каждого проекта,
/// невидимая виду не показывается, но запомненная не стирается — проект
/// вернётся, и его вкладка восстановится.
fn effective_tab(tabs: &HashMap<String, Tab>, path: &Path, rust: bool) -> Tab {
    let saved = tabs.get(&tab_key(path)).copied().unwrap_or_default();
    restore_tab(saved, rust)
}

/// Запомнить выбранную вкладку за проектом (выбор на вкладках экрана).
fn remember_tab(tabs: &mut HashMap<String, Tab>, path: &Path, tab: Tab) {
    tabs.insert(tab_key(path), tab);
}

/// Подпись вкладки с числом внимания: изменения у источников и на вкладке
/// изменений, дубли версий у зависимостей, нарушения у правил — как подписи
/// egui-вкладок `Changes`/`Deps`/`Rules`.
fn tab_label(tab: Tab, rust: bool, changes: usize, attention: usize, rules: usize) -> String {
    let base = tab.label().to_owned();
    let count = match tab {
        Tab::Sources | Tab::Changes if changes > 0 => changes,
        Tab::Deps if rust => attention,
        Tab::Rules if rules > 0 => rules,
        _ => 0,
    };
    if count > 0 { format!("{base} · {count}") } else { base }
}

/// Нужно ли фоновое чтение: папка сменилась или данных ещё нет, и чтение
/// прямо сейчас не идёт (повторный кадр второй запрос не запускает).
fn needs_read(loaded: Option<&Path>, current: &Path, loading: bool) -> bool {
    !loading && !loaded.is_some_and(|path| anvil_core::source::same_dir(path, current))
}

/// Та ли это папка (регистр и слэши не в счёт): списки, загрузка отдельной
/// проверки и запомненный выбор сверяются через `same_dir`, а не точным
/// равенством строк пути.
fn same_project(a: Option<&Path>, b: Option<&Path>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => anvil_core::source::same_dir(a, b),
        _ => false,
    }
}

/// Применять ли завершившее чтение: только если читали именно текущую
/// папку. Завершение же всегда снимает `loading` у вызывающего (как в
/// `forge_start_online`): иначе смену проекта во время чтения экран
/// навсегда останется в «Читаю проект…», а следующее чтение не закажется.
fn finish_read_applies(wanted: &Path, current: Option<&Path>) -> bool {
    current.is_some_and(|path| anvil_core::source::same_dir(path, wanted))
}

/// Запасной признак Rust-проекта по cargo-данным: годится, только если
/// данные прочитаны именно для этой папки. Данные предыдущего проекта
/// (до завершения нового чтения) виду не относятся — на один кадр
/// не-Rust проект иначе показывал бы Install/Deps.
fn rust_data_fallback(loaded: Option<&Path>, current: &Path, meta_ok: bool) -> bool {
    meta_ok && same_project(loaded, Some(current))
}

/// Подтверждение удаления действует только на свой проект и бинарник:
/// смена проекта с тем же именем бинарника подтверждение не переносит.
fn uninstall_armed_for(armed: &Option<(PathBuf, String)>, path: &Path, bin: &str) -> bool {
    matches!(armed, Some((armed_path, armed_bin)) if armed_bin.as_str() == bin && same_project(Some(armed_path.as_path()), Some(path)))
}

/// Одна строка истории коммитов (как `Commit` egui-карточки проекта).
#[derive(Debug, Clone, PartialEq)]
struct CommitRow {
    /// Короткий хэш.
    hash: String,
    /// Полный хэш — свой коммит в прогонах CI можно узнать.
    full: String,
    subject: String,
    author: String,
    time: i64,
}

/// Одна строка рабочих изменений (как `Change` egui: буква состояния и путь).
#[derive(Debug, Clone, PartialEq)]
struct GitChangeRow {
    /// Буква состояния: `M`, `A`, `D`, `R`, `?`, `U`.
    kind: char,
    path: String,
}

/// Разбор `git log` egui-формата (`%h\x1f%H\x1f%s\x1f%an\x1f%ct`): битые
/// строки пропускаются, а не обнуляют историю.
fn parse_commits_log(text: &str) -> Vec<CommitRow> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\x1f');
            Some(CommitRow {
                hash: fields.next()?.to_owned(),
                full: fields.next()?.to_owned(),
                subject: fields.next()?.to_owned(),
                author: fields.next()?.to_owned(),
                time: fields.next()?.trim().parse().ok()?,
            })
        })
        .collect()
}

/// Буква из пары «индекс / рабочая копия» porcelain v2 — как egui.
fn xy_kind(xy: &str) -> char {
    let mut chars = xy.chars();
    let (x, y) = (chars.next().unwrap_or('.'), chars.next().unwrap_or('.'));
    for c in [x, y] {
        if c == 'D' {
            return 'D';
        }
    }
    for c in [x, y] {
        if c == 'A' {
            return 'A';
        }
    }
    'M'
}

/// Разбор `git status --porcelain=v2` egui-формата: служебные `#`-строки и
/// всё непонятное пропускаются.
fn parse_status_v2(text: &str) -> Vec<GitChangeRow> {
    text.lines().filter_map(parse_change_line).collect()
}

fn parse_change_line(line: &str) -> Option<GitChangeRow> {
    let (tag, rest) = line.split_once(' ')?;
    match tag {
        "?" => Some(GitChangeRow { kind: '?', path: rest.to_owned() }),
        // «1 XY sub mH mI mW hH hI путь»
        "1" => {
            let fields: Vec<&str> = rest.splitn(8, ' ').collect();
            Some(GitChangeRow { kind: xy_kind(fields.first()?), path: fields.get(7)?.to_string() })
        }
        // «2 XY sub mH mI mW hH hI Xscore путь\tстарый_путь» — виден новый путь.
        "2" => {
            let fields: Vec<&str> = rest.splitn(9, ' ').collect();
            let path = fields.get(8)?.split('\t').next()?;
            Some(GitChangeRow { kind: 'R', path: path.to_owned() })
        }
        // «u XY sub m1 m2 m3 mW h1 h2 h3 путь»
        "u" => rest.splitn(10, ' ').nth(9).map(|p| GitChangeRow { kind: 'U', path: p.to_owned() }),
        _ => None,
    }
}

/// Подсказка буквы изменения — тексты egui-вкладки «Изменения».
fn change_hint(kind: char) -> &'static str {
    match kind {
        'A' => t("добавлен"),
        'D' => t("удалён"),
        'R' => t("переименован"),
        '?' => t("не отслеживается"),
        'U' => t("конфликт слияния"),
        _ => t("изменён"),
    }
}

/// Тон бейджа буквы изменения — как egui.
fn change_tone(kind: char) -> Tone {
    match kind {
        'A' => Tone::Success,
        'D' | 'U' => Tone::Danger,
        'R' => Tone::Accent,
        '?' => Tone::Neutral,
        _ => Tone::Warning,
    }
}

/// Общие флаги чтения git: без fsmonitor чужого репозитория и без
/// записи индекса (`--no-optional-locks`): `status` не освежает индекс
/// и не запускает демоны из конфига папки.
const GIT_READ_FLAGS: [&str; 7] =
    ["--no-optional-locks", "-c", "core.quotepath=false", "-c", "color.ui=never", "-c", "core.fsmonitor=false"];

/// Команда git только чтением, без окна консоли (приём соседних экранов).
fn git_out(dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    cmd.args(GIT_READ_FLAGS);
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let out = cmd.args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Списки коммитов и изменений папки одним фоновым чтением: папка не под git —
/// оба пустые. Только чтение, сети нет.
fn read_git_lists(dir: &Path) -> (Vec<CommitRow>, Vec<GitChangeRow>) {
    if !dir.join(".git").exists() {
        return (Vec::new(), Vec::new());
    }
    let commits = git_out(dir, &["log", "-40", "--format=%h%x1f%H%x1f%s%x1f%an%x1f%ct"])
        .map(|text| parse_commits_log(&text))
        .unwrap_or_default();
    let changes =
        git_out(dir, &["status", "--porcelain=v2", "--branch"]).map(|text| parse_status_v2(&text)).unwrap_or_default();
    (commits, changes)
}

/// Путь из файла-ссылки git (`gitdir: …` / `commondir`): абсолютный как есть,
/// относительный — от папки файла.
fn resolve_against(base: &Path, raw: &str) -> PathBuf {
    let path = PathBuf::from(raw.trim());
    if path.is_absolute() { path } else { base.join(path) }
}

/// Строка `gitdir: <путь>` из файла `.git` рабочей копии (worktree).
fn parse_git_file(text: &str) -> Option<String> {
    text.lines().find_map(|line| line.trim().strip_prefix("gitdir:").map(|rest| rest.trim().to_owned()))
}

/// URL секции `[remote "origin"]` из git-config.
fn parse_origin_url(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_origin = trimmed == "[remote \"origin\"]";
            continue;
        }
        if in_origin && let Some(url) = trimmed.strip_prefix("url").and_then(|rest| rest.trim_start().strip_prefix('='))
        {
            return Some(url.trim().to_owned());
        }
    }
    None
}

/// Репозиторий GitHub проекта: ядро читает `.git/config`, но у worktree
/// `.git` — файл, а config живёт в общем каталоге (`commondir`). Локальный
/// fallback только на этот случай; дальше снова разбор ядра.
fn project_origin_repo(dir: &Path) -> Option<anvil_core::github::Repo> {
    if let Some(repo) = anvil_core::sources::origin_repo(dir) {
        return Some(repo);
    }
    let text = std::fs::read_to_string(dir.join(".git")).ok()?;
    let gitdir = resolve_against(dir, &parse_git_file(&text)?);
    let common = std::fs::read_to_string(gitdir.join("commondir"))
        .map(|raw| resolve_against(&gitdir, raw.trim()))
        .unwrap_or_else(|_| gitdir.clone());
    let config = std::fs::read_to_string(common.join("config")).ok()?;
    let slug = anvil_core::release::github_repo(&parse_origin_url(&config)?)?;
    anvil_core::github::Repo::from_slug(&slug)
}

/// Вымышленные списки демо в пару к `demo_data` (изменений — те же три).
fn demo_git_lists() -> (Vec<CommitRow>, Vec<GitChangeRow>) {
    let now = anvil_core::i18n::now();
    (
        vec![
            CommitRow {
                hash: "0123abc".to_owned(),
                full: "0123abc000000000000000000000000000000".to_owned(),
                subject: "Demo commit".to_owned(),
                author: "Demo".to_owned(),
                time: now - 86_400,
            },
            CommitRow {
                hash: "4567def".to_owned(),
                full: "4567def000000000000000000000000000000".to_owned(),
                subject: "Initial demo import".to_owned(),
                author: "Demo".to_owned(),
                time: now - 172_800,
            },
        ],
        vec![
            GitChangeRow { kind: 'M', path: "src/main.rs".to_owned() },
            GitChangeRow { kind: 'A', path: "src/demo.rs".to_owned() },
            GitChangeRow { kind: '?', path: "notes.txt".to_owned() },
        ],
    )
}

/// Состояние экрана проекта: вкладки по проектам, прочитанные данные и
/// ручка фонового чтения. Живёт в `ShellView` между кадрами, поэтому вкладка
/// каждого проекта восстанавливается при возврате на экран и при смене
/// выбранного проекта туда-обратно.
#[derive(Default)]
pub(super) struct State {
    /// Выбранная вкладка по ключу папки проекта (`tab_key`).
    pub(super) tabs: HashMap<String, Tab>,
    /// Папка, для которой заказано/выполнено чтение.
    pub(super) path: Option<PathBuf>,
    /// Прочитанные данные этой папки, если чтение завершено.
    pub(super) data: Option<ProjectData>,
    /// Идёт фоновое чтение.
    pub(super) loading: bool,
    /// Идёт сетевая проверка зависимостей (только рабочий профиль).
    pub(super) checking: bool,
    /// Папка, для которой прочитаны списки коммитов и изменений.
    pub(super) git_lists_path: Option<PathBuf>,
    /// Последние коммиты этой папки, свежие первыми.
    commits: Vec<CommitRow>,
    /// Рабочие изменения этой папки.
    git_changes: Vec<GitChangeRow>,
    /// Проект и бинарник установки, ждущие подтверждения удаления на вкладке
    /// установки. Путь в ключе — чтобы подтверждение одного проекта не
    /// переехало на другой при одинаковом имени бинарника.
    pub(super) uninstall_armed: Option<(PathBuf, String)>,
    /// Ручка фоновой задачи: замена отменяет предыдущую.
    pub(super) task: Option<Task<()>>,
    /// Ручки фокуса вкладок по числу видимых (Tab-остановки набора).
    pub(super) focus_tabs: Vec<FocusHandle>,
    /// Ручки фокуса второго ряда вкладок по числу видимых там.
    pub(super) focus_tabs_func: Vec<FocusHandle>,
    /// Ручки фокуса кнопок экрана по ключу.
    pub(super) dyn_focus: HashMap<String, FocusHandle>,
}

/// Карточка раздела сводки/зависимостей: заголовок набора и тело столбцом.
fn project_card(palette: Palette, id: ElementId, name: String, icon: Icon, body: Div) -> Card {
    Card::at(palette, id, name.clone())
        .child(CardTitle::decorative(palette, icon, name))
        .child(div().h(px(sizes::GAP_Y)))
        .child(body)
}

/// Тело карточки одним столбцом с отступами между строками.
fn card_body() -> Div {
    div().flex().flex_col().gap(px(sizes::GAP_Y))
}

/// Вымышленные данные демо: те же выдуманные проекты, что у Пульта
/// (`E:\demo\lantern` и соседи), диск не трогаем.
fn demo_data(path: &Path) -> ProjectData {
    let now = anvil_core::i18n::now();
    let deps = Report {
        checked: now - 3_600,
        packages: [
            ("demoapp", "0.2.0", None),
            ("serde", "1.0.219", Some("registry+https://github.com/rust-lang/crates.io-index")),
            ("tokio", "1.40.0", Some("registry+https://github.com/rust-lang/crates.io-index")),
        ]
        .into_iter()
        .map(|(name, version, source)| anvil_core::deps::LockedPackage {
            name: name.to_owned(),
            version: version.to_owned(),
            source: source.map(str::to_owned),
        })
        .collect(),
        direct: BTreeMap::from([("serde".to_owned(), "1.0.219".to_owned()), ("tokio".to_owned(), "1.40.0".to_owned())]),
        duplicates: Vec::new(),
        kit: Some(anvil_core::deps::KitUse { tag: Some("kit-v0.3.0".to_owned()), commit: "0123456".to_owned() }),
        error: None,
        // Демо: сеть не трогаем и онлайн-поля не выдумываем.
        updates: Vec::new(),
        held: Vec::new(),
        advisories: Vec::new(),
        online_checked: false,
        rustsec_error: None,
    };
    ProjectData {
        meta: Ok(anvil_core::meta::Meta {
            version: Some("0.2.0".to_owned()),
            description: Some("Demo project for the GPUI shell.".to_owned()),
            repository: Some("https://github.com/example/demoapp".to_owned()),
            packages: 1,
            bins: vec![
                anvil_core::meta::Bin {
                    name: "demoapp-desktop".to_owned(),
                    package: "demoapp".to_owned(),
                    gui: true,
                    hint: Default::default(),
                },
                anvil_core::meta::Bin {
                    name: "demoapp-tool".to_owned(),
                    package: "demoapp".to_owned(),
                    gui: false,
                    hint: Default::default(),
                },
            ],
            target_dir: path.join("target"),
            releases_repo: None,
        }),
        git: Some(anvil_core::deps::GitSummary {
            branch: Some("main".to_owned()),
            changes: 3,
            last_tag: Some("v0.2.0".to_owned()),
            last_hash: "0123abc".to_owned(),
            last_subject: "Demo commit".to_owned(),
            last_time: now - 86_400,
        }),
        git_error: None,
        deps: Some(deps),
        notes: vec![("HANDOFF.md".to_owned(), now - 172_800)],
    }
}

impl ShellView {
    /// Демо-режимы оболочки: ни рабочего файла, ни явного `--config`.
    fn forge_demo(&self) -> bool {
        self.config_path.is_none() && self.working.is_none()
    }

    /// Вид проекта на Rust — из входов Пульта (без чтения диска на кадр);
    /// запасной путь для папки вне входов — уже прочитанные cargo-данные.
    fn project_is_rust(&self, path: &Path) -> bool {
        self.inputs.iter().any(|i| i.kind == Kind::Rust && anvil_core::source::same_dir(&i.path, path))
            || rust_data_fallback(
                self.forge_project.path.as_deref(),
                path,
                self.forge_project.data.as_ref().is_some_and(|d| d.meta.is_ok()),
            )
    }

    /// Ручка фокуса контрола экрана по ключу: создаётся один раз и кэшируется.
    fn project_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_project.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Заказать фоновое чтение папки, если его ещё нет. В демо — вымышленные
    /// данные сразу, без диска. Повторный вызов при идущем чтении молчит.
    fn forge_start_read(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.forge_project.loading || self.forge_project.checking {
            return;
        }
        if self.forge_demo() {
            let (commits, changes) = demo_git_lists();
            self.forge_project.path = Some(path.clone());
            self.forge_project.data = Some(demo_data(&path));
            self.forge_project.git_lists_path = Some(path);
            self.forge_project.commits = commits;
            self.forge_project.git_changes = changes;
            self.forge_project.loading = false;
            return;
        }
        self.forge_project.path = Some(path.clone());
        self.forge_project.data = None;
        self.forge_project.git_lists_path = None;
        self.forge_project.commits.clear();
        self.forge_project.git_changes.clear();
        self.forge_project.loading = true;
        let wanted = path.clone();
        let read = cx.background_executor().spawn(async move {
            let data = anvil_core::deps::read_project(&path);
            let lists = read_git_lists(&path);
            (data, lists)
        });
        self.forge_project.task = Some(cx.spawn(async move |this, cx| {
            let (data, (commits, changes)) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_project.task = None;
                // Чтение завершено — флаг снимаем всегда, иначе смена проекта
                // во время чтения навсегда оставит экран в «Читаю проект…».
                this.forge_project.loading = false;
                // Проект сменился, пока читали: чужой снимок не показываем.
                if finish_read_applies(&wanted, this.forge_project_path().as_deref()) {
                    this.forge_project.data = Some(data);
                    this.forge_project.git_lists_path = Some(wanted);
                    this.forge_project.commits = commits;
                    this.forge_project.git_changes = changes;
                }
                cx.notify();
            });
        }));
    }

    /// Перечитать выбранный проект (кнопка «Перечитать»): только чтение,
    /// поэтому доступно и вне рабочего режима; задачи не запускает.
    /// Офлайн-перечитывание снимок зависимостей сбрасывает — кнопка сети
    /// «Проверить» для этого не нужна.
    fn forge_project_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.forge_project_path() else { return };
        self.forge_project.task = None;
        self.forge_project.loading = false;
        self.forge_project.checking = false;
        self.forge_project.data = None;
        self.forge_project.path = None;
        self.forge_project.git_lists_path = None;
        self.forge_project.commits.clear();
        self.forge_project.git_changes.clear();
        self.forge_start_read(path, cx);
        cx.notify();
    }

    /// Явная сетевая проверка зависимостей в фоне (кнопка «Проверить»):
    /// crates.io через `cargo update --dry-run` и база RustSec — только в
    /// рабочем профиле (`can_edit()`); в демо и `--config` сети нет вообще,
    /// кнопка там отключена, а метод отказывает до любого запроса.
    fn forge_start_online(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_project.loading || self.forge_project.checking {
            return;
        }
        let Some(path) = self.forge_project_path() else { return };
        let Some(cache) = self.working.as_ref().map(|working| working.cache_dir()) else { return };
        self.forge_project.checking = true;
        let wanted = path.clone();
        let read = cx
            .background_executor()
            .spawn(async move { anvil_core::deps::check_online(&path, &cache, &anvil_core::deps::HttpChecker) });
        self.forge_project.task = Some(cx.spawn(async move |this, cx| {
            let report = read.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_project.task = None;
                this.forge_project.checking = false;
                // Проект сменился, пока проверяли: чужой отчёт не показываем.
                if this.forge_project_path().is_some_and(|p| anvil_core::source::same_dir(&p, &wanted))
                    && let Some(data) = this.forge_project.data.as_mut()
                {
                    data.deps = Some(report);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Экран выбранного проекта Кузницы: шапка, вкладки с восстановлением
    /// выбора, сводка с карточками git/версии/бинарников и специализированной
    /// карточкой; функциональные вкладки — ниже, задания, мастер и источники
    /// рисуют соседние экраны.
    pub(super) fn forge_project(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(path) = self.forge_project_path() else {
            let mut page = Self::page_base(palette).text_color(col(palette.text));
            page = page.child(Title::decorative(palette, t("Проект")));
            page = page.child(Note::decorative(palette, t("Проектов не видно")));
            page = page.child(Note::decorative(
                palette,
                t("Добавьте папку, в которой лежат проекты на Rust: Anvil найдёт в ней всё, где есть Cargo.toml."),
            ));
            return page;
        };
        // Вид проекта — из входов Пульта (без чтения диска на кадр); запасной
        // путь для папки вне входов — уже прочитанные cargo-данные.
        let kind =
            self.inputs.iter().find(|input| anvil_core::source::same_dir(&input.path, &path)).map(|input| input.kind);
        let rust = self.project_is_rust(&path);
        // Восстановление вкладки каждого проекта: своя запомненная, видимая
        // виду; уход на другой проект чужую не трогает и не стирает.
        let tab = effective_tab(&self.forge_project.tabs, &path, rust);
        if needs_read(self.forge_project.path.as_deref(), &path, self.forge_project.loading) {
            self.forge_start_read(path.clone(), cx);
        }
        let editable = self.can_edit();
        let data = self.forge_project.data.clone();
        let loading = self.forge_project.loading;
        // Число изменений для подписей: список, когда он прочитан именно для
        // этой папки; иначе счётчик сводки ядра.
        let changes = if same_project(self.forge_project.git_lists_path.as_deref(), Some(path.as_path())) {
            self.forge_project.git_changes.len()
        } else {
            data.as_ref().and_then(|d| d.git.as_ref()).map_or(0, |g| g.changes)
        };
        let attention = data.as_ref().and_then(|d| d.deps.as_ref()).map_or(0, anvil_core::deps::attention);
        let (guard_bound, guard_report, _) = self.forge_guard_snapshot();
        let rules_attention = if same_project(guard_bound.as_deref(), Some(path.as_path())) {
            guard_report.as_ref().map_or(0, |r| r.attention())
        } else {
            0
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| path.display().to_string());

        let mut page = Self::page_base(palette).text_color(col(palette.text));
        // Шапка: имя, версия и git-бейджи, описание и путь, справа — чтение заново.
        let mut header = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(Title::at(
            palette,
            ElementId::from("shell-forge-project-title"),
            name.clone(),
        ));
        if let Some(version) = data.as_ref().and_then(|d| d.meta.as_ref().ok()).and_then(|m| m.version.clone()) {
            header = header.child(Badge::decorative(palette, Tone::Neutral, format!("v{version}")));
        }
        if let Some(git) = data.as_ref().and_then(|d| d.git.as_ref()) {
            if let Some(tag) = &git.last_tag {
                header = header.child(Badge::decorative(palette, Tone::Accent, tag.clone()));
            }
            if git.changes > 0 {
                header = header.child(Badge::decorative(palette, Tone::Warning, t("есть правки")));
            }
        }
        if let Some(kind) = kind.filter(|k| *k != Kind::Rust) {
            header = header.child(Badge::decorative(palette, Tone::Accent, kind.label().to_owned()));
        }
        let refresh_focus = self.project_focus(cx, "refresh");
        header = header.child(
            Button::secondary(palette, "shell-forge-project-refresh", t("Перечитать"))
                .disabled(loading)
                .focus(refresh_focus)
                .on_click(cx, |this, _window, cx| {
                    this.forge_project_refresh(cx);
                }),
        );
        if loading {
            header = header.child(Spinner::new(palette, "shell-forge-project-loading", t("Читаю проект…")).size(14.0));
        }
        page = page.child(header);
        if let Some(description) = data.as_ref().and_then(|d| d.meta.as_ref().ok()).and_then(|m| m.description.clone())
        {
            page = page.child(Note::decorative(palette, description));
        }
        page = page.child(Mono::decorative(palette, path.display().to_string()).color(palette.weak));
        if !editable {
            page = page.child(Note::decorative(palette, t("данные только для чтения: сборка и обновление отключены")));
        }

        // Вкладки двумя рядами: выбор живёт в `State`, поэтому переживает
        // уход с экрана. Один ряд из двенадцати не уложился бы при 1040×640;
        // выбранная вкладка всегда в своём ряду, в другом ряду выбора нет.
        self.forge_project.focus_tabs.resize_with(SHELL_TABS.len(), || tab_stop_handle(cx));
        let shell_selected = SHELL_TABS.iter().position(|visible_tab| *visible_tab == tab).unwrap_or(SHELL_TABS.len());
        page = page.child(
            Tabs::new(
                palette,
                "shell-forge-project-tabs",
                t("Разделы проекта"),
                SHELL_TABS
                    .iter()
                    .copied()
                    .map(|tab| TabOption::new(tab_label(tab, rust, changes, attention, rules_attention)))
                    .collect(),
                shell_selected,
            )
            .focus_handles(self.forge_project.focus_tabs.clone())
            .on_select(cx, |this, index, _window, cx| {
                if let (Some(path), Some(tab)) = (this.forge_project_path(), SHELL_TABS.get(index)) {
                    remember_tab(&mut this.forge_project.tabs, &path, *tab);
                }
                cx.notify();
            }),
        );
        let functional = functional_tabs(rust);
        self.forge_project.focus_tabs_func.resize_with(functional.len(), || tab_stop_handle(cx));
        let func_selected = functional.iter().position(|visible_tab| *visible_tab == tab).unwrap_or(functional.len());
        page = page.child(
            // Имя второго списка отдельно от первого: два одинаковых
            // a11y-имени у рядов диктор не различал бы.
            Tabs::new(
                palette,
                "shell-forge-project-tabs-func",
                t("Проект"),
                functional
                    .iter()
                    .copied()
                    .map(|tab| TabOption::new(tab_label(tab, rust, changes, attention, rules_attention)))
                    .collect(),
                func_selected,
            )
            .focus_handles(self.forge_project.focus_tabs_func.clone())
            .on_select(cx, |this, index, _window, cx| {
                let path = this.forge_project_path();
                let rust = path.as_ref().is_some_and(|p| this.project_is_rust(p));
                if let (Some(path), Some(tab)) = (path, functional_tabs(rust).get(index).copied()) {
                    remember_tab(&mut this.forge_project.tabs, &path, tab);
                }
                cx.notify();
            }),
        );

        let body = match tab {
            Tab::Summary => self.forge_project_summary(palette, _window, cx, data.as_ref(), kind),
            Tab::Jobs => self.forge_jobs(palette, _window, cx),
            Tab::Release => self.forge_release(palette, _window, cx),
            Tab::Sources => self.forge_sources(palette, _window, cx),
            Tab::Commits => self.forge_project_commits(palette, data.as_ref(), loading),
            Tab::Changes => self.forge_project_changes(palette, data.as_ref(), loading),
            Tab::Ci => self.forge_project_github(palette, cx, true),
            Tab::Releases => self.forge_project_github(palette, cx, false),
            Tab::Install => self.forge_project_install(palette, cx, data.as_ref()),
            Tab::Deps => self.forge_project_deps(palette, cx, data.as_ref(), loading),
            Tab::Rules => self.forge_project_rules(palette, cx),
            Tab::Notes => self.forge_project_notes(palette, cx, data.as_ref(), loading),
        };
        page.child(body)
    }

    /// Сводка проекта: ошибки чтения, карточки git/версии/бинарников,
    /// специализированная карточка соседа и заметки проекта.
    fn forge_project_summary(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
        data: Option<&ProjectData>,
        kind: Option<Kind>,
    ) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        match data {
            None => {
                body = body.child(Note::decorative(palette, t("Читаю проект…")));
                return body;
            }
            Some(data) => {
                if let Err(error) = &data.meta {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("cargo metadata не удался")));
                    body = body.child(Note::decorative(palette, error.clone()));
                }
                if let Some(error) = &data.git_error {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("git не читается")));
                    body = body.child(Note::decorative(palette, error.clone()));
                }
            }
        }
        let data = data.unwrap();

        // Git: ветка, дерево, последний коммит — одной карточкой, как egui.
        let mut git_body = card_body();
        match &data.git {
            Some(git) => {
                let branch = match &git.branch {
                    Some(branch) => branch.clone(),
                    None => t("отсоединённый HEAD").to_owned(),
                };
                git_body =
                    git_body.child(FieldRow::decorative(palette, t("Ветка")).child(Mono::decorative(palette, branch)));
                let tree = if git.changes > 0 {
                    format!("{} {}", git.changes, t("изменений"))
                } else {
                    t("чисто").to_owned()
                };
                let tone = if git.changes > 0 { Tone::Warning } else { Tone::Success };
                git_body = git_body.child(
                    FieldRow::decorative(palette, t("Дерево"))
                        .child(Dot::decorative(palette, tone))
                        .child(div().child(tree)),
                );
                if !git.last_hash.is_empty() {
                    git_body = git_body.child(
                        FieldRow::decorative(palette, t("Последний"))
                            .child(Mono::decorative(palette, git.last_hash.clone()))
                            .child(Note::decorative(palette, anvil_core::i18n::ago(git.last_time))),
                    );
                    if !git.last_subject.is_empty() {
                        git_body = git_body.child(div().child(git.last_subject.clone()));
                    }
                }
            }
            None => {
                let text = if data.git_error.is_some() {
                    t("Состояние не прочитано.")
                } else {
                    t("Папка не под git.")
                };
                git_body = git_body.child(Note::decorative(palette, text));
            }
        }
        let git_card =
            project_card(palette, ElementId::from("shell-forge-project-git"), "Git".to_owned(), Icon::Branch, git_body);

        // Версия: Cargo, тег, пакеты, репозиторий из metadata.
        let mut ver_body = card_body();
        let meta = data.meta.as_ref().ok();
        match (kind, meta) {
            (_, Some(meta)) => {
                ver_body = ver_body.child(
                    FieldRow::decorative(palette, "Cargo")
                        .child(Mono::decorative(palette, meta.version.clone().unwrap_or_else(|| "—".to_owned()))),
                );
                if meta.packages > 1 {
                    ver_body = ver_body.child(
                        FieldRow::decorative(palette, t("Крейтов")).child(div().child(meta.packages.to_string())),
                    );
                }
                if let Some(url) = meta.repository.as_ref().and_then(|s| reqwest::Url::parse(s).ok())
                    && let Some(host) = url.host_str()
                {
                    let label = if host == "github.com" {
                        url.path().trim_matches('/').to_owned()
                    } else {
                        format!("{host}{}", url.path())
                    };
                    ver_body = ver_body.child(
                        FieldRow::decorative(palette, t("Код")).child(div().min_w(px(0.0)).truncate().child(label)),
                    );
                }
            }
            _ if kind == Some(Kind::Rust) => {
                ver_body = ver_body.child(Note::decorative(palette, t("Cargo.toml не прочитан.")));
            }
            _ => {
                ver_body = ver_body.child(Note::decorative(palette, t("неизвестно")));
            }
        }
        if let Some(git) = &data.git {
            let tag = git.last_tag.clone().unwrap_or_else(|| t("нет").to_owned());
            ver_body = ver_body.child(FieldRow::decorative(palette, t("Тег")).child(Mono::decorative(palette, tag)));
        }
        let ver_card = project_card(
            palette,
            ElementId::from("shell-forge-project-version"),
            t("Версия").to_owned(),
            Icon::Package,
            ver_body,
        );

        // Бинарники: имя и пакет, точка запущенного снимка (действия запуска
        // и остановки — во вкладке заданий, не здесь).
        let mut bins_body = card_body();
        match meta {
            Some(meta) if meta.bins.is_empty() => {
                bins_body = bins_body.child(Note::decorative(palette, t("Библиотека: запускать нечего.")));
            }
            Some(meta) => {
                for bin in &meta.bins {
                    let running =
                        self.runs.iter().filter(|run| run.running() && run.name == bin.name).map(|run| run.pid).next();
                    let label = if bin.package == bin.name {
                        bin.name.clone()
                    } else {
                        format!("{} · {}", bin.name, bin.package)
                    };
                    let mut row = div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Dot::decorative(palette, if running.is_some() { Tone::Success } else { Tone::Neutral }))
                        .child(Mono::decorative(palette, label));
                    if let Some(pid) = running {
                        row = row.child(Note::decorative(palette, format!("{} · PID {pid}", t("запущен"))));
                    }
                    bins_body = bins_body.child(row);
                }
            }
            None => {
                bins_body = bins_body.child(Note::decorative(palette, "—"));
            }
        }
        let bins_card = project_card(
            palette,
            ElementId::from("shell-forge-project-bins"),
            t("Бинарники").to_owned(),
            Icon::Terminal,
            bins_body,
        );

        let cards = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(sizes::GAP_X))
            .child(div().flex_1().min_w(px(260.0)).child(git_card))
            .child(div().flex_1().min_w(px(260.0)).child(ver_card));
        let cards = if kind == Some(Kind::Rust) || meta.is_some() {
            cards.child(div().flex_1().min_w(px(260.0)).child(bins_card))
        } else {
            cards
        };
        body = body.child(cards);

        // Специализированная карточка соседа (amber и подобные) — в сводку, как
        // строка amber в egui-карточке проекта.
        body = body.child(self.forge_special(palette, window, cx));

        // Заметки проекта: файлы из корня папки и время их правок.
        let mut notes_body = card_body();
        if data.notes.is_empty() {
            notes_body = notes_body.child(Note::decorative(
                palette,
                t("Здесь появятся HANDOFF.md, TODO.md, SPEC.md и README.md проекта."),
            ));
        } else {
            for (name, modified) in &data.notes {
                notes_body = notes_body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Mono::decorative(palette, name.clone()))
                        .child(Note::decorative(
                            palette,
                            format!("{} {}", t("правка"), anvil_core::i18n::ago(*modified)),
                        )),
                );
            }
        }
        body.child(project_card(
            palette,
            ElementId::from("shell-forge-project-notes"),
            t("Заметки").to_owned(),
            Icon::File,
            notes_body,
        ))
    }

    /// Вкладка «Коммиты»: история из фонового списка, свежие первыми (как egui).
    fn forge_project_commits(&mut self, palette: Palette, _data: Option<&ProjectData>, loading: bool) -> Div {
        let body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let lists_here =
            same_project(self.forge_project.git_lists_path.as_deref(), self.forge_project_path().as_deref());
        if loading && !lists_here {
            return body.child(Note::decorative(palette, t("Читаю проект…")));
        }
        if self.forge_project.commits.is_empty() || !lists_here {
            // Нет истории или списки ещё не пришли для этой папки — честный пустой вид egui.
            let mut empty = card_body();
            empty = empty.child(div().child(t("Коммитов нет")));
            empty = empty.child(Note::decorative(palette, t("История появится после первого коммита.")));
            return body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-commits"),
                t("Коммиты").to_owned(),
                Icon::Branch,
                empty,
            ));
        }
        let mut list = card_body();
        for commit in &self.forge_project.commits {
            let row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Mono::decorative(palette, commit.hash.clone()).color(palette.accent_text))
                .child(div().flex_1().min_w(px(0.0)).truncate().child(commit.subject.clone()))
                .child(Note::decorative(palette, anvil_core::i18n::ago(commit.time)))
                .child(Note::decorative(palette, commit.author.clone()));
            list = list.child(row);
        }
        body.child(project_card(
            palette,
            ElementId::from("shell-forge-project-commits"),
            t("Коммиты").to_owned(),
            Icon::Branch,
            list,
        ))
    }

    /// Вкладка «Изменения»: рабочие изменения из фонового списка (как egui).
    fn forge_project_changes(&mut self, palette: Palette, _data: Option<&ProjectData>, loading: bool) -> Div {
        let body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let lists_here =
            same_project(self.forge_project.git_lists_path.as_deref(), self.forge_project_path().as_deref());
        if loading && !lists_here {
            return body.child(Note::decorative(palette, t("Читаю проект…")));
        }
        if self.forge_project.git_changes.is_empty() || !lists_here {
            let mut empty = card_body();
            empty = empty.child(div().child(t("Всё закоммичено")));
            empty = empty.child(Note::decorative(palette, t("В рабочей копии нет изменений.")));
            return body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-changes"),
                t("Изменения").to_owned(),
                Icon::Check,
                empty,
            ));
        }
        let mut list = card_body();
        for change in &self.forge_project.git_changes {
            let row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Badge::decorative(palette, change_tone(change.kind), change.kind.to_string()))
                .child(Mono::decorative(palette, change.path.clone()))
                .child(Note::decorative(palette, change_hint(change.kind).to_owned()));
            list = list.child(row);
        }
        body.child(project_card(
            palette,
            ElementId::from("shell-forge-project-changes"),
            t("Изменения").to_owned(),
            Icon::Check,
            list,
        ))
    }

    /// Вкладки «CI» и «Выпуски»: уже спрошенные сведения GitHub проекта
    /// (`forge_sources`), блоки — её же. Сети здесь нет: обновление сведений
    /// — кнопкой ниже (общий запрос источников, только рабочий режим).
    fn forge_project_github(&mut self, palette: Palette, cx: &mut Context<Self>, ci: bool) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let Some(path) = self.forge_project_path() else {
            return body.child(Note::decorative(
                palette,
                t("Проект не выбран: выберите проект на Пульте, чтобы увидеть его GitHub."),
            ));
        };
        if project_origin_repo(&path).is_none() {
            let mut empty = card_body();
            empty = empty.child(div().child(t("Проект не на GitHub")));
            empty = empty.child(Note::decorative(palette, t("origin ведёт не на github.com или его нет.")));
            let (name, icon) =
                if ci { (t("CI").to_owned(), Icon::Play) } else { (t("Выпуски").to_owned(), Icon::Rocket) };
            return body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-github-missing"),
                name,
                icon,
                empty,
            ));
        }
        let (remote, loading) = self.forge_remote_snapshot(&path);
        let editable = self.can_edit();
        let focus = self.project_focus(cx, "github-refresh");
        let mut head = div().flex().flex_row().flex_wrap().items_center().gap(px(sizes::GAP_X));
        head = head.child(
            Button::secondary(palette, "shell-forge-project-github-refresh", t("Обновить сведения"))
                .disabled(!editable || loading)
                .focus(focus)
                .on_click(cx, |this, _window, cx| {
                    this.forge_refresh_remote(cx);
                }),
        );
        if loading {
            head = head
                .child(Spinner::new(palette, "shell-forge-project-github-loading", t("Спрашиваю GitHub…")).size(14.0));
        }
        body = body.child(head);
        let Some(remote) = remote else {
            return body.child(Note::decorative(
                palette,
                if loading {
                    t("Спрашиваю GitHub…").to_owned()
                } else {
                    t("Сведения о GitHub ещё не загружены.").to_owned()
                },
            ));
        };
        if let Some(error) = &remote.error {
            body = body.child(Badge::decorative(palette, Tone::Warning, t("GitHub не ответил")));
            body = body.child(Note::decorative(palette, error.clone()));
        }
        if ci {
            body.child(self.forge_ci_block(palette, &remote))
        } else {
            body.child(self.forge_releases_block(palette, &remote))
        }
    }

    /// Вкладка «Правила»: отчёт отдельной проверки стража (`forge_release`):
    /// свой guard-only путь без сброса черновика мастера. Проверка только
    /// читает, поэтому доступна и в read-only; в демо проект не читается.
    fn forge_project_rules(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let Some(path) = self.forge_project_path() else {
            return body.child(Note::decorative(palette, t("Проект не выбран: откройте проект в Кузнице.")));
        };
        if self.forge_demo() {
            return body
                .child(Note::decorative(palette, t("В демо-режиме проект не читается: откройте рабочий профиль.")));
        }
        let (bound, _, _) = self.forge_guard_snapshot();
        if !same_project(bound.as_deref(), Some(path.as_path())) {
            self.forge_guard_check(&path, cx, false);
        }
        let (_, report, loading) = self.forge_guard_snapshot();
        let when = match &report {
            Some(report) => format!("{} {}", t("Проверено"), anvil_core::i18n::ago(report.checked)),
            None if loading => t("Проверяю…").to_owned(),
            None => t("Ещё не проверяли").to_owned(),
        };
        let check_path = path.clone();
        let focus = self.project_focus(cx, "rules-check");
        let mut head = div().flex().flex_row().flex_wrap().items_center().gap(px(sizes::GAP_X));
        head = head.child(Note::decorative(palette, when));
        if loading {
            head = head.child(Spinner::new(palette, "shell-forge-project-rules-loading", t("Проверяю…")).size(14.0));
        }
        head = head.child(
            Button::secondary(palette, "shell-forge-project-rules-check", t("Проверить"))
                // Проверка только читает: в read-only разрешена, в демо экран
                // выше уже вернул заметку, а `forge_guard_check` повторно откажет.
                .disabled(loading || self.forge_demo())
                .focus(focus)
                .on_click(cx, move |this, _window, cx| {
                    this.forge_guard_check(&check_path, cx, true);
                    cx.notify();
                }),
        );
        body = body.child(head);
        if !self.config.guard.enabled {
            return body.child(Note::decorative(palette, t("Проверки правил выключены в настройках.")));
        }
        let Some(report) = report else { return body };
        let mut list = card_body();
        if report.findings.is_empty() {
            list = list.child(div().child(t("Нарушений нет")));
            list = list.child(Note::decorative(palette, t("Все проверки правил прошли.")));
        }
        for finding in &report.findings {
            let (title, detail) = super::forge_release::describe(finding);
            let row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Dot::decorative(palette, super::forge_release::tone_of(finding.severity())))
                .child(div().child(title))
                .child(Badge::decorative(
                    palette,
                    super::forge_release::tone_of(finding.severity()),
                    super::forge_release::severity_label(finding.severity()).to_owned(),
                ));
            list = list.child(row).child(Note::decorative(palette, detail));
        }
        list = list.child(Note::decorative(
            palette,
            t("Слова ищутся в текстовых файлах под git и в последних 300 сообщениях коммитов; картинки смотрите глазами."),
        ));
        body.child(project_card(
            palette,
            ElementId::from("shell-forge-project-rules"),
            t("Правила").to_owned(),
            Icon::Check,
            list,
        ))
    }

    /// Вкладка «Заметки»: файлы проекта из сводки, открытие — в VS Code
    /// (в демо вымышленные пути не открываются).
    fn forge_project_notes(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        data: Option<&ProjectData>,
        loading: bool,
    ) -> Div {
        let body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let Some(data) = data else {
            return body.child(Note::decorative(palette, t("Читаю проект…")));
        };
        let _ = loading;
        if data.notes.is_empty() {
            let mut empty = card_body();
            empty = empty.child(div().child(t("Заметок нет")));
            empty = empty.child(Note::decorative(
                palette,
                t("Здесь появятся HANDOFF.md, TODO.md, SPEC.md и README.md проекта."),
            ));
            return body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-notes-tab"),
                t("Заметки").to_owned(),
                Icon::File,
                empty,
            ));
        }
        let Some(dir) = self.forge_project_path() else { return body };
        // Открытие в редакторе — запуск вне рабочего режима запрещён (5.2):
        // кнопка отключена, обработчик проверяет повторно.
        let editable = self.can_edit();
        let mut list = card_body();
        for (name, modified) in &data.notes {
            let file = dir.join(name);
            let open_dir = dir.clone();
            let focus = self.project_focus(cx, &format!("note-open:{name}"));
            let row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Mono::decorative(palette, name.clone()))
                .child(Note::decorative(palette, format!("{} {}", t("правка"), anvil_core::i18n::ago(*modified))))
                .child(div().flex_1().min_w(px(0.0)))
                .child(
                    Button::ghost_at(
                        palette,
                        ElementId::from(format!("shell-forge-project-note-open-{name}")),
                        t("Открыть"),
                    )
                    .label(t("Открыть"))
                    .disabled(!editable)
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        if !this.can_edit() {
                            return;
                        }
                        if let Err(error) = anvil_platform::open_code(&file, &open_dir) {
                            this.push_toast(format!("{}: {error}", file.display()), Tone::Danger, cx);
                        }
                    }),
                );
            list = list.child(row);
        }
        body.child(project_card(
            palette,
            ElementId::from("shell-forge-project-notes-tab"),
            t("Заметки").to_owned(),
            Icon::File,
            list,
        ))
    }

    /// Вкладка «Установка»: установленные копии бинарников проекта, версии и
    /// откат (как egui). Действия исполняют методы магазина (`forge_store`):
    /// сборка из кода и установка с GitHub в фоне с проверкой SHA-256,
    /// активация версии, запуск установленной через Пульт, удаление установки.
    /// В демо и read-only всё изменяющее отключено, состояние только показано.
    fn forge_project_install(&mut self, palette: Palette, cx: &mut Context<Self>, data: Option<&ProjectData>) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let Some(project_path) = self.forge_project_path() else {
            return body.child(Note::decorative(palette, t("Проект не выбран: откройте проект в Кузнице.")));
        };
        let Some(meta) = data.and_then(|d| d.meta.as_ref().ok()) else {
            return body.child(Note::decorative(palette, t("Читаю Cargo.toml…")));
        };
        if meta.bins.is_empty() {
            let mut empty = card_body();
            empty = empty.child(div().child(t("Ставить нечего")));
            empty = empty.child(Note::decorative(palette, t("Библиотека: запускать нечего.")));
            return body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-install"),
                t("Установка").to_owned(),
                Icon::Package,
                empty,
            ));
        }
        let editable = self.can_edit();
        let git = data.and_then(|d| d.git.as_ref());
        let local = anvil_core::store::local_label(
            meta.version.as_deref().unwrap_or("0.0.0"),
            git.and_then(|g| (!g.last_hash.is_empty()).then_some(g.last_hash.as_str())),
            git.is_some_and(|g| g.changes > 0),
        );
        // Программа с GitHub по бинарнику: выпуски уже спрошены источниками.
        let (remote, _) = self.forge_remote_snapshot(&project_path);
        let programs: Vec<anvil_core::store::Program> = match (&remote, project_origin_repo(&project_path)) {
            (Some(remote), Some(repo)) => match anvil_core::store::Repo::from_slug(&repo.slug()) {
                Some(store_repo) => {
                    let releases: Vec<_> = remote.releases.iter().map(store_release_of).collect();
                    anvil_core::store::programs(&store_repo, &releases, self.config.common.prerelease)
                }
                None => Vec::new(),
            },
            _ => Vec::new(),
        };
        let releases_from = remote.as_ref().and_then(|r| r.releases_from.clone());

        for bin in &meta.bins {
            let mut card = card_body();
            let installed = self.snapshot.installed.get(&bin.name).cloned();
            let current = installed.as_ref().and_then(|i| i.current.clone());
            let program = programs.iter().find(|p| p.bin == bin.name).cloned();
            let versions: Vec<(String, i64)> = self.snapshot.versions.get(&bin.name).cloned().unwrap_or_default();
            let running_pid = self.snapshot.copies.get(&bin.name).and_then(|copies| {
                let root = anvil_core::installs::root(&bin.name);
                copies
                    .iter()
                    .find(|c| c.path.as_ref().is_some_and(|p| anvil_core::installs::inside(p, &root)))
                    .map(|c| c.pid)
            });
            let job = self.forge_store.jobs.get(&bin.name).cloned();
            let busy = matches!(&job, Some(super::forge_store::Job::Running));

            let mut title = div().flex().flex_row().flex_wrap().items_center().gap(px(sizes::GAP_X));
            title = title.child(div().child(bin.name.clone()));
            title = title.child(Mono::decorative(palette, bin.name.clone()).color(palette.weak));
            match &current {
                Some(current) => title = title.child(Badge::decorative(palette, Tone::Accent, current.clone())),
                None => title = title.child(Badge::decorative(palette, Tone::Neutral, t("не установлена"))),
            }
            if let Some(program) = &program
                && newer_than(current.as_deref(), &program.version)
            {
                title = title.child(Badge::decorative(
                    palette,
                    Tone::Success,
                    format!("{} v{}", t("есть"), program.version),
                ));
            }
            if let Some(pid) = running_pid {
                title = title.child(Note::decorative(palette, format!("· {} (PID {pid})", t("запущена из установки"))));
            }
            card = card.child(title);
            if let Some(super::forge_store::Job::Failed(error)) = &job {
                card = card.child(Note::decorative(
                    palette,
                    format!("{}: {error}", t("Не поставилось: смотрите журнал задач")),
                ));
            }

            let mut actions = div().flex().flex_row().flex_wrap().items_center().gap(px(sizes::GAP_X));
            let local_label = format!("{} · {local}", t("Из сборки"));
            let bin_local = bin.name.clone();
            let project_local = project_path.clone();
            let focus_local = self.project_focus(cx, &format!("install-local:{}", bin.name));
            actions = actions.child(
                Button::secondary_at(
                    palette,
                    ElementId::from(format!("shell-forge-project-install-local-{}", bin.name)),
                    local_label.clone(),
                )
                .label(local_label)
                .disabled(!editable || busy)
                .focus(focus_local)
                .on_click(cx, move |this, _window, cx| {
                    this.store_local_install(project_local.clone(), bin_local.clone(), cx);
                }),
            );
            match &program {
                Some(program) => {
                    let github_label = format!("{} · v{}", t("С GitHub"), program.version);
                    let program_click = program.clone();
                    let focus_github = self.project_focus(cx, &format!("install-github:{}", bin.name));
                    actions = actions.child(
                        Button::secondary_at(
                            palette,
                            ElementId::from(format!("shell-forge-project-install-github-{}", bin.name)),
                            github_label.clone(),
                        )
                        .label(github_label)
                        .disabled(!editable || busy)
                        .focus(focus_github)
                        .on_click(cx, move |this, _window, cx| {
                            this.store_install(&program_click, cx);
                        }),
                    );
                }
                None => {
                    let focus_github = self.project_focus(cx, &format!("install-github:{}", bin.name));
                    actions = actions
                        .child(
                            Button::secondary_at(
                                palette,
                                ElementId::from(format!("shell-forge-project-install-github-{}", bin.name)),
                                t("С GitHub"),
                            )
                            .label(t("С GitHub"))
                            .disabled(true)
                            .focus(focus_github),
                        )
                        .child(Note::decorative(
                            palette,
                            t("На GitHub нет выпуска по соглашению: архива <бинарник>-X.Y.Z-windows-x64.zip и SHA256SUMS"),
                        ));
                }
            }
            let armed = uninstall_armed_for(&self.forge_project.uninstall_armed, &project_path, &bin.name);
            if installed.is_some() {
                let bin_launch = bin.name.clone();
                let focus_launch = self.project_focus(cx, &format!("install-launch:{}", bin.name));
                actions = actions.child(
                    Button::ghost_at(
                        palette,
                        ElementId::from(format!("shell-forge-project-install-launch-{}", bin.name)),
                        t("Запустить"),
                    )
                    .label(t("Запустить"))
                    .disabled(!editable)
                    .focus(focus_launch)
                    .on_click(cx, move |this, _window, cx| {
                        this.store_launch(&bin_launch, cx);
                    }),
                );
                let root_open = anvil_core::installs::root(&bin.name);
                let focus_folder = self.project_focus(cx, &format!("install-folder:{}", bin.name));
                actions = actions.child(
                    Button::ghost_at(
                        palette,
                        ElementId::from(format!("shell-forge-project-install-folder-{}", bin.name)),
                        t("Открыть папку установки"),
                    )
                    .label(t("Открыть папку установки"))
                    // Открытие папки — запуск: вне рабочего режима запрещён,
                    // обработчик проверяет повторно (как заметки выше).
                    .disabled(!editable)
                    .focus(focus_folder)
                    .on_click(cx, move |this, _window, cx| {
                        if !this.can_edit() {
                            return;
                        }
                        if let Err(error) = anvil_platform::open_folder(&root_open) {
                            this.push_toast(format!("{}: {error}", root_open.display()), Tone::Danger, cx);
                        }
                    }),
                );
                if armed {
                    let bin_uninstall = bin.name.clone();
                    let focus_uninstall = self.project_focus(cx, &format!("install-uninstall-do:{}", bin.name));
                    let focus_cancel = self.project_focus(cx, &format!("install-uninstall-cancel:{}", bin.name));
                    actions = actions
                        .child(
                            Button::danger_at(
                                palette,
                                ElementId::from(format!("shell-forge-project-install-uninstall-do-{}", bin.name)),
                                t("Удалить установку"),
                            )
                            .label(t("Удалить установку"))
                            .disabled(!editable || busy)
                            .focus(focus_uninstall)
                            .on_click(cx, move |this, _window, cx| {
                                this.forge_project.uninstall_armed = None;
                                this.store_uninstall_bin(bin_uninstall.clone(), cx);
                            }),
                        )
                        .child(
                            Button::ghost_at(
                                palette,
                                ElementId::from(format!("shell-forge-project-install-uninstall-cancel-{}", bin.name)),
                                t("Отмена"),
                            )
                            .label(t("Отмена"))
                            .focus(focus_cancel)
                            .on_click(cx, |this, _window, cx| {
                                this.forge_project.uninstall_armed = None;
                                cx.notify();
                            }),
                        );
                } else {
                    let bin_arm = bin.name.clone();
                    let arm_path = project_path.clone();
                    let focus_arm = self.project_focus(cx, &format!("install-uninstall-arm:{}", bin.name));
                    actions = actions.child(
                        Button::danger_at(
                            palette,
                            ElementId::from(format!("shell-forge-project-install-uninstall-arm-{}", bin.name)),
                            t("Удалить…"),
                        )
                        .label(t("Удалить…"))
                        .disabled(!editable || busy)
                        .focus(focus_arm)
                        .on_click(cx, move |this, _window, cx| {
                            this.forge_project.uninstall_armed = Some((arm_path.clone(), bin_arm.clone()));
                            cx.notify();
                        }),
                    );
                }
            }
            card = card.child(actions);
            if armed {
                card = card
                    .child(Note::decorative(palette, t("Удалить установку программы? Данные программы не трогаются.")));
            }

            if !versions.is_empty() {
                card = card.child(div().child(t("Версии")));
                for (label, when) in &versions {
                    let is_current = current.as_deref() == Some(label.as_str());
                    let mut row = div().flex().flex_row().flex_wrap().items_center().gap(px(sizes::GAP_X));
                    row = row
                        .child(Dot::decorative(palette, if is_current { Tone::Accent } else { Tone::Neutral }))
                        .child(Mono::decorative(palette, label.clone()))
                        .child(Note::decorative(
                            palette,
                            format!("{} {}", t("поставлена"), anvil_core::i18n::ago(*when)),
                        ));
                    if is_current {
                        row = row.child(Badge::decorative(palette, Tone::Accent, t("текущая")));
                    } else {
                        let bin_activate = bin.name.clone();
                        let version_activate = label.clone();
                        let focus_activate = self.project_focus(cx, &format!("install-activate:{}:{label}", bin.name));
                        row = row.child(
                            Button::ghost_at(
                                palette,
                                ElementId::from(format!("shell-forge-project-install-activate-{}-{label}", bin.name)),
                                t("Сделать текущей"),
                            )
                            .label(t("Сделать текущей"))
                            .disabled(!editable)
                            .focus(focus_activate)
                            .on_click(cx, move |this, _window, cx| {
                                this.store_activate(bin_activate.clone(), version_activate.clone(), cx);
                            }),
                        );
                    }
                    card = card.child(row);
                }
            }
            body = body.child(project_card(
                palette,
                ElementId::from(format!("shell-forge-project-install-{}", bin.name)),
                bin.name.clone(),
                Icon::Package,
                card,
            ));
        }

        if let Some(from) = releases_from {
            body = body.child(Note::decorative(palette, format!("{} {from}", t("Выпуски с GitHub берутся из"))));
        }
        body.child(Note::decorative(
            palette,
            t("Установка — в папке Programs внутри %LOCALAPPDATA%, ярлык — в «Пуске». Данные программ живут в %APPDATA%, их Anvil не трогает."),
        ))
    }

    /// Вкладка зависимостей: офлайн-отчёт ядра (прямые зависимости из lockfile,
    /// дубли версий, набор Anvil) и, после явной сетевой проверки рабочего
    /// профиля, совместимые обновления с crates.io и совпадения RustSec.
    /// Само обновление зависимостей запускает вкладка заданий.
    fn forge_project_deps(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        data: Option<&ProjectData>,
        loading: bool,
    ) -> Div {
        let editable = self.can_edit();
        let checking = self.forge_project.checking;
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let report = data.and_then(|d| d.deps.as_ref());
        let when = match report {
            Some(r) => format!("{} {}", t("Проверено"), anvil_core::i18n::ago(r.checked)),
            None if loading || checking => t("Проверяю…").to_owned(),
            None => t("Ещё не проверяли").to_owned(),
        };
        let check_focus = self.project_focus(cx, "deps-check");
        let head = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(Note::decorative(palette, when));
        let head = if loading || checking {
            head.child(Spinner::new(palette, "shell-forge-project-deps-loading", t("Проверяю…")).size(14.0))
        } else {
            head
        };
        // Сеть — только по этой кнопке и только в рабочем профиле: в демо и
        // `--config` она отключена, `forge_start_online` повторно откажет.
        let head = head.child(
            Button::secondary(palette, "shell-forge-project-deps-check", t("Проверить"))
                .disabled(!editable || loading || checking)
                .focus(check_focus)
                .on_click(cx, |this, _window, cx| {
                    this.forge_start_online(cx);
                }),
        );
        body = body.child(head);
        if !editable {
            body = body.child(Note::decorative(palette, t("Проверка в сети доступна только в рабочем профиле.")));
        }

        let Some(report) = report else {
            body = body.child(Note::decorative(palette, t("Зависимости ещё не проверены")));
            body = body
                .child(Note::decorative(palette, t("Anvil сверит Cargo.lock с прямыми зависимостями из Cargo.toml.")));
            return body;
        };
        if let Some(error) = &report.error {
            let heading = if error.starts_with("Cargo.lock") {
                t("Cargo.lock не прочитан")
            } else {
                t("crates.io не ответил")
            };
            body = body.child(Badge::decorative(palette, Tone::Warning, heading));
            body = body.child(Note::decorative(palette, error.clone()));
        }
        if let Some(error) = &report.rustsec_error {
            body = body.child(Badge::decorative(palette, Tone::Warning, t("RustSec не обновился")));
            body = body.child(Note::decorative(palette, error.clone()));
        }

        // Уязвимости — первыми, как egui-вкладка.
        if !report.advisories.is_empty() {
            let mut adv_body = card_body();
            for hit in &report.advisories {
                adv_body = adv_body.child(advisory_row(palette, hit));
            }
            adv_body = adv_body.child(Note::decorative(
                palette,
                t("Обычно помогает «Обновить совместимые»; если исправление только в новой мажорной версии — обновить её руками."),
            ));
            body = body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-deps-advisories"),
                "RustSec".to_owned(),
                Icon::Warning,
                adv_body,
            ));
        }

        // Совместимые обновления с crates.io — только после сетевой проверки.
        if report.online_checked {
            let mut upd_body = card_body();
            if report.updates.is_empty() {
                upd_body = upd_body.child(Note::decorative(palette, t("Всё уже на последних совместимых версиях.")));
            }
            for change in report.updates.iter().filter(|c| c.direct) {
                upd_body = upd_body.child(change_row(palette, change));
            }
            let chained: Vec<&Change> = report.updates.iter().filter(|c| !c.direct).collect();
            if !chained.is_empty() {
                upd_body = upd_body.child(Note::decorative(palette, format!("{} {}", t("По цепочке:"), chained.len())));
                for change in chained {
                    upd_body = upd_body.child(change_row(palette, change));
                }
            }
            body = body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-deps-updates"),
                t("Совместимые обновления").to_owned(),
                Icon::Hammer,
                upd_body,
            ));

            // Новые мажорные версии и то, что держат требования других пакетов.
            let held_back: Vec<&Change> = report.held.iter().filter(|c| c.compatible()).collect();
            if !report.majors().is_empty() || !held_back.is_empty() {
                let mut held_body = card_body();
                if report.majors().is_empty() {
                    held_body =
                        held_body.child(Note::decorative(palette, t("У прямых зависимостей мажорных обновлений нет.")));
                } else {
                    held_body = held_body.child(Note::decorative(
                        palette,
                        t("Сами не обновляются: API мог поменяться. Посмотрите, что нового, и поднимите руками."),
                    ));
                    for change in report.majors() {
                        held_body = held_body.child(change_row(palette, change));
                    }
                }
                if !held_back.is_empty() {
                    held_body = held_body.child(Note::decorative(
                        palette,
                        format!("{} {}", t("Держат требования других пакетов:"), held_back.len()),
                    ));
                    for change in held_back {
                        held_body = held_body.child(change_row(palette, change));
                    }
                }
                body = body.child(project_card(
                    palette,
                    ElementId::from("shell-forge-project-deps-held"),
                    t("Новые мажорные версии").to_owned(),
                    Icon::Rocket,
                    held_body,
                ));
            }
        }

        // Прямые зависимости: имя и версия из lockfile, как строки egui-вкладки.
        let mut direct_body = card_body();
        if report.direct.is_empty() {
            direct_body = direct_body.child(Note::decorative(palette, t("Прямых зависимостей не найдено.")));
        } else {
            for (name, version) in &report.direct {
                direct_body = direct_body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(div().child(name.clone()))
                        .child(Mono::decorative(palette, version.clone()).color(palette.weak)),
                );
            }
        }
        direct_body = direct_body.child(
            FieldRow::decorative(palette, t("Пакетов в Cargo.lock")).child(div().child(report.total().to_string())),
        );
        body = body.child(project_card(
            palette,
            ElementId::from("shell-forge-project-deps-direct"),
            format!("{} · {}", t("Прямые зависимости"), report.direct.len()),
            Icon::Package,
            direct_body,
        ));

        if !report.duplicates.is_empty() {
            let mut dup_body = card_body();
            for (name, versions) in &report.duplicates {
                dup_body = dup_body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(div().child(name.clone()))
                        .child(Mono::decorative(palette, versions.join(", ")).color(palette.weak)),
                );
            }
            dup_body = dup_body.child(Note::decorative(
                palette,
                t("Несколько версий одного пакета в Cargo.lock: так бывает, когда требования расходятся."),
            ));
            body = body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-deps-duplicates"),
                t("Несколько версий в Cargo.lock").to_owned(),
                Icon::Warning,
                dup_body,
            ));
        }

        if let Some(kit) = &report.kit {
            let current = kit.tag.clone().unwrap_or_else(|| format!("{} {}", t("коммит"), kit.commit));
            let mut kit_body = card_body();
            kit_body = kit_body
                .child(FieldRow::decorative(palette, t("Набор Anvil")).child(Mono::decorative(palette, current)));
            kit_body = kit_body.child(Note::decorative(palette, t("Свежесть тега набора офлайн не проверяется.")));
            body = body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-deps-kit"),
                t("Набор Anvil").to_owned(),
                Icon::Hammer,
                kit_body,
            ));
        }

        if report.online_checked {
            body.child(Note::decorative(palette, t("Обновить совместимые зависимости можно во вкладке заданий.")))
        } else {
            body.child(Note::decorative(
                palette,
                t("Обновления и уязвимости офлайн не проверяются: совместимые обновления — во вкладке заданий."),
            ))
        }
    }
}

/// Выпуск GitHub в тип магазина: разбор архивов и установка — общее ядро
/// (`anvil_core::store`), а сведения о проекте даёт поток источников.
fn store_release_of(release: &anvil_core::github::Release) -> anvil_core::store::Release {
    anvil_core::store::Release {
        tag: release.tag.clone(),
        name: release.name.clone(),
        url: release.url.clone(),
        published: release.published,
        prerelease: release.prerelease,
        draft: release.draft,
        assets: release
            .assets
            .iter()
            .map(|asset| anvil_core::store::Asset {
                name: asset.name.clone(),
                size: asset.size,
                downloads: asset.downloads,
                url: asset.url.clone(),
                api_url: asset.api_url.clone(),
            })
            .collect(),
    }
}

/// Есть ли на GitHub версия новее установленной — как `newer` egui-вкладки
/// «Установка»: локальная сборка той же версии (`0.1.0-3f89301`) не старше.
fn newer_than(installed: Option<&str>, version: &anvil_update::Version) -> bool {
    let Some(current) = installed.and_then(anvil_update::Version::parse) else { return false };
    let current = anvil_update::Version { pre: None, ..current };
    let released = anvil_update::Version { pre: None, ..version.clone() };
    released > current
}

/// Строка совпадения RustSec: вид, пакет с версией, id и что с исправлением.
fn advisory_row(palette: Palette, hit: &AdvisoryHit) -> Div {
    let (tone, kind) = match hit.informational.as_deref() {
        None => (Tone::Danger, t("уязвимость")),
        Some("unsound") => (Tone::Danger, t("небезопасно")),
        Some("unmaintained") => (Tone::Warning, t("не поддерживается")),
        Some(_) => (Tone::Neutral, t("заметка")),
    };
    let fixed = if hit.patched.is_empty() {
        t("исправления пока нет").to_owned()
    } else {
        format!("{} {}", t("исправлено:"), hit.patched.join(", "))
    };
    let text = if hit.title.is_empty() { fixed } else { format!("{} · {fixed}", hit.title) };
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Badge::decorative(palette, tone, kind))
                .child(div().child(format!("{} {}", hit.package, hit.version)))
                .child(Mono::decorative(palette, hit.id.clone()).color(palette.weak)),
        )
        .child(Note::decorative(palette, text))
}

/// Строка обновления: имя и `from → to`, как строки egui-вкладки.
fn change_row(palette: Palette, change: &Change) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .child(div().child(change.name.clone()))
        .child(Mono::decorative(palette, format!("{} → {}", change.from, change.to)).color(palette.weak))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_filter_deps_for_non_rust() {
        // Первый ряд оболочки и второй egui: у Rust двенадцать, у остальных десять.
        assert_eq!(tabs_for(true).len(), 12);
        assert!(tabs_for(true).contains(&Tab::Install));
        let non_rust = tabs_for(false);
        assert_eq!(non_rust.len(), 10);
        assert!(!non_rust.contains(&Tab::Deps));
        assert!(!non_rust.contains(&Tab::Install));
        assert_eq!(&non_rust[..SHELL_TABS.len()], &SHELL_TABS[..]);
        assert!(non_rust.contains(&Tab::Commits) && non_rust.contains(&Tab::Notes));
    }

    #[test]
    fn tab_rows_fit_narrow_window() {
        // Два ряда вместо одного: подписи (RU — самая длинная) по символам
        // с запасом на счётчики « · N» влезают в рабочую ширину 1040×640.
        let row_chars = |tabs: &[Tab]| tabs.iter().map(|tab| tab.label().chars().count()).sum::<usize>() + 4 * 3;
        assert!(row_chars(&SHELL_TABS) <= 90, "первый ряд: {}", row_chars(&SHELL_TABS));
        assert!(row_chars(&functional_tabs(true)) <= 90, "второй ряд: {}", row_chars(&functional_tabs(true)));
        assert_eq!(functional_tabs(false).len(), 6);
    }

    #[test]
    fn restore_tab_keeps_saved_visible_tab() {
        assert_eq!(restore_tab(Tab::Deps, true), Tab::Deps);
        assert_eq!(restore_tab(Tab::Jobs, false), Tab::Jobs);
        assert_eq!(restore_tab(Tab::Sources, true), Tab::Sources);
        assert_eq!(restore_tab(Tab::Commits, false), Tab::Commits);
        assert_eq!(restore_tab(Tab::Rules, true), Tab::Rules);
        assert_eq!(restore_tab(Tab::Release, false), Tab::Release);
        // Сохранённая вкладка невидима виду проекта — восстановление к сводке.
        assert_eq!(restore_tab(Tab::Deps, false), Tab::Summary);
        assert_eq!(restore_tab(Tab::Install, false), Tab::Summary);
    }

    #[test]
    fn tab_labels_carry_counts_only_when_positive() {
        assert_eq!(tab_label(Tab::Summary, true, 3, 2, 1), "Сводка");
        assert_eq!(tab_label(Tab::Sources, true, 0, 2, 1), "Источники");
        assert_eq!(tab_label(Tab::Sources, true, 3, 0, 0), "Источники · 3");
        assert_eq!(tab_label(Tab::Changes, true, 3, 0, 0), "Изменения · 3");
        assert_eq!(tab_label(Tab::Changes, true, 0, 0, 0), "Изменения");
        assert_eq!(tab_label(Tab::Deps, true, 0, 2, 0), "Зависимости · 2");
        assert_eq!(tab_label(Tab::Deps, true, 0, 0, 0), "Зависимости");
        assert_eq!(tab_label(Tab::Deps, false, 0, 2, 0), "Зависимости");
        assert_eq!(tab_label(Tab::Rules, true, 0, 0, 4), "Правила · 4");
        assert_eq!(tab_label(Tab::Rules, true, 0, 0, 0), "Правила");
        assert_eq!(tab_label(Tab::Release, true, 5, 5, 5), "Мастер выпуска");
    }

    #[test]
    fn needs_read_only_for_changed_path_not_loading() {
        let a = Path::new(r"E:\demo\lantern");
        let b = Path::new(r"E:\demo\mirage");
        assert!(needs_read(None, a, false));
        assert!(!needs_read(Some(a), a, false));
        assert!(needs_read(Some(a), b, false));
        assert!(!needs_read(Some(a), b, true), "идущее чтение второй запрос не запускает");
        assert!(!needs_read(None, a, true));
    }

    #[test]
    fn demo_data_is_invented_and_complete() {
        let data = demo_data(Path::new(r"E:\demo\lantern"));
        let meta = data.meta.expect("демо-meta собрана в памяти");
        assert_eq!(meta.version.as_deref(), Some("0.2.0"));
        assert_eq!(meta.bins.len(), 2);
        let git = data.git.expect("демо-git");
        assert_eq!(git.branch.as_deref(), Some("main"));
        assert_eq!(git.last_tag.as_deref(), Some("v0.2.0"));
        let deps = data.deps.expect("демо-зависимости");
        assert_eq!(deps.direct.len(), 2);
        assert_eq!(deps.kit.and_then(|k| k.tag).as_deref(), Some("kit-v0.3.0"));
        assert!(!data.notes.is_empty());
    }

    #[test]
    fn state_default_is_summary_unloaded() {
        let state = State::default();
        assert!(state.tabs.is_empty());
        assert!(state.path.is_none() && state.data.is_none() && !state.loading && !state.checking);
        assert!(state.git_lists_path.is_none() && state.commits.is_empty() && state.git_changes.is_empty());
        assert!(state.focus_tabs_func.is_empty() && state.uninstall_armed.is_none());
        assert_eq!(effective_tab(&state.tabs, Path::new(r"E:\demo\lantern"), true), Tab::Summary);
    }

    #[test]
    fn tab_restoration_is_per_project() {
        let lantern = Path::new(r"E:\demo\lantern");
        let mirage = Path::new(r"E:\demo\mirage");
        let iqube = Path::new(r"E:\demo\iqube");
        let mut tabs: HashMap<String, Tab> = HashMap::new();
        // Старого выбора нет — сводка; выбор запоминается за своим проектом.
        assert_eq!(effective_tab(&tabs, lantern, true), Tab::Summary);
        remember_tab(&mut tabs, lantern, Tab::Deps);
        remember_tab(&mut tabs, mirage, Tab::Sources);
        // Уход на другой проект и возврат — каждый со своей вкладкой, регистр пути не важен.
        assert_eq!(effective_tab(&tabs, mirage, true), Tab::Sources);
        assert_eq!(effective_tab(&tabs, Path::new(r"e:\DEMO\Lantern"), true), Tab::Deps);
        // Не-Rust проект: запомненная Deps невидима — пока сводка, но запись не стерта.
        remember_tab(&mut tabs, iqube, Tab::Deps);
        assert_eq!(effective_tab(&tabs, iqube, false), Tab::Summary);
        assert_eq!(tabs.get(&tab_key(iqube)), Some(&Tab::Deps), "запись пережила показ сводки");
        assert_eq!(effective_tab(&tabs, lantern, true), Tab::Deps, "чужие проекты не тронуты");
    }

    #[test]
    fn parses_egui_git_lists_and_skips_broken_lines() {
        let log = "0123abc\x1f0123abc000000000000000000000000000000\x1fDemo commit\x1fDemo\x1f1700000000\n\
                   broken line\n\
                   4567def\x1fgHI\x1fSecond\x1fAnn\x1f1700000100\n";
        let commits = parse_commits_log(log);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].hash, "0123abc");
        assert_eq!(commits[0].subject, "Demo commit");
        assert_eq!(commits[0].author, "Demo");
        assert_eq!(commits[1].time, 1_700_000_100);

        let status = "\
            # branch.head main\n\
            1 MM N... 100644 100644 100644 abc def src/main.rs\n\
            1 .A N... 100644 100644 100644 abc def src/new.rs\n\
            1 D. N... 100644 100644 100644 abc def src/gone.rs\n\
            2 R. N... 100644 100644 100644 abc def R100 src/renamed.rs\tsrc/old.rs\n\
            u UU N... 100644 100644 100644 100644 abc def ghi src/conflict.rs\n\
            ? src/untracked.rs\n\
            garbage line here\n";
        let changes = parse_status_v2(status);
        let got: Vec<(char, &str)> = changes.iter().map(|c| (c.kind, c.path.as_str())).collect();
        assert_eq!(
            got,
            [
                ('M', "src/main.rs"),
                ('A', "src/new.rs"),
                ('D', "src/gone.rs"),
                ('R', "src/renamed.rs"),
                ('U', "src/conflict.rs"),
                ('?', "src/untracked.rs"),
            ]
        );
        assert_eq!(xy_kind("AM"), 'A');
        assert_eq!(xy_kind(".D"), 'D');
        assert_eq!(xy_kind("MM"), 'M');
        assert_eq!(change_hint('M'), "изменён");
        assert_eq!(change_tone('D'), Tone::Danger);
        assert_eq!(change_tone('A'), Tone::Success);
    }

    #[test]
    fn demo_git_lists_match_demo_summary() {
        let (commits, changes) = demo_git_lists();
        let data = demo_data(Path::new(r"E:\demo\lantern"));
        assert_eq!(changes.len(), data.git.as_ref().expect("демо-git").changes);
        assert_eq!(commits.first().map(|c| c.hash.as_str()), Some("0123abc"));
        assert_eq!(commits.first().map(|c| c.subject.as_str()), Some("Demo commit"));
    }

    #[test]
    fn newer_than_ignores_local_build_suffix() {
        let v = |s: &str| anvil_update::Version::parse(s).expect("версия из теста");
        assert!(newer_than(Some("0.0.9"), &v("0.1.0")));
        assert!(!newer_than(Some("0.1.0-3f89301-dirty"), &v("0.1.0")));
        assert!(!newer_than(Some("0.1.0"), &v("0.1.0")));
        assert!(!newer_than(None, &v("0.1.0")));
        assert!(!newer_than(Some("не версия"), &v("0.1.0")));
    }

    #[test]
    fn store_release_conversion_keeps_fields() {
        let release = anvil_core::github::Release {
            tag: "v0.1.0".to_owned(),
            name: "Release".to_owned(),
            url: "https://github.com/o/r/releases/tag/v0.1.0".to_owned(),
            published: 42,
            prerelease: false,
            draft: false,
            assets: vec![anvil_core::github::Asset {
                name: "demoapp-0.1.0-windows-x64.zip".to_owned(),
                size: 10,
                downloads: 3,
                url: "https://github.com/o/r/releases/download/v0.1.0/demoapp-0.1.0-windows-x64.zip".to_owned(),
                api_url: "https://api.github.com/x".to_owned(),
            }],
        };
        let converted = store_release_of(&release);
        assert_eq!(converted.tag, "v0.1.0");
        assert_eq!(converted.assets.len(), 1);
        assert_eq!(converted.assets[0].name, release.assets[0].name);
        assert_eq!(converted.assets[0].downloads, 3);
        // Дальше — общий разбор магазина: программа по соглашению находится.
        let repo = anvil_core::store::Repo::from_slug("o/r").expect("slug из теста");
        let programs = anvil_core::store::programs(&repo, &[converted], false);
        assert!(programs.is_empty(), "без SHA256SUMS выпуска программа не предлагается");
    }

    #[test]
    fn stale_read_finish_unblocks_next_read() {
        let old = Path::new(r"E:\demo\lantern");
        let new = Path::new(r"E:\demo\mirage");
        // Читали старую папку, проект уже сменился: снимок не применяем…
        assert!(!finish_read_applies(old, Some(new)));
        assert!(!finish_read_applies(old, None));
        assert!(finish_read_applies(old, Some(Path::new(r"e:\DEMO\Lantern"))));
        // …а завершение снимает loading (безусловно, в обработчике), и новый
        // проект следующим кадром заказывает своё чтение, а не висит вечно.
        assert!(needs_read(Some(old), new, false), "после завершения чтение новой папки заказывается");
        assert!(!needs_read(Some(old), new, true), "пока чтение идёт — второго запроса нет");
    }

    #[test]
    fn same_project_ignores_case_and_slashes() {
        let a = Path::new(r"E:\demo\lantern");
        assert!(same_project(Some(a), Some(Path::new("e:/DEMO/Lantern"))));
        assert!(same_project(Some(a), Some(a)));
        assert!(!same_project(Some(a), Some(Path::new(r"E:\demo\mirage"))));
        assert!(!same_project(None, Some(a)));
        assert!(!same_project(Some(a), None));
        assert!(!same_project(None, None));
    }

    #[test]
    fn rust_fallback_only_for_own_loaded_data() {
        let lantern = Path::new(r"E:\demo\lantern");
        let mirage = Path::new(r"E:\demo\mirage");
        // Данные предыдущей папки текущему проекту вид не дают.
        assert!(!rust_data_fallback(Some(lantern), mirage, true));
        assert!(!rust_data_fallback(None, lantern, true));
        assert!(!rust_data_fallback(Some(lantern), lantern, false));
        assert!(rust_data_fallback(Some(lantern), Path::new(r"e:\DEMO\Lantern"), true));
    }

    #[test]
    fn uninstall_arm_is_bound_to_project_and_bin() {
        let lantern = PathBuf::from(r"E:\demo\lantern");
        let armed = Some((lantern.clone(), "demoapp".to_owned()));
        assert!(uninstall_armed_for(&armed, Path::new(r"e:\DEMO\Lantern"), "demoapp"));
        assert!(
            !uninstall_armed_for(&armed, Path::new(r"E:\demo\mirage"), "demoapp"),
            "другой проект — без подтверждения"
        );
        assert!(
            !uninstall_armed_for(&armed, Path::new(r"E:\demo\lantern"), "other"),
            "другой бинарник — без подтверждения"
        );
        assert!(!uninstall_armed_for(&None, Path::new(r"E:\demo\lantern"), "demoapp"));
    }

    #[test]
    fn git_read_flags_never_touch_index_or_fsmonitor() {
        assert!(GIT_READ_FLAGS.contains(&"--no-optional-locks"));
        assert!(GIT_READ_FLAGS.contains(&"core.fsmonitor=false"));
        assert!(GIT_READ_FLAGS.contains(&"core.quotepath=false"));
    }

    #[test]
    fn worktree_origin_parsing() {
        assert_eq!(parse_git_file("gitdir: ../.git/worktrees/demo\n").as_deref(), Some("../.git/worktrees/demo"));
        assert_eq!(parse_git_file("nope\n"), None);
        let config = "\
            [core]\n\trepositoryformatversion = 0\n\
            [remote \"upstream\"]\n\turl = https://github.com/other/repo.git\n\
            [remote \"origin\"]\n\turl = git@github.com:owner/demo.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";
        assert_eq!(parse_origin_url(config).as_deref(), Some("git@github.com:owner/demo.git"));
        assert_eq!(parse_origin_url("[core]\n\tbare = false\n"), None);
        let base = Path::new(r"E:\demo\wt");
        assert_eq!(resolve_against(base, "../.git/worktrees/wt"), Path::new(r"E:\demo\wt\..\.git\worktrees\wt"));
        assert_eq!(resolve_against(base, r"C:\main\.git"), Path::new(r"C:\main\.git"));
    }
}
