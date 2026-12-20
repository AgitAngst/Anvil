//! Обзор проектов Кузницы GPUI (задача 7.1 OpenSpec `migrate-anvil-desktop`):
//! сетка карточек всех проектов из `self.inputs` — как egui `ui/overview.rs`:
//! имя, вид, версия, точка и бейдж состояния, ветка git с грязью и
//! отношением к upstream, последний коммит, запущенные бинарники.
//!
//! Источники честные: входы даёт оболочка (демо — вымышленные, `--config` и
//! рабочая сессия — реальные с диска), git читается в фоне отдельным чтением
//! `git status`/`git log` (только чтение), запущенные бинарники — из снимка
//! Пульта (`snapshot.copies`), точки серверов Amber — из сводки amber-admin
//! (`anvil_core::amber::visible_servers`), бейдж CI — из `Remote` ядра.
//! CI спрашивается только по явной кнопке и только в рабочем режиме:
//! сеть — `reqwest` blocking (редиректы запрещены, адрес только
//! api.github.com, токен — `find_token` ядра); в демо вместо сети —
//! вымышленный `Remote`. Сводка Amber: настоящая — только при `can_edit()`,
//! в демо — вымышленная, в чтении — честный отказ. Отчёта RustSec и гарда
//! у GPUI-оболочки ещё нет — карточка их не выдумывает.
//!
//! Демо-пути не существуют на диске — git для них не читается
//! (`GitStatus::Unavailable`), а не «Папка не под git»: вымышленное не
//! выдаётся за прочитанное. Переход к проекту — `open_forge_project`;
//! сортировка и фильтры — состояние экрана, файлы и настройки не трогают.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anvil_core::amber::{self, Health, Server, Summary};
use anvil_core::deck::{Kind, ProjectInput, project_display_name};
use anvil_core::github::{Fetcher, Remote, Repo, RunState, Target, TokenSource, run_word};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Button, Card, Dot, EmptyState, Mono, Note, Title, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Task, Window, div, px};

use super::{ShellView, col};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Ширина карточки, от которой egui ставит ещё одну карточку в ряд.
const CARD_WIDTH: f32 = 330.0;

/// Сортировка карточек обзора.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Sort {
    /// По имени проекта (порядок egui по умолчанию — как пришли входы).
    #[default]
    Name,
    /// Сначала те, что требуют внимания: ошибка, грязь, отставание, впереди.
    Attention,
    /// По времени последнего коммита, свежие первыми.
    Recent,
}

/// Фильтр по виду проекта.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum KindFilter {
    #[default]
    All,
    Rust,
    Godot,
    Unity,
    Git,
}

impl KindFilter {
    fn allows(self, kind: Kind) -> bool {
        match self {
            KindFilter::All => true,
            KindFilter::Rust => kind == Kind::Rust,
            KindFilter::Godot => kind == Kind::Godot,
            KindFilter::Unity => kind == Kind::Unity,
            KindFilter::Git => kind == Kind::Git,
        }
    }
}

/// Фильтр по состоянию: грязные/чистые — по git, запущенные — по снимку.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum StatusFilter {
    #[default]
    All,
    Dirty,
    Clean,
    Running,
}

/// Последний коммит одной строкой, как показывает карточка egui.
#[derive(Debug, Clone, PartialEq)]
struct CommitBrief {
    hash: String,
    subject: String,
    time: i64,
}

/// Краткое состояние репозитория для карточки: ветка, upstream, счётчики.
#[derive(Debug, Clone, PartialEq)]
struct GitBrief {
    branch: Option<String>,
    upstream: Option<String>,
    /// Адрес `origin` как есть (`git remote get-url origin`) — для GitHub.
    remote: Option<String>,
    ahead: u32,
    behind: u32,
    changes: usize,
    last_tag: Option<String>,
    commit: Option<CommitBrief>,
}

impl GitBrief {
    fn dirty(&self) -> bool {
        self.changes > 0
    }
}

/// Что известно о git проекта: прочитано, не под git, не удалось, недоступно.
#[derive(Debug, Clone, PartialEq)]
enum GitStatus {
    /// Сканирование ещё не закончилось (или не запускалось).
    Pending,
    /// Прочитано: `Some` — репозиторий, `None` — папка не под git.
    Loaded(Option<GitBrief>),
    /// git ответил ошибкой — строка ошибки для карточки.
    Failed(String),
    /// Читать нельзя: папки нет на диске (вымышленное демо).
    Unavailable,
}

/// Строка обзора: вход проекта плюс прочитанное о нём.
#[derive(Debug, Clone)]
struct Row {
    input: ProjectInput,
    name: String,
    git: GitStatus,
    /// Версия для шапки карточки: движок — из входа, Rust — из `Cargo.toml`.
    version: Option<String>,
    /// Запущенные сейчас бинарники проекта (по снимку Пульта).
    running: Vec<String>,
}

impl Row {
    fn dirty(&self) -> bool {
        matches!(&self.git, GitStatus::Loaded(Some(g)) if g.dirty())
    }

    /// Чистый — git прочитан и грязи нет; не прочитанный чистым не считается.
    fn clean(&self) -> bool {
        matches!(&self.git, GitStatus::Loaded(Some(g)) if !g.dirty()) || matches!(self.git, GitStatus::Loaded(None))
    }
}

/// Состояние экрана обзора: фильтры, сортировка, строки и фоновая задача.
#[derive(Default)]
pub(super) struct State {
    sort: Sort,
    kind_filter: KindFilter,
    status_filter: StatusFilter,
    /// Строки по текущим `self.inputs`; пересобираются при смене входов.
    rows: Vec<Row>,
    /// Подпись входов, по которым построены строки: путь, вид, `no_git`.
    sig: Vec<(PathBuf, Kind, bool)>,
    /// Идёт фоновое чтение git.
    loading: bool,
    /// Ручка фоновой задачи: замена отменяет доставку устаревшего результата.
    task: Option<Task<()>>,
    /// Идёт явный запрос CI (только кнопка «Спросить CI» в рабочем режиме).
    ci_loading: bool,
    /// Ручка фоновой задачи CI: замена задачи отменяет устаревший результат.
    ci_task: Option<Task<()>>,
    /// Сведения GitHub по проекту, спрошенные явным запросом (или демо).
    ci_remotes: HashMap<PathBuf, Remote>,
    /// Откуда взяли токен при последнем запросе — подпись под кнопкой.
    ci_source: Option<TokenSource>,
    /// Наблюдение за файлом сводки Amber (ядро читает не чаще раза в 3 с;
    /// вызывается только при `can_edit()` вне демо).
    amber_watch: amber::Watch,
    /// Ручки фокуса контролов и карточек по ключу (создаются один раз).
    focus: HashMap<String, FocusHandle>,
}

