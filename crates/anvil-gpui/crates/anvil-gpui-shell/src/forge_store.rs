//! «Магазин программ» GPUI (задача 7.5 OpenSpec `migrate-anvil-desktop`):
//! каталог, установка и обновление по egui-образцам (`crates/anvil/src/ui/store.rs`,
//! `ui/install.rs`, `src/store.rs`). Разбор выпусков и установка локального архива —
//! общее ядро (`anvil_core::store` поверх `anvil-update`); здесь — экран, поиск,
//! фильтр, карточки, фоновая постановка через `anvil-update` (SHA-256 сверяется
//! с `SHA256SUMS` выпуска до распаковки, прежняя версия остаётся для отката)
//! и сборка из кода с установкой сборки.
//!
//! Источники по режимам (строго): вымышленный каталог — только в демо
//! (`self.demo_mode()`); в рабочем профиле (`--working`) источники настоящие —
//! подключённые проекты (`self.inputs`: origin читается из `.git/config` на
//! диске), выпуски GitHub спрашиваются в фоне только по явному нажатию
//! «Перечитать выпуски», обновления идут очередью по одному. В `--config`
//! (только чтение) сети и записи нет вовсе: origin/repo читаются с диска,
//! выпуски не запрашиваются, всё изменяющее отключено. Токен GitHub (свой из
//! хранилища ключей, иначе из git credential) уходит только на `api.github.com`;
//! публичные адреса архивов скачиваются без него.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

use anvil_core::deck::{Role, bin_display_name, role_of};
use anvil_core::installs;
use anvil_core::store::{self as store_core, Filter, Program, Repo, RepoInfo, State as ProgramState};
use serde::Deserialize;
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Button, Card, CardTitle, Dot, FieldRow, IconButton, Mono, Note, Progress, SectionLabel, TextInput, Title, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, Entity, FocusHandle, Task, Window, div, px};
use anvil_update::Version;

use super::{ShellView, notify_parent};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Ход установки программы в карточке.
#[derive(Debug, Clone)]
pub(super) enum Job {
    Running,
    Failed(String),
}

/// Карточка каталога: программа выпуска и сведения репозитория рядом с ней.
/// Установленное состояние не хранится: оно считается при рендере из снимка
/// установок оболочки (`snapshot.installed`), как страница программы.
#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub(super) program: Program,
    pub(super) description: Option<String>,
    pub(super) private: bool,
    pub(super) tool: bool,
}

/// Репозиторий без программ в выпусках (или с ошибкой чтения).
#[derive(Debug, Clone)]
pub(super) struct EmptyRepo {
    pub(super) repo: Repo,
    pub(super) description: Option<String>,
    pub(super) error: Option<String>,
    /// Проект на диске и программа в нём: собрать и поставить из кода.
    pub(super) local: Option<(PathBuf, String)>,
}

/// Подключённый проект как источник магазина: репозиторий проекта (origin),
/// репозиторий выпусков (настройки проекта или workflow выпуска, иначе origin)
/// и сам проект на диске. Собирается в фоне из локальных файлов (`.git/config`,
/// `.github/workflows`) — сеть для этого не нужна.
#[derive(Debug, Clone)]
pub(super) struct RepoSource {
    pub(super) info: RepoInfo,
    pub(super) releases_slug: String,
}

/// Состояние экрана «Магазин программ»: каталог, поиск, фильтр, открытая
/// карточка, задачи установки и ручки фокуса. Поле в `ShellView` добавляет
/// владелец каркаса (`self.forge_store: forge_store::State = Default::default()`).
pub(super) struct State {
    /// Готовый каталог: программы из выпусков, собранные вызывающей стороной
    /// (`anvil_core::store::programs` по данным потока GitHub, задача 7.2).
    /// В демо — вымышленный набор (`demo_catalog`).
    pub(super) entries: Vec<Entry>,
    /// Репозитории без программ, для сворачиваемого списка внизу.
    pub(super) empty: Vec<EmptyRepo>,
    /// Идёт чтение выпусков (поток GitHub её выставит, когда подключён).
    pub(super) loading: bool,
    /// Когда каталог прочитали (секунды UNIX); 0 — ни разу.
    pub(super) read_at: i64,
    pub(super) filter: Filter,
    /// Открытая программа (`Program::key`).
    pub(super) open: Option<String>,
    /// Показать репозитории без программ.
    pub(super) show_empty: bool,
    /// Задачи установки по имени бинарника: ход и ошибка — в карточке.
    pub(super) jobs: HashMap<String, Job>,
    /// Фоновые задачи установки/отката/удаления по ключу; ручка в карте
    /// держит задачу живой до завершения (приём `runtime_tasks`).
    pub(super) tasks: HashMap<String, Task<()>>,
    /// Двухшаговое подтверждение удаления: имя бинарника, ждущее подтверждения
    /// следующей кнопкой там же (диалога каркаса у экрана нет).
    pub(super) uninstall_armed: Option<String>,
    /// Двухшаговое подтверждение «Собрать и поставить из кода»: проект и бинарник.
    pub(super) local_armed: Option<(PathBuf, String)>,
    /// Источники рабочего режима и read-only: подключённые проекты с origin
    /// (собраны в фоне из локальных файлов; в демо не используются).
    pub(super) repos: Vec<RepoSource>,
    /// Выпуски по репозиторию выпусков (`owner/name` в нижнем регистре) —
    /// итог явного запроса; `Err` — причина, почему не прочитались.
    pub(super) releases: HashMap<String, Result<Vec<store_core::Release>, String>>,
    /// Папки `self.inputs`, для которых источники уже собраны: сменились —
    /// источники пересобираются в фоне (только локальные файлы).
    pub(super) prepared_for: Vec<PathBuf>,
    /// Очередь обновлений: программы в порядке нажатий; выполняется по одной,
    /// следующая стартует после завершения предыдущей (как очередь задач egui).
    pub(super) queue: VecDeque<Program>,
    /// Общий текст поля поиска: `on_change` пишет сюда, экран фильтрует им
    /// (приём поля Пульта в `main.rs`).
    pub(super) search_text: Rc<RefCell<String>>,
    /// Поле поиска: сущность создаётся один раз при первом показе экрана.
    pub(super) search_field: Option<Entity<TextInput>>,
    /// Ручки фокуса controls по строковому ключу (приём `program_dyn_focus`).
    pub(super) focus: HashMap<String, FocusHandle>,
}

impl State {
    /// Ручка фокуса controls экрана по ключу.
    fn focus_handle(&mut self, cx: &mut Context<ShellView>, key: &str) -> FocusHandle {
        self.focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }
}

