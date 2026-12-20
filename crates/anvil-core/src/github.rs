//! GitHub: типы, разбор ответов API и чистая логика запросов — без сети и потоков.
//! Сеть даёт вызывающий через [`Fetcher`] (в egui это `reqwest` в `Hub`, в тестах — подмена):
//! ядро только строит пути, разбирает JSON и собирает [`Remote`]/списки. Токен — только для
//! чтения и только до api.github.com; откуда он берётся, решает оболочка (хранилище Windows
//! или git credential), ядро получает уже готовое: есть токен или нет.

use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;

use serde::{Deserialize, Serialize};

const API_BASE: &str = "https://api.github.com";
const KEYRING_SERVICE: &str = "anvil";
const KEYRING_USER: &str = "github";
/// Сколько страниц репозиториев аккаунта читать (по 100 на странице).
const MAX_REPO_PAGES: u32 = 5;

/// Репозиторий на GitHub: `owner/name`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Repo {
    pub owner: String,
    pub name: String,
}

impl Repo {
    /// Из адреса `https://github.com/owner/name`.
    pub fn from_url(url: &str) -> Option<Repo> {
        Repo::from_slug(url.strip_prefix("https://github.com/")?)
    }

    /// Из `owner/name`.
    pub fn from_slug(slug: &str) -> Option<Repo> {
        let (owner, name) = slug.trim().split_once('/')?;
        let ok = |s: &str| !s.is_empty() && !s.contains(['/', ' ']);
        (ok(owner) && ok(name)).then(|| Repo { owner: owner.to_owned(), name: name.to_owned() })
    }

    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// Что спросить у GitHub о проекте.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub path: PathBuf,
    pub repo: Repo,
    /// Ветка, по которой смотреть CI.
    pub branch: Option<String>,
    /// Откуда выпуски, если не из `repo` (например, `lantern-releases`).
    pub releases: Option<Repo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunState {
    Queued,
    Running,
    Success,
    Failure,
    Cancelled,
    /// Пропущен, нейтральный итог и прочее без явного «да» или «нет».
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CiRun {
    pub id: u64,
    pub workflow: String,
    pub number: u64,
    pub state: RunState,
    pub head_sha: String,
    pub title: String,
    pub url: String,
    pub updated: i64,
    /// Упавшие задачи прогона — только у упавшего последнего.
    pub failed_jobs: Vec<FailedJob>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedJob {
    pub name: String,
    pub url: String,
    /// Упавшие шаги.
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub url: String,
    pub published: i64,
    pub prerelease: bool,
    pub draft: bool,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub downloads: u64,
    pub url: String,
    /// Адрес файла в API — через него файл отдаётся и из приватного репозитория (с токеном).
    pub api_url: String,
}

/// Что известно о проекте на GitHub.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Remote {
    /// Последние прогоны CI по ветке, свежие первыми.
    pub runs: Vec<CiRun>,
    pub releases: Vec<Release>,
    /// Когда спрашивали (секунды UNIX).
    pub checked: i64,
    pub error: Option<String>,
    /// Выпуски взяты не из репозитория проекта, а отсюда (`owner/name`).
    pub releases_from: Option<String>,
    /// Закрытый ли репозиторий (по ответу GitHub); `None` — ещё не знаем.
    pub private: Option<bool>,
}

impl Remote {
    /// Последний завершённый или идущий прогон по ветке.
    pub fn latest(&self) -> Option<&CiRun> {
        self.runs.first()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenSource {
    /// Свой токен из хранилища Windows.
    Keyring,
    /// Тот же, что у git (Git Credential Manager).
    Git,
    None,
}

/// Репозиторий аккаунта в окне «Добавить проект».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRepo {
    pub repo: Repo,
    pub private: bool,
    pub description: Option<String>,
    pub fork: bool,
    pub archived: bool,
}

/// Состояние входа: откуда токен и кто под ним.
#[derive(Debug, Clone)]
pub struct Auth {
    pub source: TokenSource,
    pub login: Option<String>,
    /// Сколько запросов осталось в этом часу.
    pub remaining: Option<u32>,
    pub error: Option<String>,
}

/// Минуты Actions репозитория за месяц: оценка по длительности завершённых прогонов.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    pub runs: u32,
    pub minutes: f64,
    /// Прогонов было больше, чем влезло на страницу: минут не меньше показанного.
    pub capped: bool,
}

/// Как идёт выпуск по тегу: прогоны, которые тег запустил, и сам Release.
#[derive(Debug, Clone)]
pub struct Watch {
    pub tag: String,
    pub runs: Vec<CiRun>,
    pub release: Option<Release>,
    /// Слежение кончилось: выпуск с файлами на месте, прогон упал или вышел срок.
    pub done: bool,
}

/// Итог прогона одним словом-ключом словаря ядра (русская строка — ключ `t`).
pub const fn run_word(state: RunState) -> &'static str {
    match state {
        RunState::Success => "прошёл",
        RunState::Failure => "упал",
        RunState::Running => "идёт",
        RunState::Queued => "в очереди",
        RunState::Cancelled => "отменён",
        RunState::Other => "без итога",
    }
}

// ─── Токен ─────────────────────────────────────────────────────────────────}

/// Токен как он есть, но обрезанный; пустой — не токен.
fn clean_token(token: Option<String>) -> Option<String> {
    token.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Порядок источников общий для egui и GPUI: свой токен из хранилища Windows,
/// затем тот же, что у git, иначе без токена. Подмена источников — для тестов
/// без настоящих ключей и сети.
pub fn find_token_with(
    own: impl FnOnce() -> Option<String>,
    git: impl FnOnce() -> Option<String>,
) -> (Option<String>, TokenSource) {
    if let Some(token) = clean_token(own()) {
        return (Some(token), TokenSource::Keyring);
    }
    if let Some(token) = clean_token(git()) {
        return (Some(token), TokenSource::Git);
    }
    (None, TokenSource::None)
}

/// Найти токен: хранилище Windows (платформа с фичей `credentials`), иначе git credential.
/// Секретом наружу не отдаём дальше вызывающего: в ошибки и журналы он не пишется.
pub fn find_token() -> (Option<String>, TokenSource) {
    find_token_with(own_token, git_credential)
}

fn own_token() -> Option<String> {
    clean_token(anvil_platform::credentials::read(KEYRING_SERVICE, KEYRING_USER).ok().flatten())
}

fn git_credential() -> Option<String> {
    let mut cmd = std::process::Command::new("git");
    cmd.args(["credential", "fill"])
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Без окна консоли на Windows; флаги создания ставит anvil-platform (как в `meta`).
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let mut child = cmd.spawn().ok()?;
    child.stdin.take()?.write_all(b"protocol=https\nhost=github.com\n\n").ok()?;
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    clean_token(
        String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.strip_prefix("password=")).map(str::to_owned),
    )
}

// ─── Подменный источник ответов ─────────────────────────────────────────────

/// Ответы GitHub одним JSON-значением: сеть даёт оболочка, разбор — ядро.
/// Ошибка строкой — тот же текст, что раньше возвращал `Hub::get` (`401: …`, `rate limit`, …).
pub trait Fetcher {
    fn get(&self, path: &str) -> Result<(serde_json::Value, Option<u32>), String>;
}

fn parse<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}