/// Разобрать `git status --porcelain=v2 --branch`: ветка, upstream, ahead/behind
/// и число изменённых строк (строка `# …` — заголовок, прочие — изменения).
fn parse_status(text: &str) -> GitBrief {
    let mut brief = GitBrief {
        branch: None,
        upstream: None,
        remote: None,
        ahead: 0,
        behind: 0,
        changes: 0,
        last_tag: None,
        commit: None,
    };
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            brief.branch = (head.trim() != "(detached)").then(|| head.trim().to_owned());
        } else if let Some(up) = line.strip_prefix("# branch.upstream ") {
            brief.upstream = Some(up.trim().to_owned());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            for part in ab.split_whitespace() {
                if let Some(n) = part.strip_prefix('+') {
                    brief.ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = part.strip_prefix('-') {
                    brief.behind = n.parse().unwrap_or(0);
                }
            }
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            brief.changes += 1;
        }
    }
    brief
}

/// Первая строка `git log -1 --format=%h%x1f%s%x1f%ct`.
fn parse_log_first(text: &str) -> Option<CommitBrief> {
    let line = text.lines().next()?;
    let mut fields = line.split('\x1f');
    Some(CommitBrief {
        hash: fields.next()?.trim().to_owned(),
        subject: fields.next().unwrap_or_default().to_owned(),
        time: fields.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0),
    })
}

/// Версия пакета из текста `Cargo.toml`: `version = "…"` в секции `[package]`
/// (workspace-вариант с `version.workspace` — не ours, честно `None`).
fn cargo_version(text: &str) -> Option<String> {
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line.trim_matches(|c| c == '[' || c == ']') == "package";
            continue;
        }
        if in_package && let Some(rest) = line.strip_prefix("version") {
            let rest = rest.trim_start();
            if let Some(value) = rest.strip_prefix('=').map(str::trim) {
                let value = value.trim_matches('"');
                let plain = !value.is_empty() && value.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-');
                return plain.then(|| value.to_owned());
            }
        }
    }
    None
}

/// Запустить git в папке проекта; ошибка — последняя непустая строка stderr.
fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotepath=false", "-c", "color.ui=never"])
        .args(args.iter().copied())
        .current_dir(dir)
        .stdin(Stdio::null())
        .env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let output = cmd.output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr.lines().rev().find(|l| !l.trim().is_empty()).map(str::trim).unwrap_or("git");
        let line =
            if line.chars().count() > 200 { line.chars().take(200).collect::<String>() } else { line.to_owned() };
        return Err(line);
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Прочитать git одного проекта (фоново): статус, последний коммит, тег,
/// версия `Cargo.toml`. Папка не под git, отсутствующая папка и `no_git`
/// из входа не запускают git вовсе.
fn read_project(input: &ProjectInput) -> (GitStatus, Option<String>) {
    let dir = &input.path;
    let cargo = (input.kind == Kind::Rust)
        .then(|| std::fs::read_to_string(dir.join("Cargo.toml")).ok().and_then(|s| cargo_version(&s)))
        .flatten();
    if input.no_git || !dir.join(".git").exists() {
        if !dir.is_dir() && !input.no_git {
            return (GitStatus::Unavailable, cargo);
        }
        return (GitStatus::Loaded(None), cargo);
    }
    let status = match run_git(dir, &["status", "--porcelain=v2", "--branch"]) {
        Ok(text) => text,
        Err(error) => return (GitStatus::Failed(error), cargo),
    };
    let mut brief = parse_status(&status);
    brief.commit = run_git(dir, &["log", "-1", "--format=%h%x1f%s%x1f%ct"]).ok().and_then(|s| parse_log_first(&s));
    brief.remote =
        run_git(dir, &["remote", "get-url", "origin"]).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    brief.last_tag = run_git(dir, &["describe", "--tags", "--abbrev=0", "--match", "v[0-9]*"])
        .or_else(|_| run_git(dir, &["describe", "--tags", "--abbrev=0"]))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    (GitStatus::Loaded(Some(brief)), cargo)
}

/// Упал ли последний прогон CI — как `failed` в egui (`ui/github.rs`).
fn ci_failed(remote: Option<&Remote>) -> bool {
    remote.and_then(Remote::latest).is_some_and(|r| r.state == RunState::Failure)
}

/// Точка и бейдж проекта — подмножество egui `sidebar::status` из того, что
/// GPUI-оболочка реально читает: ошибка git, упавший CI, грязь, отставание,
/// впереди, без origin. RustSec и гарда здесь нет — их веток нет и в бейдже.
fn status_of(row: &Row, remote: Option<&Remote>) -> (Tone, Option<(String, Tone)>) {
    if matches!(row.git, GitStatus::Failed(_)) {
        return (Tone::Danger, Some((t("ошибка git").to_owned(), Tone::Danger)));
    }
    if ci_failed(remote) {
        return (Tone::Danger, Some(("CI".to_owned(), Tone::Danger)));
    }
    match &row.git {
        GitStatus::Failed(_) => (Tone::Danger, Some((t("ошибка git").to_owned(), Tone::Danger))),
        GitStatus::Loaded(None) => (Tone::Neutral, Some((t("без git").to_owned(), Tone::Neutral))),
        GitStatus::Loaded(Some(git)) => {
            if git.dirty() {
                return (
                    Tone::Warning,
                    Some((
                        anvil_core::i18n::count(git.changes, ["файл", "файла", "файлов"], ["file", "files"]),
                        Tone::Warning,
                    )),
                );
            }
            if git.behind > 0 {
                return (Tone::Warning, Some((format!("↓{}", git.behind), Tone::Warning)));
            }
            if git.ahead > 0 {
                return (Tone::Accent, Some((format!("↑{}", git.ahead), Tone::Accent)));
            }
            if git.upstream.is_none() {
                return (Tone::Neutral, Some((t("без origin").to_owned(), Tone::Neutral)));
            }
            (Tone::Success, None)
        }
        GitStatus::Pending | GitStatus::Unavailable => (Tone::Neutral, None),
    }
}

/// Ранг внимания для сортировки: ошибка раньше грязи, чисто — последним.
fn attention_rank(tone: Tone) -> u8 {
    match tone {
        Tone::Danger => 0,
        Tone::Warning => 1,
        Tone::Accent => 2,
        Tone::Neutral => 3,
        Tone::Success => 4,
    }
}

