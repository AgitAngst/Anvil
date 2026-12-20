//! GitHub в egui-оболочке: поток, который ходит в API (`reqwest`), и реэкспорт
//! типов ядра. Типы, разбор ответов и чистая логика запросов — в
//! `anvil_core::github` (общий с GPUI); здесь сеть, кеш на диске и токен:
//! свой из хранилища Windows (`keyring`, служба `anvil`), тот же, что у git
//! (`git credential fill` без окон входа), иначе — без токена: видны только
//! публичные репозитории, 60 запросов в час.
//!
//! Последнее известное лежит в `cache/github.json` рядом с `anvil.toml`: окно открывается сразу
//! с ним, свежее приходит следом. Токенов там нет — только прогоны и выпуски.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use anvil_core::github::{ApiRelease, Fetcher, Runs, encode};

use crate::run;

// Типы ядра — одним путём `crate::github::…`, как раньше.
pub use anvil_core::github::{
    AccountRepo, Asset, Auth, CiRun, FailedJob, Release, Remote, Repo, RunState, Target, TokenSource, Usage, Watch,
    month_start, parse_time, run_state,
};

const KEYRING_SERVICE: &str = "anvil";
const KEYRING_USER: &str = "github";
const API: &str = "https://api.github.com";
/// Как часто спрашивать GitHub без просьбы.
const POLL_EVERY: Duration = Duration::from_secs(5 * 60);
/// Слежение за выпуском: как часто и сколько всего.
const WATCH_EVERY: Duration = Duration::from_secs(15);
const WATCH_FOR: Duration = Duration::from_secs(30 * 60);

pub enum Cmd {
    /// Список проектов на GitHub изменился.
    Targets(Vec<Target>),
    /// Следить за выпуском по тегу: раз в 15 с, до файлов в выпуске, падения прогона или 30 мин.
    /// Прогоны — в `repo`, сам выпуск — в `releases` (если выпуски живут отдельно).
    Watch { path: PathBuf, repo: Repo, releases: Option<Repo>, tag: String },
    /// Спросить сейчас, не дожидаясь срока.
    Refresh,
    /// Сохранить свой токен (`None` — забыть) и перечитать всё.
    SetToken(Option<String>),
    /// Спросить список репозиториев аккаунта (владелец и организации).
    ListRepos,
    /// Минуты Actions с начала месяца у этих проектов.
    Minutes(Vec<Target>),
    /// Прочитать выпуски репозиториев для магазина программ; ответы приходят по одному.
    StoreScan(Vec<Repo>),
}

pub enum Event {
    Remote(PathBuf, Box<Remote>),
    Watch(PathBuf, Box<Watch>),
    Auth(Auth),
    /// Чем кончилось сохранение токена: `Ok` или текст ошибки.
    TokenSaved(Result<(), String>),
    /// Репозитории аккаунта или причина, почему списка нет.
    Repos(Result<Vec<AccountRepo>, String>),
    /// Минуты Actions по проектам.
    Minutes(Vec<(PathBuf, Result<Usage, String>)>),
    /// Выпуски одного репозитория для магазина.
    StoreRepo(Repo, Result<Vec<Release>, String>),
    /// Чтение выпусков для магазина закончено.
    StoreDone,
}

/// `cache_dir` — куда класть последнее известное (`github.json`).
pub fn spawn(wake: crate::wake::Wake, cache_dir: PathBuf) -> (Sender<Cmd>, Receiver<Event>) {
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("anvil-github".into())
        .spawn(move || Hub::new(wake, event_tx, cache_dir.join("github.json")).run(cmd_rx))
        .expect("spawn github");
    (cmd_tx, event_rx)
}

struct Hub {
    wake: crate::wake::Wake,
    events: Sender<Event>,
    http: Option<reqwest::blocking::Client>,
    token: Option<String>,
    source: TokenSource,
    targets: Vec<Target>,
    watches: Vec<Watching>,
    /// Последнее известное по проектам и где оно лежит.
    known: HashMap<PathBuf, Remote>,
    cache_file: PathBuf,
}

/// Сеть для чистой логики ядра: тот же `get`, только ответ одним JSON-значением.
impl Fetcher for Hub {
    fn get(&self, path: &str) -> Result<(serde_json::Value, Option<u32>), String> {
        self.get::<serde_json::Value>(path)
    }
}