fn get<T: serde::de::DeserializeOwned, F: Fetcher + ?Sized>(
    fetcher: &F,
    path: &str,
) -> Result<(T, Option<u32>), String> {
    let (value, remaining) = fetcher.get(path)?;
    Ok((parse(value)?, remaining))
}

/// Состояние входа: с токеном — кто под ним (`/user`), без — сколько запросов осталось.
pub fn auth<F: Fetcher + ?Sized>(fetcher: &F, token: Option<&str>, source: TokenSource) -> Auth {
    let mut auth = Auth { source, login: None, remaining: None, error: None };
    if token.is_some() {
        match get::<User, _>(fetcher, "/user") {
            Ok((user, remaining)) => {
                auth.login = Some(user.login);
                auth.remaining = remaining;
            }
            Err(e) => auth.error = Some(e),
        }
    } else {
        auth.remaining = get::<RateLimit, _>(fetcher, "/rate_limit").ok().map(|(r, _)| r.rate.remaining);
    }
    auth
}

/// Репозитории аккаунта: свои и организаций, где состоит владелец токена. До 5 страниц по 100.
/// Без токена сети не трогаем: `Err("no token")`, как ждёт окно «Добавить проект».
pub fn list_repos<F: Fetcher + ?Sized>(fetcher: &F, has_token: bool) -> Result<Vec<AccountRepo>, String> {
    if !has_token {
        return Err("no token".to_owned());
    }
    let mut all = Vec::new();
    for page in 1..=MAX_REPO_PAGES {
        let path = format!("/user/repos?per_page=100&sort=pushed&affiliation=owner,organization_member&page={page}");
        let (items, _) = get::<Vec<ApiRepoItem>, _>(fetcher, &path)?;
        let last = items.len() < 100;
        all.extend(items.into_iter().filter_map(AccountRepo::from_api));
        if last {
            break;
        }
    }
    Ok(all)
}