/// Вымышленный каталог демо: адреса `example.invalid`, версии и репозитории
/// выдуманы; совпадение с демо-снимком Пульта (установленные `lantern-desktop`
/// 0.2.0 и `mirage` 1.0.0) сделано намеренно, чтобы состояния карточек были
/// разными: обновление, актуальна, не установлена.
fn demo_catalog() -> (Vec<Entry>, Vec<EmptyRepo>) {
    let now = anvil_core::i18n::now();
    let release = |owner: &str, name: &str, tag: &str, bins: &[&str], published: i64| {
        let version = Version::parse(tag).unwrap();
        let slug = format!("{owner}/{name}");
        let asset = |bin: &str| {
            let file = anvil_update::asset_name(bin, &version);
            store_core::Asset {
                name: file.clone(),
                size: 4_200_000,
                downloads: 0,
                url: format!("https://example.invalid/{slug}/releases/download/{tag}/{file}"),
                api_url: format!("https://example.invalid/api/{slug}/assets/{file}"),
            }
        };
        let mut assets: Vec<store_core::Asset> = bins.iter().map(|b| asset(b)).collect();
        assets.push(store_core::Asset {
            name: "SHA256SUMS".into(),
            size: 200,
            downloads: 0,
            url: format!("https://example.invalid/{slug}/releases/download/{tag}/SHA256SUMS"),
            api_url: format!("https://example.invalid/api/{slug}/assets/SHA256SUMS"),
        });
        store_core::Release {
            tag: tag.into(),
            name: tag.into(),
            url: format!("https://example.invalid/{slug}/releases/tag/{tag}"),
            published,
            prerelease: false,
            draft: false,
            assets,
        }
    };
    let program = |owner: &str, name: &str, tag: &str, bin: &str, published: i64| {
        let version = Version::parse(tag).unwrap();
        Program {
            repo: Repo { owner: owner.into(), name: name.into() },
            bin: bin.into(),
            version,
            size: 4_200_000,
            release: release(owner, name, tag, &[bin], published),
        }
    };
    let entries = vec![
        Entry {
            program: program("demo", "lantern", "v0.3.0", "lantern-desktop", now - 86_400),
            description: Some("Демо-программа: фонарь для долгих вечеров".into()),
            private: false,
            tool: false,
        },
        Entry {
            program: program("demo", "mirage", "v1.0.0", "mirage", now - 172_800),
            description: Some("Демо-программа: миражи и отражения".into()),
            private: false,
            tool: false,
        },
        Entry {
            program: program("demo", "sandbox-releases", "v0.1.2", "sandbox-tool", now - 3_600),
            description: None,
            private: true,
            tool: true,
        },
    ];
    let empty = vec![
        EmptyRepo {
            repo: Repo { owner: "demo".into(), name: "quiet".into() },
            description: Some("Демо-репозиторий без выпусков".into()),
            error: None,
            local: None,
        },
        EmptyRepo {
            repo: Repo { owner: "demo".into(), name: "broken".into() },
            description: None,
            error: Some("HTTP 404".into()),
            local: None,
        },
    ];
    (entries, empty)
}

impl Default for State {
    // Ручной Default поверх вымышленного демо-каталога — набор полей в остальном обычный.
    fn default() -> Self {
        let (entries, empty) = demo_catalog();
        Self {
            entries,
            empty,
            loading: false,
            read_at: anvil_core::i18n::now(),
            filter: Filter::default(),
            open: None,
            show_empty: false,
            jobs: HashMap::new(),
            tasks: HashMap::new(),
            uninstall_armed: None,
            local_armed: None,
            repos: Vec::new(),
            releases: HashMap::new(),
            prepared_for: Vec::new(),
            queue: VecDeque::new(),
            search_text: Rc::new(RefCell::new(String::new())),
            search_field: None,
            focus: HashMap::new(),
        }
    }
}

/// Папки входов Пульта — подпись «какой набор источников собран» для `prepared_for`.
fn paths_of(inputs: &[anvil_core::deck::ProjectInput]) -> Vec<PathBuf> {
    inputs.iter().map(|i| i.path.clone()).collect()
}

/// Имя программы для людей: совпадает с репозиторием — как у репозитория, иначе по правилу Пульта.
fn title_of(entry: &Entry) -> String {
    if entry.program.repo.name.eq_ignore_ascii_case(&entry.program.bin) {
        entry.program.repo.name.clone()
    } else {
        bin_display_name(&entry.program.bin)
    }
}

/// Размер файла словами, как `bytes_text` egui-экрана ресурсов.
fn bytes_text(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB { format!("{:.1} {}", b / GB, t("ГБ")) } else { format!("{:.0} {}", b / MB, t("МБ")) }
}

/// Токен GitHub для чтения API: свой из хранилища ключей, тот же, что у git
/// (`git credential fill` без окон входа), иначе `None` — только публичное.
/// Тот же порядок, что `github::find_token` в egui-приложении. Зовётся только
/// в фоновых нитях; сам токен нигде не пишется и не светится в журнале.
fn find_token_blocking() -> Option<String> {
    if let Some(token) = anvil_platform::credentials::read("anvil", "github")
        .ok()
        .flatten()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
    {
        return Some(token);
    }
    let mut cmd = Command::new("git");
    cmd.args(["credential", "fill"])
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let mut child = cmd.spawn().ok()?;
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

/// Адрес именно API GitHub — только на него токен и можно посылать.
fn is_github_api(url: &str) -> bool {
    url.starts_with("https://api.github.com/")
}

/// Источник скачивания файла выпуска: с токеном — только адрес API
/// (`…/releases/assets/<id>` того же `api.github.com`), публичный адрес —
/// без токена всегда (переадресация к хранилищу файлов токен не уносит и
/// не должна получать его обратно).
fn download_source<'a>(public_url: &'a str, api_url: &'a str, token: Option<&'a str>) -> anvil_update::install::Source<'a> {
    match token {
        Some(token) if is_github_api(api_url) => anvil_update::install::Source { url: api_url, token: Some(token) },
        _ => anvil_update::install::Source::public(public_url),
    }
}

/// Скачать `SHA256SUMS`, сверить сумму и поставить архив в установленный
/// расклад бинарника — в фоне, блокирующимся клиентом `anvil-update` так же,
/// как egui-задача `download` (`jobs.rs`). Источник перед скачиванием
/// проверяется ещё раз: имя архива обязано быть именем по соглашению для
/// этой версии, а токен уходит только на `api.github.com`.
fn install_blocking(download: store_core::Download, root: PathBuf) -> Result<PathBuf, String> {
    let version = anvil_update::Version::parse(&download.version).ok_or("bad release version")?;
    if anvil_update::asset_name(&download.bin, &version) != download.asset {
        return Err(format!("unexpected archive name in source: {}", download.asset));
    }
    let token = find_token_blocking();
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("anvil/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let sums_source = download_source(&download.sums_url, &download.sums_api, token.as_deref());
    let sums = anvil_update::install::fetch_text(&http, sums_source)?;
    let expected = anvil_update::expected_sum(&sums, &download.asset)
        .ok_or_else(|| format!("{} is not listed in SHA256SUMS", download.asset))?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let layout = anvil_update::Layout::Managed { root: root.clone() };
    let exe_name = format!("{}{}", download.bin, std::env::consts::EXE_SUFFIX);
    let asset_source = download_source(&download.asset_url, &download.asset_api, token.as_deref());
    anvil_update::install::install_archive(
        &http,
        &layout,
        asset_source,
        &download.asset,
        &expected,
        &download.version,
        std::ffi::OsStr::new(&exe_name),
        |_done, _total| {},
    )
}

/// Ответ API GitHub о выпуске — зеркало `github::ApiRelease` egui-приложения.
#[derive(Debug, Deserialize)]
struct ApiRelease {
    tag_name: String,
    name: Option<String>,
    html_url: String,
    published_at: Option<String>,
    created_at: String,
    prerelease: bool,
    draft: bool,
    assets: Vec<ApiAsset>,
}

#[derive(Debug, Deserialize)]
struct ApiAsset {
    name: String,
    size: u64,
    download_count: u64,
    browser_download_url: String,
    url: String,
}

fn release_from_api(r: ApiRelease) -> store_core::Release {
    store_core::Release {
        name: r.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| r.tag_name.clone()),
        tag: r.tag_name,
        url: r.html_url,
        published: store_core::parse_time(r.published_at.as_deref().unwrap_or(&r.created_at)).unwrap_or(0),
        prerelease: r.prerelease,
        draft: r.draft,
        assets: r
            .assets
            .into_iter()
            .map(|a| store_core::Asset {
                name: a.name,
                size: a.size,
                downloads: a.download_count,
                url: a.browser_download_url,
                api_url: a.url,
            })
            .collect(),
    }
}