/// Диалог сортировки строк на месте, без касания исходного порядка входов.
fn sort_rows(rows: &mut [Row], sort: Sort, remotes: &HashMap<PathBuf, Remote>) {
    match sort {
        Sort::Name => rows.sort_by(|a, b| {
            a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.input.path.cmp(&b.input.path))
        }),
        Sort::Attention => rows.sort_by(|a, b| {
            attention_rank(status_of(a, remotes.get(&a.input.path)).0)
                .cmp(&attention_rank(status_of(b, remotes.get(&b.input.path)).0))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        Sort::Recent => rows.sort_by(|a, b| {
            let time = |r: &Row| match &r.git {
                GitStatus::Loaded(Some(g)) => g.commit.as_ref().map_or(0, |c| c.time),
                _ => 0,
            };
            time(b).cmp(&time(a)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
    }
}

/// Подходит ли строка под фильтры экрана.
fn row_matches(row: &Row, kind: KindFilter, status: StatusFilter) -> bool {
    if !kind.allows(row.input.kind) {
        return false;
    }
    match status {
        StatusFilter::All => true,
        StatusFilter::Dirty => row.dirty(),
        StatusFilter::Clean => row.clean(),
        StatusFilter::Running => !row.running.is_empty(),
    }
}

/// Версия шапки карточки из входа: движок — `Godot 4.7`/`Unity …`, Rust —
/// прочитанная в фоне версия пакета, иначе последний тег репозитория.
fn row_version(row: &Row) -> Option<String> {
    if let Some(Some(v)) = &row.input.engine_version {
        return Some(v.clone());
    }
    if let Some(version) = &row.version {
        return Some(version.clone());
    }
    match &row.git {
        GitStatus::Loaded(Some(g)) => g.last_tag.clone(),
        _ => None,
    }
}

/// Подпись входов целиком: смена любого поля требует перестройки строк.
fn signature(inputs: &[ProjectInput]) -> Vec<(PathBuf, Kind, bool)> {
    inputs.iter().map(|i| (i.path.clone(), i.kind, i.no_git)).collect()
}

/// Перестроить строки по входам, сохранив уже прочитанный git по пути проекта.
/// Запущенные бинарники пересчитываются по снимку Пульта каждый раз.
fn sync_rows(rows: &mut Vec<Row>, inputs: &[ProjectInput], running_bins: &HashSet<String>) {
    let mut next: Vec<Row> = Vec::with_capacity(inputs.len());
    for input in inputs {
        let kept = rows.iter().find(|r| r.input.path == input.path);
        let running: Vec<String> =
            input.bins.iter().flatten().filter(|b| running_bins.contains(&b.name)).map(|b| b.name.clone()).collect();
        next.push(Row {
            name: project_display_name(&input.path),
            git: kept.map_or(GitStatus::Pending, |r| r.git.clone()),
            version: kept.and_then(|r| r.version.clone()),
            running,
            input: input.clone(),
        });
    }
    *rows = next;
}

/// Репозиторий GitHub из адреса `origin` как его пишет git: https, ssh и
/// токенные формы (`git@github.com:o/n.git`, `ssh://git@github.com/o/n`,
/// `https://token@github.com/o/n`) — тот же разбор, что `github_url` в egui.
fn repo_from_remote(url: &str) -> Option<Repo> {
    let rest = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .or_else(|| url.strip_prefix("https://github.com/"))
        .or_else(|| url.split_once("@github.com/").map(|(_, r)| r))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    Repo::from_slug(rest)
}

/// Цели запроса CI: проекты с прочитанным git и GitHub-адресом `origin`.
/// Ветка — текущая из git; без неё ядро смотрит прогоны без фильтра ветки.
fn ci_targets(rows: &[Row]) -> Vec<(PathBuf, Target)> {
    rows.iter()
        .filter_map(|row| {
            let git = match &row.git {
                GitStatus::Loaded(Some(git)) => git,
                _ => return None,
            };
            let repo = git.remote.as_deref().and_then(repo_from_remote)?;
            Some((
                row.input.path.clone(),
                Target { path: row.input.path.clone(), repo, branch: git.branch.clone(), releases: None },
            ))
        })
        .collect()
}

/// Спросить ядро о каждой цели подменным источником ответов (сеть даёт
/// вызывающий [`Fetcher`], разбор и сборку `Remote` — ядро).
fn fetch_ci(targets: &[(PathBuf, Target)], fetcher: &dyn Fetcher, now: i64) -> Vec<(PathBuf, Remote)> {
    targets.iter().map(|(path, target)| (path.clone(), anvil_core::github::remote(fetcher, target, now))).collect()
}

/// Сеть обзора для ядра: только `https://api.github.com`, редиректы запрещены
/// (токен утекать на чужие адреса не должен), таймаут 20 с. Токен хранится
/// для заголовка и нигде не пишется в ошибки (`without_url` в `send`).
struct OverviewFetcher {
    client: Option<reqwest::blocking::Client>,
    token: Option<String>,
}

impl OverviewFetcher {
    fn new(token: Option<String>) -> Self {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("anvil-gpui/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .build()
            .ok();
        Self { client, token }
    }
}

impl Fetcher for OverviewFetcher {
    fn get(&self, path: &str) -> Result<(serde_json::Value, Option<u32>), String> {
        // Только относительные пути API: абсолютный адрес или чужой хост
        // сюда попасть не должен по построению вызывающих (ядро строит пути).
        if !path.starts_with('/') || path.contains("://") {
            return Err("bad API path".to_owned());
        }
        let http = self.client.as_ref().ok_or("HTTP client is unavailable")?;
        let mut request = http
            .get(format!("https://api.github.com{path}"))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = request.send().map_err(|e| e.without_url().to_string())?;
        let status = response.status();
        let remaining =
            response.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
        if status.is_success() {
            return response
                .json::<serde_json::Value>()
                .map(|v| (v, remaining))
                .map_err(|e| e.without_url().to_string());
        }
        Err(match status.as_u16() {
            401 => "401: token rejected".to_owned(),
            403 | 429 if remaining == Some(0) => "rate limit".to_owned(),
            404 => "404: not visible (private repository without a token?)".to_owned(),
            code => format!("HTTP {code}"),
        })
    }
}

/// Подпись источника токена под кнопкой CI — откуда пришёл токен запроса.
fn token_source_word(source: TokenSource) -> &'static str {
    match source {
        TokenSource::Keyring => t("свой токен"),
        TokenSource::Git => t("токен git"),
        TokenSource::None => t("без токена"),
    }
}

/// Тон бейджа прогона — как `run_tone` в egui (`ui/github.rs`).
fn run_tone(state: RunState) -> Tone {
    match state {
        RunState::Success => Tone::Success,
        RunState::Failure => Tone::Danger,
        RunState::Running | RunState::Queued => Tone::Accent,
        RunState::Cancelled | RunState::Other => Tone::Neutral,
    }
}

/// Вымышленные сведения GitHub для демо: один прогон, без сети и токена.
/// Mirage честно «упал», остальные «прошли» — обе ветки бейджа видны.
fn demo_remote(path: &Path, now: i64) -> Remote {
    let failed = path.to_string_lossy().to_lowercase().contains("mirage");
    Remote {
        runs: vec![anvil_core::github::CiRun {
            id: 1,
            workflow: "CI".to_owned(),
            number: 7,
            state: if failed { RunState::Failure } else { RunState::Success },
            head_sha: "demo0000".to_owned(),
            title: "demo".to_owned(),
            url: String::new(),
            updated: now - 600,
            failed_jobs: vec![],
        }],
        releases: vec![],
        checked: now,
        error: None,
        releases_from: None,
        private: Some(false),
    }
}

/// Вымышленная сводка Amber для демо (как в спецкарточке): два сервера,
/// один работает, второй недоступен; настоящие машины демо не видит.
fn demo_amber_summary(now: i64) -> Summary {
    Summary {
        checked_at: now - 300,
        servers: vec![
            Server {
                name: "demo-home".to_owned(),
                health: "up".to_owned(),
                version: Some("0.3.0".to_owned()),
                members: Some(5),
                online: Some(2),
            },
            Server {
                name: "demo-spare".to_owned(),
                health: "unreachable".to_owned(),
                version: None,
                members: None,
                online: None,
            },
        ],
    }
}

/// Подходит ли вход проекта точкам Amber: Rust-проект, у которого виден
/// бинарник amber-admin (как `has_admin` в egui по `meta().bins`).
fn project_has_admin(input: &ProjectInput) -> bool {
    input.kind == Kind::Rust && input.bins.as_ref().is_some_and(|bins| bins.iter().any(|bin| bin.name == amber::ADMIN))
}

/// Что карточка покажет про Amber: четыре ветки `ui/amber.rs` плюс гейт
/// режима — настоящая сводка читается только при `can_edit()` вне демо.
#[derive(Debug, PartialEq)]
enum AmberView {
    /// У проекта нет amber-admin — строки нет вовсе, как в egui.
    Hidden,
    /// Сводка запрещена режимом (чтение без рабочей сессии и не демо).
    Gated,
    /// Сводки ещё нет: amber-admin на этой машине серверы не проверял.
    Missing,
    /// Сводка не читается: текст ошибки — из чтения файла, как есть.
    Unreadable(String),
    /// Сводка прочитана, серверов в ней нет.
    Empty,
    /// Сводка прочитана: точки серверов и «проверено … назад».
    Ready { servers: Vec<Server>, checked_at: i64 },
}

fn amber_view(summary: &Option<Result<Summary, String>>, has_admin: bool, gated: bool) -> AmberView {
    if !has_admin {
        return AmberView::Hidden;
    }
    if gated {
        return AmberView::Gated;
    }
    match summary {
        None => AmberView::Missing,
        Some(Err(error)) => AmberView::Unreadable(error.clone()),
        Some(Ok(found)) => {
            // Серверы — только через общую видимость ядра (`visible_servers`).
            let ok: Result<Summary, String> = Ok(found.clone());
            let servers = amber::visible_servers(Some(&ok), true);
            if servers.is_empty() {
                AmberView::Empty
            } else {
                AmberView::Ready { servers, checked_at: found.checked_at }
            }
        }
    }
}

/// Тон точки и слова состояния сервера — как `health` в egui-карточке Amber,
/// поверх общей классификации ядра.
fn amber_health(code: &str) -> (Tone, &'static str) {
    match Health::classify(code) {
        Health::Up => (Tone::Success, t("работает")),
        Health::Down => (Tone::Danger, t("служба остановлена")),
        Health::Unreachable => (Tone::Danger, t("недоступен")),
        Health::Bare => (Tone::Neutral, t("Amber не стоит")),
        Health::Unknown => (Tone::Neutral, t("не проверен")),
    }
}

impl ShellView {
    /// Ручка фокуса контролов обзора по ключу: создаётся один раз и кэшируется.
    fn forge_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_overview.focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Сегменты контрола: по одной ручке на вариант.
    fn forge_seg_focuses(&mut self, cx: &mut Context<Self>, prefix: &str, count: usize) -> Vec<FocusHandle> {
        (0..count).map(|n| self.forge_focus(cx, &format!("{prefix}-{n}"))).collect()
    }

    /// Фоновое чтение git по всем входам. Замена `task` отменяет доставку
    /// устаревшего снимка; результат применяется по пути проекта.
    fn forge_start_scan(&mut self, cx: &mut Context<Self>) {
        if self.demo_mode() {
            for row in &mut self.forge_overview.rows {
                row.git = GitStatus::Unavailable;
            }
            return;
        }
        let inputs: Vec<ProjectInput> = self.forge_overview.rows.iter().map(|row| row.input.clone()).collect();
        if inputs.is_empty() {
            self.forge_overview.loading = false;
            return;
        }
        for row in &mut self.forge_overview.rows {
            row.git = GitStatus::Pending;
        }
        self.forge_overview.loading = true;
        let scan = cx
            .background_executor()
            .spawn(async move { inputs.iter().map(|i| (i.path.clone(), read_project(i))).collect::<Vec<_>>() });
        self.forge_overview.task = Some(cx.spawn(async move |this, cx| {
            let results = scan.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_overview.task = None;
                this.forge_overview.loading = false;
                for (path, (git, version)) in results {
                    if let Some(row) = this.forge_overview.rows.iter_mut().find(|r| r.input.path == path) {
                        row.git = git;
                        if version.is_some() {
                            row.version = version;
                        }
                    }
                }
                cx.notify();
            });
        }));
    }

    /// Спросить CI по всем проектам с GitHub-remote — только по этой кнопке.
    /// Строгий гейт: сеть и токен только при `can_edit()`; в демо — те же
    /// бейджи, но вымышленные и без сети вовсе. В чтении — отказ молча
    /// (кнопка отключена, метод повторно проверяет).
    fn forge_start_ci(&mut self, cx: &mut Context<Self>) {
        if self.forge_overview.ci_loading {
            return;
        }
        if self.demo_mode() {
            let now = anvil_core::i18n::now();
            let paths: Vec<PathBuf> = self.forge_overview.rows.iter().map(|r| r.input.path.clone()).collect();
            for path in paths {
                self.forge_overview.ci_remotes.insert(path.clone(), demo_remote(&path, now));
            }
            self.forge_overview.ci_source = Some(TokenSource::None);
            cx.notify();
            return;
        }
        if !self.can_edit() {
            return;
        }
        let targets = ci_targets(&self.forge_overview.rows);
        if targets.is_empty() {
            return;
        }
        self.forge_overview.ci_loading = true;
        // Токен и сеть — целиком в фоне: `find_token` может ходить в
        // хранилище/credential git, reqwest blocking — в api.github.com.
        let read = cx.background_executor().spawn(async move {
            let (token, source) = anvil_core::github::find_token();
            let fetcher = OverviewFetcher::new(token);
            let results = fetch_ci(&targets, &fetcher, anvil_core::i18n::now());
            (results, source)
        });
        self.forge_overview.ci_task = Some(cx.spawn(async move |this, cx| {
            let (results, source) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_overview.ci_task = None;
                this.forge_overview.ci_loading = false;
                this.forge_overview.ci_source = Some(source);
                for (path, remote) in results {
                    this.forge_overview.ci_remotes.insert(path, remote);
                }
                cx.notify();
            });
        }));
    }

    /// Сводка Amber для карточек: настоящая — только при `can_edit()` вне
    /// демо (локальное чтение файла amber-admin), в демо — вымышленная,
    /// в чтении — `None` (карточка покажет гейт режима, а файл не тронут).
    fn forge_amber_summary(&mut self) -> Option<Result<Summary, String>> {
        if self.demo_mode() {
            Some(Ok(demo_amber_summary(anvil_core::i18n::now())))
        } else if self.can_edit() {
            self.forge_overview.amber_watch.get().cloned()
        } else {
            None
        }
    }

    /// Экран обзора Кузницы (`Ctrl+0`): заголовок со счётчиком, сортировка,
    /// фильтры по виду и состоянию, карточки проектов. Карточка и кнопка
    /// «Открыть» ведут в карточку проекта (`open_forge_project`).
    pub(super) fn forge_overview(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        // Строки — по всем входам; входы сменились (перечитано) — перестроить
        // и перечитать git в фоне. Сканирование не дублируется, пока идёт.
        let inputs: Vec<_> = self
            .inputs
            .iter()
            .filter(|i| !self.config.hidden.iter().any(|h| super::same_path(h, &i.path)))
            .cloned()
            .collect();
        let sig = signature(&inputs);
        let stale = sig != self.forge_overview.sig;
        if stale {
            let running_bins: HashSet<String> = self
                .snapshot
                .copies
                .iter()
                .filter(|(_, copies)| !copies.is_empty())
                .map(|(bin, _)| bin.clone())
                .collect();
            sync_rows(&mut self.forge_overview.rows, &inputs, &running_bins);
            self.forge_overview.sig = sig;
        }
        let needs_scan = stale
            || (self.forge_overview.rows.iter().any(|r| r.git == GitStatus::Pending)
                && self.forge_overview.task.is_none()
                && !self.forge_overview.rows.is_empty());
        if needs_scan {
            self.forge_start_scan(cx);
        }

        let editable = self.can_edit();
        let demo = self.demo_mode();
        let ci_loading = self.forge_overview.ci_loading;
        let total = self.forge_overview.rows.len();
        let (sort, kind_filter, status_filter, loading) = (
            self.forge_overview.sort,
            self.forge_overview.kind_filter,
            self.forge_overview.status_filter,
            self.forge_overview.loading,
        );

        let mut page = Self::page_base(palette).text_color(col(palette.text));
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(Title::decorative(palette, t("Обзор").to_owned()))
            .child(Note::decorative(
                palette,
                anvil_core::i18n::count(total, ["проект", "проекта", "проектов"], ["project", "projects"]),
            ));
        page = page.child(header);
        if !editable {
            // Обзор только читает: навигация и фильтры тут не «рабочие
            // операции», но страница обязана честно сказать о режиме.
            page = page.child(Note::decorative(palette, t("данные только для чтения: запуск и сохранение отключены")));
        }
        if loading {
            page = page.child(Note::decorative(palette, t("Читаем состояние проектов…")));
        }
        if ci_loading {
            page = page.child(Note::decorative(palette, t("Спрашиваем CI на GitHub…")));
        } else if let Some(source) = self.forge_overview.ci_source {
            page = page.child(Note::decorative(palette, format!("CI · {}", token_source_word(source))));
        }

        // Сортировка и фильтры: сегменты набора, выбор хранит состояние экрана.
        let sort_focuses = self.forge_seg_focuses(cx, "sort", 3);
        let kind_focuses = self.forge_seg_focuses(cx, "kind", 5);
        let status_focuses = self.forge_seg_focuses(cx, "status", 4);
        let refresh_focus = self.forge_focus(cx, "refresh");
        let controls = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap(px(sizes::GAP_X))
            .child(
                Segmented::new(
                    palette,
                    "shell-forge-overview-sort",
                    t("Сортировка"),
                    vec![
                        SegmentedOption::new(Sort::Name, t("по имени")),
                        SegmentedOption::new(Sort::Attention, t("сначала с изменениями")),
                        SegmentedOption::new(Sort::Recent, t("по последнему коммиту")),
                    ],
                    sort,
                )
                .focus_handles(sort_focuses)
                .on_change(cx, |this, value, _w, cx| {
                    this.forge_overview.sort = value;
                    cx.notify();
                }),
            )
            .child(
                Segmented::new(
                    palette,
                    "shell-forge-overview-kind",
                    t("Вид проекта"),
                    vec![
                        SegmentedOption::new(KindFilter::All, t("Все")),
                        SegmentedOption::new(KindFilter::Rust, Kind::Rust.label()),
                        SegmentedOption::new(KindFilter::Godot, Kind::Godot.label()),
                        SegmentedOption::new(KindFilter::Unity, Kind::Unity.label()),
                        SegmentedOption::new(KindFilter::Git, Kind::Git.label()),
                    ],
                    kind_filter,
                )
                .focus_handles(kind_focuses)
                .on_change(cx, |this, value, _w, cx| {
                    this.forge_overview.kind_filter = value;
                    cx.notify();
                }),
            )
            .child(
                Segmented::new(
                    palette,
                    "shell-forge-overview-status",
                    t("Состояние"),
                    vec![
                        SegmentedOption::new(StatusFilter::All, t("Все")),
                        SegmentedOption::new(StatusFilter::Dirty, t("Только грязные")),
                        SegmentedOption::new(StatusFilter::Clean, t("Без изменений")),
                        SegmentedOption::new(StatusFilter::Running, t("Только запущенные")),
                    ],
                    status_filter,
                )
                .focus_handles(status_focuses)
                .on_change(cx, |this, value, _w, cx| {
                    this.forge_overview.status_filter = value;
                    cx.notify();
                }),
            )
            .child(
                Button::secondary(palette, "shell-forge-overview-refresh", t("Обновить"))
                    .disabled(loading)
                    .focus(refresh_focus)
                    .on_click(cx, |this, _w, cx| {
                        this.forge_start_scan(cx);
                        cx.notify();
                    }),
            )
            .child(
                Button::secondary(palette, "shell-forge-overview-ci", t("Спросить CI"))
                    .disabled(ci_loading || (!editable && !demo))
                    .focus(self.forge_focus(cx, "ci"))
                    .on_click(cx, |this, _w, cx| {
                        this.forge_start_ci(cx);
                    }),
            );
        page = page.child(controls);

        if total == 0 {
            page = page.child(
                EmptyState::new(
                    palette,
                    "shell-forge-overview-empty",
                    t("Обзор проектов"),
                    Icon::Tiles,
                    t("Проектов не видно"),
                )
                .text(t("Добавьте папку с проектами в настройках.")),
            );
            return page;
        }

        // Видимые строки: фильтр, затем сортировка копии для отображения.
        let mut visible: Vec<Row> =
            self.forge_overview.rows.iter().filter(|r| row_matches(r, kind_filter, status_filter)).cloned().collect();
        sort_rows(&mut visible, sort, &self.forge_overview.ci_remotes);
        let shown = visible.len();
        page = page.child(Note::decorative(palette, format!("{} {shown} {} {total}", t("Показано"), t("из"))));

        if visible.is_empty() {
            page = page.child(
                EmptyState::new(
                    palette,
                    "shell-forge-overview-filtered",
                    t("Обзор проектов"),
                    Icon::Search,
                    t("По этим фильтрам ничего нет"),
                )
                .text(t("Ослабьте фильтр — проекты все на месте, просто скрыты.")),
            );
            let reset_focus = self.forge_focus(cx, "reset-filters");
            page = page.child(
                Button::secondary(palette, "shell-forge-overview-reset", t("Сбросить фильтры"))
                    .focus(reset_focus)
                    .on_click(cx, |this, _w, cx| {
                        this.forge_overview.kind_filter = KindFilter::All;
                        this.forge_overview.status_filter = StatusFilter::All;
                        cx.notify();
                    }),
            );
            return page;
        }

        // Сводка Amber одна на все карточки; гейт — чтение вне демо.
        let amber_summary = self.forge_amber_summary();
        let amber_gated = !editable && !demo;
        // Сетка карточек: ширина как в egui, ряды ставит flex_wrap оболочки.
        let mut grid = div().flex().flex_row().flex_wrap().gap(px(sizes::GAP_CARDS));
        for (index, row) in visible.iter().enumerate() {
            let focus = self.forge_focus(cx, &format!("open-{}", row.input.path.to_string_lossy()));
            let amber = amber_view(&amber_summary, project_has_admin(&row.input), amber_gated);
            grid = grid.child(
                div().w(px(CARD_WIDTH)).flex_none().child(self.forge_card(palette, row, index, focus, &amber, cx)),
            );
        }
        page.child(grid)
    }

    /// Карточка проекта обзора: шапка со статусом, git, коммит, запущенное,
    /// путь и переход в Кузницу. Клик по карточке и кнопка делают одно.
    fn forge_card(
        &self,
        palette: Palette,
        row: &Row,
        index: usize,
        focus: FocusHandle,
        amber: &AmberView,
        cx: &mut Context<Self>,
    ) -> Div {
        let remote = self.forge_overview.ci_remotes.get(&row.input.path);
        let demo = self.demo_mode();
        let (tone, trailing) = status_of(row, remote);
        let mut head = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(Dot::decorative(palette, tone))
            .child(Title::at(palette, ElementId::named_usize("shell-forge-card-title", index), row.name.clone()));
        if let Some(version) = row_version(row) {
            head = head.child(Mono::decorative(palette, format!("v{version}")));
        }
        if row.input.kind != Kind::Rust {
            head = head.child(Badge::decorative(palette, Tone::Accent, row.input.kind.label()));
        }
        if let Some((text, tone)) = &trailing {
            head = head.child(div().flex_1()).child(Badge::decorative(palette, *tone, text.clone()));
        }
        if let Some(run) = remote.and_then(Remote::latest) {
            if trailing.is_none() {
                head = head.child(div().flex_1());
            }
            head =
                head.child(Badge::decorative(palette, run_tone(run.state), format!("CI {}", t(run_word(run.state)))));
        }

        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y)).child(head);
        match &row.git {
            GitStatus::Loaded(Some(git)) => {
                let branch = git.branch.as_deref().unwrap_or("HEAD");
                let mut line = format!("{branch} · ");
                line.push_str(&if git.dirty() {
                    anvil_core::i18n::count(git.changes, ["изменение", "изменения", "изменений"], ["change", "changes"])
                } else {
                    t("чисто").to_owned()
                });
                if git.upstream.is_some() {
                    line.push_str(&format!(" · ↑{} ↓{}", git.ahead, git.behind));
                }
                body = body.child(Mono::decorative(palette, line));
                if let Some(commit) = &git.commit {
                    body = body.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .child(Mono::decorative(palette, commit.hash.clone()))
                            .child(Note::decorative(palette, commit.subject.clone()))
                            .child(div().flex_1())
                            .child(Note::decorative(palette, anvil_core::i18n::ago(commit.time))),
                    );
                }
            }
            GitStatus::Loaded(None) => {
                body = body.child(Note::decorative(palette, t("Папка не под git.")));
            }
            GitStatus::Failed(error) => {
                body = body.child(Note::decorative(palette, format!("{}: {error}", t("ошибка git"))));
            }
            GitStatus::Pending => {
                body = body.child(Note::decorative(palette, t("git ещё не прочитан")));
            }
            GitStatus::Unavailable => {
                body = body.child(Note::decorative(palette, t("состояние git недоступно")));
            }
        }
        if !row.running.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(Dot::decorative(palette, Tone::Success))
                    .child(Note::decorative(palette, format!("{}: {}", t("запущен"), row.running.join(", ")))),
            );
        }
        if let Some(error) = remote.and_then(|r| r.error.as_ref()) {
            body = body.child(Note::decorative(palette, format!("CI: {error}")));
        }
        match amber {
            AmberView::Hidden => {}
            AmberView::Gated => {
                body = body.child(Note::decorative(palette, t("сводка Amber — в рабочем режиме")));
            }
            AmberView::Missing => {
                body = body.child(Note::decorative(palette, t("сводки нет — проверьте серверы в amber-admin")));
            }
            AmberView::Unreadable(error) => {
                body = body.child(Note::decorative(palette, format!("{}: {error}", t("сводка не читается"))));
            }
            AmberView::Empty => {
                body = body.child(Note::decorative(palette, t("серверов в amber-admin нет")));
            }
            AmberView::Ready { servers, checked_at } => {
                let mut dots = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
                dots = dots.child(Note::decorative(palette, t("Серверы Amber")));
                for server in servers {
                    let (tone, state) = amber_health(&server.health);
                    dots = dots.child(Dot::decorative(palette, tone));
                    dots = dots.child(Note::decorative(palette, format!("{}: {}", amber::label(&server.name), state)));
                }
                dots = dots.child(div().flex_1());
                dots = dots.child(Note::decorative(
                    palette,
                    format!("{} {}", t("проверено"), anvil_core::i18n::ago(*checked_at)),
                ));
                body = body.child(dots);
                if demo {
                    body = body.child(Note::decorative(palette, t("Демо: сводка вымышлена, серверы не проверяются")));
                }
            }
        }
        body = body.child(Mono::decorative(palette, row.input.path.display().to_string()));

        let path = row.input.path.clone();
        let open_path = path.clone();
        body = body.child(
            div().flex().flex_row().justify_end().child(
                Button::ghost_at(palette, ElementId::named_usize("shell-forge-overview-open", index), t("Открыть"))
                    .focus(focus)
                    .on_click(cx, move |this, _w, cx| {
                        this.open_forge_project(open_path.clone(), cx);
                    }),
            ),
        );

        let card = Card::at(palette, ElementId::named_usize("shell-forge-card", index), row.name.clone()).child(body);
        let click_path = path.clone();
        div().child(
            div()
                .id(ElementId::named_usize("shell-forge-card-hit", index))
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    this.open_forge_project(click_path.clone(), cx);
                }))
                .child(card),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::deck::BinInput;

    fn input(path: &str, kind: Kind) -> ProjectInput {
        ProjectInput {
            path: PathBuf::from(path),
            kind,
            bins: (kind == Kind::Rust).then(|| {
                vec![BinInput { name: "demo".into(), gui: true, role_hint: None, name_hint: None, hidden: false }]
            }),
            engine_version: (kind == Kind::Godot).then(|| Some("4.7".into())),
            no_git: false,
            icon_name: None,
        }
    }

    fn git(changes: usize, ahead: u32, behind: u32, upstream: bool, time: i64) -> GitStatus {
        GitStatus::Loaded(Some(GitBrief {
            branch: Some("main".into()),
            upstream: upstream.then(|| "origin/main".to_owned()),
            remote: None,
            ahead,
            behind,
            changes,
            last_tag: None,
            commit: Some(CommitBrief { hash: "abc1234".into(), subject: "работа".into(), time }),
        }))
    }

    fn row(path: &str, kind: Kind, git: GitStatus) -> Row {
        Row {
            input: input(path, kind),
            name: project_display_name(Path::new(path)),
            git,
            version: None,
            running: vec![],
        }
    }

    #[test]
    fn status_v2_parsed_and_dirty_counted() {
        let text = "\
# branch.oid 451da94
# branch.head main
# branch.upstream origin/main
# branch.ab +2 -1
1 .M N... 100644 100644 100644 aaa bbb src/main.rs
? notes.txt
";
        let brief = parse_status(text);
        assert_eq!(brief.branch.as_deref(), Some("main"));
        assert_eq!(brief.upstream.as_deref(), Some("origin/main"));
        assert_eq!((brief.ahead, brief.behind, brief.changes), (2, 1, 2));
        assert!(brief.dirty());
        let detached = parse_status("# branch.head (detached)\n");
        assert_eq!(detached.branch, None);
        assert!(!detached.dirty());
    }

    #[test]
    fn log_first_and_cargo_version() {
        let commit = parse_log_first("451da94\x1fTODO: раздел\x1f1790000000\n").unwrap();
        assert_eq!(commit.hash, "451da94");
        assert_eq!(commit.subject, "TODO: раздел");
        assert_eq!(commit.time, 1_790_000_000);
        assert_eq!(parse_log_first(""), None);
        let toml = "[package]\nname = \"demo\"\nversion = \"0.3.1\"\n\n[dependencies]\nx = \"1\"\n";
        assert_eq!(cargo_version(toml).as_deref(), Some("0.3.1"));
        assert_eq!(cargo_version("[package]\nversion.workspace = true\n"), None);
        assert_eq!(cargo_version("[workspace.package]\nversion = \"9.9.9\"\n"), None);
    }

    #[test]
    fn status_mirrors_sidebar_without_unread_sources() {
        let dirty = row(r"E:\a", Kind::Rust, git(2, 0, 0, true, 100));
        let (tone, badge) = status_of(&dirty, None);
        assert_eq!(tone, Tone::Warning);
        assert_eq!(badge.as_ref().map(|(s, _)| s.as_str()), Some("2 файла"));
        let behind = row(r"E:\b", Kind::Rust, git(0, 0, 3, true, 100));
        assert_eq!(status_of(&behind, None).1.unwrap().0, "↓3");
        let ahead = row(r"E:\c", Kind::Rust, git(0, 2, 0, true, 100));
        assert_eq!(status_of(&ahead, None).0, Tone::Accent);
        assert_eq!(status_of(&ahead, None).1.unwrap().0, "↑2");
        let no_upstream = row(r"E:\d", Kind::Rust, git(0, 0, 0, false, 100));
        assert_eq!(status_of(&no_upstream, None).1.unwrap().1, Tone::Neutral);
        let clean = row(r"E:\e", Kind::Rust, git(0, 0, 0, true, 100));
        assert_eq!(status_of(&clean, None), (Tone::Success, None));
        let failed = row(r"E:\f", Kind::Rust, GitStatus::Failed("boom".into()));
        assert_eq!(status_of(&failed, None).0, Tone::Danger);
        let no_git = row(r"E:\g", Kind::Rust, GitStatus::Loaded(None));
        assert_eq!(status_of(&no_git, None).1.unwrap().0, "без git");
        let pending = row(r"E:\h", Kind::Rust, GitStatus::Pending);
        assert_eq!(status_of(&pending, None), (Tone::Neutral, None));
    }

    #[test]
    fn filters_and_sorts() {
        let mut rows = vec![
            row(r"E:\zeta", Kind::Rust, git(0, 0, 0, true, 300)),
            row(r"E:\alpha", Kind::Godot, git(1, 0, 0, true, 100)),
            row(r"E:\mid", Kind::Rust, GitStatus::Failed("x".into())),
        ];
        rows[0].running = vec!["zeta".into()];
        assert!(row_matches(&rows[0], KindFilter::All, StatusFilter::Running));
        assert!(row_matches(&rows[0], KindFilter::Rust, StatusFilter::Clean));
        assert!(!row_matches(&rows[0], KindFilter::Godot, StatusFilter::All));
        assert!(row_matches(&rows[1], KindFilter::All, StatusFilter::Dirty));
        assert!(!row_matches(&rows[2], KindFilter::All, StatusFilter::Clean));
        sort_rows(&mut rows, Sort::Name, &HashMap::new());
        assert_eq!(rows[0].name, "Alpha");
        sort_rows(&mut rows, Sort::Attention, &HashMap::new());
        assert_eq!(rows[0].name, "Mid"); // ошибка git раньше грязи
        assert_eq!(rows[1].name, "Alpha");
        sort_rows(&mut rows, Sort::Recent, &HashMap::new());
        assert_eq!(rows[0].name, "Zeta"); // самый свежий коммит
    }

    #[test]
    fn sync_preserves_read_git_and_marks_running() {
        let mut rows = vec![row(r"E:\demo\zeta", Kind::Rust, git(1, 0, 0, true, 100))];
        let inputs = vec![input(r"E:\demo\zeta", Kind::Rust), input(r"E:\demo\new", Kind::Godot)];
        let running: HashSet<String> = HashSet::from(["demo".to_owned()]);
        sync_rows(&mut rows, &inputs, &running);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].running, vec!["demo"]);
        assert!(matches!(rows[0].git, GitStatus::Loaded(Some(_))));
        assert_eq!(rows[1].git, GitStatus::Pending);
        assert_eq!(row_version(&rows[1]).as_deref(), Some("4.7"));
    }

    #[test]
    fn missing_and_plain_dirs_do_not_run_git() {
        let missing = input(r"E:\demo\no-such-forge-overview-dir", Kind::Rust);
        assert_eq!(read_project(&missing).0, GitStatus::Unavailable);
        let dir = std::env::temp_dir().join(format!("anvil-forge-overview-plain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut plain = input(dir.to_str().unwrap(), Kind::Rust);
        assert_eq!(read_project(&plain).0, GitStatus::Loaded(None));
        plain.no_git = true;
        assert_eq!(read_project(&plain).0, GitStatus::Loaded(None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repo_from_remote_forms() {
        let want = Repo { owner: "AgitAngst".into(), name: "Anvil".into() };
        for url in [
            "https://github.com/AgitAngst/Anvil",
            "https://github.com/AgitAngst/Anvil.git",
            "git@github.com:AgitAngst/Anvil.git",
            "ssh://git@github.com/AgitAngst/Anvil",
            "https://token@github.com/AgitAngst/Anvil",
        ] {
            assert_eq!(repo_from_remote(url).as_ref(), Some(&want), "{url}");
        }
        assert_eq!(repo_from_remote("https://gitlab.com/a/b"), None);
        assert_eq!(repo_from_remote("https://github.com/onlyowner"), None);
    }

    #[test]
    fn ci_targets_skip_rows_without_github_remote() {
        let mut with_remote = row(r"E:\demo\zeta", Kind::Rust, git(0, 0, 0, true, 100));
        if let GitStatus::Loaded(Some(g)) = &mut with_remote.git {
            g.remote = Some("git@github.com:demo/zeta.git".into());
        }
        let rows = vec![with_remote, row(r"E:\demo\plain", Kind::Rust, GitStatus::Loaded(None))];
        let targets = ci_targets(&rows);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].1.repo.slug(), "demo/zeta");
        assert_eq!(targets[0].1.branch.as_deref(), Some("main"));
    }

    struct FakeFetcher;

    impl Fetcher for FakeFetcher {
        fn get(&self, path: &str) -> Result<(serde_json::Value, Option<u32>), String> {
            if path.contains("/jobs?") {
                return Ok((serde_json::json!({"jobs": []}), Some(59)));
            }
            if path.contains("/actions/runs?") {
                return Ok((
                    serde_json::json!({"workflow_runs": [{
                        "id": 9, "name": "CI", "run_number": 3,
                        "status": "completed", "conclusion": "failure",
                        "head_sha": "abc1234", "display_title": "demo",
                        "html_url": "https://github.com/demo/zeta/actions/runs/9",
                        "updated_at": "2026-09-23T15:04:05Z",
                        "run_started_at": "2026-09-23T15:00:00Z"
                    }]}),
                    Some(59),
                ));
            }
            if path.contains("/releases?") {
                return Ok((serde_json::json!([]), Some(59)));
            }
            Ok((serde_json::json!({"private": false}), Some(59)))
        }
    }

    #[test]
    fn fetch_ci_uses_core_remote_over_fake_fetcher() {
        let target = Target {
            path: PathBuf::from(r"E:\demo\zeta"),
            repo: Repo::from_slug("demo/zeta").unwrap(),
            branch: Some("main".into()),
            releases: None,
        };
        let results = fetch_ci(&[(target.path.clone(), target)], &FakeFetcher, 1_790_000_000);
        assert_eq!(results.len(), 1);
        let remote = &results[0].1;
        assert_eq!(remote.private, Some(false));
        assert!(remote.error.is_none(), "ошибка fake-сети: {:?}", remote.error);
        let run = remote.latest().unwrap();
        assert_eq!(run.state, RunState::Failure);
        assert_eq!(run.workflow, "CI");
        assert!(ci_failed(Some(remote)));
    }

    #[test]
    fn overview_fetcher_rejects_non_api_paths_without_client() {
        let fetcher = OverviewFetcher { client: None, token: None };
        let bad = fetcher.get("https://evil.example/repos/a/b").unwrap_err();
        assert!(bad.contains("API path"), "{bad}");
        assert!(fetcher.get("/repos/a/b").is_err(), "без клиента сети нет");
    }

    #[test]
    fn ci_failure_beats_clean_status_and_demo_is_fictional() {
        let clean = row(r"E:\demo\zeta", Kind::Rust, git(0, 0, 0, true, 100));
        let mut failed_remote = demo_remote(Path::new(r"E:\demo\mirage"), 1_790_000_000);
        assert_eq!(failed_remote.latest().unwrap().state, RunState::Failure);
        let (tone, badge) = status_of(&clean, Some(&failed_remote));
        assert_eq!(tone, Tone::Danger);
        assert_eq!(badge.as_ref().map(|(s, _)| s.as_str()), Some("CI"));
        failed_remote.runs[0].state = RunState::Success;
        assert_eq!(status_of(&clean, Some(&failed_remote)).0, Tone::Success);
        assert_eq!(demo_remote(Path::new(r"E:\demo\lantern"), 10).latest().unwrap().state, RunState::Success);
    }

    #[test]
    fn amber_view_gates_and_uses_core_visibility() {
        let mut admin = input(r"E:\demo\amber", Kind::Rust);
        admin.bins = Some(vec![BinInput {
            name: "amber-admin".into(),
            gui: true,
            role_hint: None,
            name_hint: None,
            hidden: false,
        }]);
        assert!(project_has_admin(&admin));
        assert!(!project_has_admin(&input(r"E:\demo\zeta", Kind::Rust)));
        let demo = Some(Ok(demo_amber_summary(1_000)));
        assert!(matches!(amber_view(&demo, true, false), AmberView::Ready { .. }));
        assert_eq!(amber_view(&demo, true, true), AmberView::Gated);
        assert_eq!(amber_view(&demo, false, false), AmberView::Hidden);
        assert_eq!(amber_view(&None, true, false), AmberView::Missing);
        assert_eq!(amber_view(&Some(Err("бито".to_owned())), true, false), AmberView::Unreadable("бито".to_owned()));
        assert_eq!(amber_view(&Some(Ok(Summary { checked_at: 1, servers: vec![] })), true, false), AmberView::Empty);
    }
}