/// Что известно о проекте: видимость, прогоны по ветке (у упавшего — задачи и шаги), выпуски.
/// Не достучались — `Remote` с `error` и пустыми списками: вызывающий показывает прежнее.
pub fn remote<F: Fetcher + ?Sized>(fetcher: &F, target: &Target, now: i64) -> Remote {
    let repo = format!("/repos/{}/{}", target.repo.owner, target.repo.name);
    let mut remote = Remote { checked: now, ..Remote::default() };
    remote.private = get::<ApiRepoInfo, _>(fetcher, &repo).ok().map(|(info, _)| info.private);
    let branch = target.branch.as_deref().map(|b| format!("&branch={}", encode(b))).unwrap_or_default();
    match get::<Runs, _>(fetcher, &format!("{repo}/actions/runs?per_page=10{branch}")) {
        Ok((runs, _)) => remote.runs = runs.workflow_runs.into_iter().map(CiRun::from).collect(),
        Err(e) => remote.error = Some(e),
    }
    // У упавшего последнего прогона — какие задачи и шаги упали.
    if let Some(run) = remote.runs.first_mut()
        && run.state == RunState::Failure
        && let Ok((jobs, _)) = get::<Jobs, _>(fetcher, &format!("{repo}/actions/runs/{}/jobs?per_page=50", run.id))
    {
        run.failed_jobs = jobs
            .jobs
            .into_iter()
            .filter(|j| j.conclusion.as_deref() == Some("failure"))
            .map(|j| FailedJob {
                name: j.name,
                url: j.html_url,
                steps: j
                    .steps
                    .into_iter()
                    .filter(|s| s.conclusion.as_deref() == Some("failure"))
                    .map(|s| s.name)
                    .collect(),
            })
            .collect();
    }
    // Выпуски — из своего репозитория выпусков, если он есть (у закрытого кода — публичный).
    let releases_repo = match &target.releases {
        Some(other) if *other != target.repo => {
            remote.releases_from = Some(other.slug());
            format!("/repos/{}", other.slug())
        }
        _ => repo.clone(),
    };
    match get::<Vec<ApiRelease>, _>(fetcher, &format!("{releases_repo}/releases?per_page=10")) {
        Ok((releases, _)) => remote.releases = releases.into_iter().map(Release::from).collect(),
        Err(e) if remote.error.is_none() => remote.error = Some(e),
        Err(_) => {}
    }
    remote
}