/// Путь `.git/config` проекта (worktree с файлом `.git` тоже поддержан).
fn git_config_path(project: &Path) -> Option<PathBuf> {
    let dot = project.join(".git");
    if dot.is_dir() {
        return Some(dot.join("config"));
    }
    if dot.is_file() {
        let text = std::fs::read_to_string(&dot).ok()?;
        let rel = text.trim().strip_prefix("gitdir:")?.trim();
        let dir = Path::new(rel);
        let dir = if dir.is_absolute() { dir.to_path_buf() } else { project.join(dir) };
        return Some(dir.join("config"));
    }
    None
}

/// Источники магазина из подключённых проектов — только локальные файлы:
/// origin из `.git/config`, репозиторий выпусков из настроек проекта или
/// workflow выпуска (как `github::targets` в egui). Сеть не используется.
fn prepare_repos_blocking(targets: &[(PathBuf, Option<String>)]) -> Vec<RepoSource> {
    let mut out = Vec::new();
    for (path, setting) in targets {
        let Some(config_path) = git_config_path(path) else { continue };
        let Ok(text) = std::fs::read_to_string(&config_path) else { continue };
        let Some(slug) = store_core::origin_url(&text).and_then(|url| store_core::github_slug(&url)) else {
            continue;
        };
        let Some(repo) = Repo::from_slug(&slug) else { continue };
        let releases_slug = setting
            .as_deref()
            .and_then(Repo::from_slug)
            .or_else(|| anvil_core::meta::releases_repo(path).and_then(|s| Repo::from_slug(&s)))
            .map(|r| r.slug())
            .unwrap_or_else(|| slug.clone());
        // Описание и закрытость аккаунтных репозиториев принесёт список аккаунта
        // (поток GitHub, 7.2); у подключённого проекта их здесь не выдумывают.
        out.push(RepoSource {
            info: RepoInfo { repo, description: None, private: false, project: Some(path.clone()) },
            releases_slug,
        });
    }
    out
}