impl Hub {
    fn new(wake: crate::wake::Wake, events: Sender<Event>, cache_file: PathBuf) -> Self {
        let http = reqwest::blocking::Client::builder()
            .user_agent(concat!("anvil/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .build()
            .ok();
        Self {
            wake,
            events,
            http,
            token: None,
            source: TokenSource::None,
            targets: Vec::new(),
            watches: Vec::new(),
            known: load_cache(&cache_file),
            cache_file,
        }
    }

    fn send(&self, event: Event) {
        let _ = self.events.send(event);
        (self.wake)();
    }

    fn run(mut self, commands: Receiver<Cmd>) {
        self.load_token();
        let mut last = Instant::now() - POLL_EVERY;
        let mut last_watch = Instant::now();
        loop {
            if !self.watches.is_empty() && last_watch.elapsed() >= WATCH_EVERY {
                self.poll_watches();
                last_watch = Instant::now();
            }
            let mut wait = POLL_EVERY.saturating_sub(last.elapsed());
            if !self.watches.is_empty() {
                wait = wait.min(WATCH_EVERY.saturating_sub(last_watch.elapsed()));
            }
            match commands.recv_timeout(wait) {
                Ok(Cmd::Watch { path, repo, releases, tag }) => {
                    self.watches.retain(|w| !(w.path == path && w.tag == tag));
                    self.watches.push(Watching { path, repo, releases, tag, started: Instant::now() });
                    self.poll_watches();
                    last_watch = Instant::now();
                    continue;
                }
                Ok(Cmd::Targets(targets)) => {
                    let new: Vec<Target> = targets.iter().filter(|t| !self.targets.contains(t)).cloned().collect();
                    self.targets = targets;
                    // Новые проекты: сначала всё известное из кеша разом, потом свежее по одному.
                    for target in &new {
                        if let Some(remote) = self.known.get(&target.path) {
                            self.send(Event::Remote(target.path.clone(), Box::new(remote.clone())));
                        }
                    }
                    for target in &new {
                        self.poll(target);
                    }
                    continue;
                }
                Ok(Cmd::Refresh) => {}
                Ok(Cmd::StoreScan(repos)) => {
                    for repo in repos {
                        let result = self
                            .get::<Vec<ApiRelease>>(&format!("/repos/{}/releases?per_page=8", repo.slug()))
                            .map(|(list, _)| list.into_iter().map(Release::from).collect());
                        self.send(Event::StoreRepo(repo, result));
                    }
                    self.send(Event::StoreDone);
                    continue;
                }
                Ok(Cmd::Minutes(targets)) => {
                    let since = month_start(crate::i18n::now());
                    let list = targets.iter().map(|t| (t.path.clone(), self.usage(t, &since))).collect();
                    self.send(Event::Minutes(list));
                    continue;
                }
                Ok(Cmd::ListRepos) => {
                    let repos = anvil_core::github::list_repos(self, self.token.is_some());
                    self.send(Event::Repos(repos));
                    continue;
                }
                Ok(Cmd::SetToken(token)) => {
                    let result = store_token(token.as_deref());
                    self.send(Event::TokenSaved(result));
                    self.load_token();
                }
                Err(RecvTimeoutError::Timeout) if last.elapsed() < POLL_EVERY => continue,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            for target in self.targets.clone() {
                self.poll(&target);
            }
            last = Instant::now();
        }
    }

    fn load_token(&mut self) {
        (self.token, self.source) = find_token();
        let auth = anvil_core::github::auth(self, self.token.as_deref(), self.source);
        self.send(Event::Auth(auth));
    }

    fn usage(&self, target: &Target, since: &str) -> Result<Usage, String> {
        anvil_core::github::usage(self, target, since)
    }

    fn poll_watches(&mut self) {
        let mut finished = Vec::new();
        for (i, Watching { path, repo, releases, tag, started }) in self.watches.iter().enumerate() {
            let base = format!("/repos/{}", repo.slug());
            let runs: Vec<CiRun> = self
                .get::<Runs>(&format!("{base}/actions/runs?per_page=5&branch={}", encode(tag)))
                .map(|(r, _)| r.workflow_runs.into_iter().map(CiRun::from).collect())
                .unwrap_or_default();
            let release_base = format!("/repos/{}", releases.as_ref().unwrap_or(repo).slug());
            let release = self
                .get::<ApiRelease>(&format!("{release_base}/releases/tags/{}", encode(tag)))
                .ok()
                .map(|(r, _)| Release::from(r));
            let failed = runs.first().is_some_and(|r| matches!(r.state, RunState::Failure | RunState::Cancelled));
            let published = release.as_ref().is_some_and(|r| !r.assets.is_empty());
            let done = failed || published || started.elapsed() >= WATCH_FOR;
            if done {
                finished.push(i);
            }
            let watch = Watch { tag: tag.clone(), runs, release, done };
            self.send(Event::Watch(path.clone(), Box::new(watch)));
        }
        for i in finished.into_iter().rev() {
            self.watches.remove(i);
        }
    }

    fn poll(&mut self, target: &Target) {
        let mut remote = self.remote(target);
        if remote.private.is_none() {
            remote.private = self.known.get(&target.path).and_then(|old| old.private);
        }
        match self.known.get(&target.path) {
            // Не достучались — показать прежнее с ошибкой, а не пустоту.
            Some(old) if remote.error.is_some() && remote.runs.is_empty() && remote.releases.is_empty() => {
                remote = Remote { error: remote.error, ..old.clone() };
            }
            _ => {
                self.known.insert(target.path.clone(), remote.clone());
                save_cache(&self.cache_file, &self.known);
            }
        }
        self.send(Event::Remote(target.path.clone(), Box::new(remote)));
    }

    fn remote(&self, target: &Target) -> Remote {
        anvil_core::github::remote(self, target, crate::i18n::now())
    }

    /// GET к API. Вторым — сколько запросов осталось в этом часу.
    fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<(T, Option<u32>), String> {
        let http = self.http.as_ref().ok_or("HTTP client is unavailable")?;
        let mut request = http
            .get(format!("{API}{path}"))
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
            return response.json::<T>().map(|v| (v, remaining)).map_err(|e| e.without_url().to_string());
        }
        Err(match status.as_u16() {
            401 => "401: token rejected".to_owned(),
            403 | 429 if remaining == Some(0) => "rate limit".to_owned(),
            404 => "404: not visible (private repository without a token?)".to_owned(),
            code => format!("HTTP {code}"),
        })
    }
}

/// Слежение за выпуском по тегу.
struct Watching {
    path: PathBuf,
    repo: Repo,
    releases: Option<Repo>,
    tag: String,
    started: Instant,
}

fn load_cache(file: &Path) -> HashMap<PathBuf, Remote> {
    std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Через временный файл: оборванная запись не портит кеш. Не вышло — не беда, это только кеш.
fn save_cache(file: &Path, known: &HashMap<PathBuf, Remote>) {
    let Ok(text) = serde_json::to_string(known) else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = file.with_extension("json.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, file);
    }
}

// ─── Токен ─────────────────────────────────────────────────────────────────

fn own_token() -> Option<String> {
    anvil_platform::credentials::read(KEYRING_SERVICE, KEYRING_USER)
        .ok()
        .flatten()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
}

pub fn find_token() -> (Option<String>, TokenSource) {
    if let Some(token) = own_token() {
        return (Some(token), TokenSource::Keyring);
    }
    if let Some(token) = git_credential() {
        return (Some(token), TokenSource::Git);
    }
    (None, TokenSource::None)
}

fn store_token(token: Option<&str>) -> Result<(), String> {
    anvil_platform::credentials::write(KEYRING_SERVICE, KEYRING_USER, token.map(str::trim).filter(|t| !t.is_empty()))
}

fn git_credential() -> Option<String> {
    let mut child = run::command("git", Path::new("."))
        .args(["credential", "fill"])
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(b"protocol=https\nhost=github.com\n\n").ok()?;
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("password="))
        .map(str::to_owned)
        .filter(|t| !t.is_empty())
}

/// Цели для GitHub из проектов: у кого origin на GitHub.
/// Проекты на GitHub. Выпуски — из `releases` в настройках проекта, иначе — из workflow выпуска.
pub fn targets(projects: &[crate::worker::Project], config: &crate::config::Config) -> Vec<Target> {
    projects
        .iter()
        .filter_map(|p| {
            let git = p.git()?;
            let releases = config
                .project(&p.path)
                .releases
                .or_else(|| p.meta().and_then(|m| m.releases_repo.clone()))
                .and_then(|slug| Repo::from_slug(&slug));
            Some(Target {
                path: p.path.clone(),
                repo: Repo::from_url(&git.github()?)?,
                branch: git.branch.clone(),
                releases,
            })
        })
        .collect()
}

pub type Remotes = HashMap<PathBuf, Remote>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_round_trip() {
        let dir = std::env::temp_dir().join(format!("anvil-gh-cache-{}", std::process::id()));
        let file = dir.join("github.json");
        let run = CiRun {
            id: 7,
            workflow: "CI".into(),
            number: 68,
            state: RunState::Success,
            head_sha: "cdb7351".into(),
            title: "t".into(),
            url: "u".into(),
            updated: 1,
            failed_jobs: Vec::new(),
        };
        let remote = Remote { runs: vec![run], checked: 5, ..Remote::default() };
        let known = HashMap::from([(PathBuf::from("lantern"), remote)]);
        save_cache(&file, &known);
        let back = load_cache(&file);
        let _ = std::fs::remove_dir_all(&dir);
        let lantern = &back[&PathBuf::from("lantern")];
        assert_eq!((lantern.checked, lantern.runs[0].number, lantern.runs[0].state), (5, 68, RunState::Success));
        assert!(load_cache(&dir.join("missing.json")).is_empty());
    }
}