/// Минуты Actions с `since` (например, `>=2026-09-01`) по завершённым прогонам ветки проекта.
pub fn usage<F: Fetcher + ?Sized>(fetcher: &F, target: &Target, since: &str) -> Result<Usage, String> {
    let path = format!(
        "/repos/{}/actions/runs?per_page=100&status=completed&created={}",
        target.repo.slug(),
        encode(&format!(">={since}"))
    );
    let (runs, _) = get::<Runs, _>(fetcher, &path)?;
    let capped = runs.workflow_runs.len() >= 100;
    let mut usage = Usage { runs: 0, minutes: 0.0, capped };
    for run in &runs.workflow_runs {
        let started = run.run_started_at.as_deref().and_then(parse_time);
        let Some(secs) = started.and_then(|s| parse_time(&run.updated_at).map(|e| e - s)) else { continue };
        usage.runs += 1;
        usage.minutes += (secs.max(0) as f64 / 60.0).ceil().max(1.0);
    }
    Ok(usage)
}

pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

// ─── Ответы API ─────────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct User {
    pub login: String,
}

#[derive(Deserialize)]
pub struct ApiRepoInfo {
    pub private: bool,
}

#[derive(Deserialize)]
pub struct ApiRepoItem {
    pub full_name: String,
    pub private: bool,
    pub description: Option<String>,
    #[serde(default)]
    pub fork: bool,
    #[serde(default)]
    pub archived: bool,
}

impl AccountRepo {
    pub fn from_api(item: ApiRepoItem) -> Option<AccountRepo> {
        Some(AccountRepo {
            repo: Repo::from_slug(&item.full_name)?,
            private: item.private,
            description: item.description.filter(|d| !d.trim().is_empty()),
            fork: item.fork,
            archived: item.archived,
        })
    }
}

#[derive(Deserialize)]
pub struct RateLimit {
    pub rate: Rate,
}

#[derive(Deserialize)]
pub struct Rate {
    pub remaining: u32,
}

#[derive(Deserialize)]
pub struct Runs {
    pub workflow_runs: Vec<ApiRun>,
}

#[derive(Deserialize)]
pub struct ApiRun {
    pub id: u64,
    pub name: Option<String>,
    pub run_number: u64,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub head_sha: String,
    pub display_title: Option<String>,
    pub html_url: String,
    pub updated_at: String,
    pub run_started_at: Option<String>,
}

impl From<ApiRun> for CiRun {
    fn from(r: ApiRun) -> Self {
        CiRun {
            id: r.id,
            workflow: r.name.unwrap_or_default(),
            number: r.run_number,
            state: run_state(r.status.as_deref(), r.conclusion.as_deref()),
            head_sha: r.head_sha,
            title: r.display_title.unwrap_or_default(),
            url: r.html_url,
            updated: parse_time(&r.updated_at).unwrap_or(0),
            failed_jobs: Vec::new(),
        }
    }
}

pub fn run_state(status: Option<&str>, conclusion: Option<&str>) -> RunState {
    match (status, conclusion) {
        (Some("completed"), Some("success")) => RunState::Success,
        (Some("completed"), Some("failure" | "timed_out" | "startup_failure")) => RunState::Failure,
        (Some("completed"), Some("cancelled")) => RunState::Cancelled,
        (Some("completed"), _) => RunState::Other,
        (Some("in_progress"), _) => RunState::Running,
        (Some(_), _) => RunState::Queued,
        (None, _) => RunState::Other,
    }
}

#[derive(Deserialize)]
pub struct Jobs {
    pub jobs: Vec<ApiJob>,
}

#[derive(Deserialize)]
pub struct ApiJob {
    pub name: String,
    pub conclusion: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub steps: Vec<ApiStep>,
}

#[derive(Deserialize)]
pub struct ApiStep {
    pub name: String,
    pub conclusion: Option<String>,
}

#[derive(Deserialize)]
pub struct ApiRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub html_url: String,
    pub published_at: Option<String>,
    pub created_at: String,
    pub prerelease: bool,
    pub draft: bool,
    pub assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
pub struct ApiAsset {
    pub name: String,
    pub size: u64,
    pub download_count: u64,
    pub browser_download_url: String,
    pub url: String,
}