/// Один запрос выпусков к API в фоновой нити: ошибки — теми же словами, что
/// `github::get` в egui. Токен уходит только на `api.github.com`.
fn releases_blocking(http: &reqwest::blocking::Client, token: Option<&str>, slug: &str) -> Result<Vec<store_core::Release>, String> {
    let mut request = http
        .get(format!("https://api.github.com/repos/{slug}/releases?per_page=8"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().map_err(|e| e.without_url().to_string())?;
    let status = response.status();
    let remaining = response
        .headers()
        .get("x-ratelimit-remaining")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok());
    if status.is_success() {
        let list: Vec<ApiRelease> = response.json().map_err(|e| e.without_url().to_string())?;
        return Ok(list.into_iter().map(release_from_api).collect());
    }
    Err(match status.as_u16() {
        401 => "401: token rejected".to_owned(),
        403 | 429 if remaining == Some(0) => "rate limit".to_owned(),
        404 => "404: not visible (private repository without a token?)".to_owned(),
        code => format!("HTTP {code}"),
    })
}

/// Источники и выпуски одним фоном явного запроса: сначала локальные файлы,
/// затем по одному запросу на репозиторий выпусков.
fn fetch_catalog_blocking(
    targets: Vec<(PathBuf, Option<String>)>,
) -> (Vec<RepoSource>, HashMap<String, Result<Vec<store_core::Release>, String>>) {
    let repos = prepare_repos_blocking(&targets);
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("anvil/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(60))
        .build();
    let mut releases: HashMap<String, Result<Vec<store_core::Release>, String>> = HashMap::new();
    match http {
        Ok(http) => {
            let token = find_token_blocking();
            for source in &repos {
                let key = source.releases_slug.to_lowercase();
                releases.entry(key).or_insert_with(|| releases_blocking(&http, token.as_deref(), &source.releases_slug));
            }
        }
        Err(error) => {
            for source in &repos {
                releases
                    .entry(source.releases_slug.to_lowercase())
                    .or_insert_with(|| Err(error.to_string()));
            }
        }
    }
    (repos, releases)
}

/// Короткий хеш `HEAD` проекта для метки локальной сборки (как в `runtime.rs`).
fn git_short(project: &Path) -> Option<String> {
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

/// Есть ли незакоммиченное в проекте (для суффикса `-dirty` метки сборки).
fn git_dirty(project: &Path) -> bool {
    let mut cmd = Command::new("git");
    cmd.args(["status", "--porcelain=v1"]).current_dir(project).stdin(Stdio::null());
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    match cmd.output() {
        Ok(out) => out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().is_empty(),
        Err(_) => false,
    }
}

/// Ярлык в «Пуске» на `current\<exe>` — как `installs::create_shortcut` в
/// egui-приложении (здесь ярлык ставит сама оболочка после сборки из кода).
fn create_shortcut(bin: &str) -> Result<PathBuf, String> {
    let lnk = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join(format!("{}.lnk", bin_display_name(bin)));
    #[cfg(windows)]
    {
        if let Some(dir) = lnk.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let current = installs::root(bin).join("current");
        let target = current.join(format!("{bin}{}", std::env::consts::EXE_SUFFIX));
        let script = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:ANVIL_LNK); \
                      $s.TargetPath = $env:ANVIL_TARGET; $s.WorkingDirectory = $env:ANVIL_DIR; \
                      $s.Description = $env:ANVIL_DESC; $s.Save()";
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("ANVIL_LNK", &lnk)
            .env("ANVIL_TARGET", &target)
            .env("ANVIL_DIR", &current)
            .env("ANVIL_DESC", bin_display_name(bin));
        anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
    }
    Ok(lnk)
}

/// Собрать release из кода и поставить с меткой `версия-хеш` — фоном, как
/// egui `install_local` поверх задач: cargo, временная папка, `versions\…`,
/// `current`, ярлык. `separate` — сборка в `target/anvil`, когда обычный
/// exe сейчас запущен и relink не пройдёт (приём `runtime.rs`).
fn local_build_blocking(project: PathBuf, bin: String, jobs: u32, separate: bool) -> Result<String, String> {
    let meta = anvil_core::meta::meta_locked(&project)?;
    let package = meta.bins.iter().find(|b| b.name == bin).map(|b| b.package.clone());
    let workspace = meta.packages > 1;
    let mut target = if meta.target_dir.as_os_str().is_empty() { project.join("target") } else { meta.target_dir.clone() };
    if separate {
        target = target.join("anvil");
    }
    let mut args: Vec<String> = vec!["build".to_owned()];
    if workspace && let Some(package) = &package {
        args.push("-p".to_owned());
        args.push(package.clone());
    }
    args.push("--bin".to_owned());
    args.push(bin.clone());
    args.push("--release".to_owned());
    if jobs > 0 {
        args.push("-j".to_owned());
        args.push(jobs.to_string());
    }
    if separate {
        args.push("--target-dir".to_owned());
        args.push(target.to_string_lossy().into_owned());
    }
    let mut cmd = Command::new("cargo");
    cmd.args(&args).current_dir(&project).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let output = cmd.output().map_err(|e| format!("cargo: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr.lines().rev().find(|l| !l.trim().is_empty()).map(str::trim).unwrap_or_default();
        return Err(if line.chars().count() > 200 { line.chars().take(200).collect() } else { line.to_owned() });
    }
    let exe = target.join("release").join(format!("{bin}{}", std::env::consts::EXE_SUFFIX));
    if !exe.is_file() {
        return Err(format!("{}: {}", t("Сборка не удалась"), exe.display()));
    }
    let label = store_core::local_label(
        meta.version.as_deref().unwrap_or("0.0.0"),
        git_short(&project).as_deref(),
        git_dirty(&project),
    );
    let root = installs::root(&bin);
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let staging = root.join(format!(".stage-{label}"));
    anvil_update::install::remove_dir_patiently(&staging);
    let staged = (|| {
        std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
        let name = exe.file_name().ok_or("no exe name")?;
        std::fs::copy(&exe, staging.join(name)).map_err(|e| format!("{}: {e}", exe.display()))?;
        Ok::<(), String>(())
    })();
    if let Err(e) = staged {
        anvil_update::install::remove_dir_later(staging);
        return Err(e);
    }
    if let Err(e) = anvil_update::install::install_version(&staging, &root, &label) {
        anvil_update::install::remove_dir_later(staging);
        return Err(e);
    }
    create_shortcut(&bin)?;
    Ok(label)
}

impl ShellView {
    /// Установленная метка бинарника из живого снимка Пульта.
    fn store_installed(&self, bin: &str) -> Option<String> {
        self.snapshot.installed.get(bin).and_then(|i| i.current.clone())
    }

    /// Состояние программы на этом ПК против версии её выпуска.
    fn store_state_of(&self, entry: &Entry) -> ProgramState {
        store_core::state(self.store_installed(&entry.program.bin).as_deref(), &entry.program.version)
    }

    /// Рабочий профиль магазина: не демо и сессия `--working` есть.
    /// В `--config` источников сеть не ходит, в демо — только вымышленный каталог.
    fn store_working(&self) -> bool {
        !self.demo_mode() && self.working.is_some()
    }

    /// Цели источников из подключённых проектов: папка и репозиторий выпусков
    /// из настроек проекта (иначе его определит локальный скан workflow).
    fn store_targets(&self) -> Vec<(PathBuf, Option<String>)> {
        self.inputs
            .iter()
            .filter(|input| !self.config.hidden.iter().any(|h| anvil_core::source::same_dir(h, &input.path)))
            .map(|input| (input.path.clone(), self.config.project(&input.path).releases.clone()))
            .collect()
    }

    /// Собрать источники из локальных файлов в фоне, если `self.inputs`
    /// сменились. Сети здесь нет — только `.git/config` и workflow на диске;
    /// работает и в `--config`. Вызывается на показе экрана, один раз на набор.
    fn store_prepare(&mut self, cx: &mut Context<Self>) {
        if self.demo_mode() {
            return;
        }
        let paths = paths_of(&self.inputs);
        if paths == self.forge_store.prepared_for || self.forge_store.tasks.contains_key("store-prepare") {
            return;
        }
        let targets = self.store_targets();
        let done_paths = paths.clone();
        let bg = cx.background_executor().spawn(async move { prepare_repos_blocking(&targets) });
        self.forge_store.tasks.insert(
            "store-prepare".to_owned(),
            cx.spawn(async move |this, cx| {
                let repos = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.forge_store.tasks.remove("store-prepare");
                    this.forge_store.repos = repos;
                    // Помечены именно те входы, для которых готовили: сменились за полётом — перепроверят на показе.
                    this.forge_store.prepared_for = done_paths.clone();
                    cx.notify();
                });
            }),
        );
    }

    /// Явный запрос выпусков (кнопка «Перечитать выпуски»): только рабочий
    /// режим, в фоне; повторный запрос, пока идёт предыдущий, не стартует.
    fn store_fetch(&mut self, cx: &mut Context<Self>) {
        if !self.store_working() || self.forge_store.loading {
            return;
        }
        self.forge_store.loading = true;
        let targets = self.store_targets();
        let done_paths = paths_of(&self.inputs);
        let bg = cx.background_executor().spawn(async move { fetch_catalog_blocking(targets) });
        self.forge_store.tasks.insert(
            "store-fetch".to_owned(),
            cx.spawn(async move |this, cx| {
                let (repos, releases) = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.forge_store.tasks.remove("store-fetch");
                    this.forge_store.loading = false;
                    this.forge_store.repos = repos;
                    this.forge_store.releases = releases;
                    this.forge_store.prepared_for = done_paths.clone();
                    this.forge_store.read_at = anvil_core::i18n::now();
                    this.refresh_live(cx);
                    cx.notify();
                });
            }),
        );
        cx.notify();
    }

    /// Каталог рабочего/read-only режимов из собранных источников и выпусков —
    /// как egui `entries`: программы свежих выпусков с состоянием и ролью
    /// из входов Пульта, репозитории без программ (или с ошибкой) — отдельно.
    /// Выпуски ещё не спрошены — репозиторий честно не показан вовсе.
    fn store_catalog(&self) -> (Vec<Entry>, Vec<EmptyRepo>) {
        let prerelease = self.config.common.prerelease;
        let mut entries = Vec::new();
        let mut empty = Vec::new();
        for source in &self.forge_store.repos {
            let input = source
                .info
                .project
                .as_ref()
                .and_then(|path| self.inputs.iter().find(|i| anvil_core::source::same_dir(&i.path, path)));
            let local = input.and_then(|i| {
                let bin = i.bins.as_ref()?.iter().find(|b| !b.hidden)?;
                source.info.project.as_ref().map(|p| (p.clone(), bin.name.clone()))
            });
            match self.forge_store.releases.get(&source.releases_slug.to_lowercase()) {
                Some(Ok(releases)) => {
                    let programs = store_core::programs(&source.info.repo, releases, prerelease);
                    if programs.is_empty() {
                        empty.push(EmptyRepo {
                            repo: source.info.repo.clone(),
                            description: source.info.description.clone(),
                            error: None,
                            local,
                        });
                        continue;
                    }
                    for program in programs {
                        let tool = input
                            .and_then(|i| i.bins.as_ref())
                            .and_then(|bins| bins.iter().find(|b| b.name == program.bin))
                            .is_some_and(|b| role_of(&b.name, b.gui, b.role_hint.as_deref()) == Role::Tool);
                        entries.push(Entry {
                            program,
                            description: source.info.description.clone(),
                            private: source.info.private,
                            tool,
                        });
                    }
                }
                Some(Err(error)) => {
                    empty.push(EmptyRepo {
                        repo: source.info.repo.clone(),
                        description: source.info.description.clone(),
                        error: Some(error.clone()),
                        local,
                    });
                }
                None => {}
            }
        }
        entries.sort_by_key(|e| e.program.bin.to_lowercase());
        (entries, empty)
    }

    /// Собрать и поставить программу из кода (подтверждено в карточке):
    /// фоном cargo release + установка; ход и ошибка — как у загрузки.
    /// Только рабочий режим.
    fn store_local_install(&mut self, project: PathBuf, bin: String, cx: &mut Context<Self>) {
        if !self.can_edit() || matches!(self.forge_store.jobs.get(&bin), Some(Job::Running)) {
            return;
        }
        self.forge_store.local_armed = None;
        // Занятый обычный exe не даст relink — сборка в отдельную папку, как в `runtime.rs`.
        let target = self
            .snapshot
            .targets
            .get(&project)
            .cloned()
            .unwrap_or_else(|| project.join("target"));
        let exe = target.join("release").join(format!("{bin}{}", std::env::consts::EXE_SUFFIX));
        let separate = self
            .snapshot
            .copies
            .get(&bin)
            .is_some_and(|copies| copies.iter().any(|c| c.path.as_ref().is_some_and(|p| anvil_core::source::same_dir(p, &exe))));
        let jobs = self.config.build_jobs;
        self.forge_store.jobs.insert(bin.clone(), Job::Running);
        let bg = cx
            .background_executor()
            .spawn(async move { local_build_blocking(project, bin.clone(), jobs, separate) });
        let task_key = format!("store-local:{bin}");
        let done_key = task_key.clone();
        let bin_done = bin.clone();
        self.forge_store.tasks.insert(
            task_key,
            cx.spawn(async move |this, cx| {
                let result = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.forge_store.tasks.remove(&done_key);
                    match result {
                        Ok(label) => {
                            this.forge_store.jobs.remove(&bin_done);
                            this.push_toast(format!("{bin_done}: {} {label}", t("установлена")), Tone::Success, cx);
                        }
                        Err(error) => {
                            this.push_toast(format!("{bin_done}: {error}"), Tone::Danger, cx);
                            this.forge_store.jobs.insert(bin_done, Job::Failed(error));
                        }
                    }
                    this.refresh_live(cx);
                    this.store_pump_queue(cx);
                    cx.notify();
                });
            }),
        );
        cx.notify();
    }

    /// Поле поиска экрана: сущность создаётся один раз, текст уходит в общий
    /// холдер, вид будит `on_change` через слабую ссылку (приём Пульта).
    fn store_search_field(&mut self, palette: Palette, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(field) = &self.forge_store.search_field {
            return field.clone();
        }
        let shared = Rc::clone(&self.forge_store.search_text);
        let slot: super::WeakSlot = Rc::new(RefCell::new(Some(cx.entity().downgrade())));
        let focus = tab_stop_handle(cx);
        let field = cx.new(|_cx| {
            TextInput::search(
                palette,
                t("Найти программу"),
                t("Найти программу"),
                t("Очистить поиск"),
                focus,
            )
            .element_id(ElementId::from("shell-store-search"))
            .on_change(move |value, _window, cx| {
                *shared.borrow_mut() = value.to_owned();
                notify_parent(&slot, cx);
            })
        });
        self.forge_store.search_field = Some(field.clone());
        field
    }

    /// Поставить или обновить программу из выпуска: в очередь обновлений.
    /// Только рабочий режим: без `can_edit()` — отказ до любого скачивания.
    fn store_install(&mut self, program: &Program, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let bin = &program.bin;
        let busy = matches!(self.forge_store.jobs.get(bin), Some(Job::Running))
            || self.forge_store.queue.iter().any(|p| &p.bin == bin);
        if !busy {
            self.forge_store.queue.push_back(program.clone());
            self.store_pump_queue(cx);
        }
        cx.notify();
    }

    /// Запустить следующую программу из очереди, если сейчас ничего не ставится:
    /// обновления выполняются по одному, как задачи очереди egui.
    fn store_pump_queue(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() {
            self.forge_store.queue.clear();
            return;
        }
        if self.forge_store.jobs.values().any(|j| matches!(j, Job::Running)) {
            return;
        }
        let Some(program) = self.forge_store.queue.pop_front() else { return };
        self.store_start_download(program, cx);
    }

    /// Скачать и поставить одну программу из очереди, в фоне; ход — в карточке.
    /// Завершение (в том числе ошибкой) запускает следующую из очереди.
    fn store_start_download(&mut self, program: Program, cx: &mut Context<Self>) {
        let bin = program.bin.clone();
        let Some(download) = store_core::download_for(&bin, &program.release) else {
            self.push_toast(
                format!("{bin}: {}", t("В выпуске нет архива по соглашению или SHA256SUMS")),
                Tone::Danger,
                cx,
            );
            self.forge_store.jobs.insert(bin, Job::Failed(t("В выпуске нет архива по соглашению или SHA256SUMS").to_owned()));
            self.store_pump_queue(cx);
            return;
        };
        let root = installs::root(&bin);
        self.forge_store.jobs.insert(bin.clone(), Job::Running);
        let bg = cx.background_executor().spawn(async move { install_blocking(download, root) });
        let task_key = format!("store-install:{bin}");
        let done_key = task_key.clone();
        let bin_done = bin.clone();
        self.forge_store.tasks.insert(
            task_key,
            cx.spawn(async move |this, cx| {
                let result = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.forge_store.tasks.remove(&done_key);
                    match result {
                        Ok(_) => {
                            this.forge_store.jobs.remove(&bin_done);
                            this.push_toast(format!("{bin_done}: {}", t("установлена")), Tone::Success, cx);
                        }
                        Err(error) => {
                            this.push_toast(format!("{bin_done}: {error}"), Tone::Danger, cx);
                            this.forge_store.jobs.insert(bin_done, Job::Failed(error));
                        }
                    }
                    this.refresh_live(cx);
                    this.store_pump_queue(cx);
                    cx.notify();
                });
            }),
        );
    }

    /// Сделать активной другую установленную версию (откат или возврат) — из
    /// списка версий карточки, как вкладка «Установка» в egui.
    fn store_activate(&mut self, bin: String, version: String, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let root = installs::root(&bin);
        let bg = cx.background_executor().spawn(async move { anvil_update::install::activate(&root, &version) });
        let task_key = format!("store-activate:{bin}:{version}");
        let done_key = task_key.clone();
        let bin_done = bin.clone();
        let version_done = version.clone();
        self.forge_store.tasks.insert(
            task_key,
            cx.spawn(async move |this, cx| {
                let result = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.forge_store.tasks.remove(&done_key);
                    match result {
                        Ok(()) => {
                            this.push_toast(
                                format!("{} {} — {}", bin_done, version_done, t("текущая")),
                                Tone::Success,
                                cx,
                            );
                        }
                        Err(error) => {
                            this.push_toast(format!("{bin_done}: {error}"), Tone::Danger, cx);
                        }
                    }
                    this.refresh_live(cx);
                    cx.notify();
                });
            }),
        );
        cx.notify();
    }

    /// Удалить установку целиком (вызывается после двухшагового подтверждения
    /// в карточке). Запущенную из установки программу не удаляем — как в egui.
    /// Данные программы (`%APPDATA%`) не трогаются никогда.
    fn store_uninstall(&mut self, program: &Program, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let bin = program.bin.clone();
        let root = installs::root(&bin);
        let running = self
            .snapshot
            .copies
            .get(&bin)
            .is_some_and(|copies| copies.iter().any(|c| c.path.as_ref().is_some_and(|p| installs::inside(p, &root))));
        if running {
            self.push_toast(
                format!("{bin}: {}", t("программа запущена из установки — сначала закройте её")),
                Tone::Warning,
                cx,
            );
            return;
        }
        self.forge_store.uninstall_armed = None;
        let bg = cx.background_executor().spawn(async move { anvil_update::install::uninstall(&root) });
        let task_key = format!("store-uninstall:{bin}");
        let done_key = task_key.clone();
        let bin_done = bin.clone();
        self.forge_store.tasks.insert(
            task_key,
            cx.spawn(async move |this, cx| {
                let result = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.forge_store.tasks.remove(&done_key);
                    match result {
                        Ok(()) => {
                            this.forge_store.jobs.remove(&bin_done);
                            this.push_toast(format!("{bin_done}: {}", t("удалена")), Tone::Success, cx);
                        }
                        Err(error) => {
                            this.push_toast(format!("{bin_done}: {error}"), Tone::Danger, cx);
                        }
                    }
                    this.refresh_live(cx);
                    cx.notify();
                });
            }),
        );
        cx.notify();
    }

    /// Запустить установленную копию: переиспользуем запуск Пульта по
    /// бинарнику (профиль, история и живой снимок — общие). Предмета Пульта
    /// с таким бинарником нет — запустить нечего, и это сказано честно.
    fn store_launch(&mut self, bin: &str, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        match self.items.iter().position(|item| item.bin.as_deref() == Some(bin)) {
            Some(index) => self.run_item(index, false, false, cx),
            None => {
                self.push_toast(format!("{bin}: {}", t("программа не подключена к Пульту")), Tone::Warning, cx);
            }
        }
    }

    /// Главное действие карточки: ход установки, повтор, обновить, запустить или поставить.
    fn store_main_action(&mut self, palette: Palette, entry: &Entry, state: &ProgramState, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let bin = entry.program.bin.clone();
        let key = entry.program.key();
        let mut row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        // Клон задачи сюда: ручки фокуса ниже берут состояние мутабельно.
        let job = self.forge_store.jobs.get(&bin).cloned();
        match job {
            Some(Job::Running) => {
                let focus_note = t("Ставлю…").to_owned();
                row = row
                    .child(Progress::indeterminate_at(palette, ElementId::from(format!("shell-store-progress-{key}")), focus_note.clone()))
                    .child(Note::decorative(palette, focus_note));
            }
            Some(Job::Failed(error)) => {
                let program = entry.program.clone();
                let focus = self.forge_store.focus_handle(cx, &format!("retry:{key}"));
                row = row
                    .child(
                        Button::secondary_at(palette, ElementId::from(format!("shell-store-retry-{key}")), t("Повторить"))
                            .label(t("Повторить"))
                            .disabled(!editable)
                            .focus(focus)
                            .on_click(cx, move |this, _window, cx| this.store_install(&program, cx)),
                    )
                    .child(Note::decorative(
                        palette,
                        format!("{} · {error}", t("Не поставилось: смотрите журнал задач")),
                    ));
            }
            None => {
                let program = entry.program.clone();
                let (label, focus_key, id) = match state {
                    ProgramState::Update(_) => (t("Обновить"), format!("update:{key}"), "shell-store-update"),
                    ProgramState::Current(_) => (t("Запустить"), format!("launch:{key}"), "shell-store-launch"),
                    ProgramState::Fresh => (t("Установить"), format!("install:{key}"), "shell-store-install"),
                };
                let focus = self.forge_store.focus_handle(cx, &focus_key);
                let bin_click = bin.clone();
                let launch = matches!(state, ProgramState::Current(_));
                row = row.child(
                    Button::secondary_at(palette, ElementId::from(format!("shell-store-{id}-{key}")), label)
                        .label(label)
                        .disabled(!editable)
                        .focus(focus)
                        .on_click(cx, move |this, _window, cx| {
                            if launch {
                                this.store_launch(&bin_click, cx);
                            } else {
                                this.store_install(&program, cx);
                            }
                        }),
                );
            }
        }
        row
    }

    /// Бейдж состояния программы против её выпуска.
    fn store_badge(palette: Palette, entry: &Entry, state: &ProgramState) -> Badge {
        match state {
            ProgramState::Update(label) => Badge::decorative(
                palette,
                Tone::Warning,
                format!("{label} → {}", entry.program.version),
            ),
            ProgramState::Current(label) => {
                Badge::decorative(palette, Tone::Success, format!("{} {label}", t("Установлена")))
            }
            ProgramState::Fresh => Badge::decorative(palette, Tone::Neutral, entry.program.version.to_string()),
        }
    }

    /// Карточка программы в списке каталога.
    fn store_card(&mut self, palette: Palette, entry: Entry, state: ProgramState, cx: &mut Context<Self>) -> Div {
        let key = entry.program.key();
        let title = title_of(&entry);
        let open_key = key.clone();
        let title_focus = self.forge_store.focus_handle(cx, &format!("open:{key}"));
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap(px(sizes::GAP_X))
            .child(
                Button::ghost_at(palette, ElementId::from(format!("shell-store-open-{key}")), title.clone())
                    .label(title)
                    .focus(title_focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.forge_store.open = Some(open_key.clone());
                        cx.notify();
                    }),
            )
            .child(Self::store_badge(palette, &entry, &state));
        body = body.child(header);
        if entry.tool {
            body = body.child(Badge::decorative(palette, Tone::Neutral, t("инструмент")));
        }
        let text = entry.description.clone().unwrap_or_else(|| entry.program.repo.slug());
        body = body.child(Note::decorative(palette, text));
        body = body.child(self.store_main_action(palette, &entry, &state, cx));
        // Заголовок карточки — кнопка выше: она же открывает сведения.
        div().child(Card::at(palette, ElementId::from(format!("shell-store-card-{key}")), key.clone()).child(body))
    }

    /// Подробная карточка открытой программы: поля выпуска, версии на диске
    /// с откатом, заметки и удаление — как egui `detail` плюс версии вкладки
    /// «Установка» (`ui/install.rs`).
    fn store_detail(&mut self, palette: Palette, entry: Entry, state: ProgramState, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let key = entry.program.key();
        let bin = entry.program.bin.clone();
        let mut page = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let back_focus = self.forge_store.focus_handle(cx, "back");
        page = page.child(
            Button::ghost(palette, "shell-store-back", t("К списку"))
                .focus(back_focus)
                .on_click(cx, |this, _window, cx| {
                    this.forge_store.open = None;
                    this.forge_store.uninstall_armed = None;
                    cx.notify();
                }),
        );

        let title = title_of(&entry);
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        body = body.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(px(sizes::GAP_X))
                .child(CardTitle::decorative(palette, Icon::Package, title.clone()))
                .child(Self::store_badge(palette, &entry, &state)),
        );
        body = body.child(Note::decorative(
            palette,
            entry.description.clone().unwrap_or_else(|| entry.program.repo.slug()),
        ));
        body = body.child(self.store_main_action(palette, &entry, &state, cx));

        let installed_text = match &state {
            ProgramState::Fresh => t("не установлена").to_owned(),
            ProgramState::Update(label) | ProgramState::Current(label) => label.clone(),
        };
        body = body.child(
            FieldRow::decorative(palette, t("Установлена"))
                .child(Mono::decorative(palette, installed_text)),
        );
        let mut latest = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        latest = latest.child(Mono::decorative(palette, entry.program.version.to_string()));
        if entry.program.release.published > 0 {
            latest = latest.child(Note::decorative(palette, anvil_core::i18n::ago(entry.program.release.published)));
        }
        body = body.child(FieldRow::decorative(palette, t("Последний выпуск")).child(latest));
        body = body.child(
            FieldRow::decorative(palette, t("Размер")).child(Note::decorative(palette, bytes_text(entry.program.size))),
        );
        let mut repo_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        repo_row = repo_row.child(Mono::decorative(palette, entry.program.repo.slug()));
        if entry.private {
            repo_row = repo_row.child(Badge::decorative(palette, Tone::Neutral, t("закрытый")));
        }
        body = body.child(FieldRow::decorative(palette, t("Репозиторий")).child(repo_row));

        // Версии на диске и откат — из снимка установок, как вкладка «Установка».
        let versions: Vec<(String, i64)> = self.snapshot.versions.get(&bin).cloned().unwrap_or_default();
        if !versions.is_empty() {
            body = body.child(SectionLabel::new(palette, "shell-store-versions-label", t("Версии")));
            for (label, when) in &versions {
                let current = matches!(&state, ProgramState::Update(c) | ProgramState::Current(c) if c == label);
                let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                row = row.child(Dot::decorative(palette, if current { Tone::Accent } else { Tone::Neutral }));
                row = row.child(Mono::decorative(palette, label.clone()));
                row = row.child(Note::decorative(
                    palette,
                    format!("{} {}", t("поставлена"), anvil_core::i18n::ago(*when)),
                ));
                if current {
                    row = row.child(Badge::decorative(palette, Tone::Accent, t("текущая")));
                } else {
                    let bin_click = bin.clone();
                    let version_click = label.clone();
                    let focus = self.forge_store.focus_handle(cx, &format!("activate:{key}:{label}"));
                    row = row.child(
                        Button::ghost_at(
                            palette,
                            ElementId::from(format!("shell-store-activate-{key}-{label}")),
                            t("Сделать текущей"),
                        )
                        .label(t("Сделать текущей"))
                        .disabled(!editable)
                        .focus(focus)
                        .on_click(cx, move |this, _window, cx| this.store_activate(bin_click.clone(), version_click.clone(), cx)),
                    );
                }
                body = body.child(row);
            }
        }

        body = body.child(Note::decorative(
            palette,
            t("Контрольная сумма SHA-256 сверяется с SHA256SUMS выпуска перед установкой."),
        ));
        body = body.child(Note::decorative(palette, t("Данные программы при удалении не трогаются.")));

        let mut actions = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        let release_url = entry.program.release.url.clone();
        let notes_focus = self.forge_store.focus_handle(cx, &format!("notes:{key}"));
        actions = actions.child(
            Button::ghost(palette, "shell-store-notes", t("Заметки выпуска"))
                .focus(notes_focus)
                .on_click(cx, move |_this, _window, cx| cx.open_url(&release_url)),
        );
        let repo_url = format!("https://github.com/{}", entry.program.repo.slug());
        let page_focus = self.forge_store.focus_handle(cx, &format!("page:{key}"));
        actions = actions.child(
            Button::ghost(palette, "shell-store-page", t("Страница на GitHub"))
                .focus(page_focus)
                .on_click(cx, move |_this, _window, cx| cx.open_url(&repo_url)),
        );
        if !matches!(state, ProgramState::Fresh) {
            let armed = self.forge_store.uninstall_armed.as_deref() == Some(bin.as_str());
            if armed {
                body = body.child(Note::decorative(
                    palette,
                    t("Удалить установку программы? Данные программы не трогаются."),
                ));
                let program = entry.program.clone();
                let cancel_focus = self.forge_store.focus_handle(cx, &format!("uninstall-cancel:{key}"));
                actions = actions
                    .child(
                        Button::danger(palette, "shell-store-uninstall-do", t("Удалить установку"))
                            .disabled(!editable || matches!(self.forge_store.jobs.get(&bin), Some(Job::Running)))
                            .focus(self.forge_store.focus_handle(cx, &format!("uninstall-do:{key}")))
                            .on_click(cx, move |this, _window, cx| this.store_uninstall(&program, cx)),
                    )
                    .child(
                        Button::ghost(palette, "shell-store-uninstall-cancel", t("Отмена"))
                            .focus(cancel_focus)
                            .on_click(cx, |this, _window, cx| {
                                this.forge_store.uninstall_armed = None;
                                cx.notify();
                            }),
                    );
            } else {
                let bin_click = bin.clone();
                let arm_focus = self.forge_store.focus_handle(cx, &format!("uninstall:{key}"));
                actions = actions.child(
                    Button::danger(palette, "shell-store-uninstall", t("Удалить"))
                        .disabled(!editable)
                        .focus(arm_focus)
                        .on_click(cx, move |this, _window, cx| {
                            this.forge_store.uninstall_armed = Some(bin_click.clone());
                            cx.notify();
                        }),
                );
            }
        }
        body = body.child(actions);
        page.child(
            Card::at(palette, ElementId::from(format!("shell-store-detail-{key}")), title)
                .child(body),
        )
    }

    /// Экран «Магазин программ»: заголовок с обновлением всех и перечитыванием,
    /// поиск и фильтр, карточки (или подробная карточка), сворачиваемый список
    /// репозиториев без программ. Подпись задаёт `forge_store` в `ShellView`.
    pub(super) fn forge_store(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let _ = window;
        let editable = self.can_edit();
        let demo = self.demo_mode();
        let working = self.store_working();
        if !demo {
            // Источники из локальных файлов — один фон на набор входов, без сети.
            self.store_prepare(cx);
        }
        // Вымышленный каталог — строго демо; иначе каталог из источников и выпусков.
        let (entries, empty) = if demo {
            (self.forge_store.entries.clone(), self.forge_store.empty.clone())
        } else {
            self.store_catalog()
        };
        let states: Vec<ProgramState> = entries.iter().map(|e| self.store_state_of(e)).collect();
        let queued: Vec<String> = self.forge_store.queue.iter().map(|p| p.bin.clone()).collect();
        let updates: Vec<Program> = entries
            .iter()
            .zip(&states)
            .filter(|(e, s)| {
                matches!(s, ProgramState::Update(_))
                    && !self.forge_store.jobs.contains_key(&e.program.bin)
                    && !queued.contains(&e.program.bin)
            })
            .map(|(e, _)| e.program.clone())
            .collect();

        let mut page = Self::page_base(palette);
        // Шапка: заголовок, справа — обновить все и перечитать.
        let mut header = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        header = header.child(Title::decorative(palette, t("Магазин программ")));
        if !updates.is_empty() {
            let label = format!("{} · {}", t("Обновить все"), updates.len());
            let focus = self.forge_store.focus_handle(cx, "update-all");
            header = header.child(
                Button::primary_at(palette, ElementId::from("shell-store-update-all"), label.clone())
                    .label(label)
                    .disabled(!editable)
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        for program in &updates {
                            this.store_install(program, cx);
                        }
                    }),
            );
        }
        let refresh_focus = self.forge_store.focus_handle(cx, "refresh");
        header = header.child(
            IconButton::new(palette, "shell-store-refresh", Icon::Refresh, t("Перечитать выпуски"))
                .tooltip(t("Перечитать выпуски"))
                // Сеть — только явный запрос в рабочем режиме; в демо и `--config` кнопка спит.
                .disabled(!working || self.forge_store.loading)
                .focus(refresh_focus)
                .on_click(cx, |this, _window, cx| this.store_fetch(cx)),
        );
        if self.forge_store.loading {
            header = header.child(Note::decorative(palette, t("Читаю выпуски…")));
        }
        page = page.child(header);

        // «Выпуски прочитаны» — только там, где их правда читали: демо или явный запрос сделан.
        let fetched = demo || !self.forge_store.releases.is_empty();
        let read_note = if fetched && self.forge_store.read_at > 0 {
            format!(" · {} {}", t("выпуски прочитаны"), anvil_core::i18n::ago(self.forge_store.read_at))
        } else {
            String::new()
        };
        page = page.child(Note::decorative(palette, format!("{}{read_note}", t("Репозитории"))));
        if demo {
            if !editable {
                page = page.child(Note::decorative(
                    palette,
                    t("Демо-каталог: адреса вымышлены, установка и удаление отключены."),
                ));
            }
        } else if !working {
            page = page.child(Note::decorative(
                palette,
                t("Режим только чтение: выпуски не запрашиваются, установка и сборка отключены."),
            ));
        } else if self.forge_store.releases.is_empty() && !self.forge_store.loading {
            page = page.child(Note::decorative(
                palette,
                t("Выпуски ещё не прочитаны: нажмите «Перечитать выпуски»."),
            ));
        }

        // Подробная карточка открытой программы — вместо списка.
        if let Some(key) = self.forge_store.open.clone()
            && let Some(pos) = entries.iter().position(|e| e.program.key() == key)
        {
            return page.child(self.store_detail(palette, entries[pos].clone(), states[pos].clone(), cx));
        }
        self.forge_store.open = None;

        // Поиск и фильтр.
        let field = self.store_search_field(palette, cx);
        let focus_filter: Vec<FocusHandle> =
            (0..3).map(|i| self.forge_store.focus_handle(cx, &format!("filter:{i}"))).collect();
        let filter_row = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap(px(sizes::GAP_X))
            .child(div().child(field))
            .child(
                Segmented::new(
                    palette,
                    "shell-store-filter",
                    t("Магазин программ"),
                    vec![
                        SegmentedOption::new(Filter::All, t("Все")),
                        SegmentedOption::new(Filter::Installed, t("Установленные")),
                        SegmentedOption::new(Filter::Updates, t("Обновления")),
                    ],
                    self.forge_store.filter,
                )
                .focus_handles(focus_filter)
                .on_change(cx, |this, choice, _window, cx| {
                    this.forge_store.filter = choice;
                    cx.notify();
                }),
            );
        page = page.child(filter_row);

        let needle = self.forge_store.search_text.borrow().trim().to_lowercase();
        let shown: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                self.forge_store.filter.allows(&states[*i])
                    && (needle.is_empty() || e.program.bin.to_lowercase().contains(&needle))
            })
            .map(|(i, _)| i)
            .collect();
        if shown.is_empty() {
            page = page.child(Note::decorative(palette, t("Программ нет")));
            page = page.child(Note::decorative(palette, t("Здесь появятся программы из выпусков ваших репозиториев: архив по соглашению и SHA256SUMS.")));
        } else {
            for i in shown {
                page = page.child(self.store_card(palette, entries[i].clone(), states[i].clone(), cx));
            }
        }

        // Репозитории без программ: сворачиваемый список внизу, как в egui;
        // у проекта с программой в коде — «Собрать и поставить» за подтверждением.
        if !empty.is_empty() {
            let label = format!(
                "{} · {}",
                if self.forge_store.show_empty { t("Скрыть без выпусков") } else { t("Показать без выпусков") },
                empty.len()
            );
            let focus = self.forge_store.focus_handle(cx, "toggle-empty");
            page = page.child(
                Button::ghost_at(palette, ElementId::from("shell-store-toggle-empty"), label.clone())
                    .label(label)
                    .focus(focus)
                    .on_click(cx, |this, _window, cx| {
                        this.forge_store.show_empty = !this.forge_store.show_empty;
                        cx.notify();
                    }),
            );
            if self.forge_store.show_empty {
                for empty_row in empty.clone() {
                    let mut row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
                    row = row.child(Mono::decorative(palette, empty_row.repo.slug()));
                    if let Some(error) = &empty_row.error {
                        row = row.child(Badge::decorative(palette, Tone::Danger, error.clone()));
                    } else {
                        row = row.child(Badge::decorative(palette, Tone::Neutral, t("нет выпусков")));
                    }
                    if let Some(description) = &empty_row.description {
                        row = row.child(Note::decorative(palette, description.clone()));
                    }
                    if let Some((path, bin)) = &empty_row.local {
                        let slug = empty_row.repo.slug();
                        match self.forge_store.jobs.get(bin).cloned() {
                            Some(Job::Running) => {
                                row = row
                                    .child(Progress::indeterminate_at(
                                        palette,
                                        ElementId::from(format!("shell-store-local-progress-{slug}")),
                                        t("Собираю и ставлю…"),
                                    ))
                                    .child(Note::decorative(palette, t("Собираю и ставлю…")));
                            }
                            job => {
                                if let Some(Job::Failed(error)) = &job {
                                    row = row.child(Note::decorative(palette, error.clone()));
                                }
                                let armed = self.forge_store.local_armed.as_ref() == Some(&(path.clone(), bin.clone()));
                                if armed {
                                    row = row.child(Note::decorative(
                                        palette,
                                        t("Собрать программу из кода и поставить её?"),
                                    ));
                                    let project = path.clone();
                                    let bin_click = bin.clone();
                                    let do_focus = self.forge_store.focus_handle(cx, &format!("local-do:{slug}"));
                                    row = row.child(
                                        Button::primary_at(
                                            palette,
                                            ElementId::from(format!("shell-store-local-do-{slug}")),
                                            t("Собрать и поставить"),
                                        )
                                        .label(t("Собрать и поставить"))
                                        .disabled(!editable)
                                        .focus(do_focus)
                                        .on_click(cx, move |this, _window, cx| {
                                            this.store_local_install(project.clone(), bin_click.clone(), cx)
                                        }),
                                    );
                                    let cancel_focus = self.forge_store.focus_handle(cx, &format!("local-cancel:{slug}"));
                                    row = row.child(
                                        Button::ghost(palette, "shell-store-local-cancel", t("Отмена"))
                                            .focus(cancel_focus)
                                            .on_click(cx, |this, _window, cx| {
                                                this.forge_store.local_armed = None;
                                                cx.notify();
                                            }),
                                    );
                                } else {
                                    let project = path.clone();
                                    let bin_click = bin.clone();
                                    let arm_focus = self.forge_store.focus_handle(cx, &format!("local:{slug}"));
                                    row = row.child(
                                        Button::ghost_at(
                                            palette,
                                            ElementId::from(format!("shell-store-local-{slug}")),
                                            t("Собрать и поставить"),
                                        )
                                        .label(t("Собрать и поставить"))
                                        .disabled(!editable)
                                        .focus(arm_focus)
                                        .on_click(cx, move |this, _window, cx| {
                                            this.forge_store.local_armed = Some((project.clone(), bin_click.clone()));
                                            cx.notify();
                                        }),
                                    );
                                }
                            }
                        }
                    }
                    page = page.child(row);
                }
            }
        }
        page
    }
}