impl From<ApiRelease> for Release {
    fn from(r: ApiRelease) -> Self {
        Release {
            name: r.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| r.tag_name.clone()),
            tag: r.tag_name,
            url: r.html_url,
            published: parse_time(r.published_at.as_deref().unwrap_or(&r.created_at)).unwrap_or(0),
            prerelease: r.prerelease,
            draft: r.draft,
            assets: r
                .assets
                .into_iter()
                .map(|a| Asset {
                    name: a.name,
                    size: a.size,
                    downloads: a.download_count,
                    url: a.browser_download_url,
                    api_url: a.url,
                })
                .collect(),
        }
    }
}

/// Полный адрес API для файла выпуска (для вызывающего, который ходит сам).
pub fn api_url(path: &str) -> String {
    format!("{API_BASE}{path}")
}

/// Первое число месяца, в котором лежит момент (`2026-09-23` → `2026-09-01`); дни — по алгоритму Хиннанта.
pub fn month_start(now: i64) -> String {
    let z = now.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-01")
}

/// `2026-09-23T15:04:05Z` → секунды UNIX.
pub fn parse_time(text: &str) -> Option<i64> {
    let (date, time) = text.trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|p| p.split('.').next().and_then(|p| p.parse::<i64>().ok()));
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    // Дни от 1970-01-01 по григорианскому календарю (алгоритм Хиннанта).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// Подмена сети: путь → готовый JSON или ошибка; каждый запрос записан.
    struct Fake {
        routes: HashMap<String, Result<serde_json::Value, String>>,
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(routes: Vec<(&str, Result<serde_json::Value, String>)>) -> Self {
            Fake {
                routes: routes.into_iter().map(|(p, r)| (p.to_owned(), r)).collect(),
                calls: RefCell::new(Vec::new()),
            }
        }
        fn ok(json: &str) -> Result<serde_json::Value, String> {
            Ok(serde_json::from_str(json).unwrap())
        }
    }

    impl Fetcher for Fake {
        fn get(&self, path: &str) -> Result<(serde_json::Value, Option<u32>), String> {
            self.calls.borrow_mut().push(path.to_owned());
            match self.routes.get(path) {
                Some(Ok(value)) => Ok((value.clone(), Some(41))),
                Some(Err(e)) => Err(e.clone()),
                None => Err("no route".to_owned()),
            }
        }
    }

    fn repo(owner: &str, name: &str) -> Repo {
        Repo { owner: owner.to_owned(), name: name.to_owned() }
    }

    #[test]
    fn rfc3339_to_unix() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-09-23T15:04:05Z"), Some(1_790_175_845));
        assert_eq!(parse_time("2000-02-29T12:00:00.123Z"), Some(951_825_600));
        assert_eq!(parse_time("вчера"), None);
    }

    #[test]
    fn month_starts() {
        assert_eq!(month_start(0), "1970-01-01");
        assert_eq!(month_start(1_790_175_845), "2026-09-01");
        assert_eq!(month_start(951_825_600), "2000-02-01");
        assert_eq!(month_start(parse_time("2026-12-31T23:59:59Z").unwrap()), "2026-12-01");
    }

    #[test]
    fn run_states() {
        assert_eq!(run_state(Some("completed"), Some("success")), RunState::Success);
        assert_eq!(run_state(Some("completed"), Some("failure")), RunState::Failure);
        assert_eq!(run_state(Some("in_progress"), None), RunState::Running);
        assert_eq!(run_state(Some("queued"), None), RunState::Queued);
        assert_eq!(run_state(Some("completed"), Some("skipped")), RunState::Other);
        assert_eq!(run_word(RunState::Failure), "упал");
    }

    #[test]
    fn runs_and_releases_parse() {
        let runs: Runs = serde_json::from_str(r#"{"total_count":1,"workflow_runs":[{"id":7,"name":"CI","run_number":12,
            "status":"completed","conclusion":"failure","event":"push","head_branch":"main","head_sha":"abc",
            "display_title":"A1","html_url":"https://github.com/o/r/actions/runs/7","updated_at":"2026-09-23T15:04:05Z"}]}"#)
        .unwrap();
        let run = CiRun::from(runs.workflow_runs.into_iter().next().unwrap());
        assert_eq!((run.number, run.state, run.updated), (12, RunState::Failure, 1_790_175_845));

        let releases: Vec<ApiRelease> = serde_json::from_str(
            r#"[{"tag_name":"v0.3.0","name":"","html_url":"u",
            "published_at":"2026-09-23T15:04:05Z","created_at":"2026-09-23T15:00:00Z","prerelease":false,"draft":false,
            "assets":[{"name":"lantern-server","size":10485760,"download_count":3,"browser_download_url":"d","url":"a"}]}]"#,
        )
        .unwrap();
        let release = Release::from(releases.into_iter().next().unwrap());
        assert_eq!(release.name, "v0.3.0");
        assert_eq!(release.assets[0].size, 10_485_760);
    }

    #[test]
    fn repo_from_slug() {
        let repo = Repo::from_slug(" example/lantern-releases ").unwrap();
        assert_eq!(repo.slug(), "example/lantern-releases");
        assert!(Repo::from_slug("lantern-releases").is_none());
        assert!(Repo::from_slug("a/b/c").is_none());
        assert!(Repo::from_slug("/b").is_none());
        let from_url = Repo::from_url("https://github.com/AgitAngst/Anvil").unwrap();
        assert_eq!((from_url.owner.as_str(), from_url.name.as_str()), ("AgitAngst", "Anvil"));
        assert_eq!(
            encode("feature/новая ветка"),
            "feature%2F%D0%BD%D0%BE%D0%B2%D0%B0%D1%8F%20%D0%B2%D0%B5%D1%82%D0%BA%D0%B0"
        );
    }

    #[test]
    fn account_repos_parse() {
        let items: Vec<ApiRepoItem> = serde_json::from_str(
            r#"[{"full_name":"o/open","private":false,"description":"Open one","fork":false,"archived":false},
            {"full_name":"o/closed","private":true,"description":"","fork":true},
            {"full_name":"broken","private":false,"description":null}]"#,
        )
        .unwrap();
        let repos: Vec<AccountRepo> = items.into_iter().filter_map(AccountRepo::from_api).collect();
        assert_eq!(repos.len(), 2);
        assert!(!repos[0].private && repos[0].description.as_deref() == Some("Open one"));
        assert!(repos[1].private && repos[1].fork && repos[1].description.is_none() && !repos[1].archived);
        let info: ApiRepoInfo = serde_json::from_str(r#"{"private":true,"id":1}"#).unwrap();
        assert!(info.private);
    }

    #[test]
    fn no_token_never_touches_network() {
        let fake = Fake::new(vec![]);
        assert_eq!(list_repos(&fake, false), Err("no token".to_owned()));
        assert!(fake.calls.borrow().is_empty(), "без токена запросов быть не должно");
    }

    #[test]
    fn list_repos_reads_account_pages() {
        let page1 = "/user/repos?per_page=100&sort=pushed&affiliation=owner,organization_member&page=1";
        let fake = Fake::new(vec![(
            page1,
            Fake::ok(r#"[{"full_name":"o/open","private":false,"description":null,"fork":false,"archived":false}]"#),
        )]);
        let list = list_repos(&fake, true).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].repo.slug(), "o/open");
        assert_eq!(fake.calls.borrow().len(), 1, "короткая первая страница — дальше не ходим");
    }

    #[test]
    fn remote_offline_keeps_error_text() {
        let target = Target { path: PathBuf::from("demo"), repo: repo("o", "r"), branch: None, releases: None };
        let fake = Fake::new(vec![]); // сети нет: ни одного маршрута не подменено
        let remote = remote(&fake, &target, 100);
        assert_eq!(remote.checked, 100);
        assert_eq!(remote.error.as_deref(), Some("no route"));
        assert!(remote.runs.is_empty() && remote.releases.is_empty() && remote.private.is_none());
    }

    #[test]
    fn remote_collects_private_runs_jobs_and_releases() {
        let target =
            Target { path: PathBuf::from("demo"), repo: repo("o", "r"), branch: Some("main".into()), releases: None };
        let fake = Fake::new(vec![
            ("/repos/o/r", Fake::ok(r#"{"private":true}"#)),
            (
                "/repos/o/r/actions/runs?per_page=10&branch=main",
                Fake::ok(
                    r#"{"workflow_runs":[{"id":7,"name":"CI","run_number":3,"status":"completed","conclusion":"failure","head_sha":"abc1234","display_title":"T","html_url":"https://github.com/o/r/actions/runs/7","updated_at":"2026-09-23T15:04:05Z"}]}"#,
                ),
            ),
            (
                "/repos/o/r/actions/runs/7/jobs?per_page=50",
                Fake::ok(
                    r#"{"jobs":[{"name":"build","conclusion":"failure","html_url":"j","steps":[{"name":"cargo test","conclusion":"failure"},{"name":"fmt","conclusion":"success"}]}]}"#,
                ),
            ),
            (
                "/repos/o/r/releases?per_page=10",
                Fake::ok(
                    r#"[{"tag_name":"v1.0.0","name":null,"html_url":"u","published_at":"2026-09-01T00:00:00Z","created_at":"2026-09-01T00:00:00Z","prerelease":false,"draft":false,"assets":[]}]"#,
                ),
            ),
        ]);
        let remote = remote(&fake, &target, 100);
        assert_eq!(remote.private, Some(true));
        assert_eq!(remote.error, None);
        let run = remote.latest().unwrap();
        assert_eq!((run.number, run.state), (3, RunState::Failure));
        assert_eq!(run.failed_jobs.len(), 1);
        assert_eq!(run.failed_jobs[0].steps, ["cargo test"]);
        assert_eq!(remote.releases[0].tag, "v1.0.0");
    }

    #[test]
    fn auth_without_token_only_reads_rate_limit() {
        let fake = Fake::new(vec![("/rate_limit", Fake::ok(r#"{"rate":{"remaining":7}}"#))]);
        let a = auth(&fake, None, TokenSource::None);
        assert_eq!((a.login, a.remaining, a.error), (None, Some(7), None));
        assert_eq!(fake.calls.borrow().as_slice(), ["/rate_limit"]);
    }

    #[test]
    fn auth_rejected_token_surfaces_error() {
        let fake = Fake::new(vec![("/user", Err("401: token rejected".to_owned()))]);
        let a = auth(&fake, Some("bad"), TokenSource::Keyring);
        assert_eq!(a.error.as_deref(), Some("401: token rejected"));
        assert_eq!(a.login, None);
    }

    #[test]
    fn token_sources_prefer_own_then_git() {
        // Подмена обоих источников: настоящих ключей и сети тест не трогает.
        let found = find_token_with(|| Some("  own-token  ".to_owned()), || Some("git-token".to_owned()));
        assert_eq!(found, (Some("own-token".to_owned()), TokenSource::Keyring));
        let found = find_token_with(|| Some("   ".to_owned()), || Some(" git-token ".to_owned()));
        assert_eq!(found, (Some("git-token".to_owned()), TokenSource::Git));
        let found = find_token_with(|| None, || Some(String::new()));
        assert_eq!(found, (None, TokenSource::None));
    }

    #[test]
    fn usage_counts_completed_minutes() {
        let target = Target { path: PathBuf::from("demo"), repo: repo("o", "r"), branch: None, releases: None };
        let path = "/repos/o/r/actions/runs?per_page=100&status=completed&created=%3E%3D2026-09-01";
        let fake = Fake::new(vec![(
            path,
            Fake::ok(
                r#"{"workflow_runs":[{"id":1,"name":"CI","run_number":1,"status":"completed","conclusion":"success","head_sha":"a","html_url":"u","updated_at":"2026-09-02T00:01:30Z","run_started_at":"2026-09-02T00:00:00Z"}]}"#,
            ),
        )]);
        let u = usage(&fake, &target, "2026-09-01").unwrap();
        assert_eq!((u.runs, u.minutes, u.capped), (1, 2.0, false));
    }
}
